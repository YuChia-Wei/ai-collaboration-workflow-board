//! Test-only DT-09 bridge. Each invocation opens a real, isolated desktop workspace.
//! No HTTP, SQL or product-only bypass is exposed through this program.
use board_composition::product_registry::{Action, Change, Request};
use board_composition::work_records::{Record, record};
use board_desktop::workspace::{Error, Intent, RecordSet, Result, Workspace};
use serde_json::json;
use std::{
    env,
    io::{self, Read},
    path::Path,
};
use uuid::Uuid;

fn when(work: &Workspace, id: Uuid, ns: &str, action: &str, raw: &[u8]) -> Result<Record> {
    let set = RecordSet::Portable(ns.into());
    match action {
        "create" => Ok(json!(work.change(&Change {
            product_id: id,
            action: Action::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "交接".into()
            }
        })?)
        .into()),
        "preflight" | "restore" => {
            let info = work.preflight(id, ns, raw)?;
            if action == "preflight" {
                Ok(
                    json!({"manifest":info.manifest,"principal":info.principal,"empty":info.empty,"originals":info.source_principals}),
                ).map(Record::from)
            } else {
                work.submit(&info.confirm()?).map(Record::from)
            }
        }
        "recover" => {
            let mut saved = vec![];
            for pending in work.intents(id)? {
                let receipt = work.lookup(&pending)?.ok_or(Error::Mismatch)?;
                work.acknowledge(&pending, &receipt)?;
                saved.push(receipt);
            }
            Ok(json!(saved).into())
        }
        "export" => work.export(id, ns),
        "command" => {
            let body = Record::parse(raw)?;
            let entry = Intent::Record {
                product: id,
                set,
                body,
            };
            let result = work.submit(&entry)?;
            work.acknowledge(&entry, &result)?;
            Ok(result.into())
        }
        _ => Err(Error::Mismatch),
    }
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [path, product, ns, action] = args.as_slice() else {
        return Err("expected directory, product, namespace, action".into());
    };
    let mut raw = vec![];
    io::stdin().read_to_end(&mut raw)?;
    let work = Workspace::open(Path::new(path))?;
    let report = match when(&work, product.parse()?, ns, action, &raw) {
        Ok(result) => record!({"data":result}),
        Err(e) => record!({"error":e.to_string()}),
    };
    println!("{report}");
    Ok(())
}
