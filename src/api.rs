//! Resolve local and shared HTTP operations after signatures and flow results are known.
mod export;
mod http;
mod schemas;

use crate::{
    Fields, Spec,
    signature::{error_check, input_type},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

impl Spec {
    /// Named APIs with resolved signatures, owners and direct call sites.
    pub fn apis(&self) -> &Value {
        &self.view["apis"]
    }
}

fn bindings(owner: &Value) -> &[Value] {
    match owner.get("api") {
        None => &[],
        Some(Value::Array(list)) => list,
        Some(one) => std::slice::from_ref(one),
    }
}

// A target written on a shared operation is equivalent to a reference on its owner.
fn link_targets(apis: &Value, flows: &mut Value, actions: &mut Value) -> Result<()> {
    for (group, api) in apis.obj() {
        for (id, operation) in api["operations"].obj() {
            let owner = if let Some(name) = operation["perform"].as_str() {
                actions
                    .get_mut(name)
                    .with_context(|| format!("{group}/{id}: unknown action {name}"))?
            } else if let Some(name) = operation["use"].as_str() {
                flows
                    .get_mut(name)
                    .with_context(|| format!("{group}/{id}: unknown flow {name}"))?
            } else {
                continue;
            };
            let reference = json!({"ref":format!("{group}/{id}")});
            if !bindings(owner).contains(&reference) {
                let mut links = bindings(owner).to_vec();
                links.push(reference);
                owner["api"] = Value::Array(links);
            }
        }
    }
    Ok(())
}

fn signature(owner: &Value) -> Value {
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

fn bind(
    declared: &Value,
    apis: &mut Value,
    owner: &mut Value,
    feature: &str,
    flow: &str,
    action: Option<&str>,
) -> Result<()> {
    if !owner.has("api") {
        return Ok(());
    }
    let name = action.unwrap_or(flow);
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

    let fields = signature(owner);
    let mut links = Vec::new();
    for binding in bindings(owner) {
        let (group, id) = if let Some(reference) = binding["ref"].as_str() {
            let (group, id) = reference
                .split_once('/')
                .context("Expected group/operation")?;
            ensure!(
                declared[group]["operations"].has(id),
                "{name}: unknown API operation {reference}"
            );
            (group, id)
        } else {
            let group = binding["group"].as_str().unwrap_or("default");
            let id = binding["id"].as_str().unwrap_or(name);
            ensure!(
                !apis[group]["operations"].has(id),
                "Duplicate API operation {group}/{id}"
            );
            apis[group]["operations"][id] = json!({"http":binding["http"]});
            (group, id)
        };
        let link = json!({"ref":format!("{group}/{id}")});
        ensure!(
            !links.contains(&link),
            "{name}: duplicate API binding {group}/{id}"
        );
        links.push(link);
        let op = &mut apis[group]["operations"][id];
        if op.has("targets") {
            for key in ["inputs", "result", "errors"] {
                ensure!(
                    op[key] == fields[key],
                    "{group}/{id}: incompatible {key} on {name}"
                );
            }
        } else {
            op.as_object_mut().unwrap().extend(fields.obj().clone());
            op["targets"] = json!([]);
            op["calls"] = json!([]);
        }
        op["targets"].as_array_mut().unwrap().push(site.clone());
    }
    owner["api"] = if links.len() == 1 {
        links.remove(0)
    } else {
        Value::Array(links)
    };
    Ok(())
}

// Only declarations own steps. A feature's "uses" membership adds no calls.
fn calls(apis: &mut Value, flows: &Value, actions: &Value, feature: &str, id: &str) {
    for step in flows[id]["steps"].items() {
        let (verb, name, owner) = if let Some(action) = step["perform"].as_str() {
            ("perform", action, &actions[action])
        } else if let Some(child) = step["use"].as_str() {
            ("use", child, &flows[child])
        } else {
            continue;
        };
        for binding in bindings(owner) {
            let (group, op) = binding["ref"].text().split_once('/').unwrap();
            let call = json!({"feature":feature, "flow":id, "step":step["id"], (verb):name});
            apis[group]["operations"][op]["calls"]
                .as_array_mut()
                .unwrap()
                .push(call);
        }
    }
}

pub(super) fn index(root: &Value, view: &mut Value, actions: &mut Value) -> Result<()> {
    let declared = &root["apis"];
    let mut apis = json!({});
    link_targets(declared, &mut view["flows"], actions)?;
    for (group, api) in declared.obj() {
        apis[group] = json!({"operations":{}});
        for (id, operation) in api["operations"].obj() {
            apis[group]["operations"][id] = json!({"http":operation["http"]});
        }
    }
    for (feature, source) in root["features"].obj() {
        for (id, declaration) in source["flows"].obj() {
            let flow = &mut view["flows"][id];
            bind(declared, &mut apis, flow, feature, id, None)?;
            for action in declaration["actions"].obj().keys() {
                let owner = &mut actions[action];
                bind(declared, &mut apis, owner, feature, id, Some(action))?;
                if let Some(links) = owner.get("api") {
                    flow["actions"][action]["api"] = links.clone();
                }
            }
        }
    }
    for (group, api) in apis.as_object_mut().unwrap() {
        api["title"] = declared[group]
            .get("title")
            .unwrap_or(&root["product"]["name"])
            .clone();
        if let Some(version) = declared[group]
            .get("version")
            .or_else(|| root.get("version"))
        {
            api["version"] = version.clone();
        }
        http::validate(group, &api["operations"])?;
    }
    if !apis.obj().is_empty() {
        for (feature, source) in root["features"].obj() {
            for id in source["flows"].obj().keys() {
                calls(&mut apis, &view["flows"], actions, feature, id);
            }
        }
    }
    view["apis"] = apis;
    Ok(())
}
