//! Arguments checked against the part of JSON Schema the 3D tools use, naming the bad field by
//! its path: `type`, `enum`, `minimum`, `maximum`, `minItems`, `maxItems`, `items`,
//! `properties`, `required` and `additionalProperties: false`. A `null` counts as not given.

use serde_json::Value;

/// How deep a value is followed; schemas are written here and are much shallower.
const MAX_DEPTH: usize = 16;

/// Check the arguments of a tool; `Err` says which field is wrong and what it must be.
pub fn check(args: &Value, schema: &Value) -> Result<(), String> {
    at(args, schema, "", 0)
}

fn is(v: &Value, kind: &str) -> bool {
    match kind {
        "string" => v.is_string(),
        // JSON Schema integers include numbers such as 2.0.
        "integer" => v.as_f64().is_some_and(|f| f.fract() == 0.0),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => true,
    }
}

fn name(path: &str) -> String {
    if path.is_empty() { "the arguments".into() } else { format!("`{path}`") }
}

fn join(path: &str, key: &str) -> String {
    let key: String = key.chars().take(60).collect();
    if path.is_empty() { key } else { format!("{path}.{key}") }
}

fn at(v: &Value, schema: &Value, path: &str, depth: usize) -> Result<(), String> {
    if depth >= MAX_DEPTH {
        return Ok(());
    }
    let kinds: Vec<&str> = match &schema["type"] {
        Value::String(t) => vec![t.as_str()],
        Value::Array(t) => t.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !kinds.is_empty() && !kinds.iter().any(|k| is(v, k)) {
        return Err(format!("{} must be {}", name(path), kinds.join(" or ")));
    }
    if let Some(list) = schema["enum"].as_array()
        && !list.contains(v)
    {
        let list: Vec<String> = list.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string)).collect();
        return Err(format!("{} must be one of: {}", name(path), list.join(", ")));
    }
    if let Some(x) = v.as_f64() {
        if let Some(m) = schema["minimum"].as_f64()
            && x < m
        {
            return Err(format!("{} must be at least {}", name(path), schema["minimum"]));
        }
        if let Some(m) = schema["maximum"].as_f64()
            && x > m
        {
            return Err(format!("{} must be at most {}", name(path), schema["maximum"]));
        }
    }
    if let Some(a) = v.as_array() {
        if let Some(m) = schema["minItems"].as_u64()
            && (a.len() as u64) < m
        {
            return Err(format!("{} needs at least {m} entries", name(path)));
        }
        if let Some(m) = schema["maxItems"].as_u64()
            && (a.len() as u64) > m
        {
            return Err(format!("{} takes at most {m} entries", name(path)));
        }
        if !schema["items"].is_null() {
            for (i, x) in a.iter().enumerate() {
                at(x, &schema["items"], &format!("{path}[{i}]"), depth + 1)?;
            }
        }
    }
    if let Some(o) = v.as_object() {
        for key in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if o.get(key).is_none_or(Value::is_null) {
                return Err(format!("{} is required", name(&join(path, key))));
            }
        }
        let properties = schema["properties"].as_object();
        let closed = schema["additionalProperties"] == Value::Bool(false);
        for (key, x) in o.iter().filter(|(_, x)| !x.is_null()) {
            match properties.and_then(|p| p.get(key)) {
                Some(s) => at(x, s, &join(path, key), depth + 1)?,
                None if closed => {
                    let known: Vec<&str> = properties.into_iter().flatten().map(|(k, _)| k.as_str()).collect();
                    return Err(format!("{} is not a known field; use {}", name(&join(path, key)), known.join(", ")));
                }
                None => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::check;

    #[test]
    fn the_bad_field_is_named_by_its_path() {
        let s = json!({"type": "object", "additionalProperties": false, "required": ["camera"], "properties": {
            "camera": {"type": "object", "properties": {"from": {"type": "array", "items": {"type": "number"}, "minItems": 2}}},
            "width": {"type": "integer", "minimum": 16, "maximum": 2048},
            "view": {"type": "string", "enum": ["top", "exterior"]}
        }});
        let e = |v| check(&v, &s).unwrap_err();
        assert_eq!(e(json!({})), "`camera` is required");
        assert!(e(json!({"camera": {"from": [1, "a"]}})).starts_with("`camera.from[1]` must be number"));
        assert!(e(json!({"camera": {}, "width": 4})).starts_with("`width` must be at least 16"));
        assert!(e(json!({"camera": {}, "width": 1e9})).starts_with("`width` must be at most 2048"));
        assert!(e(json!({"camera": {}, "view": "side"})).contains("one of: top, exterior"));
        assert!(e(json!({"camera": {}, "widht": 1})).starts_with("`widht` is not a known field"));
        assert!(e(json!([])).contains("must be object"));
        assert_eq!(check(&json!({"camera": {}, "width": null}), &s), Ok(()));
    }
}
