use crate::{Access, Change, PROFILE, domain, links, project_id, string, validate};
use board_wire::{Fault, Result, canonical, digest};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug)]
pub struct Command<'a> {
    pub id: Uuid,
    pub request: Value,
    pub access: &'a Access,
    pub digest: String,
    pub planning: bool,
    pub project: bool,
}

impl<'a> Command<'a> {
    pub fn plan(
        id: Uuid,
        workflow: &str,
        operation: &str,
        payload: Value,
        access: &'a Access,
    ) -> Result<Self> {
        access.require("read")?;
        access.require("plan")?;
        let request = links::prepare(id, workflow, operation, payload)?;
        Self::new(request, access, Some(id))
    }
    pub fn parse(request: Value, access: &'a Access) -> Result<Self> {
        access.require("read")?;
        validate(&request, false)?;
        access.command(string(&request["command"]))?;
        Self::new(request, access, None)
    }
    fn new(request: Value, access: &'a Access, planned_product: Option<Uuid>) -> Result<Self> {
        let project = string(&request["command"]).starts_with("project.");
        // Planning already holds a typed product ID. Resolve its existence in
        // the transaction, just as the registry does. Only external reference
        // objects need the collaboration protocol's strict identifier check.
        let planning = planned_product.is_some();
        let id = match planned_product {
            Some(id) => id,
            None => project_id(
                &request[if project {
                    "project_ref"
                } else {
                    "workflow_ref"
                }],
            )?,
        };
        let purpose = if planning {
            "workflow-board-planning"
        } else if project {
            "workflow-board-project-command-v2"
        } else {
            "workflow-board-command-v2"
        };
        let digest = digest(canonical(
            &json!({"purpose":purpose,"authority":{"owner_id":access.owner,"actor":access.actor},"command":request}),
        ));
        Ok(Self {
            id,
            request,
            access,
            digest,
            planning,
            project,
        })
    }
    pub fn operation(&self) -> &str {
        string(&self.request["operation_id"])
    }
    pub fn workflow(&self) -> &str {
        string(&self.request["workflow_ref"]["workflow_id"])
    }
    pub fn name(&self) -> &str {
        string(&self.request["command"])
    }
    pub fn decide(
        &self,
        current: Option<Value>,
        available: &[Value],
        at: &str,
    ) -> Result<Decision> {
        let before = current
            .as_ref()
            .map(|w| w["revision"].as_u64().unwrap_or(0));
        let mut receipt = json!({"service_contract_version":PROFILE,"schema_version":"2.0",
            "workflow_ref":self.request["workflow_ref"],"operation_id":self.operation(),"request_digest":self.digest,"actor":self.access.actor});
        let change = if self.planning {
            links::apply(current, &self.request, available, self.access, at)
        } else {
            domain::apply(current, &self.request, self.access, at)
        };
        match change {
            Ok(change) => {
                let rev = &change.state["revision"];
                let event = json!({"service_contract_version":PROFILE,"schema_version":"2.0","workflow_ref":receipt["workflow_ref"],
                    "operation_id":self.operation(),"actor":self.access.actor,"occurred_at":at,"revision":rev,
                    "name":event_name(self.name())?,"effects":change.effects});
                receipt["accepted"] = true.into();
                receipt["before_revision"] = before.unwrap_or_default().into();
                receipt["revision"] = rev.clone();
                receipt["accepted_at"] = at.into();
                receipt["effects"] = json!(change.effects);
                Ok(Decision {
                    receipt,
                    accepted: Some((change, event)),
                })
            }
            Err(fault) if !matches!(fault.category, "unsupported" | "unavailable") => {
                receipt["accepted"] = false.into();
                receipt["expected_revision"] = self.request["expected_revision"].clone();
                receipt["current_revision"] = json!(before);
                receipt["recorded_at"] = at.into();
                receipt["failure"] = json!(fault);
                Ok(Decision {
                    receipt,
                    accepted: None,
                })
            }
            Err(fault) => Err(fault),
        }
    }
}
pub struct Decision {
    pub receipt: Value,
    pub accepted: Option<(Change, Value)>,
}

fn event_name(command: &str) -> Result<&'static str> {
    Ok(match command {
        "workflow.create" => "WorkflowCreated",
        "workflow.start" => "WorkflowStarted",
        "workflow.pause" => "WorkflowPaused",
        "workflow.resume" => "WorkflowResumed",
        "workflow.cancel" => "WorkflowCancelled",
        "workflow.complete" => "WorkflowCompleted",
        "workflow.link" => "PortfolioPbisLinked",
        "workflow.unlink" => "PortfolioPbisUnlinked",
        "plan.revise" => "PlanRevised",
        "document.append" => "DocumentAppended",
        "task.claim" => "TaskClaimed",
        "task.progress" => "TaskProgressRecorded",
        "task.release" => "TaskReleased",
        "task.block" => "TaskBlocked",
        "task.unblock" => "TaskUnblocked",
        "task.complete" => "TaskCompleted",
        "task.cancel" => "TaskCancelled",
        "decision.open" => "DecisionOpened",
        "decision.resolve" => "DecisionRecorded",
        "handoff.record" => "HandoffRecorded",
        "checkpoint.append" => "CheckpointAppended",
        _ => return Err(Fault::invalid("invalid_command")),
    })
}
