use super::{Result, TIMEOUT, TOTAL, WARMUP, footprint, latency, ms};
use crate::fixture::*;
use board_composition::{
    product_backlog::{self as backlog, Edit, Operation},
    product_registry::{Action, Change, Product, Rejection, Request},
};
use board_desktop::{windows::Worker, workspace::Workspace};
use serde_json::{Value, json};
use std::{path::Path, time::Instant};

/// Both instruments cover the call through the worker, excluding verification.
/// The timing executable never links the instrumented global allocator.
pub trait Meter {
    type Start;
    type Observation;
    fn begin() -> Self::Start;
    fn finish(begin: Self::Start, elapsed_ms: f64) -> Self::Observation;
    fn report(observations: &[Self::Observation]) -> Value;
}

pub struct Elapsed;
impl Meter for Elapsed {
    type Start = ();
    type Observation = f64;
    fn begin() {}
    fn finish(_: (), elapsed_ms: f64) -> f64 {
        elapsed_ms
    }
    fn report(times: &[f64]) -> Value {
        latency(times)
    }
}

fn measure<M: Meter, T>(mut perform: impl FnMut(i32) -> T, mut check: impl FnMut(i32, T)) -> Value {
    let mut samples = Vec::with_capacity(crate::SAMPLES as usize);
    for index in 0..TOTAL {
        let before = M::begin();
        let start = Instant::now();
        let result = perform(index);
        let elapsed = ms(start);
        let observation = M::finish(before, elapsed);
        assert!(elapsed <= TIMEOUT.as_secs_f64() * 1000.);
        check(index, result);
        if index >= WARMUP {
            samples.push(observation);
        }
    }
    M::report(&samples)
}

fn call<T: Send + 'static>(
    worker: &Worker,
    job: impl FnOnce(&Workspace) -> T + Send + 'static,
) -> T {
    worker
        .schedule(job)
        .recv_timeout(TIMEOUT)
        .expect("workspace did not respond")
}

fn edit_command(i: i32) -> Operation {
    Operation {
        product_id: id(1),
        operation_id: id(5000 + i),
        actor: "local-owner".into(),
        request: backlog::Request {
            expected_revision: CARDS + i,
            change: backlog::Change::Edit(Edit {
                item_id: id(101),
                title: format!("新時段 {i:02}"),
                description: String::new(),
                related_story_id: None,
                expected_behavior: String::new(),
                actual_behavior: String::new(),
                sprint_id: None,
                status: None,
            }),
        },
    }
}

fn pair(i: i32) -> [Change; 2] {
    [(6000, "早診"), (7000, "晚診")].map(|(op, name)| Change {
        product_id: id(2),
        action: Action::Rename,
        request: Request {
            operation_id: id(op + i),
            expected_revision: i + 1,
            name: format!("{name} {i:02}"),
        },
    })
}

pub fn pass<M: Meter>(path: &Path) -> Result<Value> {
    let start = Instant::now();
    let work = Workspace::open(path)?;
    let open_ms = ms(start);
    seed(&work, STANDARD);
    let worker = Worker::start(work);
    let directory = measure::<M, _>(
        |_| call(&worker, |w| w.products().unwrap()),
        |_, products| check_directory(&products, PRODUCTS),
    );
    let read_product = measure::<M, _>(
        |i| call(&worker, move |w| read(w, i % PRODUCTS + 1)),
        |i, snapshot| check_snapshot(i % PRODUCTS + 1, snapshot, CARDS),
    );

    // Both passes include the intent, the SQLite transaction and the acknowledgement.
    let edits: Vec<_> = (0..TOTAL).map(edit_command).collect();
    let apply = |i: i32| {
        let op = edits[i as usize].clone();
        call(&worker, move |w| {
            let receipt = w.submit_plan(&op).unwrap();
            w.confirm_plan(&op, &receipt).unwrap();
            receipt
        })
    };
    let mut receipts = vec![];
    let edit = measure::<M, _>(apply, |i, receipt| {
        assert!(receipt.accepted);
        assert_eq!(
            (receipt.product_id, receipt.operation_id, receipt.revision),
            (id(1), id(5000 + i), CARDS + i + 1)
        );
        receipts.push(receipt);
    });
    let replay = measure::<M, _>(apply, |i, receipt| {
        assert_eq!(receipts[i as usize], receipt)
    });

    // Submit both jobs before reading either reply, just like two windows sharing the workspace.
    let changes: Vec<_> = (0..TOTAL).map(pair).collect();
    let mut expected = vec![];
    let rename_pair = measure::<M, _>(
        |i| {
            let answers = changes[i as usize]
                .clone()
                .map(|command| worker.schedule(move |w| w.change(&command).unwrap()));
            answers.map(|rx| rx.recv_timeout(TIMEOUT).expect("rename did not return"))
        },
        |i, results| {
            assert_ne!(results[0].accepted, results[1].accepted);
            for (receipt, command) in results.iter().zip(&changes[i as usize]) {
                assert_eq!(receipt.product_id, id(2));
                assert_eq!(receipt.operation_id, command.request.operation_id);
                assert_eq!(receipt.revision, i + 2);
                if receipt.accepted {
                    assert_eq!(
                        receipt.product,
                        Some(Product {
                            id: id(2),
                            name: command.request.name.clone(),
                            revision: i + 2
                        })
                    );
                } else {
                    assert_eq!(receipt.error, Some(Rejection::RevisionConflict));
                }
            }
            expected.extend(results);
        },
    );
    drop(worker);

    let restart = Instant::now();
    let reopened = Workspace::open(path)?;
    let (first, plan) = read(&reopened, 1);
    let first_read_ms = ms(restart);
    assert_eq!(
        (
            first.revision,
            plan.calendar.calendar_revision,
            plan.backlog.revision
        ),
        (1, 0, CARDS + TOTAL)
    );
    assert_eq!(plan.backlog.items.len(), CARDS as usize);
    assert_eq!(plan.backlog.items[0].id, id(101));
    assert_eq!(
        plan.backlog.items[0].title,
        format!("新時段 {:02}", TOTAL - 1)
    );
    let (second, plan) = read(&reopened, 2);
    assert_eq!(
        Some(second),
        expected.iter().rev().find(|r| r.accepted).unwrap().product
    );
    assert_eq!(
        (plan.backlog.revision, plan.calendar.calendar_revision),
        (CARDS, 0)
    );
    for receipt in &expected {
        let restored = reopened.receipt(receipt.product_id, receipt.operation_id)?;
        assert_eq!(restored.as_ref(), Some(receipt));
    }
    assert!(reopened.pending()?.is_empty() && reopened.unfinished()?.is_empty());
    Ok(
        json!({"openMs":open_ms,"firstReadAfterReopenMs":first_read_ms,"directory":directory,"read":read_product,
        "edit":edit,"replay":replay,"renamePair":rename_pair,"recoveredReceipts":expected.len()}),
    )
}

pub fn run(root: &Path) -> Result<Value> {
    let latency = pass::<Elapsed>(&root.join("latency"))?;
    // Match the reference's second population. No CLR allocation counters are claimed for Rust.
    let repeat = pass::<Elapsed>(&root.join("repeat"))?;
    let retention = retention(&root.join("retention"), |_| footprint())?;
    Ok(json!({"latency":latency,"repeat":repeat,"retention":retention}))
}

/// Baseline and ten checkpoints. Keep bookkeeping outside the allocation
/// measurements and reserve result space before observing the first sample.
pub fn retention<T>(path: &Path, sample: impl Fn(&Worker) -> T) -> Result<Vec<T>> {
    let workspace = Workspace::open(path)?;
    seed(&workspace, STANDARD);
    let worker = Worker::start(workspace);
    let mut states = Vec::with_capacity(11);
    states.push(sample(&worker));
    for _ in 0..10 {
        for _ in 0..100 {
            check_directory(&call(&worker, |w| w.products().unwrap()), PRODUCTS);
            check_snapshot(1, call(&worker, |w| read(w, 1)), CARDS);
        }
        states.push(sample(&worker));
    }
    Ok(states)
}
