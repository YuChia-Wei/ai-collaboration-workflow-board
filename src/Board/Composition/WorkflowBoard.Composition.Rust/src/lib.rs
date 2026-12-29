pub mod desktop;
use planning_sqlite::product_registry::{SqliteRegistry, migrate};
pub use product_planning::product_backlog;
pub use product_planning::product_registry;
pub use sqlite_support::Error as OpenError;
use sqlite_support::{Database, Space};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Board {
    database: Database,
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
        Ok(Self {
            database: Database::open(path, space, &steps)?,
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
