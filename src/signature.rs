//! Read the signature fields shared by flows, actions and action templates.
use crate::Fields;
use serde_json::Value;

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
