use crate::{
    Board, OpenError,
    collaboration::Access,
    planning_error,
    source_archive::{self, Operation, Request},
};
use board_wire::Fault;
use serde_json::Value;
use sources_sqlite::source_archive::Store;

impl Board {
    pub fn replica(
        &self,
        envelope: &Value,
        query: bool,
        access: &Access,
    ) -> Result<Value, OpenError> {
        access.require("read")?;
        if access.actor["binding_id"].is_null() {
            return Err(Fault::new("unauthorized", "unauthenticated").into());
        }
        if !query && !access.can("plan") {
            return Err(Fault::forbidden("plan_required").into());
        }
        let req = Request::parse(envelope, query)?;
        let transaction = |tx: &rusqlite::Transaction<'_>| {
            if planning_sqlite::product_registry::find(tx, req.project)
                .map_err(planning_error)?
                .is_none()
            {
                return Err(Fault::missing("project_not_found").into());
            }
            let project = req.project.to_string();
            let store = Store {
                tx,
                owner: &access.owner,
                project: &project,
            };
            match req.operation {
                Operation::Command(cmd) => {
                    let digest =
                        source_archive::request_digest(envelope, &access.owner, &access.actor);
                    source_archive::execute(&store, req.reference, cmd, &digest)
                }
                op => source_archive::query(&store, req.reference, op, access.can("plan")),
            }
        };
        if query {
            self.database.read(transaction)
        } else {
            self.database.write(transaction)
        }
    }
}
