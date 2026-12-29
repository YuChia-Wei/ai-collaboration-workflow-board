//! Case-insensitive literal segments, exact identifiers. Never normalize an
//! operation ID, profile, workflow or document name as a route keyword.
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Deserializer, de::Error};
use std::{borrow::Cow, str::FromStr};
use uuid::Uuid;

fn literal(part: &str) -> Cow<'_, str> {
    let Ok(decoded) = percent_decode_str(part).decode_utf8() else {
        return Cow::Borrowed(part);
    };
    if !decoded
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Cow::Borrowed(part);
    }
    if decoded.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(decoded.to_ascii_lowercase())
    } else {
        decoded
    }
}

fn segment_is_literal(parts: &[Cow<'_, str>]) -> bool {
    let index = parts.len();
    if index < 3 || parts[2] != "products" {
        return index < 4;
    }
    match index {
        4 => true,
        5 => matches!(parts[4].as_ref(), "catalog" | "backlog" | "delivery"),
        6 => matches!(parts[4].as_ref(), "workflows" | "records"),
        8 => parts[4] == "records" && parts[6] == "workflows",
        _ => false,
    }
}

pub(super) fn canonical_path(path: &str) -> Option<String> {
    let trimmed = path
        .strip_suffix('/')
        .filter(|p| !p.is_empty())
        .unwrap_or(path);
    if !trimmed.bytes().any(|b| b.is_ascii_uppercase() || b == b'%') {
        return (trimmed != path).then(|| trimmed.to_owned());
    }
    let mut parts = Vec::new();
    for part in trimmed.strip_prefix('/')?.split('/') {
        let segment = if segment_is_literal(&parts) {
            literal(part)
        } else if part.contains("%2F") || part.contains("%2f") {
            // Kestrel leaves encoded slashes in a path parameter intact. Axum
            // will decode the parameter once, so keep its percent sign literal.
            Cow::Owned(part.replace("%2F", "%252F").replace("%2f", "%252f"))
        } else {
            Cow::Borrowed(part)
        };
        parts.push(segment);
    }
    let canonical = format!("/{}", parts.join("/"));
    (canonical != path).then_some(canonical)
}

/// Route and query values allow the .NET Guid D, N, B, P and X formats.
/// Requests with JSON bodies still use the stricter JSON converter.
pub(crate) struct Guid(pub Uuid);

impl<'de> Deserialize<'de> for Guid {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let input = <Cow<'_, str>>::deserialize(deserializer)?;
        input.parse().map_err(|_| D::Error::custom("invalid guid"))
    }
}
impl FromStr for Guid {
    type Err = ();
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let raw = value.trim();
        let parsed = if raw.starts_with('{') && raw.contains(',') {
            hex_guid(raw)
        } else {
            let simple = if raw.len() == 38 && raw.starts_with('(') && raw.ends_with(')') {
                &raw[1..37]
            } else {
                raw
            };
            if !matches!(simple.len(), 32 | 36 | 38) {
                return Err(());
            }
            Uuid::try_parse(simple).ok()
        };
        parsed.map(Self).ok_or(())
    }
}

fn hex_guid(value: &str) -> Option<Uuid> {
    fn part(field: &str) -> Option<u32> {
        let digits = field
            .strip_prefix("0x")
            .or_else(|| field.strip_prefix("0X"))?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok()
    }
    let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let (prefix, suffix) = compact
        .strip_prefix('{')?
        .strip_suffix("}}")?
        .split_once(",{")?;
    let mut fields = prefix.split(',');
    let a = part(fields.next()?)?;
    let b = part(fields.next()?)? as u16;
    let c = part(fields.next()?)? as u16;
    let mut tail = suffix.split(',');
    let mut bytes = [0u8; 8];
    for byte in &mut bytes {
        *byte = part(tail.next()?)?.try_into().ok()?;
    }
    if fields.next().is_some() || tail.next().is_some() {
        return None;
    }
    Some(Uuid::from_fields(a, b, c, &bytes))
}
