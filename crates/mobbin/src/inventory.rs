use super::{Capture, Fields, browser, read_json, source::*, vision::bounded};
use anyhow::{Context, Result, ensure};
use indexmap::{IndexMap, IndexSet};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

#[derive(Debug)]
pub struct Selection {
    pub listing: String,
    pub release: Option<String>,
    pub flows: IndexMap<String, Option<usize>>,
    pub screens: Vec<String>,
    pub totals: Value,
    pub origin: &'static str,
}

impl Selection {
    pub fn inventory(data: Value) -> Result<Self> {
        let keys = ["listing", "release", "flows", "screens", "totals"];
        ensure!(
            keys.iter().all(|k| data.has(k)) && data.obj().len() == keys.len(),
            "Release inventory requires listing, release, flows, screens and totals"
        );
        let listing = data["listing"].text();
        listing_info(listing)?;
        let release = uuid(data["release"].text())?.to_owned();
        let ids = |kind: &str| -> Result<Vec<String>> {
            let mut seen = HashSet::new();
            data[kind]
                .as_array()
                .context("Inventory must list IDs explicitly")?
                .iter()
                .map(|v| {
                    let id = uuid(v.text())?;
                    ensure!(seen.insert(id), "Duplicate ID in release inventory");
                    Ok(id.to_string())
                })
                .collect()
        };
        let screens = ids("screens")?;
        let flows = ids("flows")?;
        ensure!(!screens.is_empty(), "Release has no screens to analyze");
        let totals = &data["totals"];
        ensure!(
            totals.is_null() || *totals == json!({"flows":flows.len(),"screens":screens.len()}),
            "IDs fail to reconcile with release totals"
        );
        Ok(Self {
            listing: listing.into(),
            release: Some(release),
            flows: flows.into_iter().map(|s| (s, None)).collect(),
            screens,
            totals: totals.clone(),
            origin: if totals.is_null() {
                "references"
            } else {
                "supplied release inventory"
            },
        })
    }
}

type Ranked = (String, IndexMap<String, Option<usize>>);
fn ranked(
    path: &Path,
    product: Option<&str>,
    platform: &str,
    listing: Option<&str>,
) -> Result<Ranked> {
    let side = if platform == "web" { "web" } else { "mobile" };
    let mut matches = vec![];
    for row in csv::Reader::from_path(path)?.deserialize::<HashMap<String, String>>() {
        let row = row?;
        let field = |key: &str| row.get(key).map(String::as_str).unwrap_or("");
        let url = field(&format!("{side}_listing_url"));
        if listing.is_some_and(|s| s == url)
            || product.is_some_and(|p| field("product").to_lowercase() == p.to_lowercase())
        {
            let mut flows = IndexMap::new();
            for col in [side, "support", "paired_support"] {
                let reference = field(&format!("{col}_flow_url"));
                if field(&format!("{col}_platform")).eq_ignore_ascii_case(platform)
                    && !reference.is_empty()
                {
                    flows.insert(
                        ref_id("flows", reference)?,
                        Some(field(&format!("{col}_screens")).parse()?),
                    );
                }
            }
            matches.push((url.to_owned(), flows));
        }
    }
    if let Some(url) = listing
        && matches.is_empty()
    {
        return Ok((url.into(), IndexMap::new()));
    }
    ensure!(
        matches.len() == 1,
        "Product must match one name in the ranked CSV"
    );
    Ok(matches.pop().unwrap())
}

pub fn select(args: &Capture, source: &impl Source) -> Result<Selection> {
    let explicit = !args.flow.is_empty() || !args.screen.is_empty();
    if let Some(path) = &args.inventory {
        ensure!(
            !explicit && args.release.is_none() && args.browser_cdp.is_none(),
            "A release inventory already defines the input set"
        );
        return Selection::inventory(if path == Path::new("-") {
            serde_json::from_reader(std::io::stdin().lock())?
        } else {
            read_json(path)?
        });
    }
    let (listing, mut flows) = if let Some(p) = &args.product {
        ranked(&args.csv, Some(p), &args.platform, None)?
    } else {
        (
            args.listing.clone().context("Expected a listing")?,
            IndexMap::new(),
        )
    };
    let (platform, _) = listing_info(&listing)?;
    if let Some(r) = &args.release {
        uuid(r)?;
    }
    if let Some(cdp) = args
        .browser_cdp
        .clone()
        .or_else(|| std::env::var("MOBBIN_BROWSER_CDP").ok())
        .filter(|s| !s.is_empty())
    {
        ensure!(!explicit, "Browser tabs define the entire selection");
        return browser::enumerate(&listing, args.release.as_deref(), &cdp, source);
    }
    if !explicit {
        let pilot = args
            .csv
            .with_file_name("pilot")
            .join(format!("{}-references.json", slug(&listing)));
        if pilot.is_file() {
            let saved = Selection::inventory(read_json(&pilot)?)?;
            if saved.listing == listing && (args.release.is_none() || args.release == saved.release)
            {
                return Ok(saved);
            }
        }
        if args.listing.is_some() && args.csv.is_file() {
            flows = ranked(&args.csv, None, platform, Some(&listing))?.1;
        }
    }
    for f in &args.flow {
        flows.entry(ref_id("flows", f)?).or_insert(None);
    }
    let screens = args
        .screen
        .iter()
        .map(|s| ref_id("screens", s))
        .collect::<Result<IndexSet<_>>>()?;
    ensure!(
        !flows.is_empty() || !screens.is_empty(),
        "Listing needs a release browser session or flow/screen references"
    );
    Ok(Selection {
        listing,
        release: args.release.clone(),
        flows,
        screens: screens.into_iter().collect(),
        totals: Value::Null,
        origin: "references",
    })
}

// Coordinates use fixed point (five decimal places) for stable equality and target ordering.
pub type Rect = [u32; 4];
pub type Targets = IndexMap<String, Rect>;
pub type Size = (u32, u32);

#[derive(Default)]
pub struct Media {
    pub url: String,
    pub size: Option<Size>,
    pub targets: Targets,
}

fn hotspot(rec: &Value) -> Option<Rect> {
    let mut coords = [0; 4];
    for (i, key) in ["hotspotX", "hotspotY", "hotspotWidth", "hotspotHeight"]
        .iter()
        .enumerate()
    {
        let n = rec[*key].as_f64()?;
        if !(0.0..=1.0).contains(&n) || (i > 1 && n == 0.0) {
            return None;
        }
        coords[i] = (n * 100_000.).round_ties_even() as u32;
    }
    Some(coords)
}

pub struct Front {
    pub product: String,
    pub platform: String,
    pub app: String,
    pub release: String,
    pub media: BTreeMap<String, Media>,
    pub flows: Value,
    pub moves: IndexMap<String, Vec<Option<Rect>>>,
}

impl Front {
    pub fn verify(&self, rec: &Value) -> Result<&Self> {
        ensure!(
            rec["appId"] == self.app && rec["platform"] == self.platform,
            "Reference belongs to another app or platform"
        );
        let release = uuid(rec["appVersionId"].text())?;
        ensure!(
            self.release.is_empty() || release == self.release,
            "References span different Mobbin releases"
        );
        Ok(self)
    }
    fn identify(&mut self, rec: &Value) -> Result<()> {
        self.verify(rec)?;
        self.release = rec["appVersionId"].text().into();
        let product = bounded(&rec["appName"])?;
        ensure!(
            self.product.is_empty() || self.product == product,
            "Inconsistent product name"
        );
        self.product = product;
        Ok(())
    }
    fn add(&mut self, sid: &str, rec: &Value) -> Result<()> {
        let media = self.media.entry(sid.into()).or_default();
        media.url = image_url(rec)?.to_owned();
        let dim = |k: &str| {
            rec[k]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .filter(|n| *n > 0)
        };
        if let (Some(w), Some(h)) = (dim("width"), dim("height")) {
            ensure!(
                media.size.is_none_or(|s| s == (w, h)),
                "Inconsistent capture dimensions for a shared screen"
            );
            media.size = Some((w, h));
        }
        Ok(())
    }
    pub fn discover(selection: &Selection, source: &impl Source) -> Result<Self> {
        let (platform, app) = listing_info(&selection.listing)?;
        let mut front = Self {
            product: String::new(),
            platform: platform.into(),
            app: app.into(),
            release: selection.release.clone().unwrap_or_default(),
            media: BTreeMap::new(),
            flows: json!({}),
            moves: IndexMap::new(),
        };
        let mut boxes: HashMap<String, Vec<Rect>> = HashMap::new();
        for (fid, count) in &selection.flows {
            let rec = source.detail("flows", fid)?;
            front.identify(&rec)?;
            let screens = rec["screens"].items();
            ensure!(
                !screens.is_empty() && count.is_none_or(|n| n == screens.len()),
                "Screen count mismatch for flow {fid}"
            );
            let mut ids = vec![];
            let mut moves = vec![];
            for (i, s) in screens.iter().enumerate() {
                let sid = uuid(s["screenId"].text())?;
                front.add(sid, s)?;
                ids.push(sid);
                if i + 1 < screens.len() {
                    let rect = hotspot(s);
                    if let Some(b) = rect {
                        boxes.entry(sid.into()).or_default().push(b);
                    }
                    moves.push(rect);
                }
            }
            front.flows[fid] = json!({"name":bounded(&rec["name"])?,"screens":ids});
            front.moves.insert(fid.clone(), moves);
        }
        ensure!(
            selection.totals.is_null()
                || front.media.keys().all(|id| selection.screens.contains(id)),
            "Flow contains a screen outside the release inventory"
        );
        for sid in &selection.screens {
            if !front.media.contains_key(sid) {
                let rec = source.detail("screens", sid)?;
                front.identify(&rec)?;
                front.add(sid, &rec)?;
            }
        }
        for (id, mut positions) in boxes {
            positions.sort_unstable();
            positions.dedup();
            front.media.get_mut(&id).unwrap().targets = positions
                .into_iter()
                .enumerate()
                .map(|(i, r)| (format!("t{}", i + 1), r))
                .collect();
        }
        ensure!(!front.media.is_empty(), "No screen references found");
        Ok(front)
    }
}
