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
    let fields = args.as_object().ok_or_else(invalid)?;
    if fields.keys().any(|k| schema["properties"].get(k).is_none())
        || schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|k| !fields.contains_key(k.as_str().unwrap_or_default()))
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
        ("delivery", "milestones") => json!(
            board
                .delivery(id)
                .map_err(failure)?
                .milestones(optional(args, "recipient")?, optional(args, "environment")?)
        ),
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
            let plan = board.planning(id, access).map_err(failure)?;
            json!({"project_id":id,"catalog":plan["catalog"],"workflows":plan["workflows"]})
        }
        ("planning", kind) => {
            let mut payload =
                json!({"type":kind,"expectedRevision":expected()?,"pbis":args["pbis"]});
            if kind == "workflow.create" {
                payload["title"] = args["title"].clone();
                payload["goal"] = args["goal"].clone()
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
