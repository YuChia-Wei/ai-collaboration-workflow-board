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
    pub fn desktop(path: &Path) -> Result<Self, OpenError> {
        Self::open(path, Space::Desktop)
    }
    fn open(path: &Path, space: Space) -> Result<Self, OpenError> {
        Ok(Self {
            database: Database::open(path, space, &[migrate])?,
        })
    }
    pub fn registry(&self) -> product_registry::Registry<impl product_registry::Store + '_> {
        product_registry::Registry(SqliteRegistry(&self.database))
    }
}
