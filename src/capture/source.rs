//! The source boundary keeps signed URLs and response bodies out of all reports.
use super::{Fields, Usage, delay, limited};
use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Duration,
};

pub const UID: &str = r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}";
const CDNS: [&str; 2] = ["bytescale.mobbin.com", "cdn.mobbin.com"];

pub fn uuid(key: &str) -> Result<&str> {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{UID}$")).unwrap());
    ensure!(RE.is_match(key), "Expected a canonical Mobbin UUID");
    Ok(key)
}
pub fn reference(kind: &str, key: &str) -> String {
    format!("https://mobbin.com/explore/{kind}/{key}")
}
pub fn mobbin(url: &str) -> Result<Url> {
    let u = Url::parse(url)?;
    ensure!(
        u.scheme() == "https"
            && u.host_str() == Some("mobbin.com")
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none(),
        "Expected a Mobbin URL"
    );
    Ok(u)
}
pub fn ref_id(kind: &str, s: &str) -> Result<String> {
    if uuid(s).is_ok() {
        return Ok(s.into());
    }
    let u = mobbin(s)?;
    let path = u.path().trim_end_matches('/');
    let path = path.strip_prefix("/explore").unwrap_or(path);
    Ok(uuid(
        path.strip_prefix(&format!("/{kind}/"))
            .context("Expected a Mobbin reference")?,
    )?
    .into())
}
pub fn listing_info(url: &str) -> Result<(&str, &str)> {
    static LISTING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"^https://mobbin\.com/apps/[\w-]+-(web|ios)-({UID})/?$"
        ))
        .unwrap()
    });
    let ids = LISTING
        .captures(url)
        .context("Expected a canonical Mobbin web or iOS app listing")?;
    Ok((ids.get(1).unwrap().as_str(), ids.get(2).unwrap().as_str()))
}
pub fn slug(listing: &str) -> &str {
    let last = listing.trim_end_matches('/').rsplit('/').next().unwrap();
    &last[..last.len() - 37]
}

pub trait Source: Sync {
    fn detail(&self, kind: &str, key: &str) -> Result<Value>;
    fn image(&self, url: &str) -> Result<(Vec<u8>, String)>;
    fn usage(&self) -> Value {
        serde_json::json!({})
    }
}

#[derive(Debug)]
pub struct HttpStatus(pub u16);
impl std::fmt::Display for HttpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Mobbin returned HTTP {}", self.0)
    }
}
impl std::error::Error for HttpStatus {}

pub struct PublicSource {
    http: Client,
    agent: String,
    robots: Mutex<HashMap<String, String>>,
    usage: Usage,
}

// Request metrics must never include an identifier, media URL or query string.
pub(super) fn request_kind(url: &Url) -> &'static str {
    if url.path() == "/robots.txt" {
        "robots"
    } else if url.host_str() != Some("mobbin.com") {
        "screen_media"
    } else if url.path().contains("/flows/") {
        "flow_details"
    } else if url.path().contains("/screens/") {
        "screen_details"
    } else {
        "other"
    }
}

impl PublicSource {
    pub fn new() -> Result<Self> {
        let agent = std::env::var("MOBBIN_USER_AGENT")
            .unwrap_or_else(|_| "SpecProductfront/1.0 (in-memory product spec research)".into());
        let http = Client::builder()
            .user_agent(&agent)
            .timeout(Duration::from_secs(35))
            .redirect(Policy::none())
            .build()?;
        Ok(Self {
            agent,
            http,
            robots: Mutex::default(),
            usage: Usage::default(),
        })
    }

    fn request(&self, url: &Url, limit: u64) -> Result<(Vec<u8>, String)> {
        let mut next = url.clone();
        for _ in 0..6 {
            let kind = request_kind(&next);
            for n in 0..3 {
                self.usage.add(kind, 1);
                let Ok(response) = self
                    .http
                    .get(next.clone())
                    .header("Cache-Control", "no-store")
                    .send()
                else {
                    ensure!(n < 2, "Mobbin connection failed after three attempts");
                    delay(n, None)?;
                    continue;
                };
                let code = response.status().as_u16();
                if response.status().is_redirection() {
                    let location = response
                        .headers()
                        .get("location")
                        .and_then(|h| h.to_str().ok())
                        .context("Missing redirect target")?;
                    let new = next.join(location)?;
                    ensure!(
                        new.origin() == url.origin()
                            && new.username().is_empty()
                            && new.password().is_none(),
                        "Source redirected to another origin"
                    );
                    next = new;
                    break;
                }
                if !response.status().is_success() {
                    if n == 2 || !matches!(code, 408 | 429 | 500 | 502 | 503 | 504) {
                        return Err(HttpStatus(code).into());
                    }
                    delay(n, response.headers().get("retry-after"))?;
                    continue;
                }
                let mime = response
                    .headers()
                    .get("content-type")
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or("")
                    .split(';')
                    .next()
                    .unwrap()
                    .trim()
                    .to_lowercase();
                return Ok((limited(response, limit)?, mime));
            }
        }
        bail!("Too many Mobbin redirects")
    }

    fn get(&self, url: &str, limit: u64) -> Result<(Vec<u8>, String)> {
        let u = Url::parse(url)?;
        let host = u.host_str().context("Missing source origin")?;
        ensure!(
            u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && u.port().is_none()
                && (host == "mobbin.com" || CDNS.contains(&host)),
            "Unexpected Mobbin source origin"
        );
        {
            let mut cache = self.robots.lock().unwrap();
            if !cache.contains_key(host) {
                let body = match self.request(&u.join("/robots.txt")?, 512_000) {
                    Ok((bytes, _)) => String::from_utf8_lossy(&bytes).into_owned(),
                    Err(e)
                        if matches!(
                            e.downcast_ref::<HttpStatus>(),
                            Some(HttpStatus(400 | 404 | 410))
                        ) =>
                    {
                        String::new()
                    }
                    Err(e) => return Err(e),
                };
                cache.insert(host.to_owned(), body);
            }
            let agent = self.agent.split([' ', '/']).next().unwrap();
            ensure!(
                robotstxt::DefaultMatcher::default().one_agent_allowed_by_robots(
                    &cache[host],
                    agent,
                    url
                ),
                "Mobbin robots.txt excludes this reference"
            );
        }
        self.request(&u, limit)
    }
}

impl Source for PublicSource {
    fn detail(&self, kind: &str, key: &str) -> Result<Value> {
        let (bytes, mime) = self.get(&reference(kind, uuid(key)?), 12_000_000)?;
        ensure!(mime == "text/html", "Expected a public Mobbin detail page");
        record(
            std::str::from_utf8(&bytes)?,
            kind.trim_end_matches('s'),
            key,
        )
    }
    fn image(&self, url: &str) -> Result<(Vec<u8>, String)> {
        ensure!(
            CDNS.contains(&Url::parse(url)?.host_str().unwrap_or("")),
            "Unexpected screen image origin"
        );
        let (bytes, mime) = self.get(url, 18_000_000)?;
        ensure!(
            matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") && !bytes.is_empty(),
            "Expected a supported image"
        );
        Ok((bytes, mime))
    }
    fn usage(&self) -> Value {
        self.usage.snapshot()
    }
}

fn first_json(text: &str) -> Option<Value> {
    serde_json::Deserializer::from_str(text)
        .into_iter::<Value>()
        .next()?
        .ok()
}

pub(super) fn record(html: &str, kind: &str, key: &str) -> Result<Value> {
    let mut data = String::new();
    for chunk in html.split("self.__next_f.push(").skip(1) {
        if let Some(row) = first_json(chunk)
            && row.items().len() == 2
            && row[0] == 1
        {
            data += row[1].text();
        }
    }
    let marker = format!("\"{kind}\":");
    for (offset, _) in data.match_indices(&marker) {
        if let Some(value) = first_json(&data[offset + marker.len()..])
            && value["id"] == key
        {
            return Ok(value);
        }
    }
    Err(anyhow!("Public {kind} did not expose the requested record"))
}

pub fn image_url(record: &Value) -> Result<&str> {
    let sources = &record["screenCdnImgSources"];
    sources["srcSet"]
        .items()
        .iter()
        .filter_map(|v| {
            let width = v["descriptor"]
                .text()
                .strip_suffix('w')?
                .parse::<u32>()
                .ok()?;
            Some((width.abs_diff(1440), v["url"].as_str()?))
        })
        .min_by_key(|p| p.0)
        .map(|p| p.1)
        .or_else(|| sources["src"].as_str())
        .context("Missing screen media")
}
