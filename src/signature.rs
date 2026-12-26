//! Read the signature fields shared by flows, actions and action templates.
use crate::Fields;
use serde_json::{Value, json};

pub(super) fn input_type(parameter: &Value) -> &Value {
    parameter.get("type").unwrap_or(parameter)
}

pub(super) fn error_check(error: &Value) -> &str {
    error.get("check").unwrap_or(error).text()
}

pub(super) fn types(owner: &Value) -> impl Iterator<Item = &Value> {
    owner["inputs"]
        .obj()
        .values()
        .map(input_type)
        .chain(owner.get("result"))
        .chain(
            owner["errors"]
                .obj()
                .values()
                .filter_map(|error| error.get("type")),
        )
}

// HTTP and CLI bindings both need a complete call, even when a story step can be partial.
pub(super) fn exposed(owner: &Value) -> Value {
    let mut signature = json!({"inputs":{}, "errors":{}});
    for (key, input) in owner["inputs"].obj() {
        signature["inputs"][key] = json!({
            "type":input_type(input), "required":input["required"] != false
        });
    }
    if let Some(result) = owner.get("result") {
        signature["result"] = result.clone();
    }
    // Two actions can agree on the response type and use different product checks.
    for (code, error) in owner["errors"].obj() {
        signature["errors"][code] = error["type"].clone();
    }
    signature
}

pub(super) fn site(owner: &Value, feature: &str, flow: &str, action: Option<&str>) -> Value {
    let mut site = json!({"feature":feature,"flow":flow});
    if let Some(action) = action {
        site["action"] = json!(action);
    }
    for key in ["as", "allow", "service"] {
        if let Some(value) = owner.get(key) {
            site[key] = value.clone();
        }
    }
    if let Some(checks) = owner.get("checks") {
        site["checks"] = if checks.is_array() {
            checks.clone()
        } else {
            json!(checks.obj().keys().collect::<Vec<_>>())
        };
    }
    for (code, error) in owner["errors"].obj() {
        site["errors"][code] = json!(error_check(error));
    }
    site
}
