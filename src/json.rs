//! Strict JSON for contract documents. Canonical form is `ake-canon-v1`:
//! UTF-8, no BOM, no duplicate members, integers only, sorted object keys,
//! and no insignificant whitespace.

use crate::error::{Result, invalid};
use std::collections::HashSet;
use std::fmt::Write as _;

/// Members after which an object's names are looked up in a set.
const LARGE_OBJECT: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(i64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn object<const N: usize>(fields: [(&str, Value); N]) -> Self {
        Self::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Object(fields) => fields
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Self::Array(values) => Some(values),
            _ => None,
        }
    }

    pub fn canonical(&self) -> String {
        let mut out = String::new();
        write_canonical(&mut out, self);
        out
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::Number(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

/// Parse a request or a configuration: at most 8 MiB.
pub fn parse(bytes: &[u8]) -> Result<Value> {
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(invalid("json", "JSON input exceeds 8 MiB."));
    }
    parse_any(bytes)
}

/// Parse a file the engine wrote for itself, such as a backup of a whole
/// store, which holds far more than any request.
pub fn parse_file(bytes: &[u8]) -> Result<Value> {
    parse_any(bytes)
}

fn parse_any(bytes: &[u8]) -> Result<Value> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(invalid("json", "JSON must not start with a BOM."));
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| invalid("json", "JSON must be valid UTF-8."))?;
    let mut parser = Parser {
        text,
        index: 0,
        depth: 0,
    };
    parser.skip();
    if parser.eof() {
        return Err(invalid("json", "JSON input is empty."));
    }
    let value = parser.value()?;
    parser.skip();
    if !parser.eof() {
        return Err(invalid("json", "JSON input has trailing data."));
    }
    Ok(value)
}

struct Parser<'a> {
    text: &'a str,
    index: usize,
    depth: usize,
}

impl Parser<'_> {
    fn eof(&self) -> bool {
        self.index >= self.text.len()
    }

    fn peek(&self) -> Option<char> {
        self.text[self.index..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.index += ch.len_utf8();
        Some(ch)
    }

    fn skip(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.bump();
        }
    }

    fn value(&mut self) -> Result<Value> {
        if self.depth > 64 {
            return Err(invalid("json", "JSON exceeds depth 64."));
        }
        match self.peek() {
            Some('n') => self.literal("null", Value::Null),
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('"') => Ok(Value::String(self.string()?)),
            Some('[') => self.array(),
            Some('{') => self.object(),
            Some('-') | Some('0'..='9') => self.number(),
            _ => Err(invalid("json", "JSON value is missing or invalid.")),
        }
    }

    fn literal(&mut self, expected: &str, value: Value) -> Result<Value> {
        if self.text[self.index..].starts_with(expected) {
            self.index += expected.len();
            Ok(value)
        } else {
            Err(invalid("json", "JSON literal is invalid."))
        }
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.index;
        if self.peek() == Some('-') {
            self.bump();
        }
        match self.peek() {
            Some('0') => {
                self.bump();
                if matches!(self.peek(), Some('0'..='9')) {
                    return Err(invalid("json", "JSON numbers reject leading zeros."));
                }
            }
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.bump();
                }
            }
            _ => return Err(invalid("json", "JSON number is invalid.")),
        }
        if matches!(self.peek(), Some('.' | 'e' | 'E' | '+')) {
            return Err(invalid("json", "Only finite integers are accepted."));
        }
        let text = &self.text[start..self.index];
        let value = text
            .parse::<i64>()
            .map_err(|_| invalid("json", "JSON integer is outside i64."))?;
        Ok(Value::Number(value))
    }

    fn string(&mut self) -> Result<String> {
        if self.bump() != Some('"') {
            return Err(invalid("json", "JSON string must be quoted."));
        }
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(invalid("json", "JSON string is unterminated.")),
                Some('"') => return Ok(out),
                Some('\\') => out.push(self.escape()?),
                Some(ch) if (ch as u32) < 0x20 => {
                    return Err(invalid(
                        "json",
                        "JSON string contains a raw control character.",
                    ));
                }
                Some(ch) => out.push(ch),
            }
        }
    }

    fn escape(&mut self) -> Result<char> {
        match self.bump() {
            Some('"') => Ok('"'),
            Some('\\') => Ok('\\'),
            Some('/') => Ok('/'),
            Some('b') => Ok('\u{0008}'),
            Some('f') => Ok('\u{000c}'),
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some('u') => self.unicode_escape(),
            _ => Err(invalid("json", "JSON string escape is invalid.")),
        }
    }

    fn unicode_escape(&mut self) -> Result<char> {
        let unit = self.hex4()?;
        if (0xD800..=0xDBFF).contains(&unit) {
            if self.bump() != Some('\\') || self.bump() != Some('u') {
                return Err(invalid("json", "JSON surrogate pair is incomplete."));
            }
            let low = self.hex4()?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(invalid("json", "JSON surrogate pair is invalid."));
            }
            let code = 0x10000 + (((unit - 0xD800) as u32) << 10) + (low - 0xDC00) as u32;
            return char::from_u32(code)
                .ok_or_else(|| invalid("json", "JSON unicode escape is invalid."));
        }
        if (0xDC00..=0xDFFF).contains(&unit) {
            return Err(invalid("json", "JSON lone surrogate is invalid."));
        }
        char::from_u32(unit as u32)
            .ok_or_else(|| invalid("json", "JSON unicode escape is invalid."))
    }

    fn hex4(&mut self) -> Result<u16> {
        let mut value = 0_u16;
        for _ in 0..4 {
            let Some(ch) = self.bump() else {
                return Err(invalid("json", "JSON unicode escape is truncated."));
            };
            let digit = match ch {
                '0'..='9' => ch as u16 - '0' as u16,
                'a'..='f' => ch as u16 - 'a' as u16 + 10,
                'A'..='F' => ch as u16 - 'A' as u16 + 10,
                _ => return Err(invalid("json", "JSON unicode escape is invalid.")),
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn array(&mut self) -> Result<Value> {
        self.bump();
        self.depth += 1;
        if self.depth > 64 {
            return Err(invalid("json", "JSON exceeds depth 64."));
        }
        let mut values = Vec::new();
        loop {
            self.skip();
            if self.peek() == Some(']') {
                self.bump();
                self.depth -= 1;
                return Ok(Value::Array(values));
            }
            if !values.is_empty() {
                if self.bump() != Some(',') {
                    return Err(invalid("json", "JSON array requires commas."));
                }
                self.skip();
                if self.peek() == Some(']') {
                    return Err(invalid("json", "JSON array rejects trailing commas."));
                }
            }
            values.push(self.value()?);
        }
    }

    fn object(&mut self) -> Result<Value> {
        self.bump();
        self.depth += 1;
        if self.depth > 64 {
            return Err(invalid("json", "JSON exceeds depth 64."));
        }
        let mut fields: Vec<(String, Value)> = Vec::new();
        // Names seen so far, kept once an object is too large to search
        // member by member: a vocabulary has hundreds of thousands.
        let mut names: Option<HashSet<String>> = None;
        loop {
            self.skip();
            if self.peek() == Some('}') {
                self.bump();
                self.depth -= 1;
                return Ok(Value::Object(fields));
            }
            if !fields.is_empty() {
                if self.bump() != Some(',') {
                    return Err(invalid("json", "JSON object requires commas."));
                }
                self.skip();
                if self.peek() == Some('}') {
                    return Err(invalid("json", "JSON object rejects trailing commas."));
                }
            }
            if self.peek() != Some('"') {
                return Err(invalid("json", "JSON object member name must be a string."));
            }
            let key = self.string()?;
            let duplicate = match &mut names {
                Some(names) => !names.insert(key.clone()),
                None => fields.iter().any(|(name, _)| name == &key),
            };
            if duplicate {
                return Err(invalid("json", "JSON object rejects duplicate members."));
            }
            self.skip();
            if self.bump() != Some(':') {
                return Err(invalid("json", "JSON object member requires a colon."));
            }
            self.skip();
            fields.push((key, self.value()?));
            if names.is_none() && fields.len() == LARGE_OBJECT {
                names = Some(fields.iter().map(|(name, _)| name.clone()).collect());
            }
        }
    }
}

fn write_canonical(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            let _ = write!(out, "{number}");
        }
        Value::String(text) => write_string(out, text),
        Value::Array(values) => {
            out.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical(out, value);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            let mut ordered = fields.clone();
            ordered.sort_by(|left, right| left.0.cmp(&right.0));
            out.push('{');
            for (index, (key, value)) in ordered.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(out, key);
                out.push(':');
                write_canonical(out, value);
            }
            out.push('}');
        }
    }
}

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

pub fn expect_object<'a>(value: &'a Value, stage: &'static str) -> Result<&'a [(String, Value)]> {
    match value {
        Value::Object(fields) => Ok(fields),
        _ => Err(invalid(stage, "Expected a JSON object.")),
    }
}

pub fn require<'a>(value: &'a Value, key: &str, stage: &'static str) -> Result<&'a Value> {
    value
        .get(key)
        .ok_or_else(|| invalid(stage, format!("Missing field {key}.")))
}

pub fn reject_unknown(value: &Value, allowed: &[&str], stage: &'static str) -> Result<()> {
    let fields = expect_object(value, stage)?;
    for (key, _) in fields {
        if !allowed.iter().any(|name| name == key) {
            return Err(invalid(stage, format!("Unknown field {key}.")));
        }
    }
    Ok(())
}

pub fn string_field<'a>(value: &'a Value, key: &str, stage: &'static str) -> Result<&'a str> {
    require(value, key, stage)?
        .as_str()
        .ok_or_else(|| invalid(stage, format!("Field {key} must be a string.")))
}

pub fn canonical_hash(value: &Value) -> String {
    crate::hashes_and_random_ids::hex_encode(&crate::hashes_and_random_ids::sha256(
        value.canonical().as_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_very_large_object_parses_at_once_and_still_rejects_a_repeated_member() {
        let members = (0..200_000)
            .map(|number| format!("\"token{number}\":{number}"))
            .collect::<Vec<_>>();
        let started = std::time::Instant::now();
        let value = parse(format!("{{{}}}", members.join(",")).as_bytes()).expect("parse");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(
            value.get("token199999").and_then(Value::as_i64),
            Some(199_999)
        );
        let repeated = format!("{{{},\"token7\":0}}", members[..100].join(","));
        assert!(parse(repeated.as_bytes()).is_err());
        assert!(parse(b"{\"a\":1,\"a\":2}").is_err());
    }
}
