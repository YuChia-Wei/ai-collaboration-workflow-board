use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use board_wire::{Fault, MAX_INTEGER, Result, canonical, digest, identifier};
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

fn schema() -> Fault {
    Fault::invalid("invalid_schema")
}
fn exact(obj: &Value, keys: &[&str]) -> Result<()> {
    if obj
        .as_object()
        .is_some_and(|m| m.len() == keys.len() && keys.iter().all(|k| m.contains_key(*k)))
    {
        Ok(())
    } else {
        Err(schema())
    }
}
pub(super) fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().ok_or_else(schema)
}
fn id<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = string(v, key)?;
    identifier(s)
        .then_some(s)
        .ok_or(Fault::invalid("invalid_identifier"))
}
pub(super) fn path(v: &Value) -> Result<&str> {
    let s = string(v, "path")?;
    valid_path(s)
        .then_some(s)
        .ok_or(Fault::invalid("invalid_path"))
}
pub(super) fn hash<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = string(v, key)?;
    valid_hash(s)
        .then_some(s)
        .ok_or(Fault::invalid("invalid_hash"))
}
pub(super) fn range(v: &Value, key: &str, min: usize, max: usize) -> Result<usize> {
    let n = v[key].as_i64().ok_or_else(schema)?;
    usize::try_from(n)
        .ok()
        .filter(|x| (min..=max).contains(x))
        .ok_or(Fault::invalid("value_out_of_range"))
}
fn batch<'a>(v: &'a Value, key: &str, error: &'static str) -> Result<&'a [Value]> {
    let arr = v[key].as_array().ok_or_else(schema)?;
    if !(1..=BATCH).contains(&arr.len()) {
        return Err(Fault::invalid(error));
    }
    Ok(arr)
}

#[derive(Debug, Copy, Clone)]
pub struct Key<'a> {
    pub source: &'a str,
    pub workflow: &'a str,
    pub version: &'a str,
}
impl<'a> Key<'a> {
    fn parse(p: &'a Value, extra: &[&str]) -> Result<Self> {
        exact(
            p,
            &[&["source_id", "workflow_id", "source_revision"][..], extra].concat(),
        )?;
        Ok(Self {
            source: id(p, "source_id")?,
            workflow: id(p, "workflow_id")?,
            version: id(p, "source_revision")?,
        })
    }
}
pub struct Request<'a> {
    pub project: Uuid,
    pub reference: &'a Value,
    pub operation: Operation<'a>,
}
pub enum Operation<'a> {
    Command(Command<'a>),
    Capabilities,
    List {
        limit: usize,
        cursor: Option<&'a str>,
    },
    Receipt(&'a str),
    Read(Key<'a>, Read<'a>),
}
pub struct Command<'a> {
    pub key: Key<'a>,
    pub id: &'a str,
    pub name: &'a str,
    pub expected: i64,
    pub change: Change<'a>,
}
pub enum Change<'a> {
    Begin(Manifest<'a>),
    Put(Vec<(&'a str, Chunk)>),
    Activate(&'a str),
}
#[derive(Clone, Copy)]
pub struct Location<'a> {
    pub path: &'a str,
    pub index: usize,
}
impl<'a> Location<'a> {
    fn parse(v: &'a Value) -> Result<Self> {
        Ok(Self {
            path: path(v)?,
            index: range(v, "index", 0, i32::MAX as usize)?,
        })
    }
}
pub enum Read<'a> {
    Metadata,
    Manifest { offset: usize, limit: usize },
    Board { offset: usize, limit: usize },
    Chunk(Location<'a>),
    Batch(Vec<Location<'a>>, usize),
}

impl<'a> Request<'a> {
    pub fn parse(v: &'a Value, query: bool) -> Result<Self> {
        if !v.is_object() {
            return Err(Fault::invalid("invalid_envelope"));
        }
        if canonical(v).len() > MAX_REQUEST {
            return Err(Fault::new("request_too_large", "limit_exceeded"));
        }
        let base = &[
            "service_contract_version",
            "schema_version",
            "project_ref",
            "payload",
        ][..];
        let extra: &[&str] = if query {
            &["query"]
        } else {
            &["command", "operation_id", "expected_revision"]
        };
        exact(v, &[base, extra].concat())?;
        if string(v, "service_contract_version")? != PROFILE {
            return Err(Fault::invalid("unsupported_contract_version"));
        }
        if string(v, "schema_version")? != "1.0" {
            return Err(Fault::invalid("unsupported_schema_version"));
        }
        let r = &v["project_ref"];
        exact(r, &["store_id", "namespace", "project_id"])?;
        if string(r, "namespace")? != "personal" {
            return Err(Fault::invalid("invalid_namespace"));
        }
        if id(r, "store_id")? != "local" {
            return Err(Fault::missing("store_not_found"));
        }
        let project = id(r, "project_id")?;
        let project = project
            .parse::<Uuid>()
            .ok()
            .filter(|u| u.to_string() == project)
            .ok_or(Fault::missing("project_not_found"))?;
        let p = &v["payload"];
        if !p.is_object() {
            return Err(schema());
        }
        let operation = if query {
            parse_query(string(v, "query")?, p)?
        } else {
            let name = string(v, "command")?;
            let id = id(v, "operation_id")?;
            let expected = v["expected_revision"].as_i64().ok_or_else(schema)?;
            if !(0..=MAX_INTEGER as i64).contains(&expected) {
                return Err(Fault::invalid("value_out_of_range"));
            }
            let (key, change) = parse_change(name, p)?;
            Operation::Command(Command {
                key,
                name,
                id,
                expected,
                change,
            })
        };
        Ok(Self {
            reference: r,
            project,
            operation,
        })
    }
}

fn parse_change<'a>(name: &str, p: &'a Value) -> Result<(Key<'a>, Change<'a>)> {
    match name {
        "replica.begin" => {
            let key = Key::parse(p, &["manifest", "manifest_hash"])?;
            let manifest =
                Manifest::verify(&p["manifest"], hash(p, "manifest_hash")?, key.workflow)?;
            Ok((key, Change::Begin(manifest)))
        }
        "replica.chunk.put" => {
            let key = Key::parse(p, &["chunks"])?;
            let mut chunks = vec![];
            let mut seen = HashSet::new();
            for c in batch(p, "chunks", "invalid_chunk_batch")? {
                if !c.is_object() {
                    return Err(Fault::invalid("invalid_chunk"));
                }
                exact(c, &["path", "index", "content_base64", "chunk_hash"])?;
                let Location { path, index } = Location::parse(c)?;
                if !seen.insert((path, index)) {
                    return Err(Fault::invalid("duplicate_chunk"));
                }
                let encoded = string(c, "content_base64")?;
                if encoded.is_empty() {
                    return Err(Fault::invalid("invalid_base64"));
                }
                let content = STANDARD
                    .decode(encoded)
                    .map_err(|_| Fault::invalid("invalid_base64"))?;
                if content.len() > CHUNK {
                    return Err(Fault::invalid("invalid_chunk_size"));
                }
                let hash = hash(c, "chunk_hash")?.to_owned();
                if digest(&content) != hash {
                    return Err(Fault::invalid("chunk_hash_mismatch"));
                }
                chunks.push((
                    path,
                    Chunk {
                        index,
                        content,
                        hash,
                    },
                ));
            }
            Ok((key, Change::Put(chunks)))
        }
        "replica.activate" => Ok((
            Key::parse(p, &["manifest_hash"])?,
            Change::Activate(hash(p, "manifest_hash")?),
        )),
        _ => Err(Fault::invalid("unknown_command")),
    }
}
fn parse_query<'a>(name: &str, p: &'a Value) -> Result<Operation<'a>> {
    let limit = || range(p, "limit", 1, PAGE);
    Ok(match name {
        "replica.capabilities" => {
            exact(p, &[])?;
            Operation::Capabilities
        }
        "replica.operation.get" => {
            exact(p, &["operation_id"])?;
            Operation::Receipt(id(p, "operation_id")?)
        }
        "replica.list" => {
            exact(p, &["cursor", "limit"])?;
            let cursor = if p["cursor"].is_null() {
                None
            } else {
                Some(string(p, "cursor")?)
            };
            Operation::List {
                limit: limit()?,
                cursor,
            }
        }
        "replica.read" => Operation::Read(Key::parse(p, &[])?, Read::Metadata),
        "replica.manifest" | "replica.board" => {
            let key = Key::parse(p, &["offset", "limit"])?;
            let offset = range(p, "offset", 0, i32::MAX as usize)?;
            let limit = limit()?;
            Operation::Read(
                key,
                if name == "replica.board" {
                    Read::Board { offset, limit }
                } else {
                    Read::Manifest { offset, limit }
                },
            )
        }
        "replica.file.chunk" => Operation::Read(
            Key::parse(p, &["path", "index"])?,
            Read::Chunk(Location::parse(p)?),
        ),
        "replica.chunks.read" => {
            let key = Key::parse(p, &["refs", "max_response_bytes"])?;
            let mut refs = vec![];
            for link in batch(p, "refs", "invalid_chunk_refs")? {
                if !link.is_object() {
                    return Err(Fault::invalid("invalid_chunk_ref"));
                }
                exact(link, &["path", "index"])?;
                refs.push(Location::parse(link)?);
            }
            Operation::Read(
                key,
                Read::Batch(refs, range(p, "max_response_bytes", 70_000, MAX_REQUEST)?),
            )
        }
        _ => return Err(Fault::invalid("unknown_query")),
    })
}

pub fn capabilities(reference: &Value, can_plan: bool) -> Value {
    json!({"service_contract_version":PROFILE,"authority":"source","replica_read_only":true,
    "project_ref":reference,"commands":if can_plan {COMMANDS} else {&[]},"queries":QUERIES,
    "limits":{"request_bytes":MAX_REQUEST,"manifest_bytes":MAX_MANIFEST,"chunk_bytes":CHUNK,
    "chunks_per_command":BATCH,"file_bytes":FILE,"version_bytes":VERSION,"files":FILES,"page":PAGE}})
}
pub fn request_digest(request: &Value, owner: &str, actor: &Value) -> String {
    digest(canonical(
        &json!({"purpose":PROFILE,"authority":{"owner_id":owner,"actor":actor},"command":request}),
    ))
}
