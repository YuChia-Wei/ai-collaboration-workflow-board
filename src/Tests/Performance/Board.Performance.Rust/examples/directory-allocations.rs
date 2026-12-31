//! Synchronous counterpart to Board.Performance/AllocationChecks.cs.
//! No HTTP, async runtime or worker pool. Create inputs before the intervals.
use board_composition::{
    Board,
    collaboration::Access,
    product_registry::{Action, Change, Page, Product, Request, valid_name},
};
use board_performance::{Counter, Observation, SYSTEM};
use serde_json::{Value, json};
use std::{env, hint::black_box, path::PathBuf};
use uuid::Uuid;

#[global_allocator]
static GLOBAL: Counter = SYSTEM;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const ROUNDS: usize = 7;

struct Samples {
    median: f64,
    data: Value,
}

// Only the repeated operation belongs inside an interval. A measured
// error terminates the entire process before any report is printed.
fn measure(
    iterations: usize,
    expected: usize,
    mut run: impl FnMut() -> Result<usize>,
) -> Result<Samples> {
    let mut bytes = [0; ROUNDS];
    let mut allocations = [0; ROUNDS];
    let mut sqlite = [0; ROUNDS];
    for round in 0..=ROUNDS {
        let before = Observation::begin();
        for _ in 0..iterations {
            assert_eq!(black_box(run()?), expected);
        }
        let observed = Observation::finish(before);
        if let Some(i) = round.checked_sub(1) {
            bytes[i] = observed.rust.bytes_allocated;
            allocations[i] = observed.rust.allocations;
            sqlite[i] = observed.sqlite_bytes.peak;
        }
    }
    let mut sorted = bytes;
    sorted.sort_unstable();
    Ok(Samples {
        median: sorted[ROUNDS / 2] as f64 / iterations as f64,
        data: json!({"iterations":iterations,"bytes":bytes,"allocations":allocations,"sqlitePeakBytes":sqlite}),
    })
}

fn product(index: usize) -> Product {
    Product {
        id: format!("00000000-0000-0000-0000-{index:012}")
            .parse()
            .unwrap(),
        name: format!("產品🧪 {index:03}"),
        revision: 1,
    }
}

fn same_directory(page: &Page, projects: &Value, size: usize) -> bool {
    let Some(rows) = projects["items"].as_array() else {
        return false;
    };
    page.next_cursor.is_none()
        && projects["has_more"] == false
        && projects.get("cursor") == Some(&Value::Null)
        && rows.len() == size
        && page.items.len() == size
        && page
            .items
            .iter()
            .zip(rows)
            .enumerate()
            .all(|(i, (item, row))| {
                let expected = product(i + 1);
                item == &expected
                    && row["name"] == expected.name
                    && row["revision"] == 1
                    && row["project_ref"]["project_id"] == expected.id.to_string()
            })
}

fn query() -> Result<Value> {
    let examples: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../BC-Contracts/Collaboration/examples.json"
    ))?;
    let mut matches = examples.into_iter().filter(|item| item["id"] == "P03");
    let mut input = matches.next().ok_or("missing P03")?;
    assert!(matches.next().is_none());
    let query = input["value"].take();
    assert_eq!(query["query"], "project.list");
    assert_eq!(query["payload"]["limit"], 100);
    Ok(query)
}

fn inspect(board: &Board) -> Result<Value> {
    let planner = Access::local(true);
    let registry = board.registry();
    let query = query()?;
    let projects = || board.query(&query, &planner);
    let boxed = black_box(Box::new(100u32));
    let full_name = "🧪".repeat(160);
    assert_eq!(full_name.encode_utf16().count(), 320);
    assert_eq!(valid_name(&full_name), Some(full_name.as_str()));
    // A black-boxed allocation must be visible, and reading a borrowed
    // value must allocate nothing. Rust has no CLR boxing instructions.
    let make = measure(10000, 100, || Ok(*black_box(Box::new(100u32)) as usize))?;
    let read = measure(10000, 100, || Ok(*black_box(boxed.as_ref()) as usize))?;
    assert_eq!(make.median, size_of::<u32>() as f64);
    assert_eq!(read.median, 0.);
    let name = measure(10000, full_name.len(), || {
        Ok(valid_name(black_box(&full_name))
            .ok_or("invalid name")?
            .len())
    })?;
    let mut pages = Vec::new();
    let mut samples = Vec::new();
    let mut registered = 0;
    for size in [1, 12, 100] {
        for index in registered + 1..=size {
            let item = product(index);
            let receipt = registry.change(&Change {
                product_id: item.id,
                action: Action::Create,
                request: Request {
                    operation_id: Uuid::new_v4(),
                    expected_revision: 0,
                    name: item.name,
                },
            })?;
            assert!(receipt.accepted && receipt.revision == 1);
        }
        registered = size;
        assert!(same_directory(
            &registry.list(100, None)?,
            &projects()?,
            size
        ));
        let direct = measure(200, size, || Ok(registry.list(100, None)?.items.len()))?;
        let collaboration = measure(200, size, || {
            Ok(projects()?["items"]
                .as_array()
                .ok_or("missing items")?
                .len())
        })?;
        assert!(same_directory(
            &registry.list(100, None)?,
            &projects()?,
            size
        ));
        pages.push(
            json!({"size":size,"registry":direct.median,"collaboration":collaboration.median}),
        );
        samples
            .push(json!({"size":size,"registry":direct.data,"collaboration":collaboration.data}));
    }
    Ok(json!({
        "configuration":if cfg!(debug_assertions) {"Debug"} else {"Release"},
        "instrument":"stats_alloc::System","rounds":ROUNDS,
        "control":{"boxAndUnbox":make.median,"unbox":read.median,"validateName":name.median},
        "pages":pages,
        "samples":{"boxAndUnbox":make.data,"unbox":read.data,"validateName":name.data,"pages":samples}
    }))
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let file = PathBuf::from(
        args.next()
            .ok_or("Supply one new absolute test database path")?,
    );
    if args.next().is_some() || !file.is_absolute() || file.try_exists()? {
        return Err("Supply one new absolute test database path".into());
    }
    println!("{}", inspect(&Board::web(&file)?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_page_requires_both_complete_ordered_views() {
        let page = Page {
            items: vec![product(1), product(2)],
            next_cursor: None,
        };
        let rows = page
            .items
            .iter()
            .map(|p| json!({"name":p.name,"project_ref":{"project_id":p.id},"revision":p.revision}))
            .collect::<Vec<_>>();
        let complete = json!({"items":rows,"cursor":null,"has_more":false});
        assert!(same_directory(&page, &complete, 2));
        for path in [
            "/items/0/name",
            "/items/1/project_ref/project_id",
            "/items/0/revision",
            "/cursor",
            "/has_more",
        ] {
            let mut data = complete.clone();
            *data.pointer_mut(path).unwrap() = json!("different");
            assert!(!same_directory(&page, &data, 2));
        }
        assert!(!same_directory(&page, &complete, 1));
        let mut changed = page;
        changed.items.reverse();
        assert!(!same_directory(&changed, &complete, 2));
        changed.items.reverse();
        changed.next_cursor = Some(Uuid::new_v4());
        assert!(!same_directory(&changed, &complete, 2));
    }
}
