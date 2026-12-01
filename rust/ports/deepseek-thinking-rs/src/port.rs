//! The Rust port of `deepseek_thinking.py`.

#![forbid(unsafe_code)]

use serde_json::{Map, Value, json};

fn is_falsy(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !*b,
        Value::Number(n) => n.as_f64().map(|f| f == 0.0).unwrap_or(false),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    }
}

fn py_str(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

fn get_or_empty(body: &Value, key: &str) -> Value {
    match body.get(key) {
        Some(v) if !is_falsy(v) => v.clone(),
        _ => Value::Object(Map::new()),
    }
}

pub fn is_deepseek_model(model: serde_json::Value) -> Result<bool, String> {
    Ok(match model {
        Value::String(s) => s.trim().to_lowercase().starts_with("deepseek"),
        _ => false,
    })
}

pub fn inject_thinking(body: &mut serde_json::Value) -> Result<serde_json::Value, String> {
    if !body.is_object() {
        return Ok(body.clone());
    }
    let model = body.get("model").cloned().unwrap_or(Value::Null);
    if !is_deepseek_model(model)? {
        return Ok(body.clone());
    }

    let thinking = body.get("thinking").cloned().unwrap_or(Value::Null);
    let reasoning_effort = body.get("reasoning_effort").cloned().unwrap_or(Value::Null);
    let chat_kwargs = get_or_empty(body, "chat_template_kwargs");
    let enable_thinking = if chat_kwargs.is_object() {
        chat_kwargs
            .get("enable_thinking")
            .cloned()
            .unwrap_or(Value::Null)
    } else {
        Value::Null
    };

    let disabled_types = ["disabled", "none", "off"];
    let thinking_disabled = thinking
        .as_object()
        .and_then(|o| o.get("type"))
        .map(|t| disabled_types.contains(&norm(&py_str(t)).as_str()))
        .unwrap_or(false);
    let effort_disabled = match &reasoning_effort {
        Value::String(s) => {
            let e = norm(s);
            e == "disable" || e == "disabled" || e == "none" || e == "off"
        }
        _ => false,
    };
    let kwargs_disabled = matches!(enable_thinking, Value::Bool(false));

    if thinking_disabled || effort_disabled || kwargs_disabled {
        body["thinking"] = json!({"type": "disabled"});
        if let Some(obj) = body.as_object_mut() {
            obj.remove("reasoning_effort");
            if let Some(k) = obj
                .get_mut("chat_template_kwargs")
                .filter(|k| k.is_object())
            {
                k["enable_thinking"] = Value::Bool(false);
            }
        }
        return Ok(body.clone());
    }

    if thinking.is_null() {
        body["thinking"] = json!({"type": "enabled"});
    }
    if body.get("reasoning_effort").map(is_falsy).unwrap_or(true) {
        body["reasoning_effort"] = Value::String("high".into());
    }
    Ok(body.clone())
}

pub fn is_thinking_enabled(body: serde_json::Value) -> Result<bool, String> {
    if !body.is_object() {
        return Ok(false);
    }
    let model = body.get("model").cloned().unwrap_or(Value::Null);
    if !is_deepseek_model(model)? {
        return Ok(false);
    }

    let thinking = body.get("thinking").cloned().unwrap_or(Value::Null);
    let thinking_type = match thinking.as_object().and_then(|o| o.get("type")) {
        Some(v) if !is_falsy(v) => norm(&py_str(v)),
        _ => String::new(),
    };
    if matches!(thinking_type.as_str(), "disabled" | "none" | "off") {
        return Ok(false);
    }

    let effort = match body.get("reasoning_effort") {
        Some(v) if !is_falsy(v) => norm(&py_str(v)),
        _ => String::new(),
    };
    if matches!(effort.as_str(), "disable" | "disabled" | "none" | "off") {
        return Ok(false);
    }

    let chat_kwargs = get_or_empty(&body, "chat_template_kwargs");
    if chat_kwargs.is_object()
        && matches!(chat_kwargs.get("enable_thinking"), Some(Value::Bool(false)))
    {
        return Ok(false);
    }

    Ok(matches!(thinking_type.as_str(), "enabled" | "true") || !effort.is_empty())
}

pub fn backfill_reasoning_content(body: serde_json::Value) -> Result<serde_json::Value, String> {
    if !body.is_object() {
        return Ok(body);
    }
    let messages = match body.get("messages") {
        Some(Value::Array(a)) => a.clone(),
        _ => return Ok(body),
    };

    let has_reasoning = messages.iter().any(|msg| {
        msg.is_object()
            && msg.get("role").and_then(|r| r.as_str()) == Some("assistant")
            && (matches!(msg.get("reasoning"), Some(Value::String(s)) if !s.is_empty())
                || msg.get("reasoning_content").is_some()
                || msg
                    .get("reasoning")
                    .map(|r| matches!(r, Value::String(s) if !s.is_empty()))
                    .unwrap_or(false))
    });

    let thinking_on = is_thinking_enabled(body.clone())?;
    if !thinking_on && !has_reasoning {
        return Ok(body);
    }

    let mut out = body.clone();
    if let Some(Value::Array(items)) = out.get_mut("messages") {
        for msg in items.iter_mut() {
            if !msg.is_object() {
                continue;
            }
            if msg.get("role").and_then(|r| r.as_str()) != Some("assistant") {
                continue;
            }
            let rc = match msg.get("reasoning_content") {
                Some(Value::String(s)) => s.clone(),
                _ => match msg.get("reasoning") {
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                },
            };
            if !msg
                .get("reasoning_content")
                .map(|v| v.is_string())
                .unwrap_or(false)
            {
                msg["reasoning_content"] = Value::String(rc.clone());
            }
            let needs_reasoning =
                !matches!(msg.get("reasoning"), Some(Value::String(s)) if !s.is_empty());
            if needs_reasoning {
                msg["reasoning"] = Value::String(if rc.is_empty() { " ".into() } else { rc });
            }
        }
    }
    Ok(out)
}
