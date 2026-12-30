use super::{CHUNK, FILE, FILES, MAX_MANIFEST, VERSION};
use board_wire::{Fault, Result, canonical, digest};
use serde_json::Value;
use std::collections::HashSet;

pub fn valid_path(path: &str) -> bool {
    path.chars().count() <= 1024
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | ':'))
        && !path.split('/').any(|part| matches!(part, "" | "." | ".."))
}
pub fn valid_hash(s: &str) -> bool {
    s.len() == 71
        && s.strip_prefix("sha256:").is_some_and(|hex| {
            hex.bytes()
                .all(|n| n.is_ascii_digit() || matches!(n, b'a'..=b'f'))
        })
}
#[derive(Debug, Clone, Copy)]
pub struct File<'a> {
    pub path: &'a str,
    pub size: usize,
    pub hash: &'a str,
}
impl File<'_> {
    pub fn chunk_size(&self, index: usize) -> Option<usize> {
        let start = index.checked_mul(CHUNK)?;
        (start < self.size).then(|| (self.size - start).min(CHUNK))
    }
    pub fn verify(&self, chunks: Vec<Chunk>) -> Result<Vec<u8>> {
        let count = self.size.div_ceil(CHUNK);
        if chunks.len() < count {
            return Err(Fault::conflict("missing_chunks"));
        }
        if chunks.len() > count {
            return Err(Fault::conflict("corrupt_content"));
        }
        let mut bytes = Vec::with_capacity(self.size);
        for (index, chunk) in chunks.into_iter().enumerate() {
            if chunk.index != index {
                return Err(Fault::conflict("missing_chunks"));
            }
            if self.chunk_size(index) != Some(chunk.content.len())
                || chunk.hash != digest(&chunk.content)
            {
                return Err(Fault::conflict("corrupt_content"));
            }
            bytes.extend_from_slice(&chunk.content);
        }
        if self.hash != digest(&bytes) {
            return Err(Fault::conflict("file_hash_mismatch"));
        }
        Ok(bytes)
    }
}
#[derive(Debug, PartialEq)]
pub struct Chunk {
    pub index: usize,
    pub hash: String,
    pub content: Vec<u8>,
}

#[derive(Debug)]
pub struct Manifest<'a> {
    pub original: &'a Value,
    pub files: Vec<File<'a>>,
    pub bytes: usize,
    pub hash: &'a str,
}
impl<'a> Manifest<'a> {
    pub fn verify(original: &'a Value, hash: &'a str, workflow: &str) -> Result<Self> {
        let encoded = canonical(original);
        if encoded.len() > MAX_MANIFEST {
            return Err(Fault::invalid("manifest_too_large"));
        }
        if digest(encoded) != hash {
            return Err(Fault::invalid("manifest_hash_mismatch"));
        }
        let invalid = Fault::invalid("invalid_schema");
        let meta = &original["workflow"];
        if !original["source"].is_object()
            || !meta["title"].is_string()
            || !meta["status"].is_string()
        {
            return Err(invalid);
        }
        if meta["id"] != workflow {
            return Err(Fault::invalid("workflow_id_mismatch"));
        }
        let records = original["files"].as_array().ok_or(invalid)?;
        if records.len() > FILES {
            return Err(Fault::invalid("too_many_files"));
        }
        let mut seen = HashSet::new();
        let mut files = Vec::with_capacity(records.len());
        let mut bytes = 0;
        for f in records {
            if !f.is_object() {
                return Err(Fault::invalid("invalid_manifest_file"));
            }
            let path = super::protocol::path(f)?;
            if !seen.insert(path) {
                return Err(Fault::invalid("duplicate_file_path"));
            }
            let mode = super::protocol::string(f, "mode")?;
            if mode.len() != 6 || !mode.bytes().all(|c| matches!(c, b'0'..=b'7')) {
                return Err(Fault::invalid("invalid_mode"));
            }
            let size = super::protocol::range(f, "size", 0, FILE)?;
            let sha = super::protocol::hash(f, "sha256")?;
            bytes += size;
            if bytes > VERSION {
                return Err(Fault::invalid("version_too_large"));
            }
            files.push(File {
                path,
                size,
                hash: sha,
            });
        }
        Ok(Self {
            original,
            files,
            bytes,
            hash,
        })
    }
    pub fn file(&self, path: &str) -> Option<&File<'_>> {
        self.files.iter().find(|f| f.path == path)
    }
}

pub struct Version {
    pub manifest: Value,
    pub hash: String,
    pub revision: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_are_portable_and_relative() {
        for invalid in [
            "", "a/", "/a", "a//a", "a/../b", "./b", "a\\b", "C:foo", "a\u{80}",
        ] {
            assert!(!valid_path(invalid));
        }
        assert!(valid_path(&"🏷".repeat(1024)));
        assert!(!valid_path(&"🏷".repeat(1025)));
    }
    #[test]
    fn final_chunk_and_empty_file_have_exact_bounds() {
        let mut file = File {
            path: "docs",
            size: 0,
            hash: &digest([]),
        };
        assert_eq!(file.chunk_size(0), None);
        assert!(file.verify(vec![]).unwrap().is_empty());
        file.size = CHUNK + 1;
        assert_eq!(file.chunk_size(0), Some(CHUNK));
        assert_eq!(file.chunk_size(1), Some(1));
        assert_eq!(file.chunk_size(2), None);
        assert_eq!(file.verify(vec![]).unwrap_err().error, "missing_chunks");
    }
}
