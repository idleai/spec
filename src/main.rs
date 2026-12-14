use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use spec::Spec;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Construct one Mobbin release with local visual inference.
    #[cfg(feature = "capture")]
    Capture(spec::capture::Capture),
    /// Construct a cohort of pinned releases.
    #[cfg(feature = "capture")]
    Batch(spec::capture::Batch),
    /// Validate products and any existing entry peers.
    Check {
        #[arg(default_value = "examples")]
        paths: Vec<PathBuf>,
        /// Require both Markdown and YAML.
        #[arg(long)]
        pairs: bool,
    },
    /// Print the Swift-style grammar generated from schema/spec.cddl.
    Grammar {
        /// Refresh the Swift-style grammar and JSON Schema in schema/.
        #[arg(long, conflicts_with = "check")]
        write: bool,
        /// Fail if either generated file differs from this build.
        #[arg(long)]
        check: bool,
    },
    /// Print the other spelling, or safely update it with --write.
    Convert {
        entry: PathBuf,
        #[arg(long)]
        write: bool,
    },
    /// Generate a portable state, starter interfaces, and acceptance harness.
    Project {
        entry: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Show a flow's callers, feature memberships, linked cases and mapped platforms.
    Impact { entry: PathBuf, flow: String },
    /// Derive missing traces, cases and screen bindings. Prints one JSON object per product.
    #[cfg(feature = "rules")]
    Review {
        #[arg(required = true)]
        entries: Vec<PathBuf>,
    },
}

fn load(path: &Path) -> Result<Spec> {
    Spec::load(path).with_context(|| path.display().to_string())
}

fn grammar(write: bool, check: bool) -> Result<()> {
    const SWIFT: &str = include_str!(concat!(env!("OUT_DIR"), "/spec.grammar"));
    const SCHEMA: &str = include_str!(concat!(env!("OUT_DIR"), "/spec.schema.json"));
    if !write && !check {
        print!("{SWIFT}");
        return Ok(());
    }
    let source =
        std::fs::read_to_string("schema/spec.cddl").context("Run from the spec repo root")?;
    ensure!(
        source == include_str!("../schema/spec.cddl"),
        "schema/spec.cddl changed since this binary was built. Rebuild with Cargo."
    );
    for (path, generated) in [
        ("schema/spec.grammar", SWIFT),
        ("schema/spec.schema.json", SCHEMA),
    ] {
        if std::fs::read_to_string(path).as_deref().ok() != Some(generated) {
            ensure!(
                write,
                "{path} is stale. Run cargo run --locked -- grammar --write"
            );
            spec::atomic_write(Path::new(path), generated.as_bytes())?;
        }
    }
    Ok(())
}

fn summary(path: &Path, spec: &Spec) {
    let view = spec.view();
    println!(
        "{}  {}  {} features, {} flows, {} actions, {} cases",
        path.display(),
        view["product"]["name"].as_str().unwrap(),
        view["features"].as_object().unwrap().len(),
        view["flows"].as_object().unwrap().len(),
        spec.actions().as_object().unwrap().len(),
        view["cases"].as_array().unwrap().len()
    );
}

fn check(paths: Vec<PathBuf>, pairs: bool) -> Result<()> {
    let mut entries = BTreeSet::new();
    for path in paths {
        if path.is_file() {
            ensure!(
                matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("md" | "yaml")
                ),
                "Expected a .yaml or .md entry"
            );
            entries.insert(path.canonicalize()?.with_extension("yaml"));
            continue;
        }
        let mut found = false;
        for item in walkdir::WalkDir::new(&path) {
            let item = item?;
            if matches!(item.file_name().to_str(), Some("main.yaml" | "main.md"))
                && item.path().is_file()
            {
                entries.insert(item.path().canonicalize()?.with_extension("yaml"));
                found = true;
            }
        }
        ensure!(found, "No main.yaml or main.md found in {}", path.display());
    }
    for base in entries {
        let yaml = base.with_extension("yaml");
        let md = base.with_extension("md");
        if pairs {
            for peer in [&yaml, &md] {
                ensure!(peer.is_file(), "Missing partner {}", peer.display());
            }
        }
        let path = if yaml.is_file() { yaml } else { md };
        summary(&path, &load(&path)?);
    }
    Ok(())
}

fn run() -> Result<ExitCode> {
    match Cli::parse().command {
        #[cfg(feature = "capture")]
        Command::Capture(args) => return Ok(ExitCode::from(args.run()?)),
        #[cfg(feature = "capture")]
        Command::Batch(args) => return Ok(ExitCode::from(args.run()?)),
        #[cfg(feature = "rules")]
        Command::Review { entries } => {
            for path in entries {
                println!("{}", spec::rules::review(&load(&path)?)?);
            }
        }
        Command::Check { paths, pairs } => check(paths, pairs)?,
        Command::Grammar { write, check } => grammar(write, check)?,
        Command::Convert { entry, write } => {
            let text = spec::convert(&entry, write).with_context(|| entry.display().to_string())?;
            if !write {
                print!("{text}");
            }
        }
        Command::Project { entry, out } => {
            let product = load(&entry)?;
            product.project(&out)?;
            summary(&entry, &product);
        }
        Command::Impact { entry, flow } => println!(
            "{}",
            serde_json::to_string_pretty(&load(&entry)?.impact(&flow)?)?
        ),
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    run().unwrap_or_else(|err| {
        eprintln!("spec: {err:#}");
        ExitCode::FAILURE
    })
}
