//! Check module ownership before compiling a portable product with plain IDs.
use crate::Fields;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::HashSet;

enum Kind {
    Flow,
    Action,
}

#[derive(Default)]
pub(super) struct Targets<'a> {
    modules: HashSet<&'a str>,
    flows: HashSet<(&'a str, &'a str)>,
    actions: HashSet<(&'a str, &'a str)>,
}

impl<'a> Targets<'a> {
    pub(super) fn include(&mut self, module: &'a str, doc: &'a Value) {
        self.modules.insert(module);
        for feature in doc["features"].obj().values() {
            for (id, flow) in feature["flows"].obj() {
                self.flows.insert((module, id));
                for action in flow["actions"].obj().keys() {
                    self.actions.insert((module, action));
                }
            }
        }
    }

    fn resolve_id(&self, name: &mut String, kind: Kind) -> Result<()> {
        let Some((module, id)) = name.split_once('@') else {
            return Ok(());
        };
        ensure!(
            self.modules.contains(module),
            "{name}: module {module} is not selected by this product"
        );
        let (label, targets) = match kind {
            Kind::Flow => ("flow", &self.flows),
            Kind::Action => ("action", &self.actions),
        };
        ensure!(
            targets.contains(&(module, id)),
            "{name}: module {module} does not declare {label} {id}"
        );
        name.drain(..=module.len());
        Ok(())
    }

    fn call(&self, site: &mut Value) -> Result<()> {
        if let Some(Value::String(name)) = site.get_mut("use") {
            self.resolve_id(name, Kind::Flow)?;
        }
        if let Some(Value::String(name)) = site.get_mut("perform") {
            self.resolve_id(name, Kind::Action)?;
        }
        Ok(())
    }

    fn commands(&self, nodes: &mut Value, prefix: &str) -> Result<()> {
        for (name, node) in nodes.as_object_mut().unwrap() {
            let path = format!("{prefix} {name}");
            self.call(node).with_context(|| path.clone())?;
            if let Some(children) = node.get_mut("commands") {
                self.commands(children, &path)?;
            }
        }
        Ok(())
    }

    // Visit only reference fields. Literal inputs, notes and even step IDs can
    // contain words like "use" or "perform" without referring to a declaration.
    pub(super) fn resolve(&self, root: &mut Value) -> Result<()> {
        for feature in entries(root, "features") {
            let mut seen = HashSet::new();
            for item in items(feature, "uses") {
                if let Value::String(name) = item {
                    self.resolve_id(name, Kind::Flow)?;
                    ensure!(seen.insert(name.as_str()), "Duplicate flow in uses: {name}");
                }
            }
            for flow in entries(feature, "flows") {
                for step in items(flow, "steps") {
                    for body in step.as_object_mut().unwrap().values_mut() {
                        self.call(body)?;
                    }
                }
            }
        }
        for api in entries(root, "apis") {
            for op in entries(api, "operations") {
                self.call(op)?;
            }
        }
        if let Some(programs) = root.get_mut("cli") {
            self.commands(programs, "cli")?;
        }
        for platform in entries(root, "platforms") {
            let doc = &mut platform["document"];
            for trace in entries(doc, "flows") {
                if let Some(Value::Object(map)) = trace.get_mut("implements") {
                    for (mut name, anchors) in std::mem::take(map) {
                        self.resolve_id(&mut name, Kind::Flow)?;
                        ensure!(
                            !map.contains_key(&name),
                            "Duplicate flow in implements: {name}"
                        );
                        map.insert(name, anchors);
                    }
                }
            }
            for screen in entries(doc, "screens") {
                for binding in items(screen, "bindings") {
                    if let Some(Value::String(name)) = binding.get_mut("action") {
                        self.resolve_id(name, Kind::Action)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn entries<'a>(parent: &'a mut Value, field: &str) -> impl Iterator<Item = &'a mut Value> {
    parent
        .get_mut(field)
        .and_then(Value::as_object_mut)
        .into_iter()
        .flat_map(|map| map.values_mut())
}

fn items<'a>(parent: &'a mut Value, field: &str) -> impl Iterator<Item = &'a mut Value> {
    parent
        .get_mut(field)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}
