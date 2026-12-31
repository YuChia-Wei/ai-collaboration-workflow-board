use super::*;
use collaboration::{Access, Cursors};

struct Pages<'a> {
    db: &'a Connection,
    product: Uuid,
}
fn unavailable(_: impl std::fmt::Debug) -> Fault {
    Fault::new("storage_unavailable", "unavailable")
}
impl Cursors for Pages<'_> {
    fn get(&self, token: &str) -> board_wire::Result<Option<Value>> {
        let row = self
            .db
            .query_row(
                "SELECT descriptor FROM collaboration_cursors WHERE cursor=? AND product_id=?",
                params![token, self.product.to_string()],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(unavailable)?;
        row.as_deref().map(decode).transpose().map_err(unavailable)
    }
    fn save(&self, descriptor: Value) -> board_wire::Result<String> {
        self.db
            .query_row(
                "INSERT INTO collaboration_cursors VALUES(?,?,?) ON CONFLICT(product_id,descriptor)
            DO UPDATE SET descriptor=excluded.descriptor RETURNING cursor",
                params![
                    Uuid::new_v4().simple().to_string(),
                    self.product.to_string(),
                    descriptor.to_string()
                ],
                |r| r.get(0),
            )
            .map_err(unavailable)
    }
}
pub fn read(tx: &Transaction<'_>, id: Uuid, request: &Value, access: &Access) -> Result<Value> {
    ensure(tx, id)?;
    let states = match request["query"].as_str() {
        Some("capabilities") => vec![],
        Some("workflow.find") => {
            let mut stmt=tx.prepare("SELECT workflow_id,json_object('workflow_ref',json_extract(state,'$.workflow_ref'),'title',json_extract(state,'$.title'),
                'status',json_extract(state,'$.status'),'revision',json_extract(state,'$.revision'))
                FROM collaboration_workflows WHERE product_id=? ORDER BY workflow_id")?;
            stmt.query_map([id.to_string()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .map(|row| {
                let (key, raw) = row?;
                checked(&raw, id, &key)
            })
            .collect::<Result<Vec<_>>>()?
        }
        _ => current(
            tx,
            id,
            request["payload"]["workflow_ref"]["workflow_id"]
                .as_str()
                .ok_or(Fault::invalid("invalid_command"))?,
        )?
        .into_iter()
        .collect(),
    };
    Ok(collaboration::query(
        request,
        &states,
        access,
        &Pages {
            db: tx,
            product: id,
        },
    )?)
}
