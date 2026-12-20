//! Reconcile against both the authored seed and annotations on the last published YAML.
//! The report stores hashes of seed-owned fields, never another copy of human text.
use crate::model::digest;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use spec::{Fields, protected_paths};
use std::{fs, path::Path};

#[derive(Default)]
pub struct Review {
    original: Option<String>,
    seed: Value,
    locks: Vec<(String, String)>,
    fields: Vec<(String, Value)>,
}

fn fingerprint(node: &Value) -> String {
    digest(&serde_json::to_vec(node).expect("JSON value"))
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn load_entry(entry: &Path, data: &[u8], edited: bool) -> Result<Value> {
    let value = spec::parse_yaml(std::str::from_utf8(data)?)?;
    // Validate hand edits, including misplaced annotations, before replacing the file.
    // Unchanged packages already passed validation at publication and are inline.
    if edited && value.is_object() {
        return Ok(spec::Spec::resolve(value, entry.parent().unwrap())?
            .state()
            .clone());
    }
    Ok(value)
}

impl Review {
    pub fn prepare(entry: &Path, doc: &mut Value, last: &Value, verify: bool) -> Result<Self> {
        let mut review = Self::default();
        for path in protected_paths(doc) {
            review.seed[&path] = json!(fingerprint(doc.pointer(&path).unwrap()));
        }
        let Some(data) = read(entry)? else {
            ensure!(!verify, "Missing published spec");
            return Ok(review);
        };
        let hash = digest(&data);
        let unchanged = last["package_sha256"] == hash;
        ensure!(!verify || unchanged, "package differs from replay");
        review.original = Some(hash);
        // Most runs have no annotations in the output beyond those copied from the seed.
        if unchanged && !last.has("output_review") {
            return Ok(review);
        }
        let before = load_entry(entry, &data, !unchanged)?;
        for path in protected_paths(&before) {
            let value = before.pointer(&path).unwrap();
            // Removing an annotation in its source seed must also remove the generated copy.
            if last["seed_review"].has(&path) && last["seed_review"][&path] == fingerprint(value) {
                continue;
            }
            if doc.pointer(&path) == Some(value) {
                continue;
            }
            if value.is_object() {
                // Restore before scoring, then keep only the digest of the locked subtree.
                if path.starts_with("/features/source.") {
                    retain_source(doc, &before, &path)?;
                }
                restore(doc, &path, value)?;
                review.locks.push((path, fingerprint(value)));
            } else {
                review.fields.push((path, value.clone()));
            }
        }
        review.check_seed(doc)?;
        Ok(review)
    }

    fn check_seed(&self, doc: &Value) -> Result<()> {
        for (path, hash) in self.seed.obj() {
            ensure!(
                doc.pointer(path).is_some_and(|v| fingerprint(v) == *hash),
                "Reconciliation conflicts with protected seed declaration at {path}"
            );
        }
        Ok(())
    }

    pub fn finish(&self, doc: &mut Value, report: &mut Value) -> Result<()> {
        if !self.seed.is_null() {
            report["seed_review"] = self.seed.clone();
        }
        let mut count = self.locks.len();
        // Notes never affect proposal selection or scoring. An explicit unlock
        // can follow its owner but cannot force a removed owner to survive.
        for (path, value) in &self.fields {
            if value == false
                && path
                    .rsplit_once('/')
                    .is_some_and(|(owner, _)| doc.pointer(owner).is_none())
            {
                continue;
            }
            restore(doc, path, value)?;
            count += 1;
        }
        if count > 0 {
            report["output_review"] = json!(count);
        }
        for (path, hash) in &self.locks {
            ensure!(
                doc.pointer(path).is_some_and(|v| fingerprint(v) == *hash),
                "Reconciliation would modify locked declaration at {path}"
            );
        }
        self.check_seed(doc)
    }

    pub fn check_current(&self, entry: &Path) -> Result<()> {
        ensure!(
            read(entry)?.map(|v| digest(&v)) == self.original,
            "{} changed during reconciliation. Rerun to include the edits.",
            entry.display()
        );
        Ok(())
    }
}

// Copy back a named declaration or field. Missing intermediate parents are ambiguous.
// Protect the previous file instead of silently dropping annotations or fabricating parents.
fn restore(doc: &mut Value, path: &str, value: &Value) -> Result<()> {
    if let Some(slot) = doc.pointer_mut(path) {
        *slot = value.clone();
        return Ok(());
    }
    let (parent, name) = path.rsplit_once('/').context("Missing product")?;
    if parent == "/model/action_templates" && !doc["model"].has("action_templates") {
        doc["model"]["action_templates"] = json!({});
    }
    let owner = doc
        .pointer_mut(parent)
        .and_then(Value::as_object_mut)
        .with_context(|| {
            format!("Cannot preserve {path}: missing owner. Resolve the edit in the seed.")
        })?;
    owner.insert(name.into(), value.clone());
    Ok(())
}

// A generated declaration has no parent in the seed. Keep just enough of its
// surrounding feature, role and scalar types to compile the retained flows.
fn retain_source(doc: &mut Value, before: &Value, path: &str) -> Result<()> {
    let mut parts = path.trim_start_matches("/features/").split('/');
    let feature = parts.next().unwrap();
    let original = &before["features"][feature];
    let retained = if parts.next() == Some("flows") {
        let id = parts.next().context("Missing generated flow ID")?;
        let target = &mut doc["features"][feature];
        if target.is_null() {
            *target = json!({"goal":original["goal"], "flows":{}});
        }
        vec![&original["flows"][id]]
    } else {
        original["flows"].obj().values().collect()
    };
    for flow in retained {
        if flow["as"] == "component" && !doc["product"]["roles"].has("component") {
            doc["product"]["roles"]["component"] = before["product"]["roles"]["component"].clone();
        }
        let actions = flow["actions"].obj().values();
        for ty in flow["inputs"]
            .obj()
            .values()
            .chain(actions.flat_map(|a| a["inputs"].obj().values().chain(a.get("result"))))
        {
            let name = ty.get("type").unwrap_or(ty).text().trim_end_matches("[]");
            if name.starts_with("source.") && !doc["model"]["types"].has(name) {
                doc["model"]["types"][name] = before["model"]["types"][name].clone();
            }
        }
    }
    Ok(())
}
