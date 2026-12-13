//! Optional release ingestion. Only validated observations and reference IDs cross the disk boundary.
mod batch;
mod browser;
mod guide;
mod inventory;
mod package;
mod source;
#[cfg(test)]
mod tests;
mod vision;

use crate::{Fields, atomic_write};
use anyhow::{Context, Result, bail, ensure};
pub use batch::Batch;
use clap::{ArgGroup, Args};
use inventory::{Front, Selection};
use rayon::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use source::{HttpStatus, PublicSource, Source};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use url::{Host, Url};
use vision::Vision;

#[derive(Args)]
pub struct Settings {
    /// Directory for validated observations and published releases.
    #[arg(long, default_value = "data/productfronts")]
    output_root: PathBuf,
    /// Private OpenAI-compatible endpoint. Defaults to SPEC_INFERENCE_URL, then data/inference-url.txt or loopback.
    #[arg(long)]
    base_url: Option<String>,
    #[arg(long, default_value = "deepseek-v4-flash")]
    model: String,
    /// Concurrent screen analyses, from 1 through 8.
    #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u8).range(1..=8))]
    jobs: u8,
}
impl Settings {
    fn vision(&self) -> Result<Vision> {
        let base = self
            .base_url
            .clone()
            .or_else(|| std::env::var("SPEC_INFERENCE_URL").ok());
        let path = Path::new("data/inference-url.txt");
        let base = match base {
            Some(url) => url,
            None if path.is_file() => fs::read_to_string(path)?.trim().to_string(),
            None => "http://127.0.0.1:8000/v1".into(),
        };
        Vision::new(&base, &self.model)
    }
}

#[derive(Args)]
#[command(group(ArgGroup::new("source").required(true).args(["product","listing","inventory"])))]
pub struct Capture {
    /// Exact product name in the ranked CSV.
    #[arg(long)]
    product: Option<String>,
    /// Canonical Mobbin web or iOS app listing URL.
    #[arg(long)]
    listing: Option<String>,
    /// Inventory JSON path or '-' for stdin.
    #[arg(long)]
    inventory: Option<PathBuf>,
    /// Platform to select from the ranked CSV.
    #[arg(long, default_value = "web", value_parser = ["web", "ios"])]
    platform: String,
    #[arg(long, default_value = "data/mobbin-top-100/top-100.csv")]
    csv: PathBuf,
    /// Flow UUID or link. Repeat for additional flows.
    #[arg(long)]
    flow: Vec<String>,
    /// Standalone screen UUID or link. Repeat for additional screens.
    #[arg(long)]
    screen: Vec<String>,
    /// Pin an app version UUID.
    #[arg(long)]
    release: Option<String>,
    /// Read counted tabs through an authorized local Chromium debugging endpoint.
    #[arg(long)]
    browser_cdp: Option<String>,
    #[command(flatten)]
    settings: Settings,
}
impl Capture {
    pub fn run(self) -> Result<u8> {
        let source = PublicSource::new()?;
        let vision = self.settings.vision()?;
        let selection = inventory::select(&self, &source)?;
        let (path, report, fresh) = build(&selection, &self.settings, &source, &vision)?;
        println!(
            "{} | {} flows | {} positions | {} distinct screens with vision | {fresh} newly analyzed\n{}",
            report["status"].text().to_uppercase(),
            report["flow_count"],
            report["position_count"],
            report["screen_count"],
            path.display()
        );
        Ok(if report["status"] == "complete" { 0 } else { 3 })
    }
}

fn private_url(base: &str) -> Result<Url> {
    let u = Url::parse(base)?;
    let local = match u.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_unique_local() || ip.is_loopback(),
        None => false,
    };
    ensure!(
        local
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        "Expected a local endpoint without credentials or query parameters"
    );
    Ok(u)
}

#[derive(Default)]
struct Usage(Mutex<BTreeMap<String, u64>>);
impl Usage {
    fn add(&self, name: &str, n: u64) {
        let mut counts = self.0.lock().unwrap();
        let slot = counts.entry(name.into()).or_default();
        *slot = slot.saturating_add(n);
    }
    fn snapshot(&self) -> Value {
        json!(*self.0.lock().unwrap())
    }
}

fn limited(response: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| anyhow::anyhow!("Response read failed"))?;
    ensure!(
        bytes.len() as u64 <= limit,
        "Response exceeds in-memory limit"
    );
    Ok(bytes)
}
fn delay(n: u32, header: Option<&reqwest::header::HeaderValue>) -> Result<()> {
    let seconds = if let Some(h) = header {
        h.to_str()?
            .parse::<u64>()
            .context("Service requested a later retry")?
    } else {
        0
    };
    ensure!(seconds <= 30, "Service requested a later retry");
    std::thread::sleep(Duration::from_secs(seconds.max(1 << n)));
    Ok(())
}
fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(
        &fs::read(path).with_context(|| path.display().to_string())?,
    )?)
}
fn save_json(path: &Path, value: &Value) -> Result<()> {
    atomic_write(
        path,
        (serde_json::to_string_pretty(value)? + "\n").as_bytes(),
    )
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn elapsed(start: Instant) -> f64 {
    (start.elapsed().as_secs_f64() * 1000.).round() / 1000.
}
fn lock(path: &Path) -> Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(path)?;
    lock.lock()?;
    Ok(lock)
}

fn checkpoint(
    dir: &Path,
    front: &Front,
    sid: &str,
    source: &impl Source,
    vision: &Vision,
) -> Result<(Value, bool)> {
    let media = &front.media[sid];
    let key = json!([
        vision::revision(),
        vision.base,
        vision.model,
        vision.settings,
        front.app,
        front.release,
        sid,
        media.targets,
        media.size,
        guide::REVISION
    ]);
    let stamp = hash(&serde_json::to_vec(&key)?);
    let path = dir.join(format!("{stamp}.json"));
    if let Ok(mut record) = read_json(&path)
        && record["id"] == sid
        && record["stamp"] == stamp
        && record["guide_revision"] == guide::REVISION
        && chrono::NaiveDate::parse_from_str(record["checked"].text(), "%Y-%m-%d").is_ok()
        && let Ok(view) = vision::contract(record["view"].clone(), &media.targets)
    {
        record["view"] = view;
        return Ok((record, false));
    }
    let (bytes, mime) = match source.image(&media.url) {
        Err(e) if matches!(e.downcast_ref::<HttpStatus>(), Some(HttpStatus(401 | 403))) => {
            let fresh = source.detail("screens", sid)?;
            front.verify(&fresh)?;
            source.image(source::image_url(&fresh)?)?
        }
        other => other?,
    };
    let view = vision.analyze(&bytes, &mime, &media.targets, media.size)?;
    let record = json!({"stamp":stamp,"id":sid,"checked":chrono::Local::now().date_naive().to_string(),"guide_revision":guide::REVISION,"view":view});
    save_json(&path, &record)?;
    Ok((record, true))
}

fn build(
    selection: &Selection,
    settings: &Settings,
    source: &impl Source,
    vision: &Vision,
) -> Result<(PathBuf, Value, usize)> {
    let start = Instant::now();
    let front = Front::discover(selection, source)?;
    let flows = &front.flows;
    let screens = front.media.keys().collect::<Vec<_>>();
    let visits = flows
        .obj()
        .values()
        .flat_map(|f| f["screens"].items())
        .map(Fields::text);
    let members: HashSet<_> = visits.clone().collect();
    let outside = screens
        .iter()
        .filter(|s| !members.contains(s.as_str()))
        .collect::<Vec<_>>();
    let status = if selection.totals.is_null() {
        "partial"
    } else {
        "complete"
    };
    let mut report = json!({"product":front.product,"platform":front.platform,"listing":selection.listing,"release":front.release,
        "inventory_basis":selection.origin,"release_totals":selection.totals,"status":status,"model":vision.model,"prompt_revision":vision::revision(),
        "guide_revision":guide::REVISION,"inference":vision.settings,"flows":flows,"screens":screens,"outside_listed_flows":outside,
        "flow_count":flows.obj().len(),"screen_count":screens.len(),"position_count":visits.count(),"screens_with_vision":screens.len()});
    let mut ids = flows.obj().keys().collect::<Vec<_>>();
    ids.sort();
    let refs = json!({"listing":selection.listing,"release":front.release,"flows":ids,"screens":screens,"totals":selection.totals});
    let dir = settings
        .output_root
        .join(source::slug(&selection.listing))
        .join(&front.release);
    fs::create_dir_all(&dir)?;
    let sizes = front.media.values().map(|m| m.size).collect::<Vec<_>>();
    let fingerprint = hash(&serde_json::to_vec(&json!([
        "spec/product",
        report,
        vision.base,
        front.moves,
        sizes
    ]))?);
    let dest = dir.join(format!("{status}-{}", &fingerprint[..16]));
    println!(
        "{} {} | {} flows | {} distinct screens | release {}",
        front.product,
        front.platform,
        ids.len(),
        screens.len(),
        front.release
    );
    let _lock = lock(&dir.join(".lock"))?;
    if dest.exists() {
        let r = package::verify(&dest, &report, &refs)?;
        return Ok((dest, r, 0));
    }
    let cache = dir.join(".checkpoints");
    fs::create_dir_all(&cache)?;
    let count = AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(settings.jobs.into())
        .build()?;
    let results = pool.install(|| {
        screens
            .par_iter()
            .map(|sid| {
                let result = checkpoint(&cache, &front, sid, source, vision);
                let n = count.fetch_add(1, Ordering::Relaxed) + 1;
                println!(
                    "[{n}/{}] {sid} {}",
                    screens.len(),
                    match &result {
                        Ok((_, true)) => "vision",
                        Ok(_) => "resumed",
                        Err(_) => "failed",
                    }
                );
                result
            })
            .collect::<Vec<_>>()
    });
    let (mut records, mut failures, mut fresh) = (json!({}), vec![], 0);
    let mut questions = json!({});
    for (sid, result) in screens.iter().zip(results) {
        match result {
            Ok((record, new)) => {
                fresh += usize::from(new);
                let q = &record["view"]["unknowns"];
                if !q.items().is_empty() {
                    questions[*sid] = q.clone();
                }
                records[*sid] = record;
            }
            Err(e) => failures.push(format!("{sid} ({e})")),
        }
    }
    if !failures.is_empty() {
        bail!("Incomplete vision pass: {}", failures.join(", "));
    }
    let moves = package::triggers(&front, &records);
    report["triggers"] = package::trigger_counts(&moves);
    report["flow_triggers"] = moves;
    report["open_implementation_questions"] = questions;
    let temp = tempfile::Builder::new()
        .prefix(".publish-")
        .tempdir_in(&dir)?;
    let stage = temp.path().join("corpus");
    fs::create_dir(&stage)?;
    package::write(&stage, &report, &records)?;
    save_json(&stage.join("coverage.json"), &report)?;
    save_json(&stage.join("references.json"), &refs)?;
    package::verify(&stage, &report, &refs)?;
    save_json(
        &stage.join("run-metrics.json"),
        &json!({"workers":settings.jobs,"fresh_screens":fresh,"reused_screen_analyses":screens.len()-fresh,
        "elapsed_seconds":elapsed(start),"inference_this_invocation":vision.usage.snapshot(),"source_http_attempts":source.usage()}),
    )?;
    fs::rename(stage, &dest)?;
    Ok((dest, report, fresh))
}
