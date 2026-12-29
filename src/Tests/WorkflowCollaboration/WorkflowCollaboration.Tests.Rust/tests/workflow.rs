use board_composition::{
    Board,
    collaboration::{self, Access, PROFILE, reference},
};
use board_wire::Schema;
use serde_json::{Value, json};
use uuid::Uuid;

const EXAMPLES: &str = include_str!("../../../../BC-Contracts/Collaboration/examples.json");

#[test]
fn validate_all_41_portable_examples() {
    let mut counts = [0; 3];
    let examples: Vec<Value> = serde_json::from_str(EXAMPLES).unwrap();
    for row in examples {
        let schema = row["schema"].as_str().unwrap();
        let index = match schema {
            "command" => 0,
            "query" => 1,
            _ => 2,
        };
        if index < 2 {
            collaboration::validate(&row["value"], index == 1).unwrap()
        } else {
            assert!(
                Schema::definition(collaboration::SCHEMA, schema).valid(&row["value"]),
                "{}",
                row["id"]
            )
        }
        counts[index] += 1;
    }
    assert_eq!(counts, [21, 11, 9]);
}

struct Case {
    board: Board,
    id: Uuid,
    examples: Vec<Value>,
    rev: u64,
}
impl Case {
    fn new(dir: &tempfile::TempDir) -> Self {
        let board = Board::web(&dir.path().join("db")).unwrap();
        let id = Uuid::new_v4();
        let examples = serde_json::from_str(EXAMPLES).unwrap();
        let case = Self {
            board,
            id,
            examples,
            rev: 0,
        };
        let mut create = case.example("P01");
        create["project_ref"] = json!({"store_id":"local","namespace":"personal","project_id":id});
        assert_eq!(
            case.board
                .collaborate(create, &Access::local(true))
                .unwrap()["accepted"],
            true
        );
        case
    }
    fn example(&self, name: &str) -> Value {
        self.examples.iter().find(|e| e["id"] == name).unwrap()["value"].clone()
    }
    fn request(&self, name: &str) -> Value {
        let mut command = self.example(name);
        command["workflow_ref"] = reference(self.id, "WF");
        command["expected_revision"] = json!(self.rev);
        command["operation_id"] = json!(Uuid::new_v4());
        command
    }
    fn execute(&mut self, request: Value, access: &Access) -> Value {
        let r = self.board.collaborate(request.clone(), access).unwrap();
        assert_eq!(r["accepted"], true, "{r}");
        assert_eq!(self.board.collaborate(request, access).unwrap(), r);
        self.rev += 1;
        assert_eq!(r["revision"], self.rev);
        r
    }
    fn accept(&mut self, name: &str) -> Value {
        self.execute(self.request(name), &Access::local(true))
    }
    fn query(&self, name: &str, mut payload: Value) -> Value {
        payload["workflow_ref"] = reference(self.id, "WF");
        self.board.query(&json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":name,"payload":payload}),&Access::local(false)).unwrap()
    }
    fn context(&self) -> Value {
        self.query("workflow.context", json!({"limit":1}))
    }
    fn refuse(&self, request: Value, code: &str) {
        let r = self
            .board
            .collaborate(request.clone(), &Access::local(true))
            .unwrap();
        assert_eq!(r["accepted"], false);
        assert_eq!(r["failure"]["error"], code);
        assert_eq!(
            self.board
                .collaborate(request, &Access::local(true))
                .unwrap(),
            r
        );
        assert_eq!(self.context()["revision"], self.rev);
    }
}

#[test]
fn decision_assignment_generation_pinned_document_and_closure() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Case::new(&dir);
    c.accept("C01");
    c.refuse(c.request("C02"), "no_ready_task");
    c.accept("C07");
    c.accept("C16");
    c.refuse(c.request("C17"), "decision_actor_mismatch");
    assert_eq!(
        c.context()["tasks"]["items"][0]["blocking_decision_ids"],
        json!(["Q1"])
    );
    let mut human = Access::local(true);
    human.actor["kind"] = "human".into();
    c.execute(c.request("C17"), &human);
    assert_eq!(
        c.query(
            "decision.read",
            json!({"decision_id":"Q1","decision_revision":2,"at_revision":c.rev})
        )["resolution"]["value"],
        "A"
    );
    c.accept("C02");
    c.accept("C03");
    c.accept("C04");
    c.accept("C09");
    let first = c.context()["tasks"]["items"][0]["assignment"]["ref"].clone();
    let handoff: Value = serde_json::from_str(include_str!(
        "../../../Conformance/WorkflowCollaboration/handoff.json"
    ))
    .unwrap();
    for name in ["C10", "C12"] {
        let mut r = c.request(name);
        r["payload"]["assignment"] = first.clone();
        if name == "C10" {
            r["payload"]["summary"] = handoff["next"]["summary"].clone();
            r["payload"]["evidence"] = handoff["next"]["evidence"].clone();
        }
        c.execute(r, &Access::local(true));
    }
    c.accept("C13");
    c.accept("C09");
    let second = c.context()["tasks"]["items"][0]["assignment"]["ref"].clone();
    assert_eq!(second["generation"], 2);
    let mut stale = c.request("C11");
    stale["payload"]["assignment"] = first;
    c.refuse(stale, "assignment_expired");
    let mut release = c.request("C11");
    release["payload"]["assignment"] = second;
    c.execute(release, &Access::local(true));
    c.accept("C09");
    let third = c.context()["tasks"]["items"][0]["assignment"]["ref"].clone();
    c.accept("C08");
    let mut finish = c.request("C14");
    finish["payload"]["assignment"] = third;
    c.execute(finish, &Access::local(true));
    c.accept("C06");
    c.accept("C18");
    c.accept("C19");
    c.refuse(c.request("C03"), "terminal_workflow");
    let context = c.context();
    assert_eq!(context["workflow"]["status"], "completed");
    let plan = c.board.snapshot(c.id, &Access::local(false)).unwrap();
    let row = &plan.workflows[0];
    assert_eq!(row["evidence"], handoff["next"]["evidence"]);
    assert_eq!(
        row["checkpoints"][0]["observation"],
        c.example("C19")["payload"]["observation"]
    );
    assert_eq!(
        row["latest_handoff"]["handoff"],
        c.example("C18")["payload"]["handoff"]
    );
    assert_eq!(row["latest_handoff"]["workflow_revision"], c.rev - 1);
    assert_eq!(
        row["history"],
        json!([{"revision":1,"action":"created",
        "at":row["created_at"],"pbis":[],"external_work_refs":c.example("C01")["payload"]["external_work_refs"]}])
    );
    assert_eq!(
        row["document_heads"]["plan"]["ref"],
        c.example("C19")["payload"]["document_refs"][0]
    );
    assert!(row.get("facts").is_none());
    assert_eq!(context["handoffs"]["total"], 3);
    let page = c.query(
        "context.page",
        json!({"section":"handoffs","cursor":context["handoffs"]["cursor"]}),
    );
    assert_eq!(page["page"]["items"][0]["task_id"], "T1");
    let task = c.query(
        "task.read",
        json!({"task_id":"T1","definition_revision":1,"at_revision":c.rev}),
    );
    assert_eq!(task["result"]["summary"], "分析完成");
    let doc = c.query(
        "document.read",
        json!({"document_ref":task["result"]["artifacts"][0]["ref"]}),
    );
    assert_eq!(doc["content"], "分析結果\n");
}

#[test]
fn cyclic_definition_rolls_back_document_and_next_valid_change_can_reuse_revision() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Case::new(&dir);
    c.accept("C01");
    let mut bad = c.request("C07");
    let mut second = bad["payload"]["task_changes"][0].clone();
    second["definition"]["id"] = "T2".into();
    second["definition"]["dependencies"] = json!(["T1"]);
    bad["payload"]["task_changes"][0]["definition"]["dependencies"] = json!(["T2"]);
    bad["payload"]["task_changes"]
        .as_array_mut()
        .unwrap()
        .push(second);
    c.refuse(bad, "dependency_cycle");
    assert!(c.context()["workflow"]["plan"].is_null());
    c.accept("C07");
    c.accept("C15");
    c.accept("C05");
    assert_eq!(c.context()["workflow"]["status"], "cancelled");
}

#[test]
fn active_card_matches_the_full_workflow_and_excludes_history_and_private_notes() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Case::new(&dir);
    let read_only = Access::local(false);
    let planner = Access::local(true);
    let mut denied = planner.clone();
    denied.rights.remove("read");
    assert!(c.board.overview(c.id, &denied).is_err());
    assert!(c.board.planning(c.id, &denied).is_err());
    assert!(c.board.linked_work(c.id, &denied).is_err());
    let overview =
        |c: &Case, a: &Access| serde_json::to_value(c.board.overview(c.id, a).unwrap()).unwrap();
    let draft = json!({
        "product_id":c.id,"workflow_count":1,"active_workflows":[],
        "catalog":{"revision":0,"coverage":"unknown","observed_at":null},"can_plan":false
    });
    c.accept("C01");
    assert_eq!(overview(&c, &read_only), draft);
    c.accept("C07");
    c.accept("C02");
    c.accept("C09");
    let mut block = c.request("C12");
    block["payload"]["assignment"] = c.context()["tasks"]["items"][0]["assignment"]["ref"].clone();
    c.execute(block, &planner);
    c.accept("C16");
    let plan = c.board.planning(c.id, &read_only).unwrap();
    let (catalog, workflows) = c.board.linked_work(c.id, &read_only).unwrap();
    assert_eq!(plan["workflows"], Value::Array(workflows));
    assert_eq!(plan["catalog"], json!(catalog));
    let workflow = &plan["workflows"][0];
    assert_eq!(workflow["status"], "active");
    assert_eq!(
        workflow["blocked_tasks"],
        json!([{"id":"T1","title":"分析"}])
    );
    assert_eq!(
        workflow["pending_decisions"],
        json!([{"id":"Q1","title":"採用哪個方案"}])
    );
    assert_eq!(plan["can_plan"], false);
    let mut expected = draft.clone();
    expected["active_workflows"] = json!([{
        "workflow_ref":reference(c.id,"WF"),"title":"Workflow","source":"collaboration/2",
        "status":"active","updated_at":workflow["updated_at"],"pbi_count":0,
        "blocked_tasks":workflow["blocked_tasks"],"pending_decisions":workflow["pending_decisions"]
    }]);
    assert_eq!(overview(&c, &read_only), expected);
    expected["can_plan"] = true.into();
    assert_eq!(overview(&c, &planner), expected);
    assert_eq!(c.board.planning(c.id, &planner).unwrap()["can_plan"], true);
    c.accept("C05");
    assert_eq!(overview(&c, &read_only), draft);
}

#[test]
fn activity_does_not_hide_invalid_utf8_in_unprojected_fields() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Case::new(&dir);
    c.accept("C01");
    let access = Access::local(false);
    assert!(c.board.overview(c.id, &access).is_ok());
    let db = rusqlite::Connection::open(dir.path().join("db")).unwrap();
    assert_eq!(db.execute(
        "UPDATE collaboration_workflows SET state=replace(state, ?, CAST(x'ff' AS TEXT)) WHERE product_id=?",
        [c.example("C01")["payload"]["goal"].as_str().unwrap(),&c.id.to_string()]
    ).unwrap(),1);
    assert!(c.board.snapshot(c.id, &access).is_err());
    assert!(c.board.overview(c.id, &access).is_err());
}
