//! References describe values in a blueprint. They never read runtime data.
use super::Types;
use crate::{Fields, graph, validation_error, validator};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Use the same local definitions for path selection, field assignments and
/// literal validation. Preserve the nominal identity of a named type.
fn named(name: &str) -> Value {
    match name.strip_suffix("[]") {
        Some(item) => json!({"type":"array","items":named(item)}),
        None => json!({"$ref":format!("#/$defs/{name}")}),
    }
}

impl Types {
    fn deref<'a>(&'a self, mut schema: &'a Value) -> Result<&'a Value> {
        let mut seen = HashSet::new();
        while let Some(pointer) = schema["$ref"].as_str() {
            ensure!(seen.insert(pointer), "Cyclic type alias {pointer}");
            schema = self
                .root
                .pointer(
                    pointer
                        .strip_prefix('#')
                        .context("Expected local reference")?,
                )
                .context("Unknown local type")?;
        }
        Ok(schema)
    }

    fn select(&self, name: &str, reference: &Value) -> Result<Value> {
        let mut schema = named(name);
        let path = reference["path"].text();
        for token in path.split('/').skip(1) {
            let field = token.replace("~1", "/").replace("~0", "~");
            let node = self.deref(&schema)?;
            if node["type"] == "array" {
                let index = field.parse::<usize>().context("Expected an array index")?;
                ensure!(
                    index.to_string() == field && node.has("items") && !node.has("prefixItems"),
                    "Expected a homogeneous array and canonical index in {name}{path}"
                );
                schema = node["items"].clone();
            } else {
                let fields = self.properties(vec![node], &field);
                ensure!(!fields.is_empty(), "Unknown field in {name}{path}");
                ensure!(
                    fields.iter().all(|v| *v == fields[0]),
                    "Ambiguous field in {name}{path}"
                );
                schema = fields[0].clone();
            }
        }
        Ok(schema)
    }

    fn input(&self, params: &Value, reference: &Value) -> Result<Value> {
        let key = reference["input"].text();
        params.knows(key, "input")?;
        self.select(params[key].text(), reference)
    }

    // Named endpoints must have the same type. An inline field may also
    // match the named definition, or accept a more specific primitive.
    fn accepts(&self, expected: &Value, actual: &Value) -> Result<bool> {
        if expected.has("$ref") && actual.has("$ref") {
            return Ok(expected["$ref"] == actual["$ref"]);
        }
        let dest = self.deref(expected)?;
        let source = self.deref(actual)?;
        if dest == source || dest == true {
            return Ok(true);
        }
        if dest.obj().len() == 1
            && let Some(kind) = dest["type"].as_str()
        {
            return Ok(kind == source["type"] || (kind == "number" && source["type"] == "integer"));
        }
        Ok(false)
    }

    pub(super) fn calls(&self, flows: &Value, actions: &Value) -> Result<()> {
        let mut validators = HashMap::new();
        let mut literal = |ty: &str, value: &Value| -> Result<()> {
            if !validators.contains_key(ty) {
                let schema = json!({"$defs":self.root["$defs"],"allOf":[named(ty)]});
                validators.insert(ty.to_owned(), validator(&schema)?);
            }
            validators[ty]
                .validate(value)
                .map_err(|e| validation_error(&e))
        };
        for (id, flow) in flows.obj() {
            for ty in flow["inputs"].obj().values() {
                self.check_type(ty.text())?;
            }
            let mut earlier = HashMap::new();
            for step in flow["steps"].items() {
                let label = format!("{id}.{}", step["id"].text());
                let callee = if let Some(name) = step["perform"].as_str() {
                    &actions[name]
                } else if let Some(name) = step["use"].as_str() {
                    &flows[name]
                } else {
                    continue;
                };
                for (arg, binding) in step["inputs"].obj() {
                    let dest = &callee["inputs"];
                    dest.knows(arg, &format!("{label} argument"))?;
                    if let Some(value) = binding.get("value") {
                        let ty = dest[arg].text();
                        literal(ty, value)
                            .with_context(|| format!("{label}.{arg}: invalid argument for {ty}"))?;
                        continue;
                    }
                    let actual = if let Some(source) = binding["step"].as_str() {
                        let previous: &&Value = earlier
                            .get(source)
                            .with_context(|| format!("{label}.{arg}: no earlier call {source}"))?;
                        ensure!(
                            !previous.has("when") || previous["when"] == step["when"],
                            "{label}.{arg}: conditional step {source} needs the same guard"
                        );
                        let ty = graph::call_result(previous, flows, actions)
                            .with_context(|| format!("{label}.{arg}: no result from {source}"))?;
                        self.select(ty, binding)
                    } else {
                        self.input(&flow["inputs"], binding)
                    }
                    .with_context(|| format!("{label}.{arg}"))?;
                    ensure!(
                        self.accepts(&named(dest[arg].text()), &actual)?,
                        "{label}.{arg}: expected {}, got {actual}",
                        dest[arg].text()
                    );
                }
                let expect = &step["expect"];
                if let Some(value) = expect.get("result") {
                    let ty = callee["result"]
                        .as_str()
                        .with_context(|| format!("{label}: call has no exported result"))?;
                    literal(ty, value)
                        .with_context(|| format!("{label}: invalid expected result for {ty}"))?;
                }
                if let Some(error) = expect["error"].as_str() {
                    callee["errors"].knows(error, &format!("{label} error"))?;
                }
                if let Some(check) = expect["check"].as_str() {
                    callee["checks"].knows(check, &format!("{label} check"))?;
                }
                earlier.insert(step["id"].text(), step);
            }
        }
        Ok(())
    }

    pub(super) fn target(
        &self,
        storage: &Value,
        entity: &str,
        target: &Value,
        params: &Value,
    ) -> Result<()> {
        let keys = storage["keys"]
            .get(entity)
            .map(Fields::items)
            .unwrap_or_else(|| std::slice::from_ref(&storage["key"]));
        ensure!(
            !keys.is_empty() && !keys[0].is_null(),
            "No storage key for {entity}"
        );
        if let Some(parts) = target.get("keys") {
            ensure!(
                parts.obj().len() == keys.len(),
                "Incomplete target for {entity}"
            );
        } else {
            ensure!(
                keys.len() == 1,
                "Composite target requires keys for {entity}"
            );
        }
        for key in keys {
            let k = key.text();
            let binding = if let Some(parts) = target.get("keys") {
                parts.knows(k, "target key")?;
                &parts[k]
            } else {
                target
            };
            let actual = self.input(params, binding)?;
            for field in self.fields(entity, k)? {
                ensure!(
                    self.accepts(field, &actual)?,
                    "Invalid target type for {entity}.{k}"
                );
            }
        }
        Ok(())
    }

    pub(super) fn effect(&self, change: &Value, params: &Value) -> Result<()> {
        let name = change["entity"].text();
        let field = change["field"].text();
        let op = ["set", "increment", "decrement", "add", "remove"]
            .into_iter()
            .find(|op| change.has(op))
            .context("Missing change operation")?;
        let actual = self.input(params, &change[op])?;
        for dest in self.fields(name, field)? {
            let schema = self.deref(dest)?;
            let valid = match op {
                "increment" | "decrement" => {
                    let value = self.deref(&actual)?;
                    matches!(
                        (schema["type"].text(), value["type"].text()),
                        ("integer" | "number", "integer") | ("number", "number")
                    )
                }
                "add" | "remove" => {
                    schema["type"] == "array"
                        && schema.has("items")
                        && !schema.has("prefixItems")
                        && self.accepts(&schema["items"], &actual)?
                }
                _ => self.accepts(dest, &actual)?,
            };
            ensure!(valid, "Invalid {op} operand for {name}.{field}");
        }
        Ok(())
    }
}
