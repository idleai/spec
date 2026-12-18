//! Compare a shorter YAML spelling with the canonical product export.
use anyhow::{Result, ensure};
use spec::Spec;
use std::{env, fs, path::PathBuf};

fn main() -> Result<()> {
    let [baseline, candidate]: [PathBuf; 2] = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected canonical YAML and candidate YAML"))?;
    let spec = Spec::load(&candidate)?;
    let expanded = serde_yaml_ng::to_string(spec.state())?;
    ensure!(
        expanded.as_bytes() == fs::read(&baseline)?,
        "canonical YAML changed for {}",
        candidate.display()
    );
    println!(
        "{} matches all {} bytes",
        candidate.display(),
        expanded.len()
    );
    Ok(())
}
