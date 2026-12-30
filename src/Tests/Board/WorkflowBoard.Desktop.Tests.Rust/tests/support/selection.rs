use board_composition::{
    Operation, PlanningSnapshot, product_backlog,
    product_registry::{Action, Change, Request},
};
use board_desktop::workspace::{Intent, RecordSet, Workspace};
use serde_json::{Value, json};
use uuid::Uuid;

pub const DATA: &str = include_str!("../../../../../BC-Contracts/Planning/selection-recovery.json");
pub fn apply(work: &Workspace, intent: &Intent) -> Value {
    let saved = work.submit(intent).unwrap();
    work.acknowledge(intent, &saved).unwrap();
    saved
}
fn create(work: &Workspace, d: &Value, id: Uuid) {
    assert!(
        work.change(&Change {
            product_id: id,
            action: Action::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                name: d["product_name"].as_str().unwrap().to_string(),
                expected_revision: 0
            }
        })
        .unwrap()
        .accepted
    );
}
fn observe(work: &Workspace, product_id: Uuid, source: &Value, index: usize) {
    let mut p = source["versions"][index].clone();
    for key in ["repository_id", "issue_id", "number"] {
        p[key] = source[key].clone()
    }
    p["issue_state"] = "open".into();
    p["project_status"] = Value::Null;
    let change = serde_json::from_value(
        json!({"coverage":"complete","observed_at":p["observed_at"],"pbis":[p]}),
    )
    .unwrap();
    assert_eq!(
        apply(
            work,
            &Intent::Observe(Operation {
                product_id,
                operation_id: Uuid::new_v4(),
                expected_revision: index as i32,
                actor: "local-owner".into(),
                change
            })
        )["accepted"],
        true
    );
}
fn selection(s: &PlanningSnapshot) -> Value {
    let native = &s.plan.backlog.items[0];
    let notice = &s.catalog.observation.pbis[0];
    json!([{"source":"native","item_id":native.id,"source_version":native.source_version},
           {"repository_id":notice.repository_id,"issue_id":notice.issue_id,"source_version":notice.source_version}])
}

/// Run the very same business journey through a direct adapter or through
/// separate native processes. No GUI dependencies are needed for the former.
pub fn run(
    recover: impl FnOnce(&std::path::Path, &Value, [(&Intent, &Value); 2]),
    remove: impl FnOnce(&std::path::Path, &Value, &Intent),
) {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let expected = &d["expected"];
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let id = d["product"].as_str().unwrap().parse().unwrap();
    let peer = d["other_product"].as_str().unwrap().parse().unwrap();
    let operation = d["operation_id"].as_str().unwrap();
    let workflow = d["workflow_id"].as_str().unwrap();
    let source = &d["observation"];
    for product in [id, peer] {
        create(&work, &d, product);
    }
    let link = |product, op: &str, pbis| Intent::Link {
        product,
        workflow: workflow.into(),
        operation: op.into(),
        payload: json!({"type":"workflow.create","expectedRevision":0,"title":d["title"],"goal":d["goal"],"pbis":pbis}),
    };
    let other = link(peer, operation, json!([]));
    let other_receipt = apply(&work, &other);
    assert_eq!(other_receipt["accepted"], true);
    let other_before = work.snapshot(peer).unwrap();

    let plan=product_backlog::Operation{product_id:id,operation_id:Uuid::new_v4(),actor:"local-owner".into(),request:
        serde_json::from_value(json!({"type":"create","expectedRevision":0,"data":{"itemId":d["native"]["item_id"],"kind":"Epic","title":d["native"]["title"]}})).unwrap()};
    let receipt = work.submit_plan(&plan).unwrap();
    assert!(receipt.accepted);
    work.confirm_plan(&plan, &receipt).unwrap();
    let delivery=Intent::Deliver(Operation{product_id:id,operation_id:Uuid::new_v4(),expected_revision:0,actor:"local-owner".into(),
        change:serde_json::from_value(json!({"command":"delivery.environment","payload":{"environment_id":"qa","name":"院方驗收","purpose":"核對公告","retired":false}})).unwrap()});
    let sent = apply(&work, &delivery);
    assert_eq!(sent["accepted"], true);

    let human = Intent::Record {
        product: id,
        set: RecordSet::Human,
        body: json!({
        "service_contract_version":"framework-board/1","workflow_id":workflow,"operation_id":operation,
        "type":"create_workflow","expected_revision":0,
        "payload":{"title":"人工盤點","goal":d["goal"],"authorized_scope":"院方","workflow_kind":"audit",
            "owner_skill":"ops","next_step":"核對公告","next_owner":"ops"}}).into(),
    };
    let personal = apply(&work, &human);
    let original_record = work
        .record_context(id, &RecordSet::Human, workflow)
        .unwrap();
    assert_eq!(personal["accepted"], true);

    observe(&work, id, source, 0);
    let stale = link(id, "outdated", selection(&work.snapshot(id).unwrap()));
    observe(&work, id, source, 1);
    let before = work.snapshot(id).unwrap();
    let refused = work.submit(&stale).unwrap();
    assert_eq!(refused["accepted"], false);
    assert_eq!(refused["failure"]["error"], expected["stale"]["error"]);
    assert_eq!(before.workflows.len(), expected["stale"]["workflows"]);
    assert_eq!(work.snapshot(id).unwrap(), before);
    let chosen = selection(&before);
    let active = link(id, operation, chosen.clone());
    work.stage(&active).unwrap();
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.lookup(&active).unwrap(), None);
    assert_eq!(work.snapshot(id).unwrap(), before);
    drop(work.submit(&active).unwrap());
    observe(&work, id, source, 2);
    drop(work);

    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.intents(peer).unwrap().is_empty());
    assert_eq!(
        work.intents(id).unwrap(),
        vec![stale.clone(), active.clone()]
    );
    let saved = work.lookup(&active).unwrap().unwrap();
    assert_eq!(saved["accepted"], true);
    assert_eq!(saved["revision"], expected["recovered"]["revision"]);
    assert!(work.acknowledge(&active, &other_receipt).is_err());
    assert!(work.submit(&link(id, operation, json!([]))).is_err());
    assert_eq!(work.intents(id).unwrap().len(), 2);
    drop(work);
    recover(dir.path(), &d, [(&active, &saved), (&stale, &refused)]);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.lookup(&stale).unwrap().unwrap(), refused);
    assert_eq!(work.lookup(&active).unwrap().unwrap(), saved);
    assert!(work.intents(id).unwrap().is_empty());
    let recovered = work.snapshot(id).unwrap();
    assert_eq!(
        recovered.catalog.observation.pbis[0].source_version,
        source["versions"][2]["source_version"]
    );
    assert_eq!(recovered.workflows.len(), 1);
    let state = &recovered.workflows[0];
    assert_eq!(state["pbis"], state["history"][0]["pbis"]);
    let linked: Vec<_> = state["pbis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!({"title":p["title"],"source_version":p["source_version"]}))
        .collect();
    assert_eq!(
        json!(linked),
        expected["recovered"]["linked"],
        "歷史選取的 source_version"
    );

    let unlink = Intent::Link {
        product: id,
        workflow: workflow.into(),
        operation: "unlink-both".into(),
        payload: json!({"type":"workflow.unlink","expectedRevision":state["revision"],"pbis":chosen}),
    };
    drop(work);
    remove(dir.path(), &d, &unlink);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.intents(id).unwrap().is_empty());
    let after = work.snapshot(id).unwrap();
    assert_eq!(after.workflows.len(), 1);
    let last = &after.workflows[0];
    assert_eq!(last["revision"], expected["unlinked"]["revision"]);
    assert_eq!(last["pbis"], expected["unlinked"]["linked"]);
    let actions: Vec<_> = last["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["action"])
        .collect();
    assert_eq!(json!(actions), expected["unlinked"]["actions"]);
    assert_eq!(last["history"][0], state["history"][0]);
    assert_eq!(work.lookup(&active).unwrap().unwrap(), saved);
    assert_eq!(work.lookup(&other).unwrap().unwrap(), other_receipt);
    assert_eq!(work.lookup(&human).unwrap().unwrap(), personal);
    assert_eq!(work.lookup(&delivery).unwrap().unwrap(), sent);
    assert_eq!(work.snapshot(peer).unwrap(), other_before);
    assert_eq!(
        work.record_context(id, &RecordSet::Human, workflow)
            .unwrap(),
        original_record
    );
    assert_eq!(after.product, before.product);
    assert_eq!(after.plan, before.plan);
    assert_eq!(after.delivery, before.delivery);
    assert_eq!(after.catalog, recovered.catalog);
    assert_eq!(
        json!({"registration":after.product.revision,"backlog":after.plan.backlog.revision,
        "calendar":json!(after.plan)["calendarRevision"],"catalog":after.catalog.revision,"delivery":after.delivery.revision,
        "human":original_record["workflow"]["revision"]}),
        expected["unchanged"]
    );
}
