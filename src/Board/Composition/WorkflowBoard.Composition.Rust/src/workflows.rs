use crate::{
    Board, OpenError, now, planning_error,
    product_registry::{Action, Product, Rejection, decide},
    source_observation::Catalog,
};
use board_wire::Fault;
use collaboration::{Access, Command, PROFILE, project_id};
use collaboration_sqlite::{Products, execute, overview};
use delivery_sqlite::DELIVERIES;
use planning_sqlite::{product_backlog as backlog, product_registry as registry};
use rusqlite::Transaction;
use serde::Serialize;
use serde_json::{Value, json};
use sources_sqlite::source_observation::CATALOG;
use std::collections::HashSet;
use uuid::Uuid;
type Result<T> = std::result::Result<T, OpenError>;

struct ProductView<'db, 'tx>(&'db Transaction<'tx>);
impl Products for ProductView<'_, '_> {
    fn selections(&self, id: Uuid, selections: &[Value]) -> Result<Vec<Value>> {
        let native: HashSet<_> = selections
            .iter()
            .filter_map(|s| s["item_id"].as_str())
            .collect();
        let observed: HashSet<_> = selections
            .iter()
            .filter_map(|s| Some((s["repository_id"].as_str()?, s["issue_id"].as_str()?)))
            .collect();
        let mut list = vec![];
        if !native.is_empty() {
            for card in backlog::read(self.0, id)
                .map_err(planning_error)?
                .backlog
                .items
            {
                if native.contains(card.id.to_string().as_str()) {
                    list.push(json!({"source":"native","item_id":card.id,"kind":card.kind,"title":card.title,
                        "status":card.status,"source_version":card.source_version,"updated_at":card.updated_at}))
                }
            }
        }
        if !observed.is_empty() {
            let catalog: Catalog = CATALOG.load(self.0, id)?;
            for row in catalog.observation.pbis {
                if observed.contains(&(row.repository_id.as_str(), row.issue_id.as_str())) {
                    list.push(json!(row))
                }
            }
        }
        Ok(list)
    }
    fn register(&self, cmd: &Command<'_>) -> Result<(i32, Option<&'static str>)> {
        let current = registry::find(self.0, cmd.id).map_err(planning_error)?;
        let action = if cmd.name() == "project.create" {
            Action::Create
        } else {
            Action::Rename
        };
        let expected = cmd.request["expected_revision"]
            .as_i64()
            .ok_or(Fault::invalid("invalid_command"))?;
        let name = cmd.request["payload"]["name"]
            .as_str()
            .ok_or(Fault::invalid("invalid_command"))?;
        match decide(cmd.id, current.as_ref(), action, expected, name) {
            Ok(next) => {
                registry::save(self.0, &next).map_err(planning_error)?;
                Ok((next.revision, None))
            }
            Err(reason) => Ok((
                current.map_or(0, |p| p.revision),
                Some(match reason {
                    Rejection::ProductNotFound => "project_not_found",
                    Rejection::ProductAlreadyExists => "project_already_exists",
                    Rejection::RevisionConflict => "revision_conflict",
                    Rejection::InvalidName => "invalid_name",
                }),
            )),
        }
    }
}

fn project_row(product: Product) -> Value {
    json!({"project_ref":{"store_id":"local","namespace":"personal","project_id":product.id},
        "name":product.name,"revision":product.revision,"workflow_contract":PROFILE})
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanningSnapshot {
    pub product: Product,
    pub catalog: Catalog,
    #[serde(rename = "backlog")]
    pub plan: crate::product_backlog::Plan,
    pub delivery: delivery::Delivery,
    pub workflows: Vec<Value>,
    pub can_plan: bool,
}

#[derive(Serialize)]
pub struct ProductOverview {
    product_id: Uuid,
    workflow_count: usize,
    active_workflows: Vec<collaboration::ActiveWorkflow>,
    catalog: CatalogStatus,
    can_plan: bool,
}

#[derive(Serialize)]
struct CatalogStatus {
    revision: i32,
    coverage: String,
    observed_at: Option<String>,
}

impl PlanningSnapshot {
    fn load(tx: &Transaction<'_>, id: Uuid, access: &Access) -> Result<Self> {
        let (product, plan) = backlog::find_plan(tx, id)
            .map_err(planning_error)?
            .ok_or(OpenError::Missing("找不到產品。"))?;
        Ok(Self {
            product,
            catalog: CATALOG.load(tx, id)?,
            plan,
            delivery: DELIVERIES.load(tx, id)?,
            workflows: overview(tx, id)?,
            can_plan: access.can("plan"),
        })
    }
}

impl Board {
    /// A workflow selection and all of its detail belong to one SQLite snapshot.
    /// A later click reads the current revision, even if another window unlinked an item.
    pub fn review_snapshot(
        &self,
        id: Uuid,
        selected: Option<&str>,
        access: &Access,
    ) -> Result<(PlanningSnapshot, Option<Value>)> {
        access.require("read")?;
        self.database.read(|tx| {
            let snapshot = PlanningSnapshot::load(tx, id, access)?;
            let row = match selected {
                Some(name) => Some(
                    snapshot
                        .workflows
                        .iter()
                        .find(|row| row["workflow_id"] == name)
                        .ok_or(Fault::missing("workflow_not_found"))?,
                ),
                None => snapshot.workflows.first(),
            };
            let review = row
                .map(|row| {
                    let name = row["workflow_id"].as_str().ok_or(OpenError::Incomplete)?;
                    let revision = row["revision"].as_i64().ok_or(OpenError::Incomplete)?;
                    collaboration_sqlite::review(tx, id, name, Some(revision), access)
                })
                .transpose()?;
            Ok((snapshot, review))
        })
    }
    pub fn review(
        &self,
        id: Uuid,
        workflow: &str,
        revision: i64,
        access: &Access,
    ) -> Result<Value> {
        self.database
            .read(|tx| collaboration_sqlite::review(tx, id, workflow, Some(revision), access))
    }
    /// A scoped reader needs only this workflow, never the full product snapshot.
    pub fn current_review(&self, id: Uuid, workflow: &str, access: &Access) -> Result<Value> {
        self.database
            .read(|tx| collaboration_sqlite::review(tx, id, workflow, None, access))
    }
    pub fn workflows(&self, id: Uuid) -> Result<Vec<Value>> {
        self.database.read(|tx| overview(tx, id))
    }
    /// A selection only needs the observation catalog and work already
    /// linked. Native cards and deliveries have separate queries.
    pub fn linked_work(&self, id: Uuid, access: &Access) -> Result<(Catalog, Vec<Value>)> {
        access.require("read")?;
        self.database
            .read(|tx| Ok((CATALOG.load(tx, id)?, overview(tx, id)?)))
    }
    pub fn planning(&self, id: Uuid, access: &Access) -> Result<Value> {
        Ok(serde_json::to_value(self.snapshot(id, access)?)?)
    }
    pub fn snapshot(&self, id: Uuid, access: &Access) -> Result<PlanningSnapshot> {
        access.require("read")?;
        self.database
            .read(|tx| PlanningSnapshot::load(tx, id, access))
    }
    pub fn overview(&self, id: Uuid, access: &Access) -> Result<ProductOverview> {
        access.require("read")?;
        self.database.read(|tx| {
            let catalog: Catalog = CATALOG.load(tx, id)?;
            let (workflow_count, active_workflows) = collaboration_sqlite::activity(tx, id)?;
            Ok(ProductOverview {
                product_id: id,
                workflow_count,
                active_workflows,
                catalog: CatalogStatus {
                    revision: catalog.revision,
                    coverage: catalog.observation.coverage,
                    observed_at: catalog.observation.observed_at,
                },
                can_plan: access.can("plan"),
            })
        })
    }
    pub fn command_receipt(&self, cmd: &Command<'_>) -> Result<Option<Value>> {
        cmd.access.require("read")?;
        self.database.read(|tx| {
            let Some(saved) = collaboration_sqlite::receipt(tx, cmd.id, cmd.operation())? else {
                return Ok(None);
            };
            if saved["request_digest"] != cmd.digest {
                return Err(Fault::conflict("operation_payload_conflict").into());
            }
            if saved["operation_id"] != cmd.operation()
                || !cmd.project
                    && (saved["workflow_ref"] != cmd.request["workflow_ref"]
                        || saved["actor"] != cmd.access.actor)
            {
                return Err(OpenError::Incomplete);
            }
            Ok(Some(saved))
        })
    }
    pub fn link(
        &self,
        id: Uuid,
        workflow: &str,
        operation: &str,
        payload: Value,
        access: &Access,
    ) -> Result<Value> {
        let cmd = Command::plan(id, workflow, operation, payload, access)?;
        self.database
            .write(|tx| execute(tx, &cmd, &ProductView(tx), &now()))
    }
    pub fn collaborate(&self, request: Value, access: &Access) -> Result<Value> {
        let cmd = Command::parse(request, access)?;
        self.database
            .write(|tx| execute(tx, &cmd, &ProductView(tx), &now()))
    }
    pub fn query(&self, request: &Value, access: &Access) -> Result<Value> {
        access.require("read")?;
        collaboration::validate(request, true)?;
        let name = request["query"]
            .as_str()
            .ok_or(Fault::invalid("invalid_command"))?;
        let p = &request["payload"];
        let reference = p
            .get("workflow_ref")
            .or_else(|| p.get("project_ref"))
            .unwrap_or(p);
        if reference["store_id"] != "local" || reference["namespace"] != "personal" {
            return Err(Fault::forbidden("store_mismatch").into());
        }
        if name == "project.list" {
            let invalid = || Fault::forbidden("invalid_cursor");
            let limit = p["limit"].as_u64().ok_or_else(invalid)? as u32;
            let cursor = p["cursor"]
                .as_str()
                .map(|s| s.parse().map_err(|_| invalid()))
                .transpose()?;
            let page = self.registry().list(limit, cursor).map_err(|e| match e {
                product_planning::Error::Invalid(_) => OpenError::Refused(invalid()),
                e => planning_error(e),
            })?;
            return Ok(json!({
                "items":page.items.into_iter().map(project_row).collect::<Vec<_>>(),
                "has_more":page.next_cursor.is_some(),
                "cursor":page.next_cursor
            }));
        }
        let id = project_id(reference)?;
        if matches!(name, "workflow.find" | "workflow.context" | "context.page") {
            return self
                .database
                .write(|tx| collaboration_sqlite::read(tx, id, request, access));
        }
        self.database.read(|tx| match name {
            "project.read" => Ok(project_row(
                registry::find(tx, id)
                    .map_err(planning_error)?
                    .ok_or(Fault::missing("project_not_found"))?,
            )),
            "project.operation.get" | "operation.get" => collaboration_sqlite::lookup(
                tx,
                id,
                reference,
                p["operation_id"]
                    .as_str()
                    .ok_or(Fault::invalid("invalid_command"))?,
                name == "project.operation.get",
            ),
            "document.read" => collaboration_sqlite::document(
                tx,
                id,
                reference["workflow_id"]
                    .as_str()
                    .ok_or(Fault::invalid("invalid_command"))?,
                &p["document_ref"],
            ),
            _ => collaboration_sqlite::read(tx, id, request, access),
        })
    }
}
