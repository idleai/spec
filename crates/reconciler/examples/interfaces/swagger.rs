//! Use operationId within one pinned Swagger 2.0 document. Check that every
//! field formerly stored by tools/expand.py can be recovered from it.
use super::{ident, pop};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use spec::Fields;
use std::collections::BTreeSet;

fn parse(raw: &str) -> Result<Value> {
    let api: Value = serde_json::from_str(&raw.replace("#/definitions/", "#/$defs/"))?;
    ensure!(api["swagger"] == "2.0", "expected Swagger 2.0");
    Ok(api)
}
type Collision = (String, String, String);
fn protocol(api: &Value, path: &str, method: &str, name: &str) -> Result<(Value, Vec<Collision>)> {
    let route = &api["paths"][path];
    let op = &route[method];
    ensure!(op["operationId"] == name, "route mismatch for {name}");
    let mut params = json!({});
    let mut collisions = vec![];
    for raw in route["parameters"]
        .items()
        .iter()
        .chain(op["parameters"].items())
    {
        let p = if let Some(pointer) = raw["$ref"].as_str() {
            api.pointer(
                pointer
                    .strip_prefix('#')
                    .context("expected local reference")?,
            )
            .context("missing parameter")?
        } else {
            raw
        };
        let k = ident(p["name"].as_str().context("unnamed parameter")?);
        if let Some(prev) = params.get(&k)
            && prev["in"] != p["in"]
        {
            // All observed collisions have a shared primitive type. Refuse
            // unrelated types until a distinct schema is supplied for each.
            ensure!(
                prev["type"] == "string"
                    && p["type"] == "string"
                    && !prev.has("schema")
                    && !p.has("schema"),
                "ambiguous types on {name}"
            );
            collisions.push((
                k.clone(),
                format!("{}.{k}", prev["in"].text()),
                format!("{}.{k}", p["in"].text()),
            ));
        }
        // Deliberately emulate the old projection only for equality checks.
        params[k] = p.clone();
    }
    Ok((
        json!({"file":"api/openapi-spec/swagger.json","path":path,"method":method,
        "gvk":op.get("x-kubernetes-group-version-kind").cloned().unwrap_or(json!({})),
        "parameters":params,"responses":op["responses"],"action":op["x-kubernetes-action"],
        "consumes":op.get("consumes").cloned().unwrap_or(json!([])),
        "produces":op.get("produces").cloned().unwrap_or(json!([]))}),
        collisions,
    ))
}

pub fn factor(doc: &mut Value, side: &mut Value, raw: &str) -> Result<(usize, usize, usize)> {
    let api = parse(raw)?;
    let types = &mut doc["model"]["types"];
    for (name, schema) in api["definitions"].obj() {
        ensure!(
            pop(types, name)? == *schema,
            "type {name} differs from Swagger"
        );
    }
    let mut ids = BTreeSet::new();
    let mut qualified = Vec::new();
    for (section, group) in side["interfaces"].as_object_mut().unwrap() {
        group["contract"] = json!("swagger.json");
        for (name, item) in group["operations"].as_object_mut().unwrap() {
            ensure!(ids.insert(name.clone()), "duplicate operation");
            let value = pop(item, "protocol")?;
            let (legacy, conflicts) =
                protocol(&api, value["path"].text(), value["method"].text(), name)?;
            ensure!(legacy == value, "inconsistent native protocol {name}");
            for (k, a, b) in conflicts {
                qualified.push((section.clone(), name.clone(), k, a, b));
            }
            item["protocol"] = json!({"method":value["method"],"path":value["path"]});
        }
    }
    let all: Vec<_> = api["paths"]
        .obj()
        .values()
        .flat_map(|p| p.obj().values())
        .filter_map(|op| op["operationId"].as_str())
        .collect();
    ensure!(
        ids.len() == all.len() && all.iter().all(|&name| ids.contains(name)),
        "route set changed"
    );
    let former = super::yaml(side)?.len();
    let resolved = qualified.len();
    for (section, name, k, a, b) in qualified {
        let inputs = &mut side["interfaces"][section]["operations"][name]["inputs"];
        let t = pop(inputs, &k)?;
        ensure!(
            types[t.text()]["type"] == "string" && !inputs.has(&a) && !inputs.has(&b),
            "ambiguous input {k}"
        );
        inputs[a] = t.clone();
        inputs[b] = t;
    }
    let extra_bytes = super::yaml(side)?.len() - former;
    Ok((api["definitions"].obj().len(), resolved, extra_bytes))
}
pub fn expand(side: &mut Value, raw: &str) -> Result<()> {
    let api = parse(raw)?;
    for group in side["interfaces"].as_object_mut().unwrap().values_mut() {
        ensure!(
            pop(group, "contract")? == "swagger.json",
            "missing contract"
        );
        for (name, item) in group["operations"].as_object_mut().unwrap() {
            let route = &item["protocol"];
            let (legacy, conflicts) =
                protocol(&api, route["path"].text(), route["method"].text(), name)?;
            for (k, a, b) in conflicts {
                let first = pop(&mut item["inputs"], &a)?;
                let second = pop(&mut item["inputs"], &b)?;
                ensure!(
                    first == second && !item["inputs"].has(&k),
                    "unresolved ambiguous input"
                );
                item["inputs"][k] = first;
            }
            item["protocol"] = legacy;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_and_query_are_distinct_even_when_the_legacy_wrapper_drops_one() -> Result<()> {
        let api = json!({
            "swagger":"2.0","definitions":{"Record":{"type":"object"}},
            "parameters":{"path":{"in":"path","required":true,"name":"path","type":"string"}},
            "paths":{"/proxy/{path}":{
                "parameters":[{"$ref":"#/parameters/path"}],
                "get":{"operationId":"proxy","parameters":[{"in":"query","name":"path","type":"string"}],"responses":{"200":{"description":"OK"}}}
            }}
        });
        let legacy = protocol(&api, "/proxy/{path}", "get", "proxy")?.0;
        let mut side = json!({"interfaces":{"core":{"operations":{"proxy":{"inputs":{"path":"Text"},"protocol":legacy}}}}});
        let mut doc =
            json!({"model":{"types":{"Text":{"type":"string"},"Record":{"type":"object"}}}});
        let original = side.clone();
        let (types, n, bytes) = factor(&mut doc, &mut side, &api.to_string())?;
        assert_eq!((types, n), (1, 1));
        assert!(bytes > 0);
        let args = &side["interfaces"]["core"]["operations"]["proxy"]["inputs"];
        assert_eq!(args, &json!({"query.path":"Text","path.path":"Text"}));
        let mut corrupt = side.clone();
        corrupt["interfaces"]["core"]["operations"]["proxy"]["inputs"]["path.path"] =
            json!("Other");
        assert!(expand(&mut corrupt, &api.to_string()).is_err());
        expand(&mut side, &api.to_string())?;
        assert_eq!(side, original);
        Ok(())
    }
}
