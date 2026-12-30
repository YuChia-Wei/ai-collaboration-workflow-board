//! Only scalars pass through serde_json. This keeps RawValue confined to
//! numbers, so a user-supplied key cannot be a Serde type marker. Reading one
//! container at a time also avoids scanning an attachment once per ancestor.
use super::*;
use serde::{Deserialize, de::Error};
use serde_json::{Deserializer, Result};

pub(super) fn decode(raw: &[u8], max_depth: u8) -> Result<Record> {
    let mut input = Input(raw);
    let result = input.value(max_depth)?;
    input.whitespace();
    if !input.0.is_empty() {
        return Err(Error::custom("trailing data"));
    }
    Ok(result)
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn whitespace(&mut self) {
        while matches!(self.0.first(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.0 = &self.0[1..];
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.whitespace();
        if let Some(rest) = self.0.strip_prefix(&[byte]) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn require(&mut self, byte: u8) -> Result<()> {
        if self.eat(byte) {
            Ok(())
        } else {
            Err(Error::custom("expected record delimiter"))
        }
    }

    fn scalar<T: Deserialize<'a>>(&mut self) -> Result<T> {
        let mut tokens = Deserializer::from_slice(self.0).into_iter::<T>();
        let item = tokens
            .next()
            .ok_or_else(|| serde_json::Error::custom("missing value"))??;
        self.0 = &self.0[tokens.byte_offset()..];
        Ok(item)
    }

    fn value(&mut self, depth: u8) -> Result<Record> {
        self.whitespace();
        match self.0.first() {
            Some(b'{' | b'[') if depth == 0 => Err(Error::custom("record nesting limit")),
            Some(b'{') => {
                self.0 = &self.0[1..];
                let mut object = IndexMap::new();
                if !self.eat(b'}') {
                    loop {
                        self.whitespace();
                        if self.0.first() != Some(&b'"') {
                            return Err(Error::custom("expected record field"));
                        }
                        let key = self.scalar::<String>()?;
                        self.require(b':')?;
                        if object.insert(key, self.value(depth - 1)?).is_some() {
                            return Err(Error::custom("duplicate record field"));
                        }
                        if self.eat(b'}') {
                            break;
                        }
                        self.require(b',')?;
                    }
                }
                Ok(Record::Object(object))
            }
            Some(b'[') => {
                self.0 = &self.0[1..];
                let mut array = Vec::new();
                if !self.eat(b']') {
                    loop {
                        array.push(self.value(depth - 1)?);
                        if self.eat(b']') {
                            break;
                        }
                        self.require(b',')?;
                    }
                }
                Ok(Record::Array(array))
            }
            Some(b'-' | b'0'..=b'9') => {
                let number = self.scalar::<&RawValue>()?;
                Ok(Record::Number(Number(number.to_owned())))
            }
            Some(b'"' | b't' | b'f' | b'n') => self.scalar::<Json>().map(Record::from),
            _ => Err(Error::custom("invalid record value")),
        }
    }
}
