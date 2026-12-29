use crate::{Board, OpenError, Operation, Receipt};
use delivery::{Change, Delivery, ItemDelivery, Items, ProductItem};
use delivery_sqlite::DELIVERIES;
use rusqlite::Transaction;
use uuid::Uuid;

fn items(tx: &Transaction<'_>, id: Uuid) -> Result<Items, OpenError> {
    let plan = planning_sqlite::product_backlog::read(tx, id).map_err(crate::planning_error)?;
    Ok(from_plan(&plan))
}
fn from_plan(plan: &crate::product_backlog::Plan) -> Items {
    plan.backlog
        .items
        .iter()
        .map(|card| {
            (
                card.id,
                ProductItem {
                    title: card.title.clone(),
                    source_version: card.source_version.clone(),
                    parent_id: card.parent_id,
                },
            )
        })
        .collect()
}
impl crate::PlanningSnapshot {
    pub fn item_delivery(
        &self,
        item: Uuid,
        recipient: Option<&str>,
        env: Option<&str>,
    ) -> Result<ItemDelivery, OpenError> {
        Ok(self
            .delivery
            .item(item, &from_plan(&self.plan), recipient, env)?)
    }
}
impl Board {
    pub fn delivery(&self, id: Uuid) -> Result<Delivery, OpenError> {
        self.database.read(|tx| DELIVERIES.load(tx, id))
    }
    pub fn delivery_receipt(&self, id: Uuid, op: Uuid) -> Result<Option<Receipt>, OpenError> {
        self.database.read(|tx| DELIVERIES.lookup(tx, id, op, None))
    }
    pub fn deliver(&self, operation: &Operation<Change>) -> Result<Receipt, OpenError> {
        self.database.write(|tx| {
            delivery_sqlite::execute(
                tx,
                operation,
                || items(tx, operation.product_id),
                &crate::now(),
            )
        })
    }
    pub fn item_delivery(
        &self,
        id: Uuid,
        item: Uuid,
        recipient: Option<&str>,
        environment: Option<&str>,
    ) -> Result<ItemDelivery, OpenError> {
        self.database.read(|tx| {
            let state: Delivery = DELIVERIES.load(tx, id)?;
            Ok(state.item(item, &items(tx, id)?, recipient, environment)?)
        })
    }
}
