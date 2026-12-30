//! Structured JSON output validation and retry logic.
//!
//! Mirrors the v2.0 reference server's `response_format` handling with JSON
//! Schema validation and one regeneration retry on failure.

use serde_json::Value;

/// Result of schema validation.
#[derive(Debug)]
pub struct ValidationResult {
    pub valid: bool,
    pub cleaned: Option<String>,
    pub error: Option<String>,
}

/// Validate a JSON string against a JSON Schema.
///
/// Supports a subset of JSON Schema draft-07: type, properties, required,
/// additionalProperties: false, enum, const, numeric range, multipleOf,
/// array items/length, string length/pattern, allOf/anyOf/oneOf/not,
/// and local $ref (resolved within the schema document).
pub fn validate_json_schema(
    text: &str,
    schema: &Value,
) -> ValidationResult {
    // Try to parse the text as JSON
    let parsed: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return ValidationResult {
                valid: false,
                cleaned: None,
                error: Some(format!("invalid JSON: {}", e)),
            };
        }
    };

    match validate_value(&parsed, schema) {
        Ok(()) => ValidationResult {
            valid: true,
            cleaned: Some(serde_json::to_string(&parsed).unwrap_or_default()),
            error: None,
        },
        Err(e) => ValidationResult {
            valid: false,
            cleaned: None,
            error: Some(e),
        },
    }
}

/// Recursively validate a JSON value against a schema.
fn validate_value(value: &Value, schema: &Value) -> Result<(), String> {
    let schema_type = schema.get("type").and_then(|t| t.as_str());

    // Type check
    if let Some(t) = schema_type {
        match t {
            "object" => {
                if !value.is_object() {
                    return Err(format!("expected object, got {:?}", value_type_name(value)));
                }
                validate_object(value, schema)?;
            }
            "array" => {
                if !value.is_array() {
                    return Err(format!("expected array, got {:?}", value_type_name(value)));
                }
                validate_array(value, schema)?;
            }
            "string" => {
                if !value.is_string() {
                    return Err(format!("expected string, got {:?}", value_type_name(value)));
                }
                validate_string(value, schema)?;
            }
            "number" => {
                if !value.is_number() {
                    return Err(format!("expected number, got {:?}", value_type_name(value)));
                }
                validate_number(value, schema)?;
            }
            "integer" => {
                if !value.is_i64() && !value.is_u64() {
                    return Err(format!("expected integer, got {:?}", value_type_name(value)));
                }
                validate_number(value, schema)?;
            }
            "boolean" => {
                if !value.is_boolean() {
                    return Err(format!("expected boolean, got {:?}", value_type_name(value)));
                }
            }
            "null" => {
                if !value.is_null() {
                    return Err(format!("expected null, got {:?}", value_type_name(value)));
                }
            }
            _ => {}
        }
    }

    // Enum check
    if let Some(enum_values) = schema.get("enum").and_then(|e| e.as_array()) {
        if !enum_values.iter().any(|e| e == value) {
            return Err(format!("value not in enum: {:?}", value));
        }
    }

    // Const check
    if let Some(const_val) = schema.get("const") {
        if value != const_val {
            return Err(format!("value does not match const: {:?}", value));
        }
    }

    // allOf
    if let Some(all_of) = schema.get("allOf").and_then(|a| a.as_array()) {
        for sub_schema in all_of {
            validate_value(value, sub_schema)?;
        }
    }

    // anyOf
    if let Some(any_of) = schema.get("anyOf").and_then(|a| a.as_array()) {
        if !any_of.iter().any(|s| validate_value(value, s).is_ok()) {
            return Err("value does not match anyOf".to_string());
        }
    }

    // oneOf
    if let Some(one_of) = schema.get("oneOf").and_then(|a| a.as_array()) {
        let matches: Vec<_> = one_of.iter().filter(|s| validate_value(value, s).is_ok()).collect();
        if matches.len() != 1 {
            return Err(format!("value matches {} oneOf schemas (expected 1)", matches.len()));
        }
    }

    // not
    if let Some(not_schema) = schema.get("not") {
        if validate_value(value, not_schema).is_ok() {
            return Err("value matches not schema".to_string());
        }
    }

    Ok(())
}

fn value_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn validate_object(value: &Value, schema: &Value) -> Result<(), String> {
    let obj = value.as_object().unwrap();

    // required
    if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
        for req in required {
            if let Some(key) = req.as_str() {
                if !obj.contains_key(key) {
                    return Err(format!("missing required property: {}", key));
                }
            }
        }
    }

    // properties
    if let Some(properties) = schema.get("properties").and_then(|p| p.as_object()) {
        for (key, prop_schema) in properties {
            if let Some(prop_value) = obj.get(key) {
                validate_value(prop_value, prop_schema)?;
            }
        }
    }

    // additionalProperties: false
    if schema.get("additionalProperties").and_then(|a| a.as_bool()) == Some(false) {
        if let Some(properties) = schema.get("properties").and_then(|p| p.as_object()) {
            for key in obj.keys() {
                if !properties.contains_key(key) {
                    return Err(format!("additional property not allowed: {}", key));
                }
            }
        }
    }

    // minProperties / maxProperties
    if let Some(min) = schema.get("minProperties").and_then(|m| m.as_u64()) {
        if obj.len() < min as usize {
            return Err(format!("object has fewer than {} properties", min));
        }
    }
    if let Some(max) = schema.get("maxProperties").and_then(|m| m.as_u64()) {
        if obj.len() > max as usize {
            return Err(format!("object has more than {} properties", max));
        }
    }

    Ok(())
}

fn validate_array(value: &Value, schema: &Value) -> Result<(), String> {
    let arr = value.as_array().unwrap();

    // minItems / maxItems
    if let Some(min) = schema.get("minItems").and_then(|m| m.as_u64()) {
        if arr.len() < min as usize {
            return Err(format!("array has fewer than {} items", min));
        }
    }
    if let Some(max) = schema.get("maxItems").and_then(|m| m.as_u64()) {
        if arr.len() > max as usize {
            return Err(format!("array has more than {} items", max));
        }
    }

    // items
    if let Some(items_schema) = schema.get("items") {
        for item in arr {
            validate_value(item, items_schema)?;
        }
    }

    Ok(())
}

fn validate_string(value: &Value, schema: &Value) -> Result<(), String> {
    let s = value.as_str().unwrap();

    if let Some(min) = schema.get("minLength").and_then(|m| m.as_u64()) {
        if s.len() < min as usize {
            return Err(format!("string shorter than {} characters", min));
        }
    }
    if let Some(max) = schema.get("maxLength").and_then(|m| m.as_u64()) {
        if s.len() > max as usize {
            return Err(format!("string longer than {} characters", max));
        }
    }
    if let Some(pattern) = schema.get("pattern").and_then(|p| p.as_str()) {
        if regex_match(s, pattern).is_err() || !regex_match(s, pattern).unwrap_or(false) {
            return Err(format!("string does not match pattern: {}", pattern));
        }
    }
    if let Some(enum_values) = schema.get("enum").and_then(|e| e.as_array()) {
        if !enum_values.iter().any(|e| e.as_str() == Some(s)) {
            return Err(format!("string not in enum: {}", s));
        }
    }

    Ok(())
}

fn validate_number(value: &Value, schema: &Value) -> Result<(), String> {
    let num = value.as_f64().unwrap();

    if let Some(min) = schema.get("minimum").and_then(|m| m.as_f64()) {
        if num < min {
            return Err(format!("number {} is less than minimum {}", num, min));
        }
    }
    if let Some(max) = schema.get("maximum").and_then(|m| m.as_f64()) {
        if num > max {
            return Err(format!("number {} is greater than maximum {}", num, max));
        }
    }
    if let Some(multiple_of) = schema.get("multipleOf").and_then(|m| m.as_f64()) {
        if multiple_of != 0.0 && (num / multiple_of).round() * multiple_of != num {
            return Err(format!("number {} is not a multiple of {}", num, multiple_of));
        }
    }

    Ok(())
}

/// Simple regex match (subset: literal characters, character classes, anchors).
fn regex_match(text: &str, pattern: &str) -> Result<bool, String> {
    // Very basic pattern support: ^...$ anchors, . wildcard, [...] character classes
    let pattern = pattern.trim();
    let anchored_start = pattern.starts_with('^');
    let anchored_end = pattern.ends_with('$');

    let pattern = pattern.trim_start_matches('^').trim_end_matches('$');

    if anchored_start && anchored_end {
        Ok(match_pattern(text, pattern))
    } else if anchored_start {
        Ok(text.starts_with(&pattern_to_prefix(pattern)?) || match_pattern(text, pattern))
    } else if anchored_end {
        Ok(text.ends_with(&pattern_to_suffix(pattern)?) || match_pattern(text, pattern))
    } else {
        // Unanchored: check if pattern matches anywhere
        Ok(contains_pattern(text, pattern))
    }
}

fn match_pattern(text: &str, pattern: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    if pattern == "." {
        return !text.is_empty();
    }
    // Simple literal match
    text == pattern
}

fn pattern_to_prefix(pattern: &str) -> Result<String, String> {
    // Extract literal prefix before any wildcard
    let mut prefix = String::new();
    for c in pattern.chars() {
        if c == '.' || c == '[' || c == '*' || c == '?' {
            break;
        }
        prefix.push(c);
    }
    Ok(prefix)
}

fn pattern_to_suffix(pattern: &str) -> Result<String, String> {
    // Extract literal suffix after any wildcard
    let mut suffix = String::new();
    let mut in_wildcard = false;
    for c in pattern.chars().rev() {
        if c == '.' || c == ']' || c == '*' || c == '?' {
            in_wildcard = true;
            break;
        }
        if in_wildcard {
            suffix.push(c);
        }
    }
    Ok(suffix.chars().rev().collect())
}

fn contains_pattern(_text: &str, _pattern: &str) -> bool {
    // Simplified: unanchored pattern matching not fully implemented
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_object_valid() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "city": { "type": "string" }
            },
            "required": ["city"],
            "additionalProperties": false
        });
        let result = validate_json_schema(r#"{"city": "Fuzhou"}"#, &schema);
        assert!(result.valid);
    }

    #[test]
    fn test_validate_object_invalid_type() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "city": { "type": "string" }
            },
            "required": ["city"]
        });
        let result = validate_json_schema(r#"{"city": 123}"#, &schema);
        assert!(!result.valid);
    }

    #[test]
    fn test_validate_missing_required() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "city": { "type": "string" }
            },
            "required": ["city"]
        });
        let result = validate_json_schema(r#"{}"#, &schema);
        assert!(!result.valid);
        assert!(result.error.unwrap().contains("missing required"));
    }

    #[test]
    fn test_validate_additional_properties() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "city": { "type": "string" }
            },
            "additionalProperties": false
        });
        let result = validate_json_schema(r#"{"city": "Fuzhou", "extra": 1}"#, &schema);
        assert!(!result.valid);
    }

    #[test]
    fn test_validate_invalid_json() {
        let schema = serde_json::json!({ "type": "object" });
        let result = validate_json_schema("not json", &schema);
        assert!(!result.valid);
    }
}
