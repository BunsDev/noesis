//! Strict JSON for files that people edit and review.
//!
//! JSON parsers usually keep the last of two equal keys. In a project that
//! could silently drop an expectation or a policy rule, so refuse the file.
use crate::{Diagnostic, Result};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;

struct Strict;

impl<'de> DeserializeSeed<'de> for Strict {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, input: D) -> std::result::Result<Value, D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Strict {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_unit<E>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_string<E>(self, v: String) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(Strict)? {
            items.push(item);
        }
        Ok(items.into())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.contains_key(&key) {
                return Err(de::Error::custom(format_args!("Duplicate key {key:?}")));
            }
            object.insert(key, map.next_value_seed(Strict)?);
        }
        Ok(object.into())
    }
}

/// Parse one JSON document, refusing repeated keys at any depth.
pub fn parse(data: &[u8]) -> Result<Value> {
    let mut input = serde_json::Deserializer::from_slice(data);
    Strict
        .deserialize(&mut input)
        .and_then(|value| input.end().map(|()| value))
        .map_err(|e| {
            let text = e.to_string();
            let prefix = if text.starts_with("Duplicate") {
                ""
            } else {
                "Invalid JSON · "
            };
            Diagnostic::new("json", format!("{prefix}{text}"))
        })
}

#[cfg(test)]
mod tests {
    use super::parse;
    use serde_json::Value;

    #[test]
    fn matches_the_usual_parser_except_for_repeated_keys() {
        let example = include_str!("../../../examples/decision-lab.noesis.json");
        for text in [
            example,
            r#"{"a":[1,-2,3.5,1e3,18446744073709551615,-0.0],"b":{"a":null,"c":"\u00e9"}}"#,
            "true",
            "[]",
        ] {
            let usual: Value = serde_json::from_str(text).unwrap();
            let strict = parse(text.as_bytes()).unwrap();
            assert_eq!(strict, usual);
            assert_eq!(strict.to_string(), usual.to_string());
        }
        for text in [
            r#"{"a":1,"a":1}"#,
            r#"{"x":[{"expect":{"outcome":"failed"},"expect":{}}]}"#,
            r#"{"a":1,"\u0061":2}"#,
        ] {
            let e = parse(text.as_bytes()).unwrap_err();
            assert!(e.message.starts_with("Duplicate key"), "{e}");
        }
        for text in ["", "{", "{} {}", "nul", &"[".repeat(500)] {
            assert!(parse(text.as_bytes()).is_err());
        }
    }
}
