//! Compile an ordered product specification. File resolution is local to the package.
#[cfg(feature = "capture")]
pub mod capture;
mod domain;
mod graph;
mod markdown;
mod project;
#[cfg(feature = "rules")]
pub mod rules;
mod surface;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::Path,
    sync::{LazyLock, OnceLock},
};

pub use graph::Impact;
type Object = Map<String, Value>;

/// The portable document and its derived indexes. All references are checked at construction.
pub struct Spec {
    source: Value,
    state: OnceLock<Value>,
    view: Value,
    actions: Value,
    graph: graph::FlowGraph,
}

impl Spec {
    /// Portable source with all local documents embedded.
    pub fn state(&self) -> &Value {
        self.state.get_or_init(|| {
            let mut state = self.source.clone();
            state["platforms"] = self.view["platforms"].clone();
            state
        })
    }

    /// Indexed features, flows, checks, variants and related case IDs.
    pub fn view(&self) -> &Value {
        &self.view
    }

    /// Actions with their declaring feature and effective platform scope.
    pub fn actions(&self) -> &Value {
        &self.actions
    }

    /// Read a YAML or typed Markdown entry and check its peer when present.
    pub fn load(path: &Path) -> Result<Self> {
        let root = read_entry(path)?;
        let other = peer(path)?;
        if other.is_file() {
            let mirror = read_entry(&other)?;
            ensure!(
                same_product(&root, &mirror),
                "Entry spellings disagree with {}",
                other.display()
            );
        }
        Self::resolve(root, parent(path))
    }

    /// Resolve a parsed entry relative to a package directory.
    pub fn resolve(mut root: Value, directory: &Path) -> Result<Self> {
        shape(&root)?;
        let mut loaded_parts = false;
        for group in ["platforms", "includes"] {
            if !root.has(group) {
                root[group] = json!({});
            }
            for (id, part) in root[group].as_object_mut().unwrap() {
                if let Some(file) = part["file"].as_str() {
                    let location = directory
                        .join(file)
                        .canonicalize()
                        .with_context(|| format!("Cannot resolve {file}"))?;
                    ensure!(
                        Path::new(file).is_relative()
                            && location.starts_with(directory.canonicalize()?),
                        "File outside package: {file}"
                    );
                    let doc = read_yaml(&location)?;
                    part.as_object_mut().unwrap().shift_remove("file");
                    part["document"] = doc;
                    loaded_parts = true;
                }
                if group == "platforms" {
                    ensure!(
                        part["document"]["platform"] == *id,
                        "Expected platform {id}"
                    );
                }
            }
        }
        if loaded_parts {
            shape(&root)?;
        }
        let (mut view, actions, graph) = graph::index(&root)?;
        surface::index(&mut view, &root["platforms"], &actions)?;
        // Keep the large screen documents once until someone requests an export.
        // take() leaves the original key in place for ordered serialization.
        view["platforms"] = root["platforms"].take();
        domain::validate(&view, &actions)?;
        Ok(Self {
            source: root,
            state: OnceLock::new(),
            view,
            actions,
            graph,
        })
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn shape(doc: &Value) -> Result<()> {
    static SCHEMA: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
        let schema: Value =
            serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/spec.schema.json")))
                .expect("JSON Schema generated from spec.cddl");
        validator(&schema).expect("embedded product schema")
    });
    SCHEMA.validate(doc).map_err(|err| {
        // A failed union would otherwise print the whole action or case step.
        let value = err.instance();
        let path = err.instance_path();
        match err.schema_path().as_str() {
            "/$defs/action/anyOf"
                if value["kind"] == "query" && !value["changes"].items().is_empty() =>
            {
                anyhow::anyhow!("{path}: a query cannot change stored state")
            }
            "/$defs/case-step/anyOf" if value["expect"].has("error") && value.has("save") => {
                anyhow::anyhow!("{path}: cannot save from a failed action")
            }
            _ => validation_error(err),
        }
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

fn validation_error(err: jsonschema::ValidationError<'_>) -> anyhow::Error {
    anyhow::anyhow!(
        "{}: {}",
        err.instance_path(),
        err.to_string().chars().take(240).collect::<String>()
    )
}

// The schema checks required fields before indexing. Absent optional collections are empty.
trait Fields {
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

fn read_entry(path: &Path) -> Result<Value> {
    match path.extension().and_then(|s| s.to_str()) {
        Some("yaml") => read_yaml(path),
        Some("md") => markdown::parse(&fs::read_to_string(path)?),
        _ => bail!("Expected a .yaml or .md entry at {}", path.display()),
    }
}

fn same_product(a: &Value, b: &Value) -> bool {
    let left = a["features"].obj();
    let right = b["features"].obj();
    a == b
        && left.keys().eq(right.keys())
        && left
            .iter()
            .all(|(id, f)| f["flows"].obj().keys().eq(right[id]["flows"].obj().keys()))
}

fn peer(path: &Path) -> Result<std::path::PathBuf> {
    Ok(
        path.with_extension(match path.extension().and_then(|x| x.to_str()) {
            Some("md") => "yaml",
            Some("yaml") => "md",
            _ => bail!("Expected a .yaml or .md entry"),
        }),
    )
}

/// Convert the selected file as authoritative. Reparse before replacing a sibling.
pub fn convert(path: &Path, write: bool) -> Result<String> {
    let root = read_entry(path)?;
    Spec::resolve(root.clone(), parent(path))?;
    let target = peer(path)?;
    let (text, parsed) = if target.extension().unwrap() == "md" {
        let text = markdown::render(&root);
        let other = markdown::parse(&text)?;
        (text, other)
    } else {
        let text = serde_yaml_ng::to_string(&root)?;
        let other = parse_yaml(&text)?;
        (text, other)
    };
    ensure!(
        same_product(&root, &parsed),
        "Conversion changed the meaning of {}",
        path.display()
    );
    if write {
        atomic_write(&target, text.as_bytes())?;
    }
    Ok(text)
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
