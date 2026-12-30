use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use board_wire::Fault;
use external_sources::source_archive::PAGE_BYTES;
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;

type Signer = Hmac<Sha256>;
struct Cursor(Signer);
impl Cursor {
    fn encode(&self, source: &str, workflow: &str) -> String {
        let bytes = serde_json::to_vec(&(source, workflow)).unwrap();
        let mut signer = self.0.clone();
        signer.update(&bytes);
        let mut token = signer.finalize().into_bytes().to_vec();
        token.extend(bytes);
        URL_SAFE_NO_PAD.encode(token)
    }
    fn decode(&self, cursor: &str) -> Result<(String, String)> {
        let invalid = || Error::Refused(Fault::invalid("invalid_cursor"));
        if cursor.len() > 4096 {
            return Err(invalid());
        }
        let bytes = URL_SAFE_NO_PAD.decode(cursor).map_err(|_| invalid())?;
        let (sig, payload) = bytes.split_at_checked(32).ok_or_else(invalid)?;
        let mut signer = self.0.clone();
        signer.update(payload);
        signer.verify_slice(sig).map_err(|_| invalid())?;
        serde_json::from_slice(payload).map_err(|_| invalid())
    }
}
impl Store<'_, '_> {
    pub(super) fn heads(
        &self,
        reference: &Value,
        limit: usize,
        token: Option<&str>,
    ) -> Result<Value> {
        let secret: Vec<u8> = self
            .tx
            .query_row("SELECT key FROM replica_cursor", [], |r| r.get(0))?;
        let mut signer = Signer::new_from_slice(&secret).map_err(|_| Error::Incomplete)?;
        signer.update(canonical(&json!([1, self.owner, reference, limit])).as_bytes());
        let cursor = Cursor(signer);
        let (source, workflow) = token
            .map(|s| cursor.decode(s))
            .transpose()?
            .unwrap_or_default();
        let mut stmt=self.tx.prepare("SELECT source,workflow,version,revision,hash,json_extract(manifest,'$.workflow')
            FROM replica_versions WHERE owner=? AND project=? AND current=1 AND (source,workflow)>(?,?)
            ORDER BY source,workflow LIMIT ?")?;
        let mut rows = stmt.query(params![
            self.owner,
            self.project,
            source,
            workflow,
            limit as i64 + 1
        ])?;
        let mut items = Vec::new();
        let mut next = None;
        let mut more = false;
        let mut bytes = 0;
        while let Some(row) = rows.next()? {
            if items.len() == limit {
                more = true;
                break;
            }
            let source: String = row.get(0)?;
            let workflow: String = row.get(1)?;
            let meta: Value = serde_json::from_str(&row.get::<_, String>(5)?)?;
            let item = json!({"source_id":source,"workflow_id":workflow,"source_revision":row.get::<_,String>(2)?,
                "revision":row.get::<_,i64>(3)?,"manifest_hash":row.get::<_,String>(4)?,"workflow":meta,"complete":true});
            let after = cursor.encode(&source, &workflow);
            bytes += canonical(&item).len() + usize::from(!items.is_empty());
            let overhead = canonical(
                &json!({"project_ref":reference,"items":[],"has_more":true,"cursor":after}),
            )
            .len();
            if bytes + overhead > PAGE_BYTES && !items.is_empty() {
                more = true;
                break;
            }
            next = Some(after);
            items.push(item);
        }
        Ok(
            json!({"project_ref":reference,"items":items,"has_more":more,"cursor":next.filter(|_|more)}),
        )
    }
}
