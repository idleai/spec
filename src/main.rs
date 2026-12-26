use anyhow::{Context, Result, ensure};
use clap::{Args, Parser};
use spec::{Entry, Fields, Spec};
use std::{
    collections::HashSet,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(version, about, disable_help_subcommand = true)]
enum Command {
    /// Validate an entry or all workspace.yaml and main.yaml files under a directory.
    Check {
        path: PathBuf,
        /// Check only this product in the named workspace.
        #[arg(long)]
        product: Option<String>,
    },
    /// Export the product's typed API surface and call sites as JSON.
    Api(Export),
    /// Export command trees, resolved targets and referenced types as JSON.
    Cli(Export),
    /// Export an OpenAPI 3.1 document as JSON.
    Openapi(Description),
    /// Export a Swagger 2.0 document as JSON.
    Swagger(Description),
}

#[derive(Args)]
struct Export {
    /// Product or workspace file, or its directory.
    path: PathBuf,
    /// Select a workspace member.
    #[arg(long)]
    product: Option<String>,
    /// Write the complete document to this file. Defaults to stdout.
    #[arg(short, long)]
    output: Option<PathBuf>,
}

#[derive(Args)]
struct Description {
    #[command(flatten)]
    export: Export,
    /// API group ID. Required when the product has several groups.
    #[arg(long)]
    api: Option<String>,
}

fn summary(label: &str, spec: &Spec) {
    let view = spec.view();
    let version = spec.version().map(|v| format!(" {v}")).unwrap_or_default();
    println!(
        "{}  {}{version}  {} features, {} flows, {} actions",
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

fn entry_file(path: &Path) -> PathBuf {
    if path.is_file() {
        return path.to_owned();
    }
    let workspace = path.join("workspace.yaml");
    if workspace.is_file() {
        workspace
    } else {
        path.join("main.yaml")
    }
}

fn check_path(path: PathBuf, product: Option<String>) -> Result<()> {
    let mut checked = HashSet::new();
    if path.is_file() {
        return check(&path, product.as_deref(), &mut checked);
    }
    if product.is_some() {
        return check(&entry_file(&path), product.as_deref(), &mut checked);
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

fn export(args: Export, render: impl FnOnce(&Spec) -> Result<serde_json::Value>) -> Result<()> {
    let entry = entry_file(&args.path);
    let spec = match Entry::load(&entry).with_context(|| entry.display().to_string())? {
        Entry::Product(spec) => {
            ensure!(args.product.is_none(), "--product requires a workspace");
            *spec
        }
        Entry::Workspace(workspace) => {
            let mut members = workspace.members();
            let id = match args.product.as_deref() {
                Some(id) => id,
                None => {
                    let (id, _) = members.next().context("Empty workspace")?;
                    ensure!(
                        members.next().is_none(),
                        "Select a workspace member with --product"
                    );
                    id
                }
            };
            workspace.product(id)?
        }
    };
    let mut data = serde_json::to_vec_pretty(&render(&spec)?)?;
    data.push(b'\n');
    match args.output {
        Some(file) => spec::atomic_write(&file, &data)?,
        None => io::stdout().lock().write_all(&data)?,
    }
    Ok(())
}

fn describe(args: Description, render: fn(&Spec, &str) -> Result<serde_json::Value>) -> Result<()> {
    export(args.export, |spec| {
        let mut names = spec.apis().obj().keys();
        let name = match args.api.as_deref() {
            Some(name) => name,
            None => {
                let first = names
                    .next()
                    .context("This product has no API declarations")?;
                ensure!(names.next().is_none(), "Select an API group with --api");
                first
            }
        };
        render(spec, name)
    })
}

fn main() -> Result<()> {
    match Command::parse() {
        Command::Check { path, product } => check_path(path, product),
        Command::Api(args) => export(args, Spec::api_surface),
        Command::Cli(args) => export(args, Spec::cli_surface),
        Command::Openapi(args) => describe(args, Spec::openapi),
        Command::Swagger(args) => describe(args, Spec::swagger),
    }
}
