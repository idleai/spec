//! Local JSON Schema types, state changes, stored records and acceptance cases.
use crate::{Fields, validation_error, validator};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

struct Types {
    root: Value,
    compiled: HashMap<(String, Option<String>), jsonschema::Validator>,
}

fn local_refs(node: &Value, root: &Value) -> Result<()> {
    for name in ["$ref", "$dynamicRef", "$recursiveRef"] {
        if let Some(reference) = node.get(name) {
            let s = reference.text();
            ensure!(s.starts_with("#/"), "Domain reference must be local: {s}");
            ensure!(
                root.pointer(&s[1..]).is_some(),
                "Unknown domain reference: {s}"
            );
        }
    }
    for item in node.obj().values().chain(node.items()) {
        local_refs(item, root)?;
    }
    Ok(())
}

impl Types {
    fn new(defs: &Value) -> Result<Self> {
        let root = json!({"$defs":defs});
        local_refs(defs, &root)?;
        jsonschema::draft202012::meta::validate(&root)
            .map_err(|err| anyhow::anyhow!("Invalid domain schema: {err}"))?;
        Ok(Self {
            root,
            compiled: HashMap::new(),
        })
    }

    fn item_type<'a>(&self, name: &'a str) -> Result<&'a str> {
        let item = name.strip_suffix("[]").unwrap_or(name);
        self.root["$defs"].knows(item, "domain type")?;
        Ok(item)
    }

    fn properties<'a>(&'a self, mut pending: Vec<&'a Value>, field: &str) -> Vec<&'a Value> {
        let mut seen = HashSet::new();
        let mut found = vec![];
        while let Some(node) = pending.pop() {
            if !seen.insert(std::ptr::from_ref(node)) {
                continue;
            }
            if let Some(reference) = node["$ref"].as_str().and_then(|s| s.strip_prefix('#'))
                && let Some(target) = self.root.pointer(reference)
            {
                pending.push(target);
            }
            pending.extend(node["allOf"].items());
            if let Some(schema) = node["properties"].get(field) {
                found.push(schema);
            }
        }
        found
    }

    fn fields(&self, name: &str, field: &str) -> Result<Vec<&Value>> {
        let found = self.properties(vec![&self.root["$defs"][name]], field);
        ensure!(!found.is_empty(), "Unknown field {name}.{field}");
        Ok(found)
    }

    fn check(&mut self, name: &str, field: Option<&str>, value: &Value) -> Result<()> {
        let key = (name.to_owned(), field.map(str::to_owned));
        if !self.compiled.contains_key(&key) {
            let mut schema = if let Some(f) = field {
                json!({"allOf":self.fields(name,f)?})
            } else {
                let item = self.item_type(name)?;
                let reference = json!({"$ref":format!("#/$defs/{item}")});
                if name == item {
                    reference
                } else {
                    json!({"type":"array","items":reference})
                }
            };
            schema["$defs"] = self.root["$defs"].clone();
            self.compiled.insert(key.clone(), validator(&schema)?);
        }
        self.compiled[&key]
            .validate(value)
            .map_err(validation_error)
            .with_context(|| match field {
                Some(f) => format!("Invalid value for {name}.{f}"),
                None => format!("Invalid value for {name}"),
            })
    }

    fn storage(&mut self, view: &Value) -> Result<()> {
        let storage = &view["storage"];
        let resources = &storage["resources"];
        for name in storage["keys"].obj().keys() {
            resources.knows(name, "storage keys")?;
        }
        for entity in resources.items() {
            let name = entity.text();
            self.root["$defs"].knows(name, "stored resource")?;
            if let Some(keys) = storage["keys"].get(name) {
                for key in keys.items() {
                    self.fields(name, key.text())?;
                }
            } else if let Some(key) = storage.get("key") {
                self.fields(name, key.text())?;
            }
        }
        for link in storage["relationships"].items() {
            let parent = link["parent"].text();
            let child = link["child"].text();
            resources.knows(parent, "parent")?;
            resources.knows(child, "child")?;
            self.fields(parent, link["key"].text())?;
            let mut schemas = vec![&self.root["$defs"][child]];
            for part in link["field"].text().split('.') {
                schemas = self.properties(schemas, part);
                ensure!(
                    !schemas.is_empty(),
                    "Unknown relationship field {child}.{}",
                    link["field"]
                );
            }
        }
        for change in view["changes"].items() {
            let name = change["entity"].text();
            resources.knows(name, "transition entity")?;
            if let Some(field) = change["field"].as_str() {
                let from = &change["from"];
                let origins = from
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(std::slice::from_ref(from));
                ensure!(
                    !origins.is_empty(),
                    "Missing transition origin for {name}.{field}"
                );
                for value in origins.iter().filter(|v| !v.is_null()) {
                    self.check(name, Some(field), value)?;
                }
                self.check(name, Some(field), &change["to"])?;
            }
        }
        for fixture in view["fixtures"].obj().values() {
            let principals = &fixture["principals"];
            for id in fixture["unauthenticated"].items() {
                principals.knows(id.text(), "fixture identity")?;
            }
            for record in fixture["records"].items() {
                principals.knows(record["owner"].text(), "fixture owner")?;
                let resource = record["type"].text();
                resources.knows(resource, "fixture resource")?;
                self.check(resource, None, &record["value"])?;
            }
        }
        Ok(())
    }

    fn case(&mut self, case: &Value, view: &Value, actions: &Value) -> Result<()> {
        let key = case["id"].text();
        for covered in case["covers"].items() {
            let c = covered.text();
            view["checks"].knows(c, key)?;
            let bound = view["checks"][c]["actions"].items();
            ensure!(
                bound.is_empty()
                    || case["steps"]
                        .items()
                        .iter()
                        .any(|s| bound.contains(&s["perform"])),
                "{key}: no action exercises {c}"
            );
        }
        let given = case["given"].text();
        view["fixtures"].knows(given, "case fixture")?;
        // None represents a declared field whose runtime value is not asserted.
        let mut saved: HashMap<&str, Option<&Value>> = HashMap::new();
        for step in case["steps"].items() {
            let name = step["perform"].text();
            actions.knows(name, key)?;
            let action = &actions[name];
            view["fixtures"][given]["principals"].knows(step["as"].text(), key)?;
            if let Some(platform) = step.get("platform") {
                action
                    .get("platforms")
                    .unwrap_or(&view["platforms"])
                    .knows(platform.text(), "action platform")?;
            }
            let expect = &step["expect"];
            let inputs = step["with"].obj();
            let types = &action["inputs"];
            if let Some(error) = expect.get("error") {
                action["errors"].knows(error.text(), "action failure")?;
            } else {
                ensure!(
                    inputs.len() == types.obj().len(),
                    "{key}: missing inputs for {name}"
                );
            }
            for (field, val) in inputs {
                types.knows(field, "action input")?;
                let kind = types[field].text();
                if val.obj().len() == 1 && val.has("saved") {
                    let alias = val["saved"]
                        .as_str()
                        .context("Expected a saved field name")?;
                    if let Some(value) = saved
                        .get(alias)
                        .with_context(|| format!("{key}: unknown reference {alias}"))?
                    {
                        self.check(kind, None, value)?;
                    }
                } else if !expect.has("error") {
                    self.check(kind, None, val)?;
                }
            }
            let result = action["result"].text();
            if let Some(v) = expect.get("value") {
                self.check(result, None, v)?;
            }
            for (field, v) in expect["fields"].obj() {
                self.check(result, Some(field), v)?;
            }
            for (alias, field) in step["save"].obj() {
                self.fields(result, field.text())?;
                let fields = expect.get("value").unwrap_or(&expect["fields"]);
                ensure!(
                    !expect.has("value") || fields.has(field.text()),
                    "{key}: saved field {field} is absent in the expected value"
                );
                saved.insert(alias, fields.get(field.text()));
            }
        }
        Ok(())
    }
}

pub(super) fn validate(view: &Value, actions: &Value) -> Result<()> {
    let mut types = Types::new(&view["types"])?;
    for action in actions.obj().values() {
        types.item_type(action["result"].text())?;
        for input in action["inputs"].obj().values() {
            types.item_type(input.text())?;
        }
    }
    for slot in view["context"].obj().values() {
        types.item_type(slot["type"].text())?;
    }
    types.storage(view)?;
    for case in view["cases"].items() {
        types
            .case(case, view, actions)
            .with_context(|| format!("Case {}", case["id"]))?;
    }
    Ok(())
}
