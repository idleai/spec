use crate::Fields;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

// Parameter names do not distinguish routes in OpenAPI. Keep the original
// spelling as well so methods on the same path agree on their placeholders.
fn template(mut path: &str) -> Result<(String, HashSet<&str>)> {
    let mut route = String::new();
    let mut parameters = HashSet::new();
    while let Some((prefix, rest)) = path.split_once('{') {
        let (name, tail) = rest.split_once('}').context("Unclosed path parameter")?;
        ensure!(
            !prefix.contains('}') && !name.is_empty() && !name.contains(['{', '/']),
            "Invalid path template"
        );
        parameters.insert(name);
        route.push_str(prefix);
        route.push_str("{}");
        path = tail;
    }
    ensure!(!path.contains('}'), "Unexpected closing brace in path");
    route.push_str(path);
    Ok((route, parameters))
}

fn request(http: &Value, inputs: &Value, mut placeholders: HashSet<&str>) -> Result<()> {
    let mut names = HashSet::new();
    let body = http["body"].as_str();
    if let Some(key) = body {
        inputs.knows(key, "request body")?;
        ensure!(!http["parameters"].has(key), "Input {key} mapped twice");
    }
    for (key, param) in http["parameters"].obj() {
        inputs.knows(key, "HTTP parameter")?;
        let location = param["in"].text();
        let name = param["name"].as_str().unwrap_or(key);
        if matches!(location, "header" | "cookie") {
            ensure!(
                name.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)),
                "Invalid {location} name {name}"
            );
        }
        let identity = match location {
            "header" => {
                let header = name.to_ascii_lowercase();
                ensure!(
                    !matches!(header.as_str(), "accept" | "content-type" | "authorization"),
                    "{name} is a reserved OpenAPI header"
                );
                header
            }
            "path" => {
                ensure!(placeholders.remove(name), "Unknown path parameter {name}");
                ensure!(
                    inputs[key]["required"] == true,
                    "Optional path parameter {name}"
                );
                name.to_owned()
            }
            "body" => {
                ensure!(
                    body.is_none(),
                    "Cannot combine a whole body and body fields"
                );
                name.to_owned()
            }
            _ => name.to_owned(),
        };
        ensure!(
            names.insert((location, identity)),
            "Duplicate {location} parameter {name}"
        );
    }
    if let Some(unbound) = placeholders.iter().min() {
        anyhow::bail!("Unbound path parameter {unbound}");
    }
    for key in inputs.obj().keys() {
        ensure!(
            http["parameters"].has(key) || body == Some(key),
            "Unmapped input {key}"
        );
    }
    Ok(())
}

fn responses(op: &Value) -> Result<()> {
    let http = &op["http"];
    let mut success = false;
    let mut mapped = HashSet::new();
    for (status, response) in http["responses"].obj() {
        let failure = status.starts_with(['4', '5']) || status == "default";
        let has_body = if let Some(code) = response["error"].as_str() {
            ensure!(
                failure,
                "Expected a failure status for {code}, got {status}"
            );
            op["errors"].knows(code, "response error")?;
            mapped.insert(code);
            !op["errors"][code].is_null()
        } else {
            ensure!(!failure, "Expected an error for status {status}");
            success |= status.starts_with('2');
            let has_result = response["result"] == true;
            ensure!(
                !has_result || op.has("result"),
                "Response {status} needs an exported result"
            );
            has_result
        };
        ensure!(
            !has_body
                || (http["method"] != "HEAD"
                    && !status.starts_with('1')
                    && !matches!(status.as_str(), "204" | "205" | "304")),
            "Response {status} cannot have a body"
        );
    }
    ensure!(success, "Missing 2xx success response");
    for code in op["errors"].obj().keys() {
        ensure!(mapped.contains(code.as_str()), "Unmapped error {code}");
    }
    Ok(())
}

pub(super) fn validate(group: &str, operations: &Value) -> Result<()> {
    ensure!(!operations.obj().is_empty(), "Empty API {group}");
    let mut paths = HashMap::new();
    let mut routes = HashMap::new();
    for (id, op) in operations.obj() {
        let http = &op["http"];
        let path = http["path"].text();
        let method = http["method"].text();
        let label = || format!("API {group}/{id} ({method} {path})");
        ensure!(op.has("targets"), "API {group}/{id} has no action or flow");
        let (route, placeholders) = template(path).with_context(label)?;
        if let Some(old) = paths.insert(route, path) {
            ensure!(old == path, "{}: conflicting path template {old}", label());
        }
        if let Some(old) = routes.insert((method, path), id) {
            anyhow::bail!("{}: duplicate route with {old}", label());
        }
        request(http, &op["inputs"], placeholders).with_context(label)?;
        responses(op).with_context(label)?;
    }
    Ok(())
}
