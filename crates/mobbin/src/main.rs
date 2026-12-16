use clap::Parser;
use spec_mobbin::{Batch, Capture};
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about)]
enum Cli {
    /// Construct one Mobbin release with local visual inference.
    Capture(Capture),
    /// Construct a cohort of pinned releases.
    Batch(Batch),
}

fn main() -> ExitCode {
    let result = match Cli::parse() {
        Cli::Capture(args) => args.run(),
        Cli::Batch(args) => args.run(),
    };
    result.map(ExitCode::from).unwrap_or_else(|err| {
        eprintln!("spec-mobbin: {err:#}");
        ExitCode::FAILURE
    })
}
