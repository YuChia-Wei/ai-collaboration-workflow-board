use super::*;
use work_records::{Listing, Page, Search, summary};

// Project directory fields inside SQLite. In particular no document revisions,
// attachments or evidence are copied into the in-memory directory.
fn select(
    tx: &Transaction<'_>,
    scope: &str,
    human: bool,
    search: &Search,
    anchor: Option<&str>,
) -> Result<Page<Listing>> {
    let mut window = search.window(human, anchor)?;
    let mut statement = tx.prepare(
        "SELECT id, json_extract(body,'$.title'), json_extract(body,'$.status'),
                json_extract(body,'$.revision'),
                CASE WHEN ?2 THEN
                    CASE WHEN json_type(body,'$.external_links')='array'
                         THEN json_extract(body,'$.external_links')
                         WHEN json_type(body,'$.work_items')='array'
                         THEN json_extract(body,'$.work_items')
                    END
                END
           FROM record_workflows WHERE scope=?1 ORDER BY id",
    )?;
    let mut results = statement.query(params![scope, !search.external_link.is_empty()])?;
    while let Some(row) = results.next()? {
        let entry = Listing {
            id: row.get(0)?,
            title: row.get(1)?,
            status: row.get(2)?,
            revision: row.get(3)?,
        };
        let links = row
            .get::<_, Option<String>>(4)?
            .as_deref()
            .map(decode)
            .transpose()?;
        window.include(entry, links.as_ref());
    }
    Ok(window.finish())
}

impl Records<'_> {
    pub fn directory(&self, search: &Search, anchor: Option<&str>) -> Result<Page<Listing>> {
        self.read(|tx, scope| select(tx, scope, self.access.human, search, anchor))
    }

    pub fn search(&self, search: &Search) -> Result<Page<Value>> {
        self.read(|tx, scope| {
            let human = self.access.human;
            let page = select(tx, scope, human, search, None)?;
            let mut read =
                tx.prepare("SELECT body FROM record_workflows WHERE scope=? AND id=?")?;
            let mut items = Vec::with_capacity(page.items.len());
            for entry in page.items {
                let raw = read.query_row(params![scope, entry.id], |r| r.get::<_, String>(0))?;
                let record = decode(&raw)?;
                if record["id"] != entry.id || record["revision"] != entry.revision {
                    return Err(Error::Incomplete);
                }
                items.push(if human { summary(&record) } else { record });
            }
            Ok(Page {
                items,
                total: page.total,
                offset: page.offset,
            })
        })
    }
}
