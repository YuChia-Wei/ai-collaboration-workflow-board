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
    backlog(tools);
    planning(tools);
    delivery(tools);
}

fn read(area: &'static str, op: &str, description: &str, schema: Value) -> Tool {
    Tool::new(
        format!("board_{area}_{op}"),
        area,
        true,
        op,
        description,
        schema,
    )
}

fn id_field() -> Value {
    json!({"type":"string","format":"uuid"})
}
fn product() -> Value {
    object(json!({"project_id":id_field()}), &["project_id"])
}
fn lookup() -> Value {
    object(
        json!({"project_id":id_field(),"operation_id":id_field()}),
        &["project_id", "operation_id"],
    )
}

fn backlog(tools: &mut Vec<Tool>) {
    tools.push(read(
        "backlog",
        "read",
        "Read Scrum items, flows, revision, sprints and calendarRevision.",
        product(),
    ));
    tools.push(read(
        "backlog",
        "operation_get",
        "Look up a backlog or sprint receipt by operation_id.",
        lookup(),
    ));
    let id = id_field();
    let option_id = json!({"type":["string","null"],"format":"uuid"});
    let default_id = json!({"type":["string","null"],"format":"uuid","default":null});
    let text = json!({"type":"string"});
    let empty = json!({"type":"string","default":""});
    let opt = json!({"type":["string","null"],"default":null});
    let integer = json!({"type":"integer"});
    let opt_int = json!({"type":["integer","null"],"default":null});
    let flag = json!({"type":"boolean"});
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
            "Create an Epic, Feature, User Story, Task or Bug.",
            object(
                json!({"itemId":id,"kind":text,"title":text,
            "description":empty,"parentId":default_id,"relatedStoryId":default_id,"expectedBehavior":empty,"actualBehavior":empty,
            "sprintId":default_id}),
                &["itemId", "kind", "title"],
            ),
        ),
        (
            "backlog_create_story_with_parents",
            "createStoryWithParents",
            "Create a story with its parents atomically.",
            object(
                json!({"itemId":id,"title":text,"featureId":id,"featureTitle":text,"epicId":id,"epicTitle":opt,
                "description":empty,"sprintId":default_id}),
                &["itemId", "title", "featureId", "featureTitle", "epicId"],
            ),
        ),
        (
            "backlog_edit",
            "edit",
            "Edit an item. Omit sprintId to keep the assignment or send null to clear it.",
            object(
                json!({"itemId":id,"title":text,"description":text,"relatedStoryId":option_id,"expectedBehavior":text,
                "actualBehavior":text,"sprintId":default_id,"status":opt}),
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
            "Set states and allowed transitions for an item kind.",
            object(json!({"kind":text,"flow":flow}), &["kind", "flow"]),
        ),
        (
            "backlog_transition",
            "transition",
            "Change state using the current flow and record the reason.",
            object(
                json!({"itemId":id,"toState":text,"reason":empty,"resolution":opt,"originalId":default_id}),
                &["itemId", "toState"],
            ),
        ),
        (
            "sprint_configure",
            "configureSprints",
            "Set default duration (1-4 weeks) and start weekday (Monday=1).",
            object(
                json!({"durationWeeks":integer,"startWeekday":integer}),
                &["durationWeeks", "startWeekday"],
            ),
        ),
        (
            "sprint_create",
            "createSprint",
            "Create a named sprint and optional following periods.",
            object(
                json!({"sprintId":id,"name":text,"startDate":date,"durationWeeks":opt_int,
                    "startWeekday":opt_int,"saveAsDefault":{"type":"boolean","default":false},
                    "following":{"type":["array","null"],"default":null,
                        "items":object(json!({"sprintId":id,"name":text}),&["sprintId","name"])}}),
                &["sprintId", "name", "startDate"],
            ),
        ),
        (
            "sprint_reschedule",
            "rescheduleSprint",
            "Move a sprint and optionally its following periods.",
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
            &format!("{description} Use {source} from board_backlog_read as expected_revision."),
            schema,
        ))
    }
}

fn planning(tools: &mut Vec<Tool>) {
    tools.push(read("planning","read","Read workflow revisions, linked snapshots and observed PBIs. Read native versions with board_backlog_read.",product()));
    let id = id_field();
    let text = json!({"type":"string"});
    let integer = json!({"type":"integer"});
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
            "Create a workflow with PBI snapshots at revision zero.",
        ),
        (
            "link",
            "workflow.link",
            "Link exact native or observed PBI versions to a workflow.",
        ),
        (
            "unlink",
            "workflow.unlink",
            "Remove linked PBI snapshots using their saved versions.",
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
            &format!("{description} Use the workflow revision and a stable operation_id."),
            object(properties, &required),
        ))
    }
}

fn delivery(tools: &mut Vec<Tool>) {
    let id = id_field();
    let text = json!({"type":"string"});
    let integer = json!({"type":"integer"});
    let flag = json!({"type":"boolean"});
    let opt = json!({"type":["string","null"]});
    let filter = json!({"type":["string","null"],"default":null});
    tools.push(read(
        "delivery",
        "read",
        "Read delivery revision, environments, policy, handoffs, attempts and observations.",
        product(),
    ));
    tools.push(read(
        "delivery",
        "milestones",
        "Compare delivered and deployed items for a recipient and environment.",
        object(
            json!({"project_id":id,"recipient":filter,"environment":filter}),
            &["project_id"],
        ),
    ));
    tools.push(read(
        "delivery",
        "item",
        "Trace handoffs, attempts and observed versions for one item.",
        object(
            json!({"project_id":id,"item_id":id,"recipient":filter,"environment":filter}),
            &["project_id", "item_id"],
        ),
    ));
    tools.push(read(
        "delivery",
        "operation_get",
        "Look up a delivery receipt before retrying an uncertain write.",
        lookup(),
    ));
    let scope = array(object(
        json!({"item_id":id,"outcome":text,"included":flag,"coverage":{"type":"string","default":"partial"}}),
        &["item_id", "outcome", "included"],
    ));
    for (op, description, mut payload) in [
        (
            "environment",
            "Register, update or retire an environment.",
            object(
                json!({"environment_id":text,"name":text,"purpose":text,"retired":flag}),
                &["environment_id", "name", "purpose", "retired"],
            ),
        ),
        (
            "policy",
            "Select the primary environment and expected recipient and evidence.",
            object(
                json!({"primary_environment_id":opt,"recipient":text,"evidence_kind":text}),
                &["primary_environment_id", "recipient", "evidence_kind"],
            ),
        ),
        (
            "applicability",
            "Declare whether an item is deployable.",
            object(
                json!({"item_id":id,"deployable":flag}),
                &["item_id", "deployable"],
            ),
        ),
        (
            "draft",
            "Draft a handoff with item scope, recipient and artifact.",
            object(
                json!({"handoff_id":text,"artifact":text,"recipient":text,"scope":scope}),
                &["handoff_id", "artifact", "recipient", "scope"],
            ),
        ),
        (
            "record",
            "Confirm a drafted handoff with evidence and UTC time.",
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
            "Record evidence of a deployment attempt. Never runs a deployment.",
            object(
                json!({"attempt_id":text,"environment_id":text,
            "artifact":text,"mode":text,"previous_id":opt,"result":text,"evidence":text,"occurred_at":text,"scope":scope,"handoff_id":filter}),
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
            "Record an independently observed environment version with evidence.",
            strings(&[
                "observation_id",
                "environment_id",
                "artifact",
                "evidence",
                "occurred_at",
            ]),
        ),
    ] {
        // The published generic envelope allows null, while each concrete
        // delivery operation rejects a missing payload before execution.
        payload["type"] = json!(["object", "null"]);
        let schema = object(
            json!({"project_id":id,"operation_id":id,"expected_revision":integer,"payload":payload}),
            &["project_id", "operation_id", "expected_revision", "payload"],
        );
        tools.push(Tool::new(
            format!("board_delivery_{op}"),
            "delivery",
            false,
            op,
            &format!("{description} Use the revision from board_delivery_read."),
            schema,
        ))
    }
}
