//! Read a single YAML core document. Account for expanded aliases before cloning.
//! No custom tags, file loading or language-specific object construction.
use serde_json::{Map, Number, Value};
use std::{collections::HashMap, str::Chars};
use yaml_rust2::{
    parser::{Event, Parser, Tag},
    scanner::TScalarStyle,
};

pub(super) fn parse(source: &str) -> Option<Value> {
    let mut reader = Reader {
        parser: Parser::new_from_str(source),
        anchors: HashMap::new(),
        aliases: 0,
        nodes: 0,
        bytes: 0,
        anchor_bytes: 0,
    };
    if reader.next()? != Event::StreamStart {
        return None;
    }
    match reader.next()? {
        Event::StreamEnd => return Some(Value::Null),
        Event::DocumentStart => {}
        _ => return None,
    }
    let event = reader.next()?;
    let value = reader.node(event, 0)?;
    (reader.next()? == Event::DocumentEnd && reader.next()? == Event::StreamEnd).then_some(value)
}
struct Anchor {
    value: Value,
    nodes: usize,
    bytes: usize,
    depth: usize,
}
struct Reader<'a> {
    parser: Parser<Chars<'a>>,
    anchors: HashMap<usize, Anchor>,
    aliases: usize,
    nodes: usize,
    bytes: usize,
    anchor_bytes: usize,
}
fn height(v: &Value) -> usize {
    match v {
        Value::Object(m) => 1 + m.values().map(height).max().unwrap_or(0),
        Value::Array(a) => 1 + a.iter().map(height).max().unwrap_or(0),
        _ => 0,
    }
}
fn tag_name(tag: &Option<Tag>) -> Option<&str> {
    match tag {
        Some(t) if t.handle == "tag:yaml.org,2002:" => Some(&t.suffix),
        Some(_) => None,
        None => Some(""),
    }
}
impl Reader<'_> {
    fn next(&mut self) -> Option<Event> {
        self.parser.next_token().ok().map(|(e, _)| e)
    }
    fn node(&mut self, event: Event, depth: usize) -> Option<Value> {
        if depth > 64 || self.nodes >= 20_000 || self.bytes > 8_388_608 {
            return None;
        }
        let start = (self.nodes, self.bytes);
        self.nodes += 1;
        let (value, anchor) = match event {
            Event::Scalar(text, style, id, tag) => {
                self.bytes += text.len();
                (scalar(text, style, tag_name(&tag)?)?, id)
            }
            Event::Alias(id) => {
                self.aliases += 1;
                let target = self.anchors.get(&id)?;
                self.nodes += target.nodes - 1;
                self.bytes += target.bytes;
                if self.aliases > 100
                    || self.nodes > 20_000
                    || self.bytes > 8_388_608
                    || depth + target.depth > 64
                {
                    return None;
                }
                return Some(target.value.clone());
            }
            Event::MappingStart(id, tag) if matches!(tag_name(&tag)?, "" | "map") => {
                let mut map = Map::new();
                loop {
                    let event = self.next()?;
                    if event == Event::MappingEnd {
                        break;
                    }
                    let key = match self.node(event, depth + 1)? {
                        Value::Null => "null".into(),
                        v => super::scalar(&v)?,
                    };
                    if map.contains_key(&key) {
                        return None;
                    }
                    let event = self.next()?;
                    map.insert(key, self.node(event, depth + 1)?);
                }
                (Value::Object(map), id)
            }
            Event::SequenceStart(id, tag) if matches!(tag_name(&tag)?, "" | "seq") => {
                let mut items = vec![];
                loop {
                    let event = self.next()?;
                    if event == Event::SequenceEnd {
                        break;
                    }
                    items.push(self.node(event, depth + 1)?);
                }
                (Value::Array(items), id)
            }
            _ => return None,
        };
        if anchor != 0 {
            let nodes = self.nodes - start.0;
            let bytes = self.bytes - start.1;
            self.anchor_bytes += bytes;
            if self.anchor_bytes > 8_388_608 {
                return None;
            }
            self.anchors.insert(
                anchor,
                Anchor {
                    value: value.clone(),
                    nodes,
                    bytes,
                    depth: height(&value),
                },
            );
        }
        Some(value)
    }
}

fn scalar(s: String, style: TScalarStyle, tag: &str) -> Option<Value> {
    if tag == "str" || tag.is_empty() && style != TScalarStyle::Plain {
        return Some(s.into());
    }
    let (kind, value) = match s.as_str() {
        "" | "null" | "Null" | "NULL" | "~" => ("null", Value::Null),
        "true" | "True" | "TRUE" => ("bool", Value::Bool(true)),
        "false" | "False" | "FALSE" => ("bool", Value::Bool(false)),
        _ => {
            let integer = if let Some(v) = s.strip_prefix("0x") {
                i64::from_str_radix(v, 16).ok()
            } else if let Some(v) = s.strip_prefix("0o") {
                i64::from_str_radix(v, 8).ok()
            } else {
                s.parse::<i64>().ok()
            };
            if let Some(n) = integer {
                ("int", n.into())
            } else if matches!(
                s.trim_start_matches(['+', '-'])
                    .to_ascii_lowercase()
                    .as_str(),
                ".inf" | ".nan"
            ) {
                return None;
            } else if let Ok(n) = s.parse::<f64>()
                && s.contains(['.', 'e', 'E'])
            {
                ("float", Value::Number(Number::from_f64(n)?))
            } else {
                ("str", s.into())
            }
        }
    };
    (tag.is_empty() || tag == kind || tag == "float" && kind == "int").then_some(value)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yaml_requires_one_bounded_core_document() {
        assert!(parse("title: &a verify\ndescription: *a").is_some());
        let doc = parse("id: no\ntitle: yes\nstatus: off\norder: 0o10").unwrap();
        assert_eq!(doc["status"], "off");
        assert_eq!(doc["order"], 8);
        for invalid in [
            "x: *a",
            "x: &x [*x]",
            "x: 1\nx: 2",
            "x: !include path",
            "---\nx\n---\ny",
            "x: .NaN",
            "x: [",
        ] {
            assert!(parse(invalid).is_none(), "{invalid}");
        }
        let mut overflow = String::from("a: &a [0,1,2,3,4,5,6,7,8,9]\n");
        for (a, b) in [('a', 'b'), ('b', 'c'), ('c', 'd'), ('d', 'e')] {
            overflow.push_str(&format!("{b}: &{b} [{}]\n", format!("*{a},").repeat(10)));
        }
        assert!(parse(&overflow).is_none());
    }
}
