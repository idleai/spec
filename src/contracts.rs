//! Resolve shared action contracts once, before calls and domain types are checked.
use crate::{Fields, Object};
use anyhow::{Context, Result, ensure};
use petgraph::{algo::toposort, graph::DiGraph};
use serde_json::{Value, json};
use std::collections::HashMap;

const FIXED: [&str; 4] = ["kind", "result", "service", "allow"];

pub(crate) fn input_type(parameter: &Value) -> &Value {
    parameter.get("type").unwrap_or(parameter)
}

pub(crate) fn error_check(error: &Value) -> &str {
    error.get("check").unwrap_or(error).text()
}

pub(crate) fn signature_types(owner: &Value) -> impl Iterator<Item = &Value> {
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

#[derive(Default, Clone)]
struct Contract {
    fields: Object,
    checks: Vec<Value>,
}

impl Contract {
    fn add_checks(&mut self, ids: impl IntoIterator<Item = Value>) {
        for id in ids {
            if !self.checks.contains(&id) {
                self.checks.push(id);
            }
        }
    }

    // One declaration per value. Overlap is harmless for identical assignments,
    // including the same inputs reached through a diamond of named parts.
    fn merge(&mut self, other: &Object) -> Result<()> {
        for (key, field) in other {
            match key.as_str() {
                "extends" | "with" | "checks" | "lock" | "note" => continue,
                "inputs" | "errors" => {
                    let group = self.fields.entry(key).or_insert_with(|| json!({}));
                    for (name, value) in field.obj() {
                        if let Some(prior) = group.get(name) {
                            ensure!(prior == value, "conflicting {key}.{name}");
                        } else {
                            group[name] = value.clone();
                        }
                    }
                }
                _ => {
                    if let Some(prior) = self.fields.get(key) {
                        ensure!(prior == field, "conflicting {key}");
                    } else {
                        self.fields.insert(key.clone(), field.clone());
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Contracts(HashMap<String, Contract>);

impl Contracts {
    pub(super) fn resolve(root: &Value, view: &Value) -> Result<Self> {
        let definitions = &root["model"]["contracts"];
        let mut graph = DiGraph::<&str, ()>::new();
        let mut nodes = HashMap::new();
        for name in definitions.obj().keys() {
            nodes.insert(name.as_str(), graph.add_node(name));
        }
        for (name, item) in definitions.obj() {
            ensure!(
                item.obj()
                    .keys()
                    .any(|k| !matches!(k.as_str(), "lock" | "note")),
                "empty contract: {name}"
            );
            for target in item.get("extends").into_iter().chain(item["with"].items()) {
                definitions.knows(target.text(), &format!("contract {name}"))?;
                graph.add_edge(nodes[target.text()], nodes[name.as_str()], ());
            }
        }
        let order = toposort(&graph, None)
            .map_err(|cycle| anyhow::anyhow!("contract cycle at {}", graph[cycle.node_id()]))?;
        let mut contracts = Self::default();
        for node in order {
            let name = graph[node];
            let item = &definitions[name];
            let mut built = contracts.combine(item, name)?;
            built.add_checks(item["checks"].obj().keys().cloned().map(Value::String));
            // Unused declarations must also have valid references.
            for role in item["allow"].items() {
                root["product"]["roles"].knows(role.text(), name)?;
            }
            for ty in signature_types(item) {
                view["types"].knows(ty.text().trim_end_matches("[]"), name)?;
            }
            if let Some(service) = item.get("service") {
                view["services"].knows(service.text(), name)?;
            }
            contracts.0.insert(name.to_owned(), built);
        }
        Ok(contracts)
    }

    fn combine(&self, item: &Value, name: &str) -> Result<Contract> {
        let lookup = |id: &str| {
            self.0
                .get(id)
                .with_context(|| format!("{name}: unknown contract {id}"))
        };
        let mut built = match item["extends"].as_str() {
            Some(id) => lookup(id)?.clone(),
            None => Contract::default(),
        };
        for id in item["with"].items() {
            let part = lookup(id.text())?;
            ensure!(
                !FIXED.iter().any(|k| part.fields.contains_key(*k)),
                "{name}: 'with' accepts only inputs, checks and errors from {id}"
            );
            built
                .merge(&part.fields)
                .with_context(|| format!("{name} with {id}"))?;
            built.add_checks(part.checks.iter().cloned());
        }
        built
            .merge(item.obj())
            .with_context(|| format!("contract of {name}"))?;
        Ok(built)
    }

    pub(super) fn apply(
        &self,
        name: &str,
        action: &mut Value,
        checks: &mut Vec<Value>,
    ) -> Result<()> {
        if !action.has("extends") && !action.has("with") {
            return Ok(());
        }
        let built = self.combine(action, name)?;
        for key in ["kind", "result"] {
            ensure!(
                built.fields.contains_key(key),
                "{name}: missing effective {key}"
            );
        }
        ensure!(
            built.fields["kind"] != "query" || action["changes"].items().is_empty(),
            "{name}: a query cannot change stored state"
        );
        for id in built.checks {
            if !checks.contains(&id) {
                checks.push(id);
            }
        }
        let local = action.get("checks").cloned();
        *action = Value::Object(built.fields);
        if let Some(ids) = local {
            action["checks"] = ids;
        }
        Ok(())
    }
}
