mod deliveries;
mod replicas;
pub use external_sources::source_archive;
pub use replicas::prepare_publication;
pub type FixedCatalog = source_archive::fixed::Catalog<archive_files::Directory>;
pub fn fixed_catalog(path: Option<std::path::PathBuf>) -> FixedCatalog {
    source_archive::fixed::Catalog(archive_files::Directory(path))
}
mod workflows;
pub use collaboration;
pub use workflows::PlanningSnapshot;
pub mod desktop;
pub use delivery;
pub use work_records;
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
fn planning_error(e: product_planning::Error) -> OpenError {
    match e {
        product_planning::Error::NotFound => OpenError::Missing("product_not_found"),
        product_planning::Error::Busy => OpenError::Busy,
        _ => OpenError::Incomplete,
    }
}
pub use board_operations::{Operation, Receipt};
pub use external_sources::source_observation;
use planning_sqlite::product_registry::{SqliteRegistry, migrate};
pub use product_planning::product_backlog;
pub use product_planning::product_registry;
use sources_sqlite::source_observation as catalog;
pub use sqlite_support::Error as OpenError;
use sqlite_support::{Database, Space};
use std::path::Path;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct Board {
    database: Database,
    desktop_lock: Option<std::sync::Arc<std::fs::File>>,
}
impl Board {
    pub fn web(path: &Path) -> Result<Self, OpenError> {
        Self::open(path, Space::Web)
    }
    fn open(path: &Path, space: Space) -> Result<Self, OpenError> {
        let mut steps: Vec<sqlite_support::Migration> = vec![migrate];
        if matches!(space, Space::Desktop) {
            steps.push(desktop::migrate);
        }
        steps.push(planning_sqlite::product_backlog::migrate);
        steps.push(catalog::migrate);
        steps.push(delivery_sqlite::migrate);
        steps.push(collaboration_sqlite::migrate);
        steps.push(records_sqlite::migrate);
        steps.push(sources_sqlite::source_archive::migrate);
        if matches!(space, Space::Desktop) {
            steps.push(desktop::migrate_binding);
        }
        Ok(Self {
            database: Database::open(path, space, &steps)?,
            desktop_lock: None,
        })
    }
    pub fn records<'a>(&'a self, access: &'a work_records::Access) -> records_sqlite::Records<'a> {
        records_sqlite::Records {
            database: &self.database,
            access,
            desktop: self.desktop_lock.is_some(),
        }
    }
    pub fn export_records(
        &self,
        access: &work_records::Access,
    ) -> Result<serde_json::Value, OpenError> {
        self.records(access).export(&now())
    }
    pub fn restore_records(
        &self,
        access: &work_records::Access,
        package: &serde_json::Value,
    ) -> Result<serde_json::Value, OpenError> {
        self.records(access).restore(package, &now())
    }
    pub fn record(
        &self,
        access: &work_records::Access,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value, OpenError> {
        self.records(access).execute(request, &now())
    }
    pub fn catalog(&self, id: Uuid) -> Result<source_observation::Catalog, OpenError> {
        self.database.read(|tx| catalog::CATALOG.load(tx, id))
    }
    pub fn replace_catalog(
        &self,
        op: &Operation<source_observation::Observation>,
    ) -> Result<Receipt, OpenError> {
        self.database.write(|tx| catalog::replace(tx, op))
    }
    pub fn catalog_receipt(&self, id: Uuid, op: Uuid) -> Result<Option<Receipt>, OpenError> {
        self.database
            .read(|tx| catalog::CATALOG.lookup(tx, id, op, None))
    }
    pub fn matching_observation(
        &self,
        op: &Operation<source_observation::Observation>,
    ) -> Result<Option<Receipt>, OpenError> {
        self.database.read(|tx| {
            catalog::CATALOG.lookup(
                tx,
                op.product_id,
                op.operation_id,
                Some(&sqlite_support::snapshots::encode(op)?),
            )
        })
    }
    pub fn matching_delivery(
        &self,
        op: &Operation<delivery::Change>,
    ) -> Result<Option<Receipt>, OpenError> {
        self.database.read(|tx| {
            delivery_sqlite::DELIVERIES.lookup(
                tx,
                op.product_id,
                op.operation_id,
                Some(&sqlite_support::snapshots::encode(op)?),
            )
        })
    }
    pub fn planning_receipt(
        &self,
        op: &product_backlog::Operation,
    ) -> product_planning::Result<Option<product_backlog::Receipt>> {
        let db = self
            .database
            .connection()
            .map_err(|_| product_planning::Error::Storage)?;
        planning_sqlite::product_backlog::previous(&db, op.product_id, op.operation_id, Some(op))
    }
    pub fn backlog(&self) -> product_backlog::Planning<impl product_backlog::Store + '_> {
        product_backlog::Planning(planning_sqlite::product_backlog::SqlitePlanning(
            &self.database,
        ))
    }
    pub fn plan(
        &self,
        op: &product_backlog::Operation,
    ) -> product_planning::Result<product_backlog::Receipt> {
        self.backlog().execute(
            op,
            &chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        )
    }
    pub fn registry(&self) -> product_registry::Registry<impl product_registry::Store + '_> {
        product_registry::Registry(SqliteRegistry(&self.database))
    }
}
