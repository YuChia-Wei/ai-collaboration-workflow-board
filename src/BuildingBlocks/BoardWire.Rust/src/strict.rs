use super::{Fault, MAX_INTEGER, Result};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Value};
use std::fmt;

pub struct Strict<const SAFE: bool = true>(pub Value);
pub fn parse(raw: &[u8], limit: usize) -> Result<Value> {
    if raw.len() > limit {
        return Err(Fault::limit());
    }
    serde_json::from_slice::<Strict>(raw)
        .map(|v| v.0)
        .map_err(|_| Fault::invalid("invalid_json"))
}
impl<'de, const SAFE: bool> Deserialize<'de> for Strict<SAFE> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        JsonVisitor {
            safe: SAFE,
            archive_depth: None,
        }
        .deserialize(d)
        .map(Strict)
    }
}

/// For projecting historical source files only. Protocols and digests always use Strict.
pub fn parse_archive_document(text: &str) -> serde_json::Result<Value> {
    let mut input = serde_json::Deserializer::from_str(text);
    let value = JsonVisitor {
        safe: false,
        archive_depth: Some(64),
    }
    .deserialize(&mut input)?;
    input.end()?;
    Ok(value)
}

#[derive(Clone, Copy)]
struct JsonVisitor {
    safe: bool,
    archive_depth: Option<u8>,
}
impl JsonVisitor {
    fn child<E: Error>(self) -> std::result::Result<Self, E> {
        match self.archive_depth {
            Some(0) => Err(E::custom("document too deep")),
            Some(n) => Ok(Self {
                archive_depth: Some(n - 1),
                ..self
            }),
            None => Ok(self),
        }
    }
}
impl<'de> DeserializeSeed<'de> for JsonVisitor {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Value, D::Error> {
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Board JSON with unique keys and safe integers")
    }
    fn visit_unit<E: Error>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E: Error>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_str<E: Error>(self, s: &str) -> std::result::Result<Value, E> {
        Ok(s.into())
    }
    fn visit_u64<E: Error>(self, v: u64) -> std::result::Result<Value, E> {
        if self.safe && v > MAX_INTEGER {
            return Err(E::custom("unsafe integer"));
        }
        Ok(v.into())
    }
    fn visit_i64<E: Error>(self, v: i64) -> std::result::Result<Value, E> {
        if self.safe && v.unsigned_abs() > MAX_INTEGER {
            return Err(E::custom("unsafe integer"));
        }
        Ok(v.into())
    }
    fn visit_f64<E: Error>(self, v: f64) -> std::result::Result<Value, E> {
        if self.safe || !v.is_finite() {
            return Err(E::custom("invalid number"));
        }
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> std::result::Result<Value, A::Error> {
        let child = self.child()?;
        let mut values = vec![];
        while let Some(v) = list.next_element_seed(child)? {
            values.push(v)
        }
        Ok(Value::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> std::result::Result<Value, A::Error> {
        let child = self.child()?;
        let mut object = Map::new();
        while let Some(k) = input.next_key::<String>()? {
            if let Some(existing) = object.get(&k) {
                if self.archive_depth.is_some() && *existing == input.next_value_seed(child)? {
                    continue;
                }
                return Err(A::Error::custom("duplicate key"));
            }
            object.insert(k, input.next_value_seed(child)?);
        }
        Ok(Value::Object(object))
    }
}
