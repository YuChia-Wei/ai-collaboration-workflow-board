use super::Tool;
use serde_json::{Value, json};

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","additionalProperties":false,"properties":properties,"required":required})
}
fn array(schema: Value) -> Value {
    json!({"type":"array","items":schema})
}
fn strings(keys: &[&str]) -> Value {
    let mut props = json!({});
    for k in keys {
        props[k] = json!({"type":"string"})
    }
    object(props, keys)
}
pub(super) fn products(tools: &mut Vec<Tool>) {
    let id = json!({"type":"string","format":"uuid"});
    let option_id = json!({"type":["string","null"],"format":"uuid"});
    let text = json!({"type":"string"});
    let opt = json!({"type":["string","null"]});
    let integer = json!({"type":"integer"});
    let flag = json!({"type":"boolean"});
    let product = object(json!({"project_id":id}), &["project_id"]);
    let lookup = object(
        json!({"project_id":id,"operation_id":id}),
        &["project_id", "operation_id"],
    );
    for (area, name, op, description, schema) in [
        (
            "backlog",
            "backlog_read",
            "read",
            "Read items, flows, revision and calendarRevision.",
            product.clone(),
        ),
        (
            "backlog",
            "backlog_operation_get",
            "operation_get",
            "Find an original backlog or sprint decision.",
            lookup.clone(),
        ),
        (
            "planning",
            "planning_read",
            "read",
            "Read the observed catalog and pinned workflows.",
            product.clone(),
        ),
        (
            "delivery",
            "delivery_read",
            "read",
            "Read delivery policy and history.",
            product,
        ),
        (
            "delivery",
            "delivery_operation_get",
            "operation_get",
            "Find an original delivery decision.",
            lookup,
        ),
        (
            "delivery",
            "delivery_milestones",
            "milestones",
            "Compare recorded handoffs and observed deployments.",
            object(
                json!({"project_id":id,"recipient":opt,"environment":opt}),
                &["project_id"],
            ),
        ),
        (
            "delivery",
            "delivery_item",
            "item",
            "Trace delivery evidence for a backlog item.",
            object(
                json!({"project_id":id,"item_id":id,"recipient":opt,"environment":opt}),
                &["project_id", "item_id"],
            ),
        ),
    ] {
        tools.push(Tool::new(
            format!("board_{name}"),
            area,
            true,
            op,
            description,
            schema,
        ))
    }
    let flow = object(
        json!({"initial":text,"states":array(strings(&["id","label","category"])),
        "transitions":array(strings(&["from","to","mode"]))}),
        &["initial", "states", "transitions"],
    );
    let date = json!({"type":"string","format":"date"});
    for (name, op, description, input) in [
        (
            "backlog_create",
            "create",
            "Create a backlog item.",
            object(
                json!({"itemId":id,"kind":text,"title":text,
            "description":text,"parentId":option_id,"relatedStoryId":option_id,"expectedBehavior":text,"actualBehavior":text,
            "sprintId":option_id}),
                &["itemId", "kind", "title"],
            ),
        ),
        (
            "backlog_create_story_with_parents",
            "createStoryWithParents",
            "Create a story and its parents atomically.",
            object(
                json!({"itemId":id,"title":text,"featureId":id,"featureTitle":text,"epicId":id,"epicTitle":opt,
                "description":text,"sprintId":option_id}),
                &["itemId", "title", "featureId", "featureTitle", "epicId"],
            ),
        ),
        (
            "backlog_edit",
            "edit",
            "Edit an item. Omit sprintId to keep it or use null to unassign.",
            object(
                json!({"itemId":id,"title":text,"description":text,"relatedStoryId":option_id,"expectedBehavior":text,
                "actualBehavior":text,"sprintId":option_id,"status":opt}),
                &[
                    "itemId",
                    "title",
                    "description",
                    "relatedStoryId",
                    "expectedBehavior",
                    "actualBehavior",
                ],
            ),
        ),
        (
            "backlog_move",
            "move",
            "Reorder siblings. A null beforeId moves to the end.",
            object(
                json!({"itemId":id,"beforeId":option_id}),
                &["itemId", "beforeId"],
            ),
        ),
        (
            "backlog_configure_flow",
            "configureFlow",
            "Set the allowed states and transitions for an item kind.",
            object(json!({"kind":text,"flow":flow}), &["kind", "flow"]),
        ),
        (
            "backlog_transition",
            "transition",
            "Move an item through its configured flow.",
            object(
                json!({"itemId":id,"toState":text,"reason":text,"resolution":opt,"originalId":option_id}),
                &["itemId", "toState"],
            ),
        ),
        (
            "sprint_configure",
            "configureSprints",
            "Set duration in weeks and start weekday. Monday is 1.",
            object(
                json!({"durationWeeks":integer,"startWeekday":integer}),
                &["durationWeeks", "startWeekday"],
            ),
        ),
        (
            "sprint_create",
            "createSprint",
            "Create one or more consecutive sprint periods.",
            object(
                json!({"sprintId":id,"name":text,"startDate":date,"durationWeeks":{"type":["integer","null"]},
                "startWeekday":{"type":["integer","null"]},"saveAsDefault":flag,"following":array(object(json!({"sprintId":id,"name":text}),&["sprintId","name"]))}),
                &["sprintId", "name", "startDate"],
            ),
        ),
        (
            "sprint_reschedule",
            "rescheduleSprint",
            "Move a sprint and optionally later periods.",
            object(
                json!({"sprintId":id,"startDate":date,"durationWeeks":integer,"startWeekday":integer,"includeFollowing":flag}),
                &[
                    "sprintId",
                    "startDate",
                    "durationWeeks",
                    "startWeekday",
                    "includeFollowing",
                ],
            ),
        ),
    ] {
        let source = if name.starts_with("sprint_") {
            "calendarRevision"
        } else {
            "revision"
        };
        let schema = object(
            json!({"project_id":id,"operation_id":id,"expected_revision":integer,"data":input}),
            &["project_id", "operation_id", "expected_revision", "data"],
        );
        tools.push(Tool::new(
            format!("board_{name}"),
            "backlog",
            false,
            op,
            &format!("{description} Use {source} from board_backlog_read."),
            schema,
        ))
    }
    let mut native = object(
        json!({"source":text,"item_id":id,"source_version":text}),
        &["source", "item_id", "source_version"],
    );
    native["properties"]["source"]["const"] = "native".into();
    let observed = strings(&["repository_id", "issue_id", "source_version"]);
    for (name, op, description) in [
        (
            "create_with_pbis",
            "workflow.create",
            "Create a workflow with exact PBI versions.",
        ),
        (
            "link",
            "workflow.link",
            "Link exact native or observed PBI versions.",
        ),
        (
            "unlink",
            "workflow.unlink",
            "Unlink the saved PBI versions.",
        ),
    ] {
        let create = op == "workflow.create";
        let mut properties = json!({"project_id":id,"workflow_id":text,"operation_id":text,"expected_revision":integer,
            "pbis":{"type":"array","minItems":if create{0}else{1},"maxItems":30,"items":{"oneOf":[native,observed]}}});
        let mut required = vec![
            "project_id",
            "workflow_id",
            "operation_id",
            "expected_revision",
            "pbis",
        ];
        if create {
            for k in ["title", "goal"] {
                properties[k] = text.clone();
                required.push(k)
            }
        }
        tools.push(Tool::new(
            format!("board_workflow_{name}"),
            "planning",
            false,
            op,
            description,
            object(properties, &required),
        ))
    }
    let scope = array(object(
        json!({"item_id":id,"outcome":text,"included":flag,"coverage":text}),
        &["item_id", "outcome", "included"],
    ));
    for (op, description, payload) in [
        (
            "environment",
            "Register or retire an environment.",
            object(
                json!({"environment_id":text,"name":text,"purpose":text,"retired":flag}),
                &["environment_id", "name", "purpose", "retired"],
            ),
        ),
        (
            "policy",
            "Set primary environment, recipient and evidence.",
            object(
                json!({"primary_environment_id":opt,"recipient":text,"evidence_kind":text}),
                &["primary_environment_id", "recipient", "evidence_kind"],
            ),
        ),
        (
            "applicability",
            "Record deployment applicability.",
            object(
                json!({"item_id":id,"deployable":flag}),
                &["item_id", "deployable"],
            ),
        ),
        (
            "draft",
            "Draft an item-scoped handoff.",
            object(
                json!({"handoff_id":text,"artifact":text,"recipient":text,"scope":scope}),
                &["handoff_id", "artifact", "recipient", "scope"],
            ),
        ),
        (
            "record",
            "Record handoff evidence.",
            strings(&[
                "handoff_id",
                "artifact",
                "recipient",
                "evidence_kind",
                "evidence",
                "occurred_at",
            ]),
        ),
        (
            "attempt",
            "Record a deployment attempt without running it.",
            object(
                json!({"attempt_id":text,"environment_id":text,
            "artifact":text,"mode":text,"previous_id":opt,"result":text,"evidence":text,"occurred_at":text,"scope":scope,"handoff_id":opt}),
                &[
                    "attempt_id",
                    "environment_id",
                    "artifact",
                    "mode",
                    "previous_id",
                    "result",
                    "evidence",
                    "occurred_at",
                    "scope",
                ],
            ),
        ),
        (
            "observe",
            "Record an environment observation.",
            strings(&[
                "observation_id",
                "environment_id",
                "artifact",
                "evidence",
                "occurred_at",
            ]),
        ),
    ] {
        let schema = object(
            json!({"project_id":id,"operation_id":id,"expected_revision":integer,"payload":payload}),
            &["project_id", "operation_id", "expected_revision", "payload"],
        );
        tools.push(Tool::new(
            format!("board_delivery_{op}"),
            "delivery",
            false,
            op,
            description,
            schema,
        ))
    }
}
