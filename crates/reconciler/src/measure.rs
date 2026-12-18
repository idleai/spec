//! Measure checked products on a single repository revision. A shared declaration
//! can contribute to each product, but only once to the repository total.
use crate::{Args, coverage::Coverage, lines, source};
use anyhow::{Result, ensure};
use serde_json::json;
use spec::Entry;
use std::path::Path;

pub fn run(args: &Args, path: &Path, revision: &str) -> Result<()> {
    ensure!(args.project.len() == 1, "Select one --project for coverage");
    let profile = source::PROJECTS
        .iter()
        .find(|p| p.slug == args.project[0])
        .unwrap();
    let base = format!("https://github.com/{}/blob/{revision}/", profile.repo);
    let entry = Entry::load(path)?;
    let mut files = source::checkout(&args.checkouts.join(profile.slug), revision, profile.slug)?;
    lines::restrict(&mut files)?;
    let excluded = lines::exclude_tests(&mut files, profile.slug);
    let total: usize = files.values().map(|file| file.measured()).sum();
    ensure!(total > 0, "No production code lines");
    let mut counts = json!({});
    let mut all = Coverage::default();
    let mut count = |id: &str, product: &spec::Spec| -> Result<()> {
        let links = Coverage::from_spec(&files, &base, product.state())?;
        counts[id] = json!(links.count);
        all.union(&links);
        Ok(())
    };
    match entry {
        Entry::Product(product) => count(profile.slug, &product)?,
        Entry::Workspace(workspace) => {
            for (id, _) in workspace.members() {
                count(id, &workspace.product(id)?)?;
            }
        }
    }
    let report = json!({
        "project":profile.slug, "revision":revision, "product_linked_lines":counts,
        "linked_lines":all.count, "implementation_lines":total,
        "percent":100. * all.count as f64 / total as f64,
        "excluded_test_lines":excluded,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
