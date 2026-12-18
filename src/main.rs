use anyhow::{Context, Result, ensure};
use clap::Parser;
use spec::{Entry, Fields, Spec};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(version, about, disable_help_subcommand = true)]
enum Cli {
    /// Validate an entry or all workspace.yaml and main.yaml files under a directory.
    Check {
        path: PathBuf,
        /// Check only this product in the named workspace.
        #[arg(long)]
        product: Option<String>,
    },
}

fn summary(label: &str, spec: &Spec) {
    let view = spec.view();
    println!(
        "{}  {}  {} features, {} flows, {} actions",
        label,
        view["product"]["name"].text(),
        view["features"].obj().len(),
        view["flows"].obj().len(),
        spec.actions().obj().len()
    );
}

fn check(path: &Path, selected: Option<&str>, checked: &mut HashSet<PathBuf>) -> Result<()> {
    match Entry::load(path).with_context(|| path.display().to_string())? {
        Entry::Product(spec) => {
            ensure!(selected.is_none(), "--product requires a workspace");
            summary(&path.display().to_string(), &spec);
        }
        Entry::Workspace(workspace) => {
            let show = |id: &str| -> Result<()> {
                summary(&format!("{}#{id}", path.display()), &workspace.product(id)?);
                Ok(())
            };
            if let Some(id) = selected {
                return show(id);
            }
            for (id, file) in workspace.members() {
                show(id)?;
                checked.insert(file.to_owned());
            }
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let Cli::Check { path, product } = Cli::parse();
    let mut checked = HashSet::new();
    if path.is_file() {
        return check(&path, product.as_deref(), &mut checked);
    }
    if product.is_some() {
        let entry = path.join("workspace.yaml");
        let entry = if entry.is_file() {
            entry
        } else {
            path.join("main.yaml")
        };
        return check(&entry, product.as_deref(), &mut checked);
    }

    // Visit manifests before their sibling or nested product entries, regardless of name.
    let mut found = false;
    for entry in walkdir::WalkDir::new(&path).sort_by_key(|e| {
        (
            e.file_name() != "workspace.yaml",
            e.file_name() != "main.yaml",
            e.file_name().to_owned(),
        )
    }) {
        let entry = entry?;
        if (entry.file_name() == "main.yaml" || entry.file_name() == "workspace.yaml")
            && entry.path().is_file()
            && !checked.contains(&entry.path().canonicalize()?)
        {
            check(entry.path(), None, &mut checked)?;
            found = true;
        }
    }
    ensure!(
        found,
        "No main.yaml or workspace.yaml found in {}",
        path.display()
    );
    Ok(())
}
