//! Strict JSON and contract checks shared by the versioned Board protocols.
mod ordinal;
mod strict;
pub use board_operations::Fault;
pub use ordinal::{OrdinalQuery, ordinal_equal};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
pub use strict::{Strict, parse, parse_archive_document};

pub const MAX_INTEGER: u64 = 9_007_199_254_740_991;
pub type Result<T> = std::result::Result<T, Fault>;
pub fn digest(bytes: impl AsRef<[u8]>) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

pub fn canonical(value: &Value) -> String {
    let mut out = String::new();
    append(value, &mut out);
    out
}
fn append(value: &Value, out: &mut String) {
    match value {
        Value::Array(values) => {
            out.push('[');
            for (i, v) in values.iter().enumerate() {
                if i > 0 {
                    out.push(',')
                }
                append(v, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            let mut sorted: Vec<_> = map.iter().collect();
            sorted.sort_unstable_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            for (i, (key, v)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    out.push(',')
                }
                out.push_str(&serde_json::to_string(key).expect("JSON object keys are strings"));
                out.push(':');
                append(v, out);
            }
            out.push('}');
        }
        _ => out.push_str(&value.to_string()),
    }
}

pub struct Schema(jsonschema::Validator);
impl Schema {
    /// Compile a local, version-controlled schema once. No network resolvers.
    pub fn definition(source: &str, name: &str) -> Self {
        let mut schema: Value = serde_json::from_str(source).expect("embedded schema");
        schema["$ref"] = json!(format!("#/$defs/{name}"));
        Self(
            jsonschema::options()
                .should_validate_formats(true)
                .build(&schema)
                .expect("valid Board schema"),
        )
    }
    pub fn valid(&self, value: &Value) -> bool {
        self.0.is_valid(value)
    }
}

pub fn identifier(s: &str) -> bool {
    (1..=160).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !matches!(s, "__proto__" | "prototype" | "constructor")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_bytes_and_invalid_input_match_the_portable_vectors() {
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../BC-Contracts/Collaboration/vectors.json"
        ))
        .unwrap();
        for row in vectors["valid"].as_array().unwrap() {
            let body = parse(row["json"].as_str().unwrap().as_bytes(), 300_000).unwrap();
            assert_eq!(canonical(&body), row["canonical"]);
            assert_eq!(digest(canonical(&body)), row["digest"]);
        }
        for row in vectors["invalid"].as_array().unwrap() {
            assert!(
                parse(row["json"].as_str().unwrap().as_bytes(), 300_000).is_err(),
                "{}",
                row["id"]
            );
        }
        for row in vectors["documents"].as_array().unwrap() {
            assert_eq!(digest(row["content"].as_str().unwrap()), row["digest"]);
        }
        for row in vectors["requests"].as_array().unwrap() {
            let value = json!({"purpose":row["purpose"],"authority":row["authority"],"command":row["command"]});
            assert_eq!(canonical(&value), row["canonical"]);
            assert_eq!(digest(canonical(&value)), row["digest"]);
        }
    }
}
