//! Explicit post-reconciliation step. The product, proposed cases and source
//! index remain readable. The optional facts file removes the need for Git.
mod explain;
mod layout;
use super::{Args, coverage::Coverage, model::digest, search, source};
use anyhow::{Context, Result, ensure};
use layout::{Casebook, Detail, Index};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use source::Profile;
use spec::Spec;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(clap::Subcommand)]
pub enum Operation {
    /// Split reconciled packages into reviewed behavior, proposed cases and evidence.
    Compress {
        /// Omit the portable observation archive and rely on the pinned checkout.
        #[arg(long)]
        source_only: bool,
    },
    /// Recreate and validate the exact reconciled YAML without model calls.
    Expand {
        #[arg(long, default_value = "build/expanded-reconciled")]
        to: PathBuf,
        /// Recompute the static observations from pinned Git objects.
        #[arg(long)]
        from_source: bool,
    },
    /// Explain one operation or find the operations citing a file and line.
    Explain {
        #[arg(long, conflicts_with = "at", required_unless_present = "at")]
        symbol: Option<String>,
        /// A repository-relative path and 1-based line, e.g. src/t_stream.c:4411.
        #[arg(long)]
        at: Option<String>,
        /// Also show each low-level source observation.
        #[arg(long)]
        details: bool,
    },
}
const CORE: &str = "main.yaml";
const CASES: &str = "cases.yaml";
const INDEX: &str = "index.json";
const FACTS: &str = "observations.json";
const MANIFEST: &str = "manifest.json";
const FORMAT: &str = "spec-reconciler/compact-v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    project: String,
    revision: String,
    expanded_sha256: String,
    sha256: BTreeMap<String, String>,
    #[serde(default)]
    implementation_details: bool,
    #[serde(default)]
    code_lines: bool,
    #[serde(default)]
    filter_tests: bool,
    // Only needed when reviewed and generated records were interleaved.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    core_positions: layout::Positions,
    counts: Value,
}

fn read(dir: &Path, m: &Manifest, name: &str) -> Result<Vec<u8>> {
    let data = fs::read(dir.join(name)).with_context(|| format!("reading {name}"))?;
    ensure!(
        m.sha256.get(name) == Some(&digest(&data)),
        "{name} digest mismatch"
    );
    Ok(data)
}
fn base(p: Profile, rev: &str) -> String {
    format!("https://github.com/{}/blob/{rev}/", p.repo)
}
fn encode_yaml<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    Ok(serde_yaml_ng::to_string(v)?.into_bytes())
}

struct Package {
    manifest: Manifest,
    core: Value,
    book: Casebook,
    index: Index,
    details: Vec<Detail>,
}
impl Package {
    fn open(dir: &Path, p: Profile, checkout: Option<&Path>) -> Result<Self> {
        let m: Manifest = serde_json::from_slice(&fs::read(dir.join(MANIFEST))?)?;
        ensure!(
            m.format == FORMAT && m.project == p.slug,
            "wrong package version or product"
        );
        let core: Value = serde_yaml_ng::from_slice(&read(dir, &m, CORE)?)?;
        let book: Casebook = serde_yaml_ng::from_slice(&read(dir, &m, CASES)?)?;
        let index: Index = serde_json::from_slice(&read(dir, &m, INDEX)?)?;
        ensure!(
            book.source == base(p, &m.revision) && core["model"]["notes"]["revision"] == m.revision,
            "wrong source revision"
        );
        let details = if let Some(folder) = checkout {
            let mut files = source::checkout(folder, &m.revision, p.slug)?;
            if m.code_lines {
                crate::lines::restrict(&mut files)?;
                if m.filter_tests {
                    crate::lines::exclude_tests(&mut files, p.slug);
                }
            }
            let regenerated = layout::derive(
                &index,
                &crate::detail::inventory(&files, m.implementation_details)?,
            )?;
            ensure!(
                m.sha256.get(FACTS) == Some(&digest(&serde_json::to_vec(&regenerated)?)),
                "reproduced observations differ"
            );
            regenerated
        } else {
            serde_json::from_slice(&read(dir, &m, FACTS)?)?
        };
        Ok(Self {
            manifest: m,
            core,
            book,
            index,
            details,
        })
    }
    fn expand(self) -> Result<Vec<u8>> {
        let mut doc = layout::reconstruct(self.core, &self.book, &self.index, &self.details)?;
        layout::restore_order(&mut doc, self.manifest.core_positions)?;
        let yaml = encode_yaml(&doc)?;
        ensure!(
            digest(&yaml) == self.manifest.expanded_sha256,
            "expansion differs from original YAML"
        );
        Spec::resolve(doc, Path::new("."))?;
        Ok(yaml)
    }
}

fn separate(dir: &Path, other: &Path) -> Result<()> {
    if other.exists() {
        ensure!(
            dir.canonicalize()? != other.canonicalize()?,
            "choose a separate destination directory"
        );
    }
    Ok(())
}

fn compress(args: &Args, p: Profile, dir: &Path, source_only: bool) -> Result<()> {
    let original = args.out.join(p.slug);
    let data = fs::read(original.join(CORE))?;
    let r: Value = serde_json::from_slice(&fs::read(original.join("report.json"))?)?;
    let sha = digest(&data);
    ensure!(
        r["package_sha256"] == sha && r["project"] == p.slug,
        "reconciled package digest mismatch"
    );
    let rev = r["revision"].as_str().context("no revision")?.to_owned();
    let mut files = source::checkout(&args.checkouts.join(p.slug), &rev, p.slug)?;
    let filter_tests = r.get("excluded_test_lines").is_some();
    if r["scope"] == "code" {
        crate::lines::restrict(&mut files)?;
        if filter_tests {
            let excluded = crate::lines::exclude_tests(&mut files, p.slug);
            ensure!(
                r["excluded_test_lines"] == excluded,
                "test exclusions changed"
            );
        }
    }
    let implementation_details = r["implementation_details"] == true;
    let inventory = crate::detail::inventory(&files, implementation_details)?;
    let mut doc: Value = serde_yaml_ng::from_slice(&data)?;
    let origin = base(p, &rev);
    let coverage = Coverage::from_spec(&files, &origin, &doc)?;
    ensure!(r["linked_lines"] == coverage.count, "coverage mismatch");
    let (book, index, core_positions) = layout::factor(&mut doc, &inventory, origin)?;
    let details = layout::derive(&index, &inventory)?;
    drop(inventory);
    // Measure only direct citations in the two readable YAML files. The
    // source index is responsible for the remaining lines, including ranges.
    let mut readable = Coverage::from_spec(&files, &book.source, &doc)?;
    for (path, ops) in &book.proposed {
        for g in ops.values().flatten() {
            for &line in g.cases.keys() {
                readable.mark(&files, path, line, line)?;
            }
        }
    }
    let core = encode_yaml(&doc)?;
    Spec::resolve(doc, Path::new("."))?;
    let book_bytes = encode_yaml(&book)?;
    let index_bytes = serde_json::to_vec(&index)?;
    let archive = serde_json::to_vec(&details)?;
    let all = layout::sections(&index)?;
    let groups = book.proposed.values().map(|f| f.len()).sum::<usize>();
    let goals = book
        .proposed
        .values()
        .flat_map(|f| f.values())
        .map(Vec::len)
        .sum::<usize>();
    let proposed = all.iter().map(|s| s.part.proposed.len()).sum::<usize>();
    let observed = all.iter().map(|s| s.part.observed.len()).sum::<usize>();
    let spans = all.iter().filter(|s| s.part.through.is_some()).count();
    let declarations = index.values().map(|f| f.len()).sum::<usize>();
    let counts = json!({
        "original_bytes":data.len(),"core_bytes":core.len(),"cases_bytes":book_bytes.len(),
        "index_bytes":index_bytes.len(),"observation_bytes":archive.len(),
        "implementation_lines":files.values().map(|f|f.measured()).sum::<usize>(),
        "linked_lines":coverage.count,"readable_lines":readable.count,"sections":all.len(),"declarations":declarations,
        "proposed_operations":groups,"goals":goals,"proposed_checks":proposed,"observed_checks":observed,
        "range_links":spans,"inline_links":spans+observed+proposed,
        "proposed_sections":all.iter().filter(|s|!s.part.proposed.is_empty()).count(),
    });
    let chunks = [
        (CORE, core),
        (CASES, book_bytes),
        (INDEX, index_bytes),
        (FACTS, archive),
    ];
    let m = Manifest {
        format: FORMAT.into(),
        project: p.slug.into(),
        revision: rev,
        expanded_sha256: sha,
        sha256: chunks
            .iter()
            .map(|(k, v)| (k.to_string(), digest(v)))
            .collect(),
        implementation_details,
        code_lines: r["scope"] == "code",
        filter_tests,
        core_positions,
        counts,
    };
    let metadata = serde_json::to_vec_pretty(&m)?;
    fs::create_dir_all(dir)?;
    separate(dir, &original)?;
    separate(dir, &args.seeds.join(p.slug))?;
    if source_only {
        ensure!(
            !dir.join(FACTS).exists(),
            "a portable archive exists here, choose a different --compact directory for source-only output"
        );
    }
    let stage = tempfile::tempdir_in(dir)?;
    for (k, v) in &chunks {
        fs::write(stage.path().join(k), v)?
    }
    fs::write(stage.path().join(MANIFEST), &metadata)?;
    // The serialized files, not the intermediate representation, must decode
    // to the exact reviewed and generated package before publishing.
    let restored = Package::open(stage.path(), p, None)?.expand()?;
    ensure!(restored == data, "round trip failed");
    for (k, v) in &chunks {
        if !source_only || *k != FACTS {
            spec::atomic_write(&dir.join(k), v)?;
        }
    }
    spec::atomic_write(&dir.join(MANIFEST), &metadata)?;
    let size = metadata.len() + chunks.iter().map(|(_, b)| b.len()).sum::<usize>();
    println!(
        "{}  {} -> {} bytes portable, {} with checkout, {} proposed operations, {} linked lines",
        p.slug,
        data.len(),
        size,
        size - chunks[3].1.len(),
        groups,
        coverage.count
    );
    Ok(())
}

pub fn run(args: &Args, op: &Operation) -> Result<()> {
    if matches!(op, Operation::Explain { .. }) {
        ensure!(args.project.len() == 1, "select one --project to explain");
    }
    for p in source::PROJECTS {
        if !args.project.is_empty() && !args.project.iter().any(|s| s == p.slug) {
            continue;
        }
        let dir = args.compact.join(p.slug);
        let git = args.checkouts.join(p.slug);
        match op {
            Operation::Compress { source_only } => compress(args, p, &dir, *source_only)
                .with_context(|| format!("compressing {}", p.slug))?,
            Operation::Expand { to, from_source } => {
                let dest = to.join(p.slug);
                fs::create_dir_all(&dest)?;
                separate(&dest, &dir)?;
                separate(&dest, &args.out.join(p.slug))?;
                separate(&dest, &args.seeds.join(p.slug))?;
                let yaml = Package::open(
                    &dir,
                    p,
                    (*from_source || !dir.join(FACTS).exists()).then_some(git.as_path()),
                )?
                .expand()?;
                spec::atomic_write(&dest.join(CORE), &yaml)?;
                println!("{}  {} bytes  verified", p.slug, yaml.len());
            }
            Operation::Explain {
                symbol,
                at,
                details,
            } => {
                let from_source = (!dir.join(FACTS).exists()).then_some(git.as_path());
                let package = Package::open(&dir, p, from_source)?;
                explain::show(&package, symbol.as_deref(), at.as_deref(), *details)?;
            }
        }
    }
    Ok(())
}
