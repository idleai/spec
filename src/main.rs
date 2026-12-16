use anyhow::{Context, Result, ensure};
use clap::Parser;
use spec::{Fields, Spec};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(version, about, disable_help_subcommand = true)]
enum Cli {
    /// Validate a YAML entry or all main.yaml files under a directory.
    Check { path: PathBuf },
}

fn check(path: &Path) -> Result<()> {
    let spec = Spec::load(path).with_context(|| path.display().to_string())?;
    let view = spec.view();
    println!(
        "{}  {}  {} features, {} flows, {} actions, {} cases",
        path.display(),
        view["product"]["name"].text(),
        view["features"].obj().len(),
        view["flows"].obj().len(),
        spec.actions().obj().len(),
        view["cases"].items().len()
    );
    Ok(())
}

fn main() -> Result<()> {
    let Cli::Check { path } = Cli::parse();
    if path.is_file() {
        return check(&path);
    }

    let mut found = false;
    for entry in walkdir::WalkDir::new(&path).sort_by_file_name() {
        let entry = entry?;
        if entry.file_name() == "main.yaml" && entry.path().is_file() {
            check(entry.path())?;
            found = true;
        }
    }
    ensure!(found, "No main.yaml found in {}", path.display());
    Ok(())
}
