mod assess;
mod behavior;
mod compact;
mod coverage;
mod detail;
mod facts;
mod learn;
mod lines;
mod measure;
mod model;
mod review;
mod search;
mod signature;
mod size;
mod source;
mod surfaces;
mod synthesis;

use anyhow::{Context, Result, ensure};
use clap::Parser;
use coverage::Coverage;
use search::{Outcome, Search};
use serde_json::{Value, json};
use source::{Files, PROJECTS, Profile};
use spec::{Spec, Workspace};
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(clap::Subcommand)]
enum Operation {
    /// Compare product YAML footprints without changing the products.
    Size {
        entry: PathBuf,
        /// Reference products for per-flow comparisons. Repeat for a cohort.
        #[arg(long)]
        peer: Vec<PathBuf>,
        /// Compare with a prior serialization of the same product.
        #[arg(long)]
        baseline: Option<PathBuf>,
    },
    /// Audit declared outcomes, optionally joining independent requirements, surfaces and observations.
    Assess {
        entry: PathBuf,
        #[arg(long)]
        inventory: Option<PathBuf>,
        #[arg(long, requires = "inventory")]
        observations: Option<PathBuf>,
        /// External coverage.tsv with surface, group, arguments and reviewed_checks.
        #[arg(long)]
        surfaces: Option<PathBuf>,
        /// Maximum review suggestions. All gaps remain in the report.
        #[arg(long, default_value_t = 10)]
        review_limit: usize,
    },
    #[command(flatten)]
    Compact(compact::Operation),
    /// Count unique production lines linked by a product or workspace. No inference.
    Coverage {
        /// Path to the YAML entry.
        entry: PathBuf,
        /// Full Git commit from the source links.
        #[arg(long)]
        revision: String,
        /// Local checkout and URL rules for an additional project, instead of --project.
        #[arg(long)]
        profile: Option<PathBuf>,
    },
}

/// Reconcile pinned Git implementations with reviewed product packages.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    #[command(subcommand)]
    operation: Option<Operation>,
    /// Compact package directory. Only used by compress, expand and explain.
    #[arg(long, global = true, default_value = "build/compact")]
    compact: PathBuf,
    /// Repeat to select projects. The default processes all five profiles.
    #[arg(long, global = true, value_name = "SLUG")]
    project: Vec<String>,
    #[arg(long, global = true, default_value = "data/checkouts")]
    checkouts: PathBuf,
    /// A workspace manifest or a directory with one main.yaml per project subdirectory.
    #[arg(long, default_value = "examples")]
    seeds: PathBuf,
    #[arg(long, global = true, default_value = "build/reconciled")]
    out: PathBuf,
    #[arg(long, default_value = "data/reconciler/cache")]
    cache: PathBuf,
    /// Required implementation-line percentage per project.
    #[arg(long, default_value_t=50,value_parser=clap::value_parser!(u8).range(1..=100))]
    target: u8,
    /// Exclude blanks, comment-only lines and identified test code from the measurement.
    #[arg(long)]
    code_lines: bool,
    /// Recover additional declaration, dependency and implementation facts.
    #[arg(long)]
    implementation_details: bool,
    /// Synthesize and challenge product behavior. Default for all profiles. Implies --code-lines.
    #[arg(long, num_args = 0..=1, default_missing_value = "true", require_equals = true)]
    behavior_only: Option<bool>,
    /// Use decisions-v2 to replay the original check-only proposal archives.
    #[arg(long, default_value = "decisions-v3", value_parser = ["decisions-v2", "decisions-v3"])]
    strategy: String,
    /// Focus synthesis on a named product flow. Repeat to study several goals.
    #[arg(long, value_name = "FLOW")]
    focus: Vec<String>,
    /// Maximum accepted improvement rounds for the legacy line search.
    #[arg(long, default_value_t=5,value_parser=clap::value_parser!(u8).range(1..=100))]
    rounds: u8,
    /// Only use local syntax analysis and previously cached proposals.
    #[arg(long)]
    offline: bool,
    /// Upper bound on new inference calls per product, including repairs.
    #[arg(long, default_value_t = 8)]
    max_requests: usize,
    #[arg(long, default_value = "deepseek-v4-flash")]
    model: String,
    #[arg(long,default_value_t=4,value_parser=clap::value_parser!(u8).range(1..=16))]
    jobs: u8,
    /// Reasoning setting sent to the inference endpoint.
    #[arg(long, value_enum, default_value = "disabled")]
    reasoning_effort: model::Effort,
    /// Recheck previously published packages and their counts without inference.
    #[arg(long)]
    verify: bool,
}

fn save_json(path: &Path, obj: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(obj)?;
    bytes.push(b'\n');
    spec::atomic_write(path, &bytes)
}

fn audit(path: &Path, files: &Files, base: &str) -> Result<Coverage> {
    let checked = Spec::load(path)?;
    Coverage::from_spec(files, base, checked.state())
}

fn file_table(output: &Outcome, files: &Files) -> Result<Vec<u8>> {
    let mut table = csv::Writer::from_writer(Vec::new());
    table.write_record([
        "path",
        "implementation_lines",
        "linked_lines",
        "witness_lines",
        "unlinked_lines",
        "linked_ranges",
        "witness_ranges",
        "unlinked_ranges",
    ])?;
    for (name, f) in files {
        let linked = output.coverage.in_file(name);
        table.serialize((
            name,
            f.measured(),
            linked,
            output.points.in_file(name),
            f.measured() - linked,
            output.coverage.ranges(name, f.lines(), true),
            output.points.ranges(name, f.lines(), true),
            Coverage::runs(f.lines(), |i| {
                f.eligible(i) && !output.coverage.lines.get(name).is_some_and(|b| b[i])
            }),
        ))?;
    }
    Ok(table.into_inner()?)
}

// Reconciliation and verification run the same search. During verification the
// only model input is the saved response map, independent of any live cache.
fn finish(
    path: &Path,
    mut output: Outcome,
    files: &Files,
    base: &str,
    answers: &[u8],
    saved: Option<&Value>,
    review: &review::Review,
) -> Result<Value> {
    let table = file_table(&output, files)?;
    let yaml = serde_yaml_ng::to_string(&output.doc)?;
    drop(output.doc);
    output.report["package_sha256"] = json!(model::digest(yaml.as_bytes()));
    output.report["responses_sha256"] = json!(model::digest(answers));
    let entry = path.join("main.yaml");
    if let Some(report) = saved {
        for (key, value) in output.report.as_object().unwrap() {
            ensure!(report.get(key) == Some(value), "replay mismatch for {key}");
        }
        ensure!(
            fs::read(path.join("files.csv"))? == table,
            "file coverage table changed"
        );
        ensure!(
            fs::read(&entry)? == yaml.as_bytes(),
            "package differs from replay"
        );
        ensure!(
            audit(&entry, files, base)? == output.coverage,
            "recount differs from replay"
        );
        return Ok(report.clone());
    }
    fs::create_dir_all(path)?;
    let stage = tempfile::tempdir_in(path)?;
    let tmp = stage.path().join("main.yaml");
    fs::write(&tmp, &yaml)?;
    ensure!(
        audit(&tmp, files, base)? == output.coverage,
        "serialized package coverage mismatch"
    );
    review.check_current(&entry)?;
    spec::atomic_write(&path.join("files.csv"), &table)?;
    spec::atomic_write(&path.join("proposals.json"), answers)?;
    spec::atomic_write(&entry, yaml.as_bytes())?;
    save_json(&path.join("report.json"), &output.report)?;
    Ok(output.report)
}

fn setting(report: &Value, key: &str) -> Result<u8> {
    let n = report[key].as_u64().context("missing numeric setting")?;
    ensure!((1..=100).contains(&n), "bad {key}");
    Ok(n as u8)
}

fn reconcile(args: &Args, p: Profile, workspace: Option<&Workspace>) -> Result<Value> {
    let source = match workspace {
        Some(ws) => ws.product(p.slug)?,
        None => Spec::load(&args.seeds.join(p.slug).join("main.yaml"))?,
    };
    let seed_hash = model::digest(&serde_json::to_vec(source.state())?);
    let mut doc = source.state().clone();
    drop(source);
    let rev = doc["model"]["notes"]["revision"]
        .as_str()
        .context("seed lacks notes.revision")?
        .to_owned();
    let base = format!("https://github.com/{}/blob/{rev}/", p.repo);
    let mut files = source::checkout(&args.checkouts.join(p.slug), &rev, p.slug)?;
    let dest = args.out.join(p.slug);
    let report = dest.join("report.json");
    let last = if args.verify || report.try_exists()? {
        serde_json::from_slice(&fs::read(report)?)?
    } else {
        Value::Null
    };
    let review = review::Review::prepare(&dest.join("main.yaml"), &mut doc, &last, args.verify)?;
    ensure!(
        doc["model"]["notes"]["revision"] == rev,
        "Locked product and seed reference different revisions"
    );
    // Replay always follows the recorded policy,
    // including the original trace format which had no publication marker.
    let recorded_behavior = matches!(
        last["publication"].as_str(),
        Some("behavior-v1" | "synthesis-v2")
    );
    let behavior_only = if args.verify {
        recorded_behavior
    } else {
        args.behavior_only.unwrap_or(true)
    };
    let synthesize = behavior_only && (!args.verify || last["publication"] == "synthesis-v2");
    ensure!(
        args.verify || args.focus.is_empty() || synthesize,
        "--focus requires behavior reconciliation"
    );
    let focus: Vec<String> = if args.verify && synthesize {
        serde_json::from_value(last["focus"].clone())?
    } else {
        args.focus.clone()
    };
    let saved = args.verify.then_some(last);
    let (target, rounds, model_name, replay) = match &saved {
        Some(r) => {
            let data = fs::read(dest.join("proposals.json"))?;
            ensure!(
                r["responses_sha256"] == model::digest(&data),
                "response archive changed"
            );
            (
                setting(r, "target_percent")?,
                setting(r, "max_rounds")?,
                r["model"].as_str().context("missing model")?,
                Some(serde_json::from_slice(&data)?),
            )
        }
        None => (args.target, args.rounds, args.model.as_str(), None),
    };
    let code_lines = behavior_only
        || saved
            .as_ref()
            .map_or(args.code_lines, |s| s["scope"] == "code");
    // Older saved reports use the original path-only test filter.
    let filter_tests = code_lines
        && saved
            .as_ref()
            .is_none_or(|r| r.get("excluded_test_lines").is_some());
    if code_lines {
        lines::restrict(&mut files)?;
    }
    let excluded = filter_tests.then(|| lines::exclude_tests(&mut files, p.slug));
    let total: usize = files.values().map(|f| f.measured()).sum();
    ensure!(total > 0, "No production lines to reconcile");
    let mut catalog = (behavior_only && !synthesize).then(|| behavior::Catalog::new(&doc));
    let skip_search = doc["product"]["lock"] == true
        || catalog.as_ref().is_some_and(behavior::Catalog::is_empty)
        || (!synthesize
            && Coverage::from_spec(&files, &base, &doc)?.count
                >= (total * target as usize).div_ceil(100));
    let detailed = !synthesize
        && saved.as_ref().map_or(args.implementation_details, |s| {
            s["implementation_details"] == true
        });
    let mut inventory = if skip_search {
        Default::default()
    } else if synthesize {
        source::sections(&files)?
    } else {
        detail::inventory(&files, detailed)?
    };
    search::filter_inventory(&doc, &mut inventory);
    let effort = match saved.as_ref() {
        None => args.reasoning_effort,
        Some(s) if s["reasoning_effort"] == "xhigh" => model::Effort::Xhigh,
        Some(_) => model::Effort::Disabled,
    };
    let settings = learn::Settings {
        cache: &args.cache,
        replay: replay.as_ref(),
        model: model_name,
        effort,
        jobs: args.jobs as usize,
        catalog: catalog.as_mut(),
        requests: if args.offline || args.verify || inventory.is_empty() {
            0
        } else {
            args.max_requests
        },
    };
    let (mut output, stats, used) = if synthesize {
        synthesis::Pass {
            files: &files,
            inventory: &inventory,
            base: &base,
            target,
            rounds,
            focus: &focus,
            strategy: match &saved {
                Some(r) => r["strategy"].as_str(),
                None => Some(&args.strategy),
            },
        }
        .run(doc, settings)?
    } else {
        let (hypotheses, stats, used) =
            learn::learn(settings, &files, &inventory, &doc["product"])?;
        let output = if let Some(catalog) = catalog {
            catalog.publish(doc, &files, &base, target, rounds)?
        } else {
            Search {
                files: &files,
                inventory: &inventory,
                base: &base,
                learned: &hypotheses,
                target,
                rounds: usize::from(rounds),
            }
            .climb(doc)?
        };
        (output, stats, used)
    };
    review.finish(&mut output.doc, &mut output.report)?;
    if code_lines {
        output.report["scope"] = json!("code");
        output.report["physical_lines"] = json!(files.values().map(|f| f.lines()).sum::<usize>());
        output.report["comment_lines"] = json!(
            files
                .values()
                .flat_map(|f| f.scope.iter().flatten())
                .filter(|&&l| l == lines::Line::Comment)
                .count()
        );
    }
    if let Some(n) = excluded {
        output.report["excluded_test_lines"] = json!(n);
    }
    if detailed {
        output.report["implementation_details"] = json!(true);
    }
    output.report["project"] = json!(p.slug);
    output.report["revision"] = json!(rev);
    output.report["model"] = json!(model_name);
    if effort == model::Effort::Xhigh {
        output.report["reasoning_effort"] = json!("xhigh");
        output.report["model_input_ranges"] = json!(stats.input_ranges);
        output.report["reasoning_tokens"] = json!(
            used.values()
                .map(|a| a.reasoning_tokens.unwrap_or_default())
                .sum::<u64>()
        );
    }
    output.report["model_responses"] = json!(used.len());
    output.report["rejected_cases"] = json!(stats.rejected_cases);
    if saved.is_none() {
        output.report["inference"] = json!(stats);
    }
    output.report["seed_sha256"] = json!(seed_hash);
    drop(inventory);
    finish(
        &dest,
        output,
        &files,
        &base,
        &serde_json::to_vec(&used)?,
        saved.as_ref(),
        &review,
    )
}
fn main() -> Result<ExitCode> {
    let args = Args::parse();
    for slug in &args.project {
        ensure!(
            PROJECTS.iter().any(|p| p.slug == slug),
            "Unsupported project {slug}"
        )
    }
    if let Some(op) = &args.operation {
        match op {
            Operation::Assess {
                entry,
                inventory,
                observations,
                surfaces,
                review_limit,
            } => assess::run(
                entry,
                inventory.as_deref(),
                observations.as_deref(),
                surfaces.as_deref(),
                *review_limit,
            )?,
            Operation::Compact(command) => compact::run(&args, command)?,
            Operation::Coverage {
                entry,
                revision,
                profile,
            } => measure::run(&args, entry, revision, profile.as_deref())?,
            Operation::Size {
                entry,
                peer,
                baseline,
            } => size::run(entry, peer, baseline.as_deref())?,
        }
        return Ok(ExitCode::SUCCESS);
    }
    let workspace = args
        .seeds
        .is_file()
        .then(|| Workspace::load(&args.seeds))
        .transpose()?;
    let mut projects = args.project.clone();
    if let Some(ws) = &workspace {
        if projects.is_empty() {
            projects.extend(ws.members().map(|(id, _)| id.to_owned()));
        }
        for id in &projects {
            ensure!(
                PROJECTS.iter().any(|p| p.slug == id),
                "Unsupported project {id}"
            );
            ensure!(
                ws.members().any(|(member, _)| member == id),
                "Unknown workspace product {id}"
            );
        }
    }
    if !args.verify {
        fs::create_dir_all(&args.out)?;
        ensure!(
            args.seeds.canonicalize()? != args.out.canonicalize()?,
            "Use a separate output directory"
        );
        // Check every destination before publishing the first member. A manifest
        // can place another product's seed under any directory name.
        let seeds = match &workspace {
            Some(ws) => ws.members().map(|(_, file)| file.to_owned()).collect(),
            None => PROJECTS
                .iter()
                .map(|p| args.seeds.join(p.slug).join("main.yaml"))
                .collect::<Vec<_>>(),
        };
        for p in PROJECTS {
            let dest = args.out.join(p.slug);
            if !dest.exists() || (!projects.is_empty() && !projects.iter().any(|s| s == p.slug)) {
                continue;
            }
            let dest = dest.canonicalize()?;
            for seed in seeds.iter().filter(|s| s.exists()) {
                ensure!(
                    seed.canonicalize()?.parent() != Some(dest.as_path()),
                    "Refusing to overwrite the seed"
                );
            }
        }
    }
    let mut ok = true;
    for p in PROJECTS {
        if !projects.is_empty() && !projects.iter().any(|s| s == p.slug) {
            continue;
        }
        let r = reconcile(&args, p, workspace.as_ref())
            .with_context(|| format!("reconciling {}", p.slug))?;
        let detail = if r["publication"] == "synthesis-v2" {
            format!(
                "{} of {} drafts reviewed  {} proposed checks  {} new flows",
                r["reviewed_rules"], r["draft_rules"], r["added_checks"], r["added_flows"]
            )
        } else {
            format!(
                "{} witness lines  {} new flows",
                r["witness_lines"], r["added_flows"]
            )
        };
        println!(
            "{}  {} of {} implementation lines ({:.3}%)  {}",
            p.slug,
            r["linked_lines"],
            r["implementation_lines"],
            r["percent"].as_f64().unwrap(),
            detail
        );
        ok &= r["target_met"] == true;
    }
    Ok(ExitCode::from(if ok { 0 } else { 3 }))
}
