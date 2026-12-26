//! Resolve command paths after template expansion and flow result inference.
mod validate;

use crate::{
    Fields, Object, Spec,
    domain::Types,
    schemas::{Format, Schemas},
    signature,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

impl Spec {
    /// Executables and their command trees, including inherited options and targets.
    pub fn cli(&self) -> &Value {
        static EMPTY: LazyLock<Value> = LazyLock::new(|| json!({}));
        self.view.get("cli").unwrap_or(&EMPTY)
    }

    /// A standalone description with only the reachable domain types.
    pub fn cli_surface(&self) -> Result<Value> {
        fn collect(nodes: &Value, types: &mut Schemas<'_>) -> Result<()> {
            for node in nodes.obj().values() {
                if let Some(children) = node.get("commands") {
                    collect(children, types)?;
                } else {
                    types.signature(node)?;
                    for option in node["options"].obj().values().filter(|o| !o.has("input")) {
                        types.typed(&option["type"])?;
                    }
                }
            }
            Ok(())
        }
        let mut types = Schemas::new(&self.view["types"], Format::Surface);
        collect(self.cli(), &mut types)?;
        types.surface(self, "cli", self.cli())
    }
}

pub(super) fn index(
    root: &Value,
    view: &mut Value,
    actions: &mut Value,
    mut types: Types,
) -> Result<()> {
    let Some(programs) = root.get("cli") else {
        return Ok(());
    };
    let mut programs = programs.clone();
    let mut features = HashMap::new();
    for (name, feature) in root["features"].obj() {
        for id in feature["flows"].obj().keys() {
            features.insert(id.as_str(), name.as_str());
        }
    }
    let mut compiler = Compiler {
        features,
        flows: &mut view["flows"],
        actions,
        types: &mut types,
    };
    compiler.nodes(&mut programs, &[], &Object::new())?;
    view["cli"] = programs;
    Ok(())
}

struct Compiler<'a> {
    features: HashMap<&'a str, &'a str>,
    flows: &'a mut Value,
    actions: &'a mut Value,
    types: &'a mut Types,
}

fn spellings(entries: &Object, kind: &str) -> Result<()> {
    let mut used = HashSet::new();
    for (name, entry) in entries {
        for spelling in
            std::iter::once(name.as_str()).chain(entry["aliases"].items().iter().map(Fields::text))
        {
            ensure!(
                used.insert(spelling),
                "Duplicate {kind} spelling {spelling}"
            );
        }
    }
    Ok(())
}

fn reverse(owner: &mut Value, path: &[String]) {
    owner
        .as_object_mut()
        .unwrap()
        .entry("cli")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .unwrap()
        .push(json!(path));
}

impl Compiler<'_> {
    fn nodes(&mut self, nodes: &mut Value, parent: &[String], inherited: &Object) -> Result<()> {
        spellings(nodes.obj(), "command").with_context(|| format!("cli {}", parent.join(" ")))?;
        for (name, node) in nodes.as_object_mut().unwrap() {
            let mut path = parent.to_vec();
            path.push(name.clone());
            let mut options = inherited.clone();
            for (key, value) in node["options"].obj() {
                ensure!(
                    !options.contains_key(key),
                    "cli {}: duplicate inherited option {key}",
                    path.join(" ")
                );
                options.insert(key.clone(), value.clone());
            }
            if let Some(children) = node.get_mut("commands") {
                self.nodes(children, &path, &options)?;
                // Every child has resolved each shared input. Propagate the common type
                // back to the group without imposing a common default or required flag.
                for (key, option) in options.iter_mut().filter(|(_, o)| o.has("input")) {
                    let mut types = children
                        .obj()
                        .values()
                        .map(|child| &child["options"][key]["type"]);
                    let first = types.next().unwrap();
                    ensure!(
                        types.all(|ty| ty == first),
                        "cli {}: incompatible input types for {key}",
                        path.join(" ")
                    );
                    option["type"] = first.clone();
                }
            } else {
                self.bind(node, &path, &mut options)
                    .with_context(|| format!("cli {}", path.join(" ")))?;
            }
            if !options.is_empty() {
                node["options"] = Value::Object(options);
            }
        }
        Ok(())
    }

    fn bind(&mut self, node: &mut Value, path: &[String], options: &mut Object) -> Result<()> {
        let (owner, site) = if let Some(name) = node["perform"].as_str() {
            let action = self
                .actions
                .get_mut(name)
                .with_context(|| format!("unknown action {name}"))?;
            let flow = action["flow"].text();
            let mut site = signature::site(action, action["feature"].text(), flow, Some(name));
            site["kind"] = action["kind"].clone();
            reverse(&mut self.flows[flow]["actions"][name], path);
            (action, site)
        } else {
            let id = node["use"].text();
            let flow = self
                .flows
                .get_mut(id)
                .with_context(|| format!("unknown flow {id}"))?;
            let site = signature::site(flow, self.features[id], id, None);
            (flow, site)
        };
        reverse(owner, path);
        let mut fields = signature::exposed(owner);
        validate::command(self.types, node, options, &fields).with_context(|| {
            format!(
                "target {}",
                site.get("action").unwrap_or(&site["flow"]).text()
            )
        })?;
        node["path"] = json!(path);
        node["target"] = site;
        node.as_object_mut()
            .unwrap()
            .append(fields.as_object_mut().unwrap());
        Ok(())
    }
}
