//! Measure checked products on a single repository revision. A shared declaration
//! can contribute to each product, but only once to the repository total.
use crate::{Args, coverage::Coverage, lines, source};
use anyhow::{Result, ensure};
use serde_json::json;
use spec::Entry;
use std::path::Path;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    project: String,
    checkout: String,
    source: String,
    include: String,
    exclude: String,
}

pub fn run(args: &Args, path: &Path, revision: &str, profile: Option<&Path>) -> Result<()> {
    let custom = profile
        .map(|file| -> Result<Profile> { Ok(serde_yaml_ng::from_slice(&std::fs::read(file)?)?) })
        .transpose()?;
    let (slug, checkout, base, filters) = if let Some(profile) = &custom {
        ensure!(
            args.project.is_empty(),
            "Use --profile or --project, not both"
        );
        ensure!(
            !profile.project.trim().is_empty()
                && !source::PROJECTS.iter().any(|p| p.slug == profile.project),
            "Expected a new project name"
        );
        ensure!(
            Path::new(&profile.checkout)
                .file_name()
                .is_some_and(|name| name == profile.checkout.as_str()),
            "Expected a single checkout directory name"
        );
        ensure!(
            profile.source.contains("{revision}") && !profile.include.is_empty(),
            "Expected a revision placeholder and include pattern"
        );
        (
            profile.project.as_str(),
            profile.checkout.as_str(),
            profile.source.replace("{revision}", revision),
            Some((
                regex::Regex::new(&profile.include)?,
                regex::Regex::new(&profile.exclude)?,
            )),
        )
    } else {
        ensure!(
            args.project.len() == 1,
            "Select one --project or --profile for coverage"
        );
        let slug = args.project[0].as_str();
        let profile = source::PROJECTS.iter().find(|p| p.slug == slug).unwrap();
        (
            slug,
            slug,
            format!("https://github.com/{}/blob/{revision}/", profile.repo),
            None,
        )
    };
    let entry = Entry::load(path)?;
    let mut files = source::checkout_filtered(
        &args.checkouts.join(checkout),
        revision,
        slug,
        filters.as_ref(),
    )?;
    lines::restrict(&mut files)?;
    let excluded = lines::exclude_tests(&mut files, slug);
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
        Entry::Product(product) => count(slug, &product)?,
        Entry::Workspace(workspace) => {
            for (id, _) in workspace.members() {
                count(id, &workspace.product(id)?)?;
            }
        }
    }
    let report = json!({
        "project":slug, "revision":revision, "product_linked_lines":counts,
        "linked_lines":all.count, "implementation_lines":total,
        "percent":100. * all.count as f64 / total as f64,
        "excluded_test_lines":excluded,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
