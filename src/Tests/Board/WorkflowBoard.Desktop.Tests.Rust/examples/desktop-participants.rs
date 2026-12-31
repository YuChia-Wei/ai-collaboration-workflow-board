//! Provision synthetic work for the native participant acceptance test.
//! Never open an existing directory, even if it contains a Rust workspace.
use board_composition::{
    collaboration::reference,
    product_registry::{Action, Change, Request},
};
use board_desktop::workspace::{Intent, RecordSet, Workspace};
use serde_json::{Value, json};
use uuid::Uuid;

fn main() {
    let dir = std::env::args_os()
        .nth(1)
        .expect("new acceptance directory");
    std::fs::create_dir(&dir).unwrap();
    let work = Workspace::open(dir.as_ref()).unwrap();
    let product = Uuid::new_v4();
    assert!(
        work.change(&Change {
            product_id: product,
            action: Action::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "門診受託工作".into()
            }
        })
        .unwrap()
        .accepted
    );
    let save = |request: Intent| {
        let r = work.submit(&request).unwrap();
        assert_eq!(r["accepted"], true, "{r}");
        work.acknowledge(&request, &r).unwrap();
    };
    let workflow = "notice";
    let examples: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../BC-Contracts/Collaboration/examples.json"
    ))
    .unwrap();
    for (index, id) in ["C01", "C07", "C02"].iter().enumerate() {
        let mut cmd = examples.iter().find(|row| row["id"] == *id).unwrap()["value"].clone();
        cmd["workflow_ref"] = reference(product, workflow);
        cmd["expected_revision"] = index.into();
        cmd["operation_id"] = json!(Uuid::new_v4());
        save(Intent::Collaborate(cmd));
    }
    let namespace = "clinic";
    let create = json!({"title":"公告核對","goal":"確認門診異動","source":{"repo":"clinic","commit":"v1","branch":"main"},
        "authorized_scope":"門診","policy_version":"1","template_version":"1","next_step":"通知","next_owner":"ops"});
    let doc = json!({"action":"create","id":"plan","name":"門診異動公告","content":"週日早診照常。\r\n晚診改至週一。\n","final":true});
    for (index, (kind, payload)) in [("create_workflow", create), ("document", doc)]
        .into_iter()
        .enumerate()
    {
        save(Intent::Record{product,set:RecordSet::Portable(namespace.into()),body:json!({
            "namespace":namespace,"workflow_id":workflow,"type":kind,"expected_revision":index,"operation_id":Uuid::new_v4(),"payload":payload
        }).into()});
    }
    assert!(work.unfinished().unwrap().is_empty());
    println!(
        "{}",
        json!({"workspace":work.identity(),"product":product,"workflow":workflow,"namespace":namespace})
    );
}
