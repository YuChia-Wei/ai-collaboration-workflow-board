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
    for name in ["C10", "C12"] {
        let mut r = c.request(name);
        r["payload"]["assignment"] = first.clone();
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
