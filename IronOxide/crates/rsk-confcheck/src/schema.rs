//! R25.6 (audit of 2026-12-03): the Config_Checker's own validation of a
//! Task_Model against the published schema, before any value is read.
//!
//! The schema document (`crates/rsk-model/schemas/task_model.json`) is
//! data, the one thing of the schema crate this tool uses (R26.1); the
//! walk below is written here and shares no code with that crate's
//! validator or with the Generator. Until this pass existed the reader in
//! `model.rs` took a missing or mistyped `ppi`, `endpoints` or `roles`
//! as an empty list, a missing `storage_offset` as zero, ignored unknown
//! keys, and stopped at its first error.
//!
//! Every violation is reported, each with the path of the value and the
//! rule it breaks. A schema keyword this walk does not know is itself a
//! violation, so no rule of the schema is passed over in silence.

use serde_json::Value;

/// The published Task_Model schema.
pub const TASK_MODEL: &str = include_str!("../../rsk-model/schemas/task_model.json");

/// The keywords read as rules, and those that state none.
const RULES: [&str; 13] = ["type", "properties", "required", "additionalProperties", "items", "enum", "const", "minimum", "maximum", "minItems", "maxItems", "pattern", "oneOf"];
const WORDS: [&str; 7] = ["$schema", "$id", "$defs", "$ref", "title", "description", "examples"];

/// The violations of `doc` against the Task_Model schema, as
/// `<path>: <rule>` lines; empty when the document conforms.
pub fn violations(doc: &Value) -> Vec<String> {
    let root: Value = match serde_json::from_str(TASK_MODEL) {
        Ok(v) => v,
        Err(e) => return vec![format!("the Task_Model schema is not JSON: {e}")],
    };
    let mut out = Vec::new();
    walk(&root, &root, doc, "", &mut out);
    out
}

fn say(out: &mut Vec<String>, path: &str, rule: String) {
    out.push(format!("{}: {rule}", if path.is_empty() { "/" } else { path }));
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn is_kind(v: &Value, name: &str) -> bool {
    kind(v) == name || (name == "number" && kind(v) == "integer")
}

fn walk(root: &Value, rule: &Value, v: &Value, path: &str, out: &mut Vec<String>) {
    let Some(r) = rule.as_object() else {
        say(out, path, "the schema's rule here is not an object".to_string());
        return;
    };
    for k in r.keys() {
        if !RULES.contains(&k.as_str()) && !WORDS.contains(&k.as_str()) {
            say(out, path, format!("the schema uses the keyword `{k}`, which this checker does not read"));
        }
    }
    if let Some(target) = r.get("$ref") {
        let found = target.as_str().and_then(|t| t.strip_prefix("#/$defs/")).and_then(|name| root.get("$defs").and_then(|d| d.get(name)));
        match found {
            Some(next) => walk(root, next, v, path, out),
            None => say(out, path, format!("the schema's reference {target} names no definition")),
        }
    }
    match r.get("type") {
        Some(Value::String(t)) if !is_kind(v, t) => {
            say(out, path, format!("type: {} where the schema asks for {t}", kind(v)));
            return;
        }
        Some(Value::Array(ts)) if !ts.iter().any(|t| t.as_str().is_some_and(|t| is_kind(v, t))) => {
            say(out, path, format!("type: {} is none of the schema's types", kind(v)));
            return;
        }
        _ => {}
    }
    if let Some(c) = r.get("const") {
        if c != v {
            say(out, path, format!("const: {v} is not {c}"));
        }
    }
    if let Some(list) = r.get("enum").and_then(Value::as_array) {
        if !list.contains(v) {
            say(out, path, format!("enum: {v} is none of {}", Value::Array(list.clone())));
        }
    }
    if let Some(n) = v.as_f64() {
        if let Some(min) = r.get("minimum").and_then(Value::as_f64) {
            if n < min {
                say(out, path, format!("minimum: {v} is below {min}"));
            }
        }
        if let Some(max) = r.get("maximum").and_then(Value::as_f64) {
            if n > max {
                say(out, path, format!("maximum: {v} is above {max}"));
            }
        }
    }
    if let (Some(s), Some(p)) = (v.as_str(), r.get("pattern").and_then(Value::as_str)) {
        // The schema's patterns are a required beginning (`^0x`).
        match p.strip_prefix('^') {
            Some(start) if !start.contains(|c: char| "^$.*+?()[]{}|\\".contains(c)) => {
                if !s.starts_with(start) {
                    say(out, path, format!("pattern: `{s}` does not begin with `{start}`"));
                }
            }
            _ => say(out, path, format!("the schema's pattern `{p}` is not of the form this checker reads (`^` and a literal beginning)")),
        }
    }
    if let Some(items) = v.as_array() {
        if let Some(min) = r.get("minItems").and_then(Value::as_u64) {
            if (items.len() as u64) < min {
                say(out, path, format!("minItems: {} item(s), fewer than {min}", items.len()));
            }
        }
        if let Some(max) = r.get("maxItems").and_then(Value::as_u64) {
            if (items.len() as u64) > max {
                say(out, path, format!("maxItems: {} item(s), more than {max}", items.len()));
            }
        }
        if let Some(each) = r.get("items") {
            for (i, x) in items.iter().enumerate() {
                walk(root, each, x, &format!("{path}/{i}"), out);
            }
        }
    }
    if let Some(members) = v.as_object() {
        for name in r.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !members.contains_key(name) {
                say(out, path, format!("required: the property `{name}` is missing"));
            }
        }
        let props = r.get("properties").and_then(Value::as_object);
        for (name, x) in members {
            match props.and_then(|p| p.get(name)) {
                Some(next) => walk(root, next, x, &format!("{path}/{name}"), out),
                None => match r.get("additionalProperties") {
                    Some(Value::Bool(false)) => say(out, path, format!("additionalProperties: the property `{name}` is not one the schema names")),
                    Some(next @ Value::Object(_)) => walk(root, next, x, &format!("{path}/{name}"), out),
                    _ => {}
                },
            }
        }
    }
    if let Some(cases) = r.get("oneOf").and_then(Value::as_array) {
        let mut matched = 0;
        for c in cases {
            let mut inner = Vec::new();
            walk(root, c, v, path, &mut inner);
            if inner.is_empty() {
                matched += 1;
            }
        }
        if matched != 1 {
            say(out, path, format!("oneOf: the value matches {matched} of the {} forms, not exactly one", cases.len()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "$defs": { "word": { "type": "string", "pattern": "^0x" } },
            "type": "object", "additionalProperties": false, "required": ["a", "list"],
            "properties": {
                "a": { "$ref": "#/$defs/word" },
                "list": { "type": "array", "minItems": 1, "items": { "type": "integer", "minimum": 1, "maximum": 3 } },
                "k": { "enum": ["defer", "discard"] },
                "s": { "oneOf": [{ "type": "null" }, { "type": "integer" }] }
            }
        })
    }

    fn check(v: Value) -> Vec<String> {
        let s = sample();
        let mut out = Vec::new();
        walk(&s, &s, &v, "", &mut out);
        out
    }

    #[test]
    fn a_conforming_value_has_no_violation() {
        assert!(check(json!({"a": "0x1", "list": [1, 3], "k": "discard", "s": null})).is_empty());
    }

    /// Every violation is reported, each with its path.
    #[test]
    fn each_violation_is_reported_with_its_path() {
        let v = check(json!({"a": "12", "list": [0, 2, 9, "x"], "k": "Discard", "s": "t", "extra": 1}));
        for part in ["/a: pattern", "/list/0: minimum", "/list/2: maximum", "/list/3: type", "/k: enum", "/s: oneOf", "/: additionalProperties: the property `extra`"] {
            assert!(v.iter().any(|l| l.starts_with(part)), "{part}: {v:?}");
        }
        assert_eq!(v.len(), 7, "{v:?}");
        let v = check(json!({"list": {}}));
        assert!(v.iter().any(|l| l.contains("required: the property `a`")) && v.iter().any(|l| l.starts_with("/list: type")), "{v:?}");
        assert!(check(json!({"a": "0x", "list": []}))[0].starts_with("/list: minItems"));
    }

    /// A keyword of the schema this walk does not read is reported, not skipped.
    #[test]
    fn an_unread_keyword_is_a_violation() {
        let s = json!({"type": "string", "minLength": 2});
        let mut out = Vec::new();
        walk(&s, &s, &json!("a"), "", &mut out);
        assert!(out[0].contains("`minLength`"), "{out:?}");
    }

    /// The published schema uses only keywords this walk reads: an empty
    /// object is reported for its missing properties and nothing else.
    #[test]
    fn the_published_schema_is_read_whole() {
        let v = violations(&json!({}));
        assert!(!v.is_empty() && v.iter().all(|l| l.starts_with("/: required")), "{v:?}");
    }
}
