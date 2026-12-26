//! Compile an ordered product specification. File resolution is local to the package.
mod action_templates;
mod api;
mod cli;
mod domain;
mod graph;
mod project;
mod review;
mod schemas;
mod signature;
mod surface;
mod workspace;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{LazyLock, OnceLock},
};

pub use graph::Impact;
pub use review::protected_paths;
pub use surface::screen as validate_screen_references;
pub use workspace::{Entry, Workspace};
type Object = Map<String, Value>;

// The product, workspace and module rules in spec.cddl supply the accepted headers.
include!(concat!(env!("OUT_DIR"), "/formats.rs"));

/// The portable document and its derived indexes. All references are checked at construction.
pub struct Spec {
    source: Value,
    state: OnceLock<Value>,
    view: Value,
    actions: Value,
    graph: graph::FlowGraph,
}

impl Spec {
    /// Version assigned by the author of this product specification.
    pub fn version(&self) -> Option<&str> {
        self.source["version"].as_str()
    }

    /// Portable source with all local documents embedded.
    pub fn state(&self) -> &Value {
        self.state.get_or_init(|| {
            let mut state = self.source.clone();
            state["platforms"] = self.view["platforms"].clone();
            state
        })
    }

    /// Indexed features, flows, checks and variants, with inherited checks resolved.
    pub fn view(&self) -> &Value {
        &self.view
    }

    /// Actions with their declaring feature and flow, effective checks and platform scope.
    pub fn actions(&self) -> &Value {
        &self.actions
    }

    /// Load a YAML entry and resolve its package files.
    pub fn load(path: &Path) -> Result<Self> {
        Self::resolve(read_entry(path)?, parent(path))
    }

    /// Resolve a parsed entry relative to a package directory.
    pub fn resolve(root: Value, directory: &Path) -> Result<Self> {
        Self::compile(Self::parts(root, directory)?)
    }

    fn parts(mut root: Value, directory: &Path) -> Result<Value> {
        ensure!(
            !root.has("includes"),
            "Move includes.model.file to model.file or inline includes.model.document directly under model"
        );
        shape(&root)?;
        let mut loaded_parts = false;
        if let Some(file) = root["model"]["file"].as_str() {
            let model = read_part(directory, file)?;
            ensure!(!model.has("file"), "{file} must define the model directly");
            root["model"] = model;
            loaded_parts = true;
        }
        if !root.has("platforms") {
            root["platforms"] = json!({});
        }
        for (id, part) in root["platforms"].as_object_mut().unwrap() {
            if let Some(file) = part["file"].as_str() {
                let doc = read_part(directory, file)?;
                part.as_object_mut().unwrap().shift_remove("file");
                part["document"] = doc;
                loaded_parts = true;
            }
            ensure!(
                part["document"]["platform"] == *id,
                "Expected platform {id}"
            );
        }
        if loaded_parts {
            shape(&root)?;
        }
        Ok(root)
    }

    fn compile(mut root: Value) -> Result<Self> {
        let (mut view, mut actions, graph) = graph::index(&root)?;
        surface::index(&mut view, &root["platforms"], &actions)?;
        // Keep the large screen documents once until someone requests an export.
        // take() leaves the original key in place for ordered serialization.
        view["platforms"] = root["platforms"].take();
        let types = domain::validate(&mut view, &actions, graph.callees_first()?)?;
        cli::index(&root, &mut view, &mut actions, types)?;
        api::index(&root, &mut view, &mut actions)?;
        Ok(Self {
            source: root,
            state: OnceLock::new(),
            view,
            actions,
            graph,
        })
    }
}

fn local_path(directory: &Path, file: &str) -> Result<PathBuf> {
    let location = directory
        .join(file)
        .canonicalize()
        .with_context(|| format!("Cannot resolve {file}"))?;
    ensure!(
        Path::new(file).is_relative() && location.starts_with(directory.canonicalize()?),
        "File outside package: {file}"
    );
    Ok(location)
}

fn read_part(directory: &Path, file: &str) -> Result<Value> {
    read_yaml(&local_path(directory, file)?)
}

fn read_entry(path: &Path) -> Result<Value> {
    ensure!(
        path.extension().is_some_and(|ext| ext == "yaml"),
        "Expected a .yaml entry at {}",
        path.display()
    );
    read_yaml(path)
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn grammar(rule: &str) -> jsonschema::Validator {
    let mut schema: Value =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/spec.schema.json")))
            .expect("JSON Schema generated from spec.cddl");
    if rule != "spec" {
        schema = json!({"$ref":format!("#/$defs/{rule}"), "$defs":schema["$defs"].take()});
    }
    validator(&schema).expect("embedded spec schema")
}

fn check_template_location(doc: &Value) -> Result<()> {
    for path in ["/contracts", "/model/contracts", "/action_templates"] {
        ensure!(
            doc.pointer(path).is_none(),
            "Move {path} to /model/action_templates"
        );
    }
    Ok(())
}

fn shape(doc: &Value) -> Result<()> {
    check_template_location(doc)?;
    static SCHEMA: LazyLock<jsonschema::Validator> = LazyLock::new(|| grammar("spec"));
    SCHEMA.validate(doc).map_err(|err| {
        if err.schema_path().as_str() == "/$defs/action/anyOf"
            && let jsonschema::error::ValidationErrorKind::AnyOf { context } = err.kind()
        {
            let value = err.instance();
            if value["kind"] == "query" && !value["changes"].items().is_empty() {
                return anyhow::anyhow!(
                    "{}: a query cannot change stored state",
                    err.instance_path()
                );
            }
            // Report the offending field from the branch matching the action's kind.
            for branch in context {
                if !branch
                    .iter()
                    .any(|e| e.instance_path().as_str().ends_with("/kind"))
                    && let Some(cause) = branch.first()
                {
                    return validation_error(cause);
                }
            }
        }
        validation_error(&err)
    })
}

fn validator(schema: &Value) -> Result<jsonschema::Validator> {
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(schema)
        .map_err(|err| {
            anyhow::anyhow!(
                "Invalid schema at {}: {}",
                err.instance_path(),
                err.to_string().chars().take(240).collect::<String>()
            )
        })
}

fn validation_error(err: &jsonschema::ValidationError<'_>) -> anyhow::Error {
    // A recursive command tree wraps a bad leaf in one anyOf error per ancestor.
    // Follow the authored branch so the diagnostic still names the offending field.
    if err.instance_path().as_str().starts_with("/cli/")
        && let jsonschema::error::ValidationErrorKind::AnyOf { context } = err.kind()
    {
        let value = err.instance();
        let branch = match err.schema_path().as_str() {
            "/$defs/cli-node/anyOf" => {
                if ["commands", "perform", "use"]
                    .iter()
                    .filter(|key| value.has(key))
                    .count()
                    != 1
                {
                    return anyhow::anyhow!(
                        "{}: expected exactly one of commands, perform or use",
                        err.instance_path()
                    );
                }
                Some(!value.has("commands"))
            }
            "/$defs/cli-option/allOf/0/anyOf" => {
                return anyhow::anyhow!(
                    "{}: specify input or type, with required only on type",
                    err.instance_path()
                );
            }
            "/$defs/cli-error/anyOf" | "/$defs/cli-output/anyOf" | "/$defs/cli-arg/anyOf" => {
                Some(value.is_object())
            }
            _ => None,
        };
        if let Some(second) = branch
            && let Some(cause) = context
                .get(usize::from(second))
                .and_then(|errors| errors.first())
        {
            return validation_error(cause);
        }
    }
    anyhow::anyhow!(
        "{}: {}",
        err.instance_path(),
        err.to_string().chars().take(240).collect::<String>()
    )
}

/// Read JSON fields after checking their shape. Missing collections and strings read as empty.
pub trait Fields {
    fn obj(&self) -> &Object;
    fn items(&self) -> &[Value];
    fn text(&self) -> &str;
    fn has(&self, key: &str) -> bool;
    fn knows(&self, key: &str, label: &str) -> Result<()>;
}
impl Fields for Value {
    fn obj(&self) -> &Object {
        static EMPTY: LazyLock<Object> = LazyLock::new(Object::new);
        self.as_object().unwrap_or(&EMPTY)
    }
    fn items(&self) -> &[Value] {
        self.as_array().map(Vec::as_slice).unwrap_or_default()
    }
    fn text(&self) -> &str {
        self.as_str().unwrap_or_default()
    }
    fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    fn knows(&self, key: &str, label: &str) -> Result<()> {
        ensure!(
            self.has(key) || self.items().iter().any(|s| s == key),
            "{label}: unknown reference {key}"
        );
        Ok(())
    }
}

// Keep the index keys first when serializing a derived record.
fn indexed(mut keys: Value, record: &Value) -> Value {
    keys.as_object_mut().unwrap().extend(record.obj().clone());
    keys
}

fn unique<'a>(items: &'a Value, label: &str) -> Result<HashSet<&'a str>> {
    let mut ids = HashSet::new();
    for item in items.items() {
        let id = item["id"].text();
        ensure!(ids.insert(id), "duplicate {label} ID: {id}");
    }
    Ok(ids)
}

pub fn parse_yaml(text: &str) -> Result<Value> {
    use serde_yaml_ng::Value as Yaml;
    fn check(value: &Yaml) -> Result<()> {
        match value {
            Yaml::Mapping(m) => {
                for (key, item) in m {
                    ensure!(key.is_string(), "non-string YAML key");
                    check(item)?;
                }
            }
            Yaml::Sequence(xs) => {
                for x in xs {
                    check(x)?;
                }
            }
            Yaml::Number(n) => ensure!(
                n.as_f64().is_some_and(f64::is_finite),
                "non-finite YAML number"
            ),
            Yaml::Tagged(_) => bail!("Unsupported YAML tag"),
            _ => {}
        }
        Ok(())
    }
    let doc: Yaml = serde_yaml_ng::from_str(text)?;
    check(&doc)?;
    Ok(serde_json::to_value(doc)?)
}

pub fn read_yaml(path: &Path) -> Result<Value> {
    parse_yaml(&fs::read_to_string(path)?).with_context(|| path.display().to_string())
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(parent(path))?;
    file.write_all(data)?;
    if let Ok(old) = path.symlink_metadata()
        && old.is_file()
    {
        file.as_file().set_permissions(old.permissions())?;
    }
    file.persist(path)?;
    Ok(())
}
