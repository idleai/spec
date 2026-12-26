//! Workspace membership is explicit. Only selected declarations enter a product's indexes.
mod references;

use crate::{
    Fields, MODULE_FORMATS, Object, PRODUCT_FORMAT, PRODUCT_FORMATS, Spec, WORKSPACE_FORMAT,
    WORKSPACE_FORMATS, check_template_location, grammar, local_path, parent, read_entry,
    validation_error,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// The two kinds of package entry accepted by `spec check`.
pub enum Entry {
    Product(Box<Spec>),
    Workspace(Workspace),
}

impl Entry {
    pub fn load(path: &Path) -> Result<Self> {
        let root = read_entry(path)?;
        match root["format"].text() {
            f if WORKSPACE_FORMATS.contains(&f) => {
                Ok(Self::Workspace(Workspace::resolve(root, parent(path))?))
            }
            f if PRODUCT_FORMATS.contains(&f) => {
                Ok(Self::Product(Box::new(Spec::resolve(root, parent(path))?)))
            }
            f if MODULE_FORMATS.contains(&f) => {
                bail!("Check this module through its {WORKSPACE_FORMAT} manifest")
            }
            _ => bail!("/format: expected {PRODUCT_FORMAT} or {WORKSPACE_FORMAT}"),
        }
    }
}

struct Member {
    id: String,
    path: PathBuf,
    modules: Vec<String>,
}

/// A manifest with locally resolved members and reusable, syntax-checked modules.
/// Compile one member at a time so a large workspace need not fit in memory.
pub struct Workspace {
    version: Option<String>,
    members: Vec<Member>,
    modules: Object,
}

impl Workspace {
    /// Version of the manifest, independent of each member's version.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The module's own description, if the module exists and declares a purpose.
    pub fn module_purpose(&self, id: &str) -> Option<&str> {
        self.modules.get(id)?.get("purpose")?.as_str()
    }

    pub fn load(path: &Path) -> Result<Self> {
        Self::resolve(read_entry(path)?, parent(path))
    }

    /// Resolve paths relative to the workspace. A product's own files remain local to it.
    pub fn resolve(manifest: Value, directory: &Path) -> Result<Self> {
        static WORKSPACE: LazyLock<jsonschema::Validator> = LazyLock::new(|| grammar("workspace"));
        static MODULE: LazyLock<jsonschema::Validator> = LazyLock::new(|| grammar("module"));
        WORKSPACE
            .validate(&manifest)
            .map_err(|e| validation_error(&e))?;
        let mut modules = Object::new();
        for (id, part) in manifest["modules"].obj() {
            let file = part["file"].text();
            let module = read_entry(&local_path(directory, file)?)?;
            check_template_location(&module)
                .and_then(|()| MODULE.validate(&module).map_err(|e| validation_error(&e)))
                .with_context(|| format!("module {id} in {file}"))?;
            ensure!(
                module.has("features")
                    || module.has("apis")
                    || module.has("cli")
                    || module.has("model"),
                "Empty module {id} in {file}: expected features, apis, cli or model"
            );
            modules.insert(id.clone(), module);
        }
        let mut members = Vec::new();
        for (id, product) in manifest["products"].obj() {
            let mut selected = Vec::new();
            for name in product["modules"].items() {
                ensure!(
                    modules.contains_key(name.text()),
                    "Product {id}: unknown module {name}"
                );
                selected.push(name.text().to_owned());
            }
            let path = local_path(directory, product["file"].text())
                .with_context(|| format!("product {id}"))?;
            members.push(Member {
                id: id.clone(),
                path,
                modules: selected,
            });
        }
        let version = manifest["version"].as_str().map(str::to_owned);
        Ok(Self {
            version,
            members,
            modules,
        })
    }

    /// Product IDs and entry paths in declaration order.
    pub fn members(&self) -> impl Iterator<Item = (&str, &Path)> {
        self.members
            .iter()
            .map(|m| (m.id.as_str(), m.path.as_path()))
    }

    /// Compile an independent, portable product with all of its selected modules.
    pub fn product(&self, id: &str) -> Result<Spec> {
        let member = self
            .members
            .iter()
            .find(|m| m.id == id)
            .with_context(|| format!("Unknown workspace product {id}"))?;
        let build = || {
            let mut root = Spec::parts(read_entry(&member.path)?, parent(&member.path))?;
            let mut targets = references::Targets::default();
            for name in &member.modules {
                merge(&mut root, &self.modules[name]).with_context(|| format!("module {name}"))?;
                targets.include(name, &self.modules[name]);
            }
            targets.resolve(&mut root)?;
            Spec::compile(root)
        };
        build().with_context(|| format!("product {id} in {}", member.path.display()))
    }
}

// Copy whole named declarations. Never merge the contents of types or silently
// replace a local rule. Flow, action and check collisions go through the normal index.
fn declarations(target: &mut Value, source: &Value, group: &str) -> Result<()> {
    for (id, value) in source[group].obj() {
        ensure!(!target[group].has(id), "Duplicate {group}.{id}");
        target[group][id] = value.clone();
    }
    Ok(())
}

fn merge(root: &mut Value, module: &Value) -> Result<()> {
    for group in ["features", "apis", "cli"] {
        declarations(root, module, group)?;
    }
    let Some(model) = module.get("model") else {
        return Ok(());
    };
    let target = root
        .as_object_mut()
        .unwrap()
        .entry("model")
        .or_insert_with(|| json!({}));
    for group in [
        "types",
        "action_templates",
        "services",
        "context",
        "sources",
        "notes",
    ] {
        declarations(target, model, group)?;
    }
    if let Some(storage) = model.get("storage") {
        let dest = target
            .as_object_mut()
            .unwrap()
            .entry("storage")
            .or_insert_with(|| json!({"resources":[]}));
        for key in ["key", "partition"] {
            if let Some(value) = storage.get(key) {
                ensure!(
                    dest.get(key).is_none_or(|old| old == value),
                    "Conflicting storage.{key}"
                );
                dest[key] = value.clone();
            }
        }
        declarations(dest, storage, "keys")?;
        for group in ["resources", "relationships"] {
            if let Some(values) = storage.get(group) {
                let items = dest
                    .as_object_mut()
                    .unwrap()
                    .entry(group)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap();
                for value in values.items() {
                    ensure!(
                        !items.contains(value),
                        "Duplicate storage.{group} entry {value}"
                    );
                    items.push(value.clone());
                }
            }
        }
    }
    Ok(())
}
