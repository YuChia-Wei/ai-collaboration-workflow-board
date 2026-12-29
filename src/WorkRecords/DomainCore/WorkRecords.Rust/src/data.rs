//! Lossless JSON for framework-board/1 and workflow-portable. The receipt covers
//! the *spelling* of each number, including -0, trailing zeroes and exponents.
//! Ordinary JSON values can round a reading, even with a 64-bit integer path.
//! Keep raw numbers only in this context. Serde parses the strings, numbers and literals.
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{Value as Json, value::RawValue};
use std::{
    fmt,
    ops::{Index, IndexMut},
};

mod parse;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Serialize)]
#[serde(transparent)]
pub struct Number(Box<RawValue>);

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        self.0.get() == other.0.get()
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Default)]
#[serde(untagged)]
pub enum Record {
    #[default]
    Null,
    Bool(bool),
    String(String),
    Number(Number),
    Array(Vec<Self>),
    Object(IndexMap<String, Self>),
}

impl Record {
    pub fn parse(raw: &[u8]) -> Result<Self, board_wire::Fault> {
        parse::decode(raw, 64).map_err(|_| board_wire::Fault::invalid("invalid_json"))
    }

    /// A persisted event can wrap the original request in additional envelopes.
    pub fn read_saved(raw: &str) -> serde_json::Result<Self> {
        parse::decode(raw.as_bytes(), 96)
    }

    /// Read-only projection for generic UI components. If a reading cannot be
    /// displayed verbatim as a JSON number, show its original digits as text.
    /// Writes, pending intents and exports serialize Record itself.
    pub fn into_display(self) -> Json {
        match self {
            Self::Null => Json::Null,
            Self::Bool(v) => v.into(),
            Self::String(s) => s.into(),
            Self::Array(a) => Json::Array(a.into_iter().map(Self::into_display).collect()),
            Self::Object(o) => {
                Json::Object(o.into_iter().map(|(k, v)| (k, v.into_display())).collect())
            }
            Self::Number(n) => {
                let raw = n.0.get();
                raw.parse::<serde_json::Number>()
                    .ok()
                    .filter(|n| n.to_string() == raw)
                    .map(Json::Number)
                    .unwrap_or_else(|| Json::String(raw.into()))
            }
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        if let Self::String(s) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn as_array(&self) -> Option<&Vec<Self>> {
        if let Self::Array(a) = self {
            Some(a)
        } else {
            None
        }
    }
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Self>> {
        if let Self::Array(a) = self {
            Some(a)
        } else {
            None
        }
    }
    pub fn as_object(&self) -> Option<&IndexMap<String, Self>> {
        if let Self::Object(o) = self {
            Some(o)
        } else {
            None
        }
    }
    pub fn as_object_mut(&mut self) -> Option<&mut IndexMap<String, Self>> {
        if let Self::Object(o) = self {
            Some(o)
        } else {
            None
        }
    }
    fn numeric<T: std::str::FromStr>(&self) -> Option<T> {
        if let Self::Number(n) = self {
            n.0.get().parse().ok()
        } else {
            None
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        self.numeric()
    }
    pub fn as_u64(&self) -> Option<u64> {
        self.numeric::<i128>()?.try_into().ok()
    }
    pub fn number(&self) -> Option<f64> {
        self.numeric()
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
    pub fn is_boolean(&self) -> bool {
        matches!(self, Self::Bool(_))
    }
    pub fn is_string(&self) -> bool {
        matches!(self, Self::String(_))
    }
    pub fn is_object(&self) -> bool {
        matches!(self, Self::Object(_))
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_object()?.get(key)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Self> {
        self.as_object_mut()?.get_mut(key)
    }
    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }
    pub fn sort_all_objects(&mut self) {
        match self {
            Self::Array(a) => a.iter_mut().for_each(Self::sort_all_objects),
            Self::Object(o) => {
                o.sort_keys();
                o.values_mut().for_each(Self::sort_all_objects)
            }
            _ => (),
        }
    }
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&serde_json::to_string(self).map_err(|_| fmt::Error)?)
    }
}

impl IndexMut<usize> for Record {
    fn index_mut(&mut self, key: usize) -> &mut Self {
        &mut self.as_array_mut().expect("validated record array")[key]
    }
}
impl Index<usize> for Record {
    type Output = Self;
    fn index(&self, key: usize) -> &Self {
        self.as_array()
            .and_then(|a| a.get(key))
            .unwrap_or(&Self::Null)
    }
}

impl<T: AsRef<str> + ?Sized> Index<&T> for Record {
    type Output = Self;
    fn index(&self, key: &T) -> &Self {
        self.get(key.as_ref()).unwrap_or(&Self::Null)
    }
}

impl<T: AsRef<str> + ?Sized> IndexMut<&T> for Record {
    fn index_mut(&mut self, key: &T) -> &mut Self {
        self.as_object_mut()
            .expect("validated record object")
            .entry(key.as_ref().to_owned())
            .or_default()
    }
}

impl From<Json> for Record {
    fn from(v: Json) -> Self {
        match v {
            Json::Null => Self::Null,
            Json::Bool(b) => Self::Bool(b),
            Json::String(s) => Self::String(s),
            Json::Number(n) => Self::Number(Number(
                serde_json::value::to_raw_value(&n).expect("JSON number"),
            )),
            Json::Array(a) => Self::Array(a.into_iter().map(Self::from).collect()),
            Json::Object(o) => Self::Object(o.into_iter().map(|(k, v)| (k, v.into())).collect()),
        }
    }
}
impl From<bool> for Record {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<&str> for Record {
    fn from(v: &str) -> Self {
        Self::String(v.into())
    }
}
impl From<String> for Record {
    fn from(v: String) -> Self {
        Self::String(v)
    }
}
impl PartialEq<bool> for Record {
    fn eq(&self, other: &bool) -> bool {
        matches!(self,Self::Bool(v) if v==other)
    }
}
impl PartialEq<str> for Record {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}
impl PartialEq<&str> for Record {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}
impl PartialEq<String> for Record {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == Some(other.as_str())
    }
}
impl PartialEq<Record> for String {
    fn eq(&self, other: &Record) -> bool {
        other == self
    }
}

macro_rules! integer {
    ($ty:ty) => {
        impl From<$ty> for Record {
            fn from(v: $ty) -> Self {
                Json::from(v).into()
            }
        }
        impl PartialEq<$ty> for Record {
            fn eq(&self, other: &$ty) -> bool {
                self.numeric::<i128>() == Some(*other as i128)
            }
        }
    };
}
integer!(i32);
integer!(u64);
integer!(usize);
integer!(i64);
impl From<&String> for Record {
    fn from(v: &String) -> Self {
        v.as_str().into()
    }
}
impl From<&Record> for Record {
    fn from(v: &Record) -> Self {
        v.clone()
    }
}
impl<T: Into<Record>> From<Option<T>> for Record {
    fn from(v: Option<T>) -> Self {
        v.map(Into::into).unwrap_or_default()
    }
}
impl From<&[Record]> for Record {
    fn from(v: &[Record]) -> Self {
        Self::Array(v.to_vec())
    }
}
impl<T: Into<Record>> From<Vec<T>> for Record {
    fn from(v: Vec<T>) -> Self {
        Self::Array(v.into_iter().map(Into::into).collect())
    }
}
impl From<[Record; 0]> for Record {
    fn from(_: [Record; 0]) -> Self {
        Self::Array(vec![])
    }
}

/// Construct a record without serializing child values through floating point.
#[macro_export]
macro_rules! record {
    ({})=>{$crate::Record::Object(Default::default())};
    ({$($name:literal:$value:expr),+ $(,)?})=>{
        $crate::Record::Object([$(($name.to_owned(),$crate::Record::from($value))),+].into_iter().collect())
    };
    ($value:expr)=>{$crate::Record::from($value)}
}
