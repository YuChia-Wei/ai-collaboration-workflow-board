use super::{Fault, MAX_INTEGER, Result};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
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
/// Work records deliberately permit 64-bit serial numbers and numeric environment values.
pub fn parse_record(raw: &[u8]) -> Result<Value> {
    serde_json::from_slice::<Strict<false>>(raw)
        .map(|v| v.0)
        .map_err(|_| Fault::invalid("invalid_json"))
}
impl<'de, const SAFE: bool> Deserialize<'de> for Strict<SAFE> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor::<SAFE>).map(Strict)
    }
}

/// Never round numbers or collapse keys before computing an operation digest.
struct StrictVisitor<const SAFE: bool>;
impl<'de, const SAFE: bool> Visitor<'de> for StrictVisitor<SAFE> {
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
        if SAFE && v > MAX_INTEGER {
            return Err(E::custom("unsafe integer"));
        }
        Ok(v.into())
    }
    fn visit_i64<E: Error>(self, v: i64) -> std::result::Result<Value, E> {
        if SAFE && v.unsigned_abs() > MAX_INTEGER {
            return Err(E::custom("unsafe integer"));
        }
        Ok(v.into())
    }
    fn visit_f64<E: Error>(self, v: f64) -> std::result::Result<Value, E> {
        if SAFE || !v.is_finite() {
            return Err(E::custom("invalid number"));
        }
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> std::result::Result<Value, A::Error> {
        let mut values = vec![];
        while let Some(Strict(v)) = list.next_element::<Strict<SAFE>>()? {
            values.push(v)
        }
        Ok(Value::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> std::result::Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some(k) = input.next_key::<String>()? {
            if object.contains_key(&k) {
                return Err(A::Error::custom("duplicate key"));
            }
            object.insert(k, input.next_value::<Strict<SAFE>>()?.0);
        }
        Ok(Value::Object(object))
    }
}
