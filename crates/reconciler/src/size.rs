//! Read-only footprint of a product's YAML dependency closure.
use anyhow::{Result, ensure};
use flate2::{Compression, write::GzEncoder};
use serde::Serialize;
use serde_json::json;
use spec::{Fields, Spec};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
pub(super) struct Footprint {
    product: String,
    documents: usize,
    platforms: usize,
    flows: usize,
    actions: usize,
    yaml_bytes: usize,
    gzip_bytes: usize,
    gzip_fraction: f64,
    yaml_bytes_per_flow: Option<f64>,
    gzip_bytes_per_flow: Option<f64>,
}

pub(super) fn measure(path: &Path) -> Result<(Spec, Footprint)> {
    let spec = Spec::load(path)?;
    let doc = spec.state();
    let root = spec::read_yaml(path)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let mut paths = BTreeSet::from([path.canonicalize()?]);
    // Keep the footprint scan inside the package even if the entry has changed since compilation.
    for part in std::iter::once(&root["model"]).chain(root["platforms"].obj().values()) {
        if let Some(name) = part["file"].as_str() {
            let part = dir.join(name).canonicalize()?;
            ensure!(
                Path::new(name).is_relative() && part.starts_with(&dir),
                "File outside package: {name}"
            );
            paths.insert(part);
        }
    }
    let mut yaml_bytes = 0;
    let mut gzip_bytes = 0;
    for file in &paths {
        let bytes = fs::read(file)?;
        yaml_bytes += bytes.len();
        let mut compressed = GzEncoder::new(Vec::new(), Compression::new(6));
        compressed.write_all(&bytes)?;
        gzip_bytes += compressed.finish()?.len();
    }
    let flows: usize = doc["features"]
        .obj()
        .values()
        .map(|f| f["flows"].obj().len())
        .sum();
    let per_flow = |n: usize| (flows > 0).then(|| n as f64 / flows as f64);
    let size = Footprint {
        product: doc["product"]["name"].text().to_owned(),
        documents: paths.len(),
        platforms: doc["platforms"].obj().len(),
        actions: spec.actions().obj().len(),
        flows,
        yaml_bytes,
        gzip_bytes,
        gzip_fraction: gzip_bytes as f64 / yaml_bytes as f64,
        yaml_bytes_per_flow: per_flow(yaml_bytes),
        gzip_bytes_per_flow: per_flow(gzip_bytes),
    };
    Ok((spec, size))
}

fn median(mut items: Vec<f64>) -> Option<f64> {
    if items.is_empty() {
        return None;
    }
    items.sort_by(f64::total_cmp);
    Some((items[(items.len() - 1) / 2] + items[items.len() / 2]) / 2.)
}

pub fn run(path: &Path, peers: &[PathBuf], baseline: Option<&Path>) -> Result<()> {
    let (product, size) = measure(path)?;
    let mut seen = BTreeSet::from([path.canonicalize()?]);
    let mut samples = Vec::new();
    for p in peers {
        ensure!(
            seen.insert(p.canonicalize()?),
            "Repeated comparison entry {}",
            p.display()
        );
        samples.push(measure(p)?.1);
    }
    let mut report = json!({"product":size,"peers":samples,
        "median_peer_yaml_bytes_per_flow":median(samples.iter().filter_map(|x|x.yaml_bytes_per_flow).collect()),
        "median_peer_gzip_bytes_per_flow":median(samples.iter().filter_map(|x|x.gzip_bytes_per_flow).collect())});
    if let Some(before) = baseline {
        let (original, reference) = measure(before)?;
        ensure!(
            reference.product == size.product,
            "Different product in --baseline"
        );
        // Preserve declaration order as well as values (including ordered flow steps).
        let identical =
            serde_json::to_vec(original.state())? == serde_json::to_vec(product.state())?;
        report["baseline"] = json!(reference);
        report["same_resolved_spec"] = json!(identical);
        if identical {
            report["yaml_bytes_saved"] =
                json!(reference.yaml_bytes as i64 - size.yaml_bytes as i64);
            report["gzip_bytes_saved"] =
                json!(reference.gzip_bytes as i64 - size.gzip_bytes as i64);
        }
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
