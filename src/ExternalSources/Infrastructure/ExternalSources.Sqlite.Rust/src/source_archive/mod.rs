//! Transactions are supplied by Board composition after checking the registered product.
mod pages;
use board_wire::canonical;
use external_sources::source_archive::{
    Archive, Chunk, Key, Manifest, Version, VersionRequirement, check_receipt,
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::Value;
use sqlite_support::Error;
type Result<T> = std::result::Result<T, Error>;

pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("
        CREATE TABLE replica_versions(
          id INTEGER PRIMARY KEY, owner TEXT NOT NULL, project TEXT NOT NULL, source TEXT NOT NULL,
          workflow TEXT NOT NULL, version TEXT NOT NULL, manifest TEXT NOT NULL, hash TEXT NOT NULL,
          revision INTEGER, current INTEGER NOT NULL DEFAULT 0 CHECK(current=0 OR (current=1 AND revision IS NOT NULL)),
          UNIQUE(owner,project,source,workflow,version),
          UNIQUE(owner,project,source,workflow,revision)
        );
        CREATE UNIQUE INDEX replica_heads ON replica_versions(owner,project,source,workflow) WHERE current=1;
        CREATE TABLE replica_chunks(
          version_id INTEGER NOT NULL REFERENCES replica_versions(id), path TEXT NOT NULL,
          part INTEGER NOT NULL, hash TEXT NOT NULL, content BLOB NOT NULL,
          PRIMARY KEY(version_id,path,part)
        ) WITHOUT ROWID;
        CREATE TABLE replica_operations(
          owner TEXT NOT NULL, project TEXT NOT NULL, operation TEXT NOT NULL, result TEXT NOT NULL,
          PRIMARY KEY(owner,project,operation)
        ) WITHOUT ROWID;
        CREATE TABLE replica_cursor(key BLOB NOT NULL);
    ")?;
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| rusqlite::Error::InvalidQuery)?;
    tx.execute("INSERT INTO replica_cursor VALUES (?)", [&secret])?;
    Ok(())
}

pub struct Store<'a, 'tx> {
    pub tx: &'a Transaction<'tx>,
    pub owner: &'a str,
    pub project: &'a str,
}
impl Store<'_, '_> {
    fn scope<'a>(&'a self, k: Key<'a>) -> [&'a str; 5] {
        [self.owner, self.project, k.source, k.workflow, k.version]
    }

    fn id(&self, k: Key<'_>) -> Result<i64> {
        Ok(self.tx.query_row(
            "SELECT id FROM replica_versions
             WHERE owner=? AND project=? AND source=? AND workflow=? AND version=?",
            self.scope(k),
            |r| r.get(0),
        )?)
    }
}

fn one(affected: usize) -> Result<()> {
    if affected != 1 {
        return Err(Error::Incomplete);
    }
    Ok(())
}

fn read_chunk(r: &rusqlite::Row<'_>) -> rusqlite::Result<Chunk> {
    Ok(Chunk {
        index: r.get::<_, u32>(0)? as usize,
        hash: r.get(1)?,
        content: r.get(2)?,
    })
}
impl Archive for Store<'_, '_> {
    type Error = Error;
    fn receipt(&self, id: &str) -> Result<Option<Value>> {
        let result: Option<String> = self
            .tx
            .query_row(
                "SELECT result FROM replica_operations WHERE owner=? AND project=? AND operation=?",
                [self.owner, self.project, id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(raw) = result else { return Ok(None) };
        let receipt: Value = serde_json::from_str(&raw)?;
        let (key, expected) =
            match check_receipt(self.project, id, &receipt).ok_or(Error::Incomplete)? {
                VersionRequirement::Rejected => return Ok(Some(receipt)),
                VersionRequirement::Exists(k) => (k, None),
                VersionRequirement::Published(k, revision) => (k, Some(revision)),
            };
        // Read only the historical version's publication number. Neither
        // today's head nor the manifest body is needed to replay a decision.
        let actual: Option<i64> = self
            .tx
            .query_row(
                "SELECT revision FROM replica_versions
             WHERE owner=? AND project=? AND source=? AND workflow=? AND version=?",
                self.scope(key),
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::Incomplete)?;
        if expected.is_some() && expected != actual {
            return Err(Error::Incomplete);
        }
        Ok(Some(receipt))
    }
    fn record(&self, id: &str, receipt: &Value) -> Result<()> {
        one(self.tx.execute(
            "INSERT INTO replica_operations VALUES (?,?,?,?)",
            [self.owner, self.project, id, &receipt.to_string()],
        )?)?;
        if self.receipt(id)?.as_ref() != Some(receipt) {
            return Err(Error::Incomplete);
        }
        Ok(())
    }
    fn head(&self, k: Key<'_>) -> Result<i64> {
        Ok(self
            .tx
            .query_row(
                "SELECT revision FROM replica_versions
             WHERE owner=? AND project=? AND source=? AND workflow=? AND current=1",
                [self.owner, self.project, k.source, k.workflow],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }
    fn version(&self, k: Key<'_>) -> Result<Option<Version>> {
        let row: Option<(String, String, Option<i64>)> = self
            .tx
            .query_row(
                "SELECT manifest,hash,revision FROM replica_versions
             WHERE owner=? AND project=? AND source=? AND workflow=? AND version=?",
                self.scope(k),
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        row.map(|(manifest, hash, revision)| {
            Ok(Version {
                manifest: serde_json::from_str(&manifest)?,
                hash,
                revision,
            })
        })
        .transpose()
    }
    fn stage(&self, k: Key<'_>, m: &Manifest<'_>) -> Result<()> {
        one(self.tx.execute(
            "INSERT INTO replica_versions(owner,project,source,workflow,version,manifest,hash) VALUES (?,?,?,?,?,?,?)",
            [self.owner,self.project,k.source,k.workflow,k.version,&canonical(m.original),m.hash]
        )?)
    }
    fn put(&self, k: Key<'_>, path: &str, chunk: &Chunk) -> Result<()> {
        one(self.tx.execute(
            "INSERT INTO replica_chunks VALUES (?,?,?,?,?)",
            params![
                self.id(k)?,
                path,
                chunk.index as i64,
                chunk.hash,
                chunk.content
            ],
        )?)
    }
    fn chunk(&self, k: Key<'_>, path: &str, index: usize) -> Result<Option<Chunk>> {
        Ok(self
            .tx
            .query_row(
                "SELECT part,hash,content FROM replica_chunks
             WHERE version_id=? AND path=? AND part=?",
                params![self.id(k)?, path, index as i64],
                read_chunk,
            )
            .optional()?)
    }
    fn chunks(&self, k: Key<'_>, path: &str) -> Result<Vec<Chunk>> {
        let mut chunks = self.tx.prepare_cached(
            "SELECT part,hash,content FROM replica_chunks
             WHERE version_id=? AND path=? ORDER BY part",
        )?;
        Ok(chunks
            .query_map(params![self.id(k)?, path], read_chunk)?
            .collect::<rusqlite::Result<_>>()?)
    }
    fn publish(&self, k: Key<'_>, revision: i64) -> Result<()> {
        self.tx.execute(
            "UPDATE replica_versions SET current=0
             WHERE owner=? AND project=? AND source=? AND workflow=? AND current=1",
            [self.owner, self.project, k.source, k.workflow],
        )?;
        one(self.tx.execute(
            "UPDATE replica_versions SET current=1,revision=? WHERE id=? AND revision IS NULL",
            params![revision, self.id(k)?],
        )?)
    }
    fn page(&self, reference: &Value, limit: usize, cursor: Option<&str>) -> Result<Value> {
        self.heads(reference, limit, cursor)
    }
}

impl Store<'_, '_> {
    pub fn published(&self) -> Result<Vec<external_sources::source_archive::VersionInfo>> {
        use external_sources::source_archive::{Identity, VersionInfo};
        let mut stmt = self.tx.prepare(
            "SELECT source,workflow,version,current,revision,hash,
             json_extract(manifest,'$.workflow.title'), json_extract(manifest,'$.workflow.status'),
             CASE WHEN json_type(manifest,'$.workflow.original_id')='text'
                THEN json_extract(manifest,'$.workflow.original_id') END,
             json_array_length(manifest,'$.files')
            FROM replica_versions WHERE owner=? AND project=? AND revision IS NOT NULL
            ORDER BY source,workflow,revision DESC",
        )?;
        Ok(stmt
            .query_map([self.owner, self.project], |r| {
                Ok(VersionInfo {
                    identity: Identity {
                        source: r.get(0)?,
                        workflow: r.get(1)?,
                        version: r.get(2)?,
                    },
                    current: r.get(3)?,
                    revision: r.get(4)?,
                    hash: r.get(5)?,
                    title: r.get(6)?,
                    status: r.get(7)?,
                    original_id: r.get(8)?,
                    file_count: r.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}
