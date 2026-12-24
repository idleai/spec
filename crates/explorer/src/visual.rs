//! Opt-in screenshots stay separate from the observations and model history.
use crate::{
    explore::{Decision, Run, Visit},
    model::digest,
    package::{file, json_bytes},
    task::Platform,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spec::Fields;
use std::{
    collections::BTreeSet,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_PNG: usize = 16 * 1024 * 1024;
// Center of a control in the captured viewport, in ten-thousandths.
pub type Point = [u16; 2];

pub struct Picture {
    pub png: Vec<u8>,
    pub points: Vec<Option<Point>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Omission {
    NativeMenu,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    captured_ms: u64,
    // Retain the visit even when the device withheld an input screen.
    sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    omitted: Option<Omission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<Point>,
    #[serde(skip)]
    bytes: Arc<[u8]>,
}

#[derive(Default)]
pub struct Recorder {
    frames: Vec<(Frame, Vec<Option<Point>>)>,
    size: usize,
}

impl Recorder {
    pub fn outside(&self, target: usize) -> bool {
        self.frames
            .last()
            .is_some_and(|(frame, points)| frame.saved() && points.get(target - 1) == Some(&None))
    }

    pub fn after_scroll(&mut self, same: bool) {
        let index = self.frames.len() - if same { 2 } else { 1 };
        self.size -= self.frames.remove(index).0.bytes.len();
    }

    pub fn push(&mut self, picture: Option<Picture>, indices: &[usize]) -> Result<()> {
        let mut frame = Frame {
            captured_ms: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64,
            sha256: None,
            omitted: None,
            target: None,
            bytes: Arc::default(),
        };
        let mut points = vec![];
        if let Some(Picture { png, points: all }) = picture {
            self.size += png.len();
            ensure!(
                self.size <= 256 * 1024 * 1024,
                "Screenshot budget exceeded. Use a shorter journey"
            );
            ensure!(png.len() <= MAX_PNG, "Screenshot exceeds 16 MiB");
            let mut reader = png::Decoder::new(Cursor::new(&png)).read_info()?;
            let len = reader
                .output_buffer_size()
                .context("Invalid screenshot dimensions")?;
            ensure!(len <= 80 * 1024 * 1024, "Screenshot dimensions too large");
            reader.next_frame(&mut vec![0; len])?;
            frame.sha256 = Some(digest(&png));
            frame.bytes = png.into();
            points = indices
                .iter()
                .map(|i| all.get(*i).copied().context("Missing screenshot control"))
                .collect::<Result<_>>()?;
        }
        self.frames.push((frame, points));
        Ok(())
    }

    pub fn finish(self, visits: &[Visit]) -> Result<Vec<Frame>> {
        ensure!(
            self.frames.len() == visits.len(),
            "Screenshot count differs from visits"
        );
        Ok(self
            .frames
            .into_iter()
            .enumerate()
            .map(|(i, (mut frame, points))| {
                if let Some(n) = next_target(visits, i) {
                    frame.target = points.get(n - 1).copied().flatten();
                }
                frame
            })
            .collect())
    }
}

fn next_target(visits: &[Visit], i: usize) -> Option<usize> {
    visits.get(i + 1)?.via?.target()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gallery {
    product: String,
    journeys: Vec<Journey>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journey {
    platform: Platform,
    feature: String,
    flow: String,
    title: String,
    source_id: String,
    status: String,
    frames: Vec<Frame>,
    // (one-based visit, accepted outcome). These are scoped UI changes.
    checks: Vec<(usize, String)>,
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit())
}

fn load(base: &Path, path: &str, max: usize) -> Result<Vec<u8>> {
    let full = base.join(path);
    let meta = full
        .symlink_metadata()
        .with_context(|| format!("Missing {path}"))?;
    ensure!(
        meta.is_file()
            && meta.len() <= max as u64
            && full.canonicalize()?.starts_with(base.canonicalize()?),
        "Invalid visual record {path}"
    );
    Ok(fs::read(full)?)
}

fn read_gallery(base: &Path) -> Result<Gallery> {
    Ok(serde_json::from_slice(&load(
        base,
        "visuals.json",
        16 * 1024 * 1024,
    )?)?)
}

fn check_data(journey: &Journey, base: &Path, out: &Path, verify: bool) -> Result<Vec<Visit>> {
    let hash = journey
        .source_id
        .strip_prefix("obs-")
        .filter(|v| valid_hash(v))
        .context("Invalid observation ID")?;
    let name = format!("observations/{}.json", journey.source_id);
    let bytes = load(base, &name, 16 * 1024 * 1024)?;
    ensure!(digest(&bytes) == hash, "Changed {name}");
    if base != out {
        file(&out.join(&name), &bytes, verify)?;
    }
    let visits: Vec<Visit> = serde_json::from_slice(&bytes)?;
    ensure!(
        !visits.is_empty() && visits.len() == journey.frames.len(),
        "Expected one screenshot record per visit"
    );
    for (i, frame) in journey.frames.iter().enumerate() {
        if let Some(n) = next_target(&visits, i) {
            ensure!(
                (1..=visits[i].nodes.len()).contains(&n),
                "Invalid visual control"
            );
        }
        if let Some([x, y]) = frame.target {
            ensure!(
                next_target(&visits, i).is_some() && x <= 10000 && y <= 10000,
                "Invalid screenshot target"
            );
        }
        if let Some(Omission::NativeMenu) = frame.omitted {
            // A browser may expose the system popup separately from the page.
            // Only an explicit, control-only menu may replace a web image.
            ensure!(
                matches!(journey.platform, Platform::Web)
                    && frame.sha256.is_none()
                    && frame.target.is_none()
                    && i > 0
                    && matches!(visits[i].via, Some(Decision::Click { .. }))
                    && !visits[i].nodes.is_empty()
                    && visits[i]
                        .nodes
                        .iter()
                        .all(|n| matches!(n.role.as_str(), "option" | "menuitem")),
                "Invalid native menu record"
            );
            continue;
        }
        let Some(hash) = &frame.sha256 else {
            ensure!(
                matches!(journey.platform, Platform::Ios) && frame.target.is_none(),
                "Missing screenshot"
            );
            continue;
        };
        ensure!(valid_hash(hash), "Invalid screenshot ID");
        let path = format!("screenshots/{hash}.png");
        let loaded;
        let data: &[u8] = if frame.bytes.is_empty() {
            loaded = load(base, &path, MAX_PNG)?;
            &loaded
        } else {
            &frame.bytes
        };
        ensure!(
            data.starts_with(b"\x89PNG\r\n\x1a\n") && digest(data) == *hash,
            "Changed screenshot {path}"
        );
        if base != out || !frame.bytes.is_empty() {
            file(&out.join(path), data, verify)?;
        }
    }
    Ok(visits)
}

impl Journey {
    fn trace<'a>(&self, spec: &'a Value) -> &'a Value {
        &spec["platforms"][self.platform.id()]["document"]["flows"]
            [format!("explorer.{}", self.flow)]
    }

    fn key(&self) -> String {
        format!("{}.{}", self.platform.id(), self.flow)
    }

    fn retained(&self, spec: &Value) -> bool {
        !matches!(self.status.as_str(), "partial" | "drift")
            && self.trace(spec)["source_id"] == self.source_id
    }
}

fn create_dirs(out: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(out, fs::Permissions::from_mode(0o700))?;
    }
    for child in ["screenshots", "observations"] {
        fs::create_dir_all(out.join(child))?;
    }
    Ok(())
}

pub fn publish(
    dir: &Path,
    seed: Option<(&Value, &Path)>,
    product: Option<&Value>,
    run: &Run,
    source: &str,
    status: &str,
    verify: bool,
) -> Result<()> {
    let mut gallery = Gallery {
        product: run.task.product.clone(),
        journeys: vec![],
    };
    if let Some((spec, base)) = seed {
        let mut pending = BTreeSet::new();
        for (platform, part) in spec["platforms"].obj() {
            for (id, trace) in part["document"]["flows"].obj() {
                if let Some(flow) = id.strip_prefix("explorer.")
                    && trace["links"].items().iter().any(|l| l == "visuals.json")
                {
                    pending.insert(format!("{platform}.{flow}"));
                }
            }
        }
        if !pending.is_empty() {
            if !verify {
                create_dirs(dir)?;
            }
            let inherited = read_gallery(base)?;
            ensure!(
                inherited.product == gallery.product,
                "Screenshots belong to another product"
            );
            for journey in inherited.journeys {
                if journey.retained(spec) {
                    check_data(&journey, base, dir, verify)?;
                    pending.remove(&journey.key());
                    gallery.journeys.push(journey);
                }
            }
            ensure!(
                pending.is_empty(),
                "Missing visual journeys for {pending:?}"
            );
        }
    }
    if !run.screenshots.is_empty() {
        if !verify {
            create_dirs(dir)?;
        }
        let journey = Journey {
            platform: run.settings.platform,
            feature: run.task.feature.clone(),
            flow: run.task.flow.clone(),
            title: run
                .story
                .clone()
                .or_else(|| run.task.goal.clone())
                .unwrap_or_else(|| run.task.flow.clone()),
            source_id: source.into(),
            status: status.into(),
            frames: run.screenshots.clone(),
            checks: run
                .selected
                .iter()
                .map(|n| {
                    let fact = &run.facts[n - 1];
                    (fact.visit, fact.expect.clone())
                })
                .collect(),
        };
        gallery.journeys.push(journey);
    }
    if !gallery.journeys.is_empty() {
        gallery.render(dir, product, product.map(|_| "main.yaml"), verify)?;
    }
    Ok(())
}

pub fn combine(archives: &[PathBuf], spec: Option<&Path>, out: &Path) -> Result<()> {
    ensure!(!out.try_exists()?, "Choose a new review directory");
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let product = crate::seed(spec)?;
    // Link back when the review is stored inside its product package. Never
    // embed workstation paths or copy private sections of the input product.
    let spec_link = if let Some(path) = spec {
        let entry = if path.is_dir() {
            path.join("main.yaml")
        } else {
            path.to_owned()
        };
        (entry.canonicalize()? == parent.canonicalize()?.join("main.yaml"))
            .then_some("../main.yaml")
    } else {
        None
    };
    let tmp = tempfile::tempdir_in(parent)?;
    create_dirs(tmp.path())?;
    let mut seen = BTreeSet::new();
    let mut gallery = Gallery {
        product: product
            .as_ref()
            .map(|s| s["product"]["name"].text().to_owned())
            .unwrap_or_default(),
        journeys: vec![],
    };
    for base in archives {
        let file = read_gallery(base)?;
        if gallery.product.is_empty() {
            gallery.product = file.product.clone();
        }
        ensure!(
            gallery.product == file.product,
            "Cannot combine different products"
        );
        for journey in file.journeys {
            check_data(&journey, base, tmp.path(), false)?;
            if seen.insert((
                journey.key(),
                journey.source_id.clone(),
                journey.frames[0].captured_ms,
            )) {
                gallery.journeys.push(journey);
            }
        }
    }
    ensure!(!gallery.journeys.is_empty(), "No captured journeys");
    gallery.render(tmp.path(), product.as_ref(), spec_link, false)?;
    ensure!(
        !out.try_exists()?,
        "Review directory appeared during export"
    );
    fs::rename(tmp.path(), out)?;
    println!(
        "{} journeys | {}",
        gallery.journeys.len(),
        out.join("review.html").display()
    );
    Ok(())
}

impl Frame {
    pub fn saved(&self) -> bool {
        self.sha256.is_some()
    }
}

// Associate a later capture only with the same named trace and an unambiguous
// action. The viewer labels the related spec separately from this run's facts.
fn match_step(trace: &Value, doc: &Value, node: &crate::task::Node) -> Option<usize> {
    let mut matches = trace["visits"]
        .items()
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| {
            let id = &pair[1]["via"]["control"];
            id.is_string()
                && doc["screens"][pair[0]["screen"].text()]["controls"]
                    .items()
                    .iter()
                    .any(|c| c["id"] == *id && c["label"] == node.label && c["role"] == node.role)
        });
    let (i, _) = matches.next()?;
    matches.next().is_none().then_some(i + 2)
}

// The same control can be reached from different tabs. Require a matching
// heading or selection before reusing the spec's name for the starting view.
fn same_start(visit: &Visit, screen: &Value) -> bool {
    let heading = visit.nodes.iter().find(|n| n.role == "heading");
    let selected = visit
        .nodes
        .iter()
        .find(|n| n.states.contains(&crate::task::State::Selected));
    (heading.is_some() || selected.is_some())
        && heading.is_none_or(|n| {
            screen["regions"]
                .items()
                .iter()
                .any(|r| r["contents"] == "heading" && r["name"] == n.label)
        })
        && selected.is_none_or(|n| {
            screen["controls"].items().iter().any(|c| {
                c["role"] == n.role
                    && c["label"] == n.label
                    && c["value"].text().split(", ").any(|v| v == "selected")
            })
        })
}

fn applies_to_visit(check: &Value, prefix: &str, anchored: bool) -> bool {
    // A visit-specific result must not appear on an earlier screen just
    // because another step in the same flow was mapped to that screen.
    let mut scoped = false;
    for link in check["links"].items() {
        let url = link.as_str().unwrap_or_else(|| link["url"].text());
        if url.starts_with(prefix) {
            return true;
        }
        scoped |= url.starts_with("observations/obs-") && url.contains(".json#/");
    }
    anchored && !scoped
}

fn spec_details(
    spec: &Value,
    trace: &Value,
    index: Option<usize>,
    journey: &Journey,
) -> Vec<Value> {
    let mut details = vec![];
    let Some(index) = index else { return details };
    let prefix = format!(
        "observations/{}.json#/{}/",
        trace["source_id"].text(),
        index - 1
    );
    let mappings = trace["implements"].obj();
    let at_result = mappings.values().any(|m| m["inspect"] == index);
    let other_platform = match journey.platform {
        Platform::Web => "seen.ios.",
        Platform::Ios => "seen.web.",
    };
    // A second platform can add an observed check to a shared flow without
    // mapping its authored steps. The check's own link still names a visit.
    let extra = (!mappings.contains_key(&journey.flow)).then_some(&journey.flow);
    for id in mappings.keys().chain(extra) {
        let mapping = &trace["implements"][id];
        let anchored = (!at_result || mapping["inspect"] == index)
            && mapping.obj().values().any(|n| n == index);
        if !anchored && *id != journey.flow {
            continue;
        }
        for (feature, section) in spec["features"].obj() {
            if let Some(flow) = section["flows"].get(id) {
                let checks: Vec<_> = flow["checks"]
                    .obj()
                    .iter()
                    .filter(|(key, check)| {
                        !key.starts_with(other_platform)
                            && applies_to_visit(check, &prefix, anchored)
                    })
                    .map(|(_, c)| c.as_str().unwrap_or_else(|| c["expect"].text()))
                    .collect();
                if !anchored && checks.is_empty() {
                    continue;
                }
                details
                    .push(json!({"id":id,"feature":feature,"story":flow["story"],"checks":checks}));
            }
        }
    }
    details
}

fn present(j: &Journey, visits: &[Visit], spec: &Value) -> Value {
    let platform = j.platform.id();
    let trace = j.trace(spec);
    let doc = &spec["platforms"][platform]["document"];
    let exact = trace["source_id"] == j.source_id;
    let mut steps = vec![];
    for (i, visit) in visits.iter().enumerate() {
        let action = i.checked_sub(1).and_then(|before| {
            let target = visit.via?.target()?;
            visits[before].nodes.get(target - 1)
        });
        let reference = if exact
            || (i == 0
                && !trace.is_null()
                && same_start(visit, &doc["screens"][trace["visits"][0]["screen"].text()])
                && visits
                    .get(1)
                    .and_then(|v| v.via?.target())
                    .and_then(|n| match_step(trace, doc, &visit.nodes[n - 1]))
                    == Some(2))
        {
            Some(i + 1)
        } else {
            action.and_then(|n| match_step(trace, doc, n))
        };
        let related = spec_details(spec, trace, reference, j);
        let title = reference
            .and_then(|r| trace["visits"].get(r - 1))
            .and_then(|v| doc["screens"][v["screen"].text()]["title"].as_str());
        let heading = visit.nodes.iter().find(|n| n.role == "heading");
        let selected: Vec<_> = visit
            .nodes
            .iter()
            .filter(|n| n.states.contains(&crate::task::State::Selected))
            .map(|n| &n.label)
            .collect();
        let first_heading = heading.map(|n| n.label.as_str());
        let selection = selected.first().map(|s| s.as_str());
        let fallback = match j.platform {
            Platform::Ios => selection.or(first_heading),
            Platform::Web => first_heading.or(selection),
        }
        .or_else(|| {
            visit
                .nodes
                .iter()
                .find(|n| n.field())
                .map(|n| n.label.as_str())
        });
        // Auto-generated screen names can come from a footer heading.
        let title = title
            .filter(|t| {
                exact
                    && *t != spec["product"]["name"].text()
                    && !visit
                        .nodes
                        .iter()
                        .filter(|n| n.role == "heading")
                        .skip(1)
                        .any(|n| n.label == *t)
            })
            .or(fallback)
            .unwrap_or("Screen");
        let arrival = match visit.via {
            Some(Decision::Fill { .. }) => "Fill",
            Some(Decision::Click { .. }) if matches!(j.platform, Platform::Ios) => "Tap",
            Some(Decision::Click { .. }) => "Click",
            Some(Decision::Wait) => "Wait",
            _ if i == 0 => "Start",
            _ => "Refresh",
        };
        let changes: Vec<_> = j
            .checks
            .iter()
            .filter_map(|(r, c)| (*r == i + 1).then_some(c))
            .collect();
        let frame = &j.frames[i];
        let mut step = json!({
            "time":frame.captured_ms, "image":frame.sha256,"target":frame.target,
            "title":title,
            "heading":heading.map(|n|&n.label), "selected":selected, "arrival":arrival,
            "action":action,"checks":changes,"related":related
        });
        if let Some(Omission::NativeMenu) = frame.omitted {
            step["menu"] = json!(visit.nodes);
        }
        steps.push(step);
    }
    json!({"key":j.key(),"title": if j.retained(spec) { trace["title"].as_str().unwrap_or(&j.title) } else { &j.title },"feature":j.feature,
        "flow":j.flow,"platform":platform,"source":j.source_id,"exact":exact,"status":j.status,"steps":steps})
}

impl Gallery {
    fn render(
        &self,
        dir: &Path,
        spec: Option<&Value>,
        spec_link: Option<&str>,
        verify: bool,
    ) -> Result<()> {
        let mut flows = Vec::new();
        for journey in &self.journeys {
            let visits = check_data(journey, dir, dir, verify)?;
            flows.push(present(journey, &visits, spec.unwrap_or(&Value::Null)));
        }
        file(&dir.join("visuals.json"), &json_bytes(self)?, verify)?;
        // Only the data files are part of an offline replay. Presentation can
        // change between releases without invalidating an archived recording.
        if verify {
            ensure!(
                dir.join("review.html").is_file(),
                "Missing screenshot viewer"
            );
        } else {
            let data = json!({"product":self.product, "flows":flows, "specLink":spec_link});
            let html = include_str!("../review.html").replace(
                "__EXPLORER_DATA__",
                &data.to_string().replace('<', "\\u003c"),
            );
            spec::atomic_write(&dir.join("review.html"), html.as_bytes())?;
        }
        Ok(())
    }
}
