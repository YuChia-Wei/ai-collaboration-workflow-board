use super::{Tool, failure, planning_failure};
use crate::binding::typed_command;
use board_composition::{Board, Operation, collaboration::Access, delivery, product_backlog};
use board_wire::{Fault, Result};
use serde_json::{Value, json};
use uuid::Uuid;

fn invalid() -> Fault {
    Fault::invalid("invalid_json")
}
fn uuid(v: &Value) -> Result<Uuid> {
    v.as_str()
        .filter(|s| s.len() == 36)
        .and_then(|s| s.parse().ok())
        .ok_or_else(invalid)
}
fn optional<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    if args[key].is_null() {
        Ok(None)
    } else {
        args[key].as_str().map(Some).ok_or_else(invalid)
    }
}
pub(super) fn invoke(board: &Board, access: &Access, tool: &Tool, args: &Value) -> Result<Value> {
    let schema = &tool.descriptor["inputSchema"];
    let create_workflow = tool.operation == "workflow.create";
    let fields = args.as_object().ok_or_else(invalid)?;
    if fields.keys().any(|k| schema["properties"].get(k).is_none())
        || schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|key| {
                // The published schema requires both fields. The wire format
                // leaves missing names for the workflow command to reject.
                let deferred = create_workflow && matches!(key, "title" | "goal");
                !deferred && !fields.contains_key(key)
            })
    {
        return Err(invalid());
    }
    let id = uuid(&args["project_id"])?;
    let op = || uuid(&args["operation_id"]);
    let expected = || {
        args["expected_revision"]
            .as_i64()
            .and_then(|i| i32::try_from(i).ok())
            .ok_or_else(invalid)
    };
    let unknown = || Fault::missing("operation_unknown");
    let actor = access.subject().to_owned();
    Ok(match (tool.area, tool.operation.as_str()) {
        ("backlog", "read") => json!(board.backlog().get(id).map_err(planning_failure)?),
        ("backlog", "operation_get") => json!(
            board
                .backlog()
                .receipt(id, op()?)
                .map_err(planning_failure)?
                .ok_or_else(unknown)?
        ),
        ("backlog", kind) => {
            let request: product_backlog::Request = typed_command(
                &json!({"expectedRevision":expected()?,"type":kind,"data":args["data"]}),
            )
            .map_err(|_| invalid())?;
            json!(
                board
                    .plan(&product_backlog::Operation {
                        product_id: id,
                        operation_id: op()?,
                        actor,
                        request
                    })
                    .map_err(planning_failure)?
            )
        }
        ("delivery", "read") => json!(board.delivery(id).map_err(failure)?),
        ("delivery", "operation_get") => json!(
            board
                .delivery_receipt(id, op()?)
                .map_err(failure)?
                .ok_or_else(unknown)?
        ),
        ("delivery", "milestones") => {
            let recipient = optional(args, "recipient")?;
            let environment = optional(args, "environment")?;
            json!(
                board
                    .delivery(id)
                    .map_err(failure)?
                    .milestones(recipient, environment)
            )
        }
        ("delivery", "item") => json!(
            board
                .item_delivery(
                    id,
                    uuid(&args["item_id"])?,
                    optional(args, "recipient")?,
                    optional(args, "environment")?
                )
                .map_err(failure)?
        ),
        ("delivery", kind) => {
            let change: delivery::Change = typed_command(
                &json!({"command":format!("delivery.{kind}"),"payload":args["payload"]}),
            )
            .map_err(|_| invalid())?;
            json!(
                board
                    .deliver(&Operation {
                        product_id: id,
                        operation_id: op()?,
                        actor,
                        expected_revision: expected()?,
                        change
                    })
                    .map_err(failure)?
            )
        }
        ("planning", "read") => {
            let (catalog, workflows) = board.linked_work(id, access).map_err(failure)?;
            let mut result = json!({"project_id":id,"catalog":catalog});
            result["workflows"] = Value::Array(workflows);
            result
        }
        ("planning", kind) => {
            // Workflow revisions use the full safe JSON integer range.
            // Delivery and backlog instead bind a 32-bit integer.
            let revision = args["expected_revision"].as_i64().ok_or_else(invalid)?;
            let pbis = args["pbis"].as_array().ok_or_else(invalid)?;
            let mut payload = json!({"type":kind,"expectedRevision":revision,"pbis":pbis});
            if create_workflow {
                payload["title"] = optional(args, "title")?.into();
                payload["goal"] = optional(args, "goal")?.into();
            }
            board
                .link(
                    id,
                    args["workflow_id"].as_str().ok_or_else(invalid)?,
                    args["operation_id"].as_str().ok_or_else(invalid)?,
                    payload,
                    access,
                )
                .map_err(failure)?
        }
        _ => return Err(Fault::new("unsupported_command", "unsupported")),
    })
}
