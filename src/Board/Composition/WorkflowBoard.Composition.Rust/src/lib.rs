pub mod desktop;
use planning_sqlite::product_registry::{SqliteRegistry, migrate};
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
        Ok(Self {
            database: Database::open(path, space, &steps)?,
        })
    }
    pub fn registry(&self) -> product_registry::Registry<impl product_registry::Store + '_> {
        product_registry::Registry(SqliteRegistry(&self.database))
    }
}
