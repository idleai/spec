//! References describe values in a blueprint. They never read runtime data.
use super::Types;
use crate::{Fields, signature::input_type, validation_error, validator};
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

// A single result retains its named type. Named outputs form an inline object schema.
pub(crate) fn schema(ty: &Value) -> Value {
    match ty.as_str() {
        Some(name) => named(name),
        None => ty.clone(),
    }
}

fn callee<'a>(step: &Value, flows: &'a Value, actions: &'a Value) -> Option<&'a Value> {
    if let Some(action) = step["perform"].as_str() {
        actions.get(action)
    } else {
        flows.get(step["use"].as_str()?)
    }
}

fn call_result<'a>(step: &Value, flows: &'a Value, actions: &'a Value) -> Option<&'a Value> {
    if step["expect"].has("error") || step["expect"]["success"] == false {
        return None;
    }
    callee(step, flows, actions)?.get("result")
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

    fn select(&self, ty: &Value, reference: &Value) -> Result<Value> {
        let name = ty.as_str().unwrap_or("result");
        let mut schema = schema(ty);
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
        self.select(input_type(&params[key]), reference)
    }

    pub(super) fn export(&self, id: &str, flows: &Value, actions: &Value) -> Result<Option<Value>> {
        let flow = &flows[id];
        let result = |source: &str, label: &str| -> Result<&Value> {
            let step = flow["steps"]
                .items()
                .iter()
                .find(|s| s["id"] == source)
                .with_context(|| format!("{id}.{label}: unknown step {source}"))?;
            ensure!(!step.has("when"), "{id}.{label}: conditional step {source}");
            call_result(step, flows, actions)
                .with_context(|| format!("{id}.{label}: no result from {source}"))
        };
        if let Some(step) = flow["returns"].as_str() {
            return Ok(Some(result(step, "returns")?.clone()));
        }
        let Some(outputs) = flow.get("outputs") else {
            return Ok(None);
        };
        let mut properties = json!({});
        for (name, selection) in outputs.obj() {
            let label = format!("outputs.{name}");
            properties[name] = if let Some(step) = selection["step"].as_str() {
                self.select(result(step, &label)?, selection)
            } else {
                let input = selection["input"].text();
                ensure!(
                    flow["inputs"][input]["required"] != false,
                    "{id}.{label}: optional input {input} cannot guarantee an output"
                );
                self.input(&flow["inputs"], selection)
            }
            .with_context(|| format!("{id}.{label}"))?;
        }
        Ok(Some(json!({
            "type": "object", "properties": properties,
            "required": outputs.obj().keys().collect::<Vec<_>>(), "additionalProperties": false
        })))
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
        let mut literal = |ty: &Value, value: &Value| -> Result<()> {
            if !validators.contains_key(ty) {
                let doc = json!({"$defs":self.root["$defs"],"allOf":[schema(ty)]});
                validators.insert(ty.clone(), validator(&doc)?);
            }
            validators[ty]
                .validate(value)
                .map_err(|e| validation_error(&e))
        };
        for (id, flow) in flows.obj() {
            let mut earlier = HashMap::new();
            for step in flow["steps"].items() {
                let label = format!("{id}.{}", step["id"].text());
                let Some(callee) = callee(step, flows, actions) else {
                    continue;
                };
                let dest = &callee["inputs"];
                for (arg, input) in dest.obj() {
                    ensure!(
                        input["required"] != true || step["inputs"].has(arg),
                        "{label}: missing required input {arg}"
                    );
                }
                for (arg, binding) in step["inputs"].obj() {
                    dest.knows(arg, &format!("{label} argument"))?;
                    let ty = input_type(&dest[arg]);
                    if let Some(value) = binding.get("value") {
                        literal(ty, value).with_context(|| {
                            format!("{label}.{arg}: invalid argument for {}", ty.text())
                        })?;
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
                        let ty = call_result(previous, flows, actions)
                            .with_context(|| format!("{label}.{arg}: no result from {source}"))?;
                        self.select(ty, binding)
                    } else {
                        let source = binding["input"].text();
                        ensure!(
                            dest[arg]["required"] != true || flow["inputs"][source]["required"] != false
                                || step.has("when"),
                            "{label}.{arg}: optional input {source} needs a guard for a required parameter"
                        );
                        self.input(&flow["inputs"], binding)
                    }
                    .with_context(|| format!("{label}.{arg}"))?;
                    ensure!(
                        self.accepts(&schema(ty), &actual)?,
                        "{label}.{arg}: expected {}, got {actual}",
                        ty.text()
                    );
                }
                let expect = &step["expect"];
                if let Some(value) = expect.get("result") {
                    let ty = callee
                        .get("result")
                        .with_context(|| format!("{label}: call has no exported result"))?;
                    literal(ty, value).with_context(|| {
                        format!(
                            "{label}: invalid expected result for {}",
                            ty.as_str().unwrap_or("named outputs")
                        )
                    })?;
                }
                if let Some(error) = expect["error"].as_str() {
                    callee["errors"].knows(error, &format!("{label} error"))?;
                    if let Some(value) = expect.get("payload") {
                        let ty = callee["errors"][error]
                            .get("type")
                            .with_context(|| format!("{label}: {error} has no payload type"))?;
                        literal(ty, value)
                            .with_context(|| format!("{label}: invalid payload for {error}"))?;
                    }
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
