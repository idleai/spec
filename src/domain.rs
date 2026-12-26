//! Local JSON Schema types, storage and state changes.
mod links;
use crate::{Fields, validation_error, validator};
use anyhow::{Context, Result, ensure};
pub(super) use links::schema;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, hash_map::Entry};

pub(super) struct Types {
    root: Value,
    validators: HashMap<Value, jsonschema::Validator>,
}

pub(super) const REFERENCES: [&str; 3] = ["$ref", "$dynamicRef", "$recursiveRef"];

pub(super) fn visit_schemas(
    node: &mut Value,
    visit: &mut impl FnMut(&mut Value) -> Result<()>,
) -> Result<()> {
    visit(node)?;
    // Only traverse schema locations. Property names can themselves be
    // "$ref" (Kubernetes JSONSchemaProps), and examples may contain data
    // that resembles a reference.
    for name in [
        "$defs",
        "definitions",
        "properties",
        "patternProperties",
        "dependentSchemas",
        "dependencies",
    ] {
        if let Some(map) = node.get_mut(name).and_then(Value::as_object_mut) {
            for schema in map.values_mut() {
                if name == "dependencies" && schema.is_array() {
                    continue;
                }
                visit_schemas(schema, visit)?;
            }
        }
    }
    for name in ["allOf", "anyOf", "oneOf", "prefixItems"] {
        if let Some(items) = node.get_mut(name).and_then(Value::as_array_mut) {
            for schema in items {
                visit_schemas(schema, visit)?;
            }
        }
    }
    for name in [
        "items",
        "additionalProperties",
        "unevaluatedProperties",
        "propertyNames",
        "contains",
        "unevaluatedItems",
        "not",
        "if",
        "then",
        "else",
        "contentSchema",
    ] {
        // Keep the boolean form of additionalProperties as a flag in both dialects.
        if let Some(schema) = node.get_mut(name)
            && !(name == "additionalProperties" && schema.is_boolean())
        {
            visit_schemas(schema, visit)?;
        }
    }
    Ok(())
}

impl Types {
    fn new(defs: &Value) -> Result<Self> {
        let mut root = json!({"$defs":defs});
        visit_schemas(&mut root, &mut |node| {
            for key in REFERENCES {
                if let Some(reference) = node.get(key) {
                    let s = reference.text();
                    ensure!(s.starts_with("#/"), "Domain reference must be local: {s}");
                    ensure!(
                        s.strip_prefix("#/$defs")
                            .and_then(|path| defs.pointer(path))
                            .is_some(),
                        "Unknown domain reference: {s}"
                    );
                }
            }
            Ok(())
        })?;
        jsonschema::draft202012::meta::validate(&root)
            .map_err(|err| anyhow::anyhow!("Invalid domain schema: {err}"))?;
        Ok(Self {
            root,
            validators: HashMap::new(),
        })
    }

    pub(crate) fn check_type(&self, name: &str) -> Result<()> {
        self.root["$defs"].knows(name.strip_suffix("[]").unwrap_or(name), "domain type")
    }

    pub(crate) fn literal(&mut self, ty: &Value, value: &Value) -> Result<()> {
        if !self.validators.contains_key(ty) {
            let doc = json!({"$defs":self.root["$defs"],"allOf":[schema(ty)]});
            self.validators.insert(ty.clone(), validator(&doc)?);
        }
        self.validators[ty]
            .validate(value)
            .map_err(|e| validation_error(&e))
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

    fn storage(&self, view: &Value, actions: &Value) -> Result<()> {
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
        let mut compiled = HashMap::new();
        for change in view["changes"].items() {
            let name = change["entity"].text();
            resources.knows(name, "transition entity")?;
            let params = &actions[change["action"].text()]["inputs"];
            if let Some(target) = change.get("target") {
                self.target(storage, name, target, params)?;
            }
            if !change.has("from") {
                self.effect(change, params)?;
                continue;
            }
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
                let schema = match compiled.entry((name, field)) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(validator(&json!({
                        "$defs": self.root["$defs"], "allOf": self.fields(name, field)?
                    }))?),
                };
                for value in origins
                    .iter()
                    .filter(|v| !v.is_null())
                    .chain([&change["to"]])
                {
                    schema
                        .validate(value)
                        .map_err(|err| validation_error(&err))
                        .with_context(|| format!("Invalid value for {name}.{field}"))?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn validate<'a>(
    view: &mut Value,
    actions: &Value,
    order: impl Iterator<Item = &'a str>,
) -> Result<Types> {
    let mut types = Types::new(&view["types"])?;
    for owner in actions.obj().values().chain(view["flows"].obj().values()) {
        for ty in crate::signature::types(owner) {
            types.check_type(ty.text())?;
        }
    }
    for slot in view["context"].obj().values() {
        types.check_type(slot["type"].text())?;
    }
    for id in order {
        if let Some(result) = types.export(id, &view["flows"], actions)? {
            view["flows"][id]["result"] = result;
        }
    }
    types.calls(&view["flows"], actions)?;
    types.storage(view, actions)?;
    Ok(types)
}
