//! Test-only trusted adapter. Real desktop users cannot select an actor in a form.
use board_composition::{
    collaboration::{Access, reference},
    desktop::Session,
};
use serde_json::{Value, json};
use std::path::Path;
use uuid::Uuid;

fn actor(id: &Value) -> Access {
    let id = id.as_str().unwrap();
    let mut access = Access::local(false);
    access.rights.insert("execute".into());
    access.actor = json!({"subject_id":id,"kind":"agent","binding_id":format!("grant-{id}")});
    access
}

struct Case {
    work: Session,
    examples: Vec<Value>,
    product: Uuid,
    revision: i64,
}

impl Case {
    fn example(&self, id: &str) -> Value {
        self.examples.iter().find(|row| row["id"] == id).unwrap()["value"].clone()
    }

    fn command(&self, id: &str) -> Value {
        let mut cmd = self.example(id);
        cmd["workflow_ref"] = reference(self.product, "notice");
        cmd["expected_revision"] = self.revision.into();
        cmd["operation_id"] = json!(Uuid::new_v4());
        cmd
    }

    fn decide(&mut self, actor: &Access, cmd: Value, failure: Option<&str>) -> Value {
        let board = self.work.board();
        let r = board.collaborate(cmd.clone(), actor).unwrap();
        assert_eq!(r["actor"], actor.actor);
        assert_eq!(r["accepted"], failure.is_none(), "{r}");
        assert_eq!(board.collaborate(cmd, actor).unwrap(), r);
        if let Some(reason) = failure {
            assert_eq!(r["failure"]["error"], reason);
            assert_eq!(r["current_revision"], self.revision);
        } else {
            self.revision += 1;
            assert_eq!(r["revision"], self.revision);
        }
        r
    }

    fn claim(&mut self, who: &Access) -> Value {
        self.decide(who, self.command("C09"), None);
        let review = self
            .work
            .board()
            .review(self.product, "notice", self.revision, who)
            .unwrap();
        let assignment = &review["tasks"][0]["assignment"];
        assert_eq!(assignment["actor"], who.actor);
        assignment["ref"].clone()
    }
}

pub fn given(dir: &Path, complete: bool) -> (Uuid, i64, Value) {
    let input: Value = serde_json::from_str(include_str!(
        "../../../../../Tests/Conformance/WorkflowCollaboration/handoff.json"
    ))
    .unwrap();
    assert_eq!(input["scenario"], "workflow/task-handoff/v1");
    let a = actor(&input["reporter"]);
    let b = actor(&input["successor"]);
    assert_ne!(a.actor, b.actor);
    let planner = Access::local(true);
    let mut c = Case {
        work: Session::open(dir).unwrap(),
        product: Uuid::new_v4(),
        revision: 0,
        examples: serde_json::from_str(include_str!(
            "../../../../../BC-Contracts/Collaboration/examples.json"
        ))
        .unwrap(),
    };
    let mut project = c.example("P01");
    project["project_ref"] =
        json!({"store_id":"local","namespace":"personal","project_id":c.product});
    assert_eq!(
        c.work.board().collaborate(project, &planner).unwrap()["accepted"],
        true
    );
    for id in ["C01", "C07", "C02"] {
        c.decide(&planner, c.command(id), None);
    }
    let first = c.claim(&a);
    let mut progress = c.command("C10");
    progress["payload"]["assignment"] = first.clone();
    progress["payload"]["summary"] = input["first"].clone();
    c.decide(&b, progress.clone(), Some("assignment_actor_mismatch"));
    progress["operation_id"] = json!(Uuid::new_v4());
    c.decide(&a, progress, None);

    let mut found = c.command("C10");
    found["payload"]["assignment"] = first.clone();
    found["payload"]["summary"] = input["next"]["summary"].clone();
    found["payload"]["evidence"] = input["next"]["evidence"].clone();
    let report = c.decide(&a, found, None);
    let mut release = c.command("C11");
    release["payload"]["assignment"] = first.clone();
    c.decide(&a, release, None);
    let second = c.claim(&b);
    let mut expected = input["expected"].clone();
    expected["progress"]["at"] = report["accepted_at"].clone();
    assert_eq!(second["generation"], expected["generation"]);
    let mut stale = c.command("C10");
    stale["payload"]["assignment"] = first;
    c.decide(&b, stale, Some("assignment_expired"));
    if complete {
        c.decide(&planner, c.command("C08"), None);
        let mut finish = c.command("C14");
        finish["payload"]["assignment"] = second;
        let completed = c.decide(&b, finish, None);
        expected["completedAt"] = completed["accepted_at"].clone();
    }
    (c.product, c.revision, expected)
}
