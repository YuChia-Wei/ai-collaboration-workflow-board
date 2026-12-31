//! A local exercise created with the same commands, revisions and receipts as the UI.
use super::{Change, Error, Intent, Result, Workspace};
use board_composition::{
    collaboration::{PROFILE, reference},
    product_registry::{Action, Request},
};
use serde_json::{Value, json};
use uuid::Uuid;

const FLOW: &str = "demo-appointments";
const PLAN: &str =
    "# 門診時段查詢\n\n先核對名額，再確認滿診提示與跨月顯示。使用本機合成資料，不連線至任何院所。";
const RESULT: &str =
    "【示範資料】週一上午有 8 個名額，已預約 6 人，可掛號 2 人。週一下午全數額滿。";
const TASKS: [(&str, &str, &str); 4] = [
    (
        "availability",
        "整理剩餘名額",
        "記錄一個可掛號時段和一個已額滿時段。",
    ),
    (
        "message",
        "設計無空位的提示",
        "附上額滿文案，提供查詢下一個時段的入口。",
    ),
    (
        "calendar",
        "核對跨月日期",
        "切換到下個月時，日期從一號開始。",
    ),
    ("review", "試用時段查詢", "分別記錄鍵盤和滑鼠操作結果。"),
];

impl Workspace {
    /// Only for a new, isolated workspace. It cannot import or re-enact external history.
    pub fn create_demo(&self) -> Result<(Uuid, usize)> {
        let product = Uuid::new_v4();
        let create = Change {
            product_id: product,
            action: Action::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "預約服務 · 操作範例".into(),
            },
        };
        let (created, story_id) = self.example_with_story(&create)?;
        self.confirm(&create, &created)?;
        if !created.accepted {
            return Err(Error::Mismatch);
        }
        let board = self.plan(product)?;
        let story = board
            .backlog
            .items
            .iter()
            .find(|item| item.id == story_id)
            .ok_or(Error::Mismatch)?;
        let mut flow = Exercise {
            work: self,
            product,
            revision: 0,
        };
        flow.commit(Intent::Link {
            product, workflow:FLOW.into(), operation:Uuid::new_v4().to_string(),
            payload:json!({"type":"workflow.create","expectedRevision":0,"title":"門診時段查詢 · 協作練習",
                "goal":"讓使用者找到還能掛號的時段。這份合成範例可以修改。",
                "pbis":[{"source":"native","item_id":story.id,"source_version":story.source_version}]}),
        })?;
        let view = self.review(product, FLOW, flow.revision)?;
        flow.send("plan.revise", plan(&view["scope"]))?;
        flow.send("workflow.start", json!({}))?;

        let first = flow.claim("availability")?;
        flow.send(
            "document.append",
            json!({"document":{"document_id":"example",
            "expected_document_revision":0,"content":RESULT},"purpose":"result"}),
        )?;
        flow.send("task.complete",json!({"task_id":"availability","assignment":first,
            "result":{"summary":"兩個時段的名額已核對，詳見範例紀錄。",
                "criterion_results":[{"criterion_index":0,"outcome":"satisfied",
                    "explanation":"上午還有兩個名額，下午已額滿。","evidence_ids":[]}],
                "artifacts":[{"kind":"document","ref":{"document_id":"example","revision":1,
                    "content_hash":board_wire::digest(RESULT)}}],"evidence":[],"limitations":["僅使用合成資料。"]}}))?;

        let calendar = flow.claim("calendar")?;
        flow.send(
            "task.block",
            json!({"task_id":"calendar","assignment":calendar,
            "reason":"尚未確認排班時區。","handoff":{"completed":"已重現跨月問題。",
            "remaining":"依排班時區核對日期。","next_step":"選定測試時區後解除阻塞。",
            "artifact_refs":[],"blockers":["時區待確認"],"limitations":[],"next_actor_hint":null}}),
        )?;

        let message = flow.claim("message")?;
        flow.send(
            "task.progress",
            json!({"task_id":"message","assignment":message,
            "summary":"已草擬「本時段已額滿」，待補下一個時段的操作。","evidence":[]}),
        )?;
        let completed = self.review(product, FLOW, flow.revision)?;
        let tasks = completed["tasks"].as_array().ok_or(Error::Mismatch)?;
        if tasks.len() != TASKS.len()
            || !["pending", "in_progress", "blocked", "completed"]
                .iter()
                .all(|s| tasks.iter().any(|t| t["status"] == *s))
            || !self.pending()?.is_empty()
            || !self.intents(product)?.is_empty()
            || !self.planning_pending(product)?.is_empty()
        {
            return Err(Error::Mismatch);
        }
        Ok((product, tasks.len()))
    }
}

struct Exercise<'a> {
    work: &'a Workspace,
    product: Uuid,
    revision: i64,
}

impl Exercise<'_> {
    fn commit(&mut self, intent: Intent) -> Result<()> {
        let receipt = self.work.submit(&intent)?;
        self.work.acknowledge(&intent, &receipt)?;
        if receipt["accepted"] != true || receipt["revision"] != self.revision + 1 {
            return Err(Error::Mismatch);
        }
        self.revision += 1;
        Ok(())
    }

    fn send(&mut self, command: &str, payload: Value) -> Result<()> {
        self.commit(Intent::Collaborate(json!({
            "service_contract_version":PROFILE,"schema_version":"2.0",
            "workflow_ref":reference(self.product, FLOW),"operation_id":Uuid::new_v4(),
            "expected_revision":self.revision,"command":command,"payload":payload
        })))
    }

    fn claim(&mut self, task: &str) -> Result<Value> {
        self.send(
            "task.claim",
            json!({"task_id":task,"expected_definition_revision":1,"session":null}),
        )?;
        let view = self.work.review(self.product, FLOW, self.revision)?;
        view["tasks"]
            .as_array()
            .and_then(|tasks| tasks.iter().find(|t| t["id"] == task))
            .map(|t| t["assignment"]["ref"].clone())
            .filter(Value::is_object)
            .ok_or(Error::Mismatch)
    }
}

fn plan(scope: &Value) -> Value {
    let basis = json!({"document_id":"plan","revision":1,"content_hash":board_wire::digest(PLAN)});
    let mut changes = Vec::new();
    let mut criteria = Vec::new();
    for (id, title, criterion) in TASKS {
        changes.push(json!({"kind":"add","definition":{"id":id,"title":title,
            "description":criterion,"scope":scope,"completion_criteria":[criterion],
            "dependencies":[],"plan_basis":basis,"inputs":[],"expected_artifacts":[],
            "decision_ids":[],"workstream":null}}));
        criteria.push(json!({"id":format!("req-{id}"),"description":criterion,"task_ids":[id],"document_refs":[]}));
    }
    json!({"plan":{"document_id":"plan","expected_document_revision":0,"content":PLAN},
        "execution_impact":"declared","task_changes":changes,"unaffected_task_ids":[],
        "decision_dispositions":[],"completion_requirements":criteria,"requirement_dispositions":[]})
}
