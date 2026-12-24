//! Fixed-name modular serialization for an explicitly selected simple web seed.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub const NAMES: [&str; 3] = ["main.yaml", "model.yaml", "web.yaml"];

pub fn validate(seed: Option<&Path>, out: &Path, verify: bool) -> Result<()> {
    let source = seed.context("--split-web requires --seed")?;
    let entry = if source.is_dir() {
        source.join("main.yaml")
    } else {
        source.into()
    };
    ensure!(
        entry.file_name().is_some_and(|name| name == "main.yaml"),
        "Split seed must use main.yaml"
    );
    let directory = entry
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for path in [
        &entry,
        &directory.join("model.yaml"),
        &directory.join("web.yaml"),
    ] {
        ensure!(
            fs::symlink_metadata(path)?.file_type().is_file(),
            "Split seed files must be regular files, not symlinks"
        );
    }
    for ancestor in entry.ancestors() {
        if let Ok(metadata) = fs::symlink_metadata(ancestor) {
            ensure!(
                !metadata.file_type().is_symlink(),
                "Split seed cannot follow symlinks"
            );
        }
    }
    let raw = spec::read_yaml(&entry)?;
    ensure!(
        raw["format"] == "idle-spec/0.1.1/product",
        "Split output requires a product seed"
    );
    ensure!(
        raw["model"].as_object().is_some_and(|m| m.len() == 1)
            && raw["model"]["file"] == "model.yaml",
        "Split seed requires model: {{file: model.yaml}}"
    );
    ensure!(
        raw["platforms"].as_object().is_some_and(|p| p.len() == 1)
            && raw["platforms"]["web"]["file"] == "web.yaml"
            && raw["platforms"]["web"].get("document").is_none(),
        "Split seed requires only file-backed web.yaml"
    );
    ensure!(
        spec::read_yaml(&directory.join("model.yaml"))?
            .get("file")
            .is_none(),
        "Nested model files are unsupported"
    );
    ensure!(
        spec::read_yaml(&directory.join("web.yaml"))?
            .get("file")
            .is_none(),
        "Nested web files are unsupported"
    );
    let absolute = if out.is_absolute() {
        out.into()
    } else {
        std::env::current_dir()?.join(out)
    };
    ensure!(
        !absolute
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Split output cannot contain parent traversal"
    );
    for path in absolute.ancestors() {
        if let Ok(metadata) = fs::symlink_metadata(path) {
            ensure!(
                !metadata.file_type().is_symlink(),
                "Split output cannot follow symlinks"
            );
        }
    }
    let existing = absolute
        .ancestors()
        .find(|p| p.exists())
        .context("Missing output ancestor")?;
    let destination = existing
        .canonicalize()?
        .join(absolute.strip_prefix(existing)?);
    ensure!(
        !destination.starts_with(directory.canonicalize()?),
        "Split output must be outside the seed directory"
    );
    if verify {
        reject_symlinks(out)?;
    }
    if !verify {
        ensure!(!out.try_exists()?, "Choose a fresh split output directory");
    }
    Ok(())
}

fn reject_symlinks(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        !metadata.file_type().is_symlink(),
        "Split artifacts cannot be symlinks"
    );
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            reject_symlinks(&entry?.path())?;
        }
    }
    Ok(())
}

pub fn files(document: &Value) -> Result<Vec<(&'static str, Vec<u8>)>> {
    let mut main = document.clone();
    let model = main["model"].clone();
    let web = main["platforms"]["web"]["document"].clone();
    ensure!(
        model.is_object() && web.is_object(),
        "Missing resolved model or web document"
    );
    main["model"] = json!({"file":"model.yaml"});
    let platform = main["platforms"]["web"]
        .as_object_mut()
        .context("Missing web platform")?;
    platform.remove("document");
    platform.insert("file".into(), json!("web.yaml"));
    [main, model, web]
        .iter()
        .zip(NAMES)
        .map(|(value, name)| Ok((name, serde_yaml_ng::to_string(value)?.into_bytes())))
        .collect()
}

pub fn hashes(files: &[(&str, Vec<u8>)]) -> (String, Value) {
    let mut bytes = vec![];
    let mut hashes = serde_json::Map::new();
    for (name, data) in files {
        bytes.extend_from_slice(&(name.len() as u64).to_be_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(&(data.len() as u64).to_be_bytes());
        bytes.extend_from_slice(data);
        hashes.insert((*name).into(), json!(crate::model::digest(data)));
    }
    (crate::model::digest(&bytes), hashes.into())
}
