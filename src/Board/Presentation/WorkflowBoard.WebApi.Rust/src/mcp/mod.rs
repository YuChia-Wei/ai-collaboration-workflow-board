//! Stateless MCP Streamable HTTP. Each call has its own authenticated Access.
mod product;
mod protocol;
mod schema;
mod transport;

use board_composition::{
    Board, OpenError,
    collaboration::{Access, SCHEMA},
    product_registry,
};
use board_wire::Fault;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;
pub(super) use transport::routes;

struct Tool {
    name: String,
    area: &'static str,
    read: bool,
    operation: String,
    descriptor: Value,
}
impl Tool {
    fn new(
        name: String,
        area: &'static str,
        read: bool,
        operation: &str,
        description: &str,
        schema: Value,
    ) -> Self {
        let descriptor = json!({"name":name,"description":description,"inputSchema":schema,
            "annotations":{"readOnlyHint":read,"idempotentHint":true,"openWorldHint":false}});
        Self {
            name,
            area,
            read,
            operation: operation.into(),
            descriptor,
        }
    }
    fn available(&self, group: &str, access: &Access) -> bool {
        let selected = group.is_empty()
            || group == self.area
            || group == "product" && matches!(self.area, "planning" | "backlog" | "delivery");
        selected
            && access.can("read")
            && (self.read
                || if self.area == "collaboration" {
                    access.command(&self.operation).is_ok()
                } else {
                    access.can("plan")
                })
    }
    fn call(&self, board: &Board, access: &Access, args: Value) -> Result<Value, Fault> {
        if matches!(self.area, "source" | "collaboration") {
            let key = if self.read { "query" } else { "command" };
            if args[key] != self.operation {
                return Err(Fault::invalid("tool_argument_mismatch"));
            }
            return if self.area == "source" {
                board.replica(&args, self.read, access)
            } else if self.read {
                board.query(&args, access)
            } else {
                board.collaborate(args, access)
            }
            .map_err(failure);
        }
        product::invoke(board, access, self, &args)
    }
}
fn dependencies(schema: &Value, defs: &Value, used: &mut Map<String, Value>) {
    match schema {
        Value::Object(obj) => {
            if let Some(key) = schema["$ref"]
                .as_str()
                .and_then(|s| s.strip_prefix("#/$defs/"))
                && !used.contains_key(key)
            {
                used.insert(key.to_owned(), defs[key].clone());
                dependencies(&defs[key], defs, used);
            }
            for sub in obj.values() {
                dependencies(sub, defs, used)
            }
        }
        Value::Array(arr) => {
            for sub in arr {
                dependencies(sub, defs, used)
            }
        }
        _ => {}
    }
}
fn contracts(tools: &mut Vec<Tool>, area: &'static str, prefix: &str, source: &str) {
    let schema: Value = serde_json::from_str(source).expect("embedded schema");
    let defs = &schema["$defs"];
    for kind in ["query", "command"] {
        for variant in defs[kind]["oneOf"].as_array().expect("schema alternatives") {
            let op = variant["properties"][kind]["const"]
                .as_str()
                .expect("named operation");
            let mut input = variant.clone();
            let mut used = Map::new();
            dependencies(&input, defs, &mut used);
            input["$defs"] = Value::Object(used);
            let name = format!("{prefix}_{}", op.replace('.', "_"));
            tools.push(Tool::new(name, area, kind == "query", op, op, input));
        }
    }
}
static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    let mut tools = vec![];
    contracts(&mut tools, "collaboration", "board", SCHEMA);
    contracts(
        &mut tools,
        "source",
        "source",
        board_composition::source_archive::SCHEMA,
    );
    schema::products(&mut tools);
    tools
});

fn failure(e: OpenError) -> Fault {
    match e {
        OpenError::Refused(f) => f,
        OpenError::Invalid(msg) => Fault::invalid(msg),
        OpenError::Missing(msg) => Fault::missing(msg),
        OpenError::Conflict(msg) => Fault::conflict(msg),
        _ => Fault::new("storage_unavailable", "unavailable"),
    }
}
fn planning_failure(e: product_registry::Error) -> Fault {
    use product_registry::Error::*;
    match e {
        NotFound => Fault::missing("product_not_found"),
        Invalid(msg) => Fault::invalid(msg),
        PayloadConflict => Fault::conflict("operation_payload_conflict"),
        Busy | Storage | StorageFull => Fault::new("storage_unavailable", "unavailable"),
    }
}

fn list_tools(access: &Access, group: &str) -> Value {
    let tools = TOOLS.iter().filter(|tool| tool.available(group, access));
    json!({"tools":tools.map(|t|&t.descriptor).collect::<Vec<_>>()})
}

fn call_tool(board: &Board, access: &Access, group: &str, params: &Value) -> Value {
    let call = TOOLS
        .iter()
        .find(|t| params["name"] == t.name && t.available(group, access))
        .ok_or(Fault::forbidden("forbidden"))
        .and_then(|t| t.call(board, access, params["arguments"].clone()));
    let (failed, value) = match call {
        Ok(v) => (v["accepted"] == false, v),
        Err(f) => (true, json!(f)),
    };
    json!({"isError":failed,"structuredContent":value,"content":[{"type":"text","text":value.to_string()}]})
}
