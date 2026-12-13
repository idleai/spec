use super::{
    Fields, Usage, delay,
    guide::Guide,
    inventory::{Size, Targets},
    limited, private_url,
};
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{Value, json};
use std::{sync::LazyLock, time::Duration};

pub const PROMPT: &str = include_str!("../../prompts/screen.md");
pub fn revision() -> String {
    format!("screen-3.{}", &super::hash(PROMPT.trim().as_bytes())[..12])
}

pub fn bounded(v: &Value) -> Result<String> {
    static PAYLOAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)https?://|data:(?:image|application)|[a-z0-9+/=_-]{100,}").unwrap()
    });
    static MASKS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
        (r"\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b","[email address]"),
        (r"(?:\+\d{1,3}[\s.-]?)?\(\d{3}\)[\s.-]?\d{3}[\s.-]\d{4}\b","[phone number]"),
        (r"\b((?:Visa(?: Debit| Credit)?|Mastercard|Amex|credit card|debit card|card)(?:\s+ending(?:\s+in)?)?(?:\s*[•*×…]{2,})?)\s*\d{4}\b","${1} [last four digits]"),
        (r"\b((?:verification code|one-time (?:passcode|code|password)|OTP)(?:\s+(?:is|reads|shows))?\s*[:=]?\s+)\d{4,8}\b","${1}[verification code]"),
        (r"\b((?:order|booking|itinerary|reservation|transfer|transaction)\s*(?:(?:number|reference|ID)\b[\s:#-]*|#\s*))\d{6,20}\b","${1}[reference]")
    ].into_iter().map(|(r,s)|(Regex::new(&format!("(?i){r}")).unwrap(),s)).collect()
    });
    let s = v.text().trim();
    ensure!(
        (1..=650).contains(&s.chars().count()),
        "Expected 1 to 650 characters of visible text"
    );
    let mut clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(
        !PAYLOAD.is_match(&clean),
        "Non-semantic payload in visual contract"
    );
    for (re, replacement) in MASKS.iter() {
        clean = re.replace_all(&clean, *replacement).into_owned();
    }
    Ok(clean)
}

fn exact(row: &Value, fields: &[&str]) -> Result<()> {
    ensure!(
        row.is_object()
            && row.obj().len() == fields.len()
            && fields.iter().all(|field| row.has(field)),
        "Missing or extra field in visual contract"
    );
    Ok(())
}

pub fn contract(mut view: Value, targets: &Targets) -> Result<Value> {
    static ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[a-z][a-z0-9]*(-[a-z0-9]+)*$").unwrap());
    exact(
        &view,
        &[
            "title", "actor", "intent", "state", "regions", "controls", "checks", "targets",
            "unknowns",
        ],
    )?;
    for field in ["title", "actor", "intent", "state"] {
        view[field] = json!(bounded(&view[field])?);
    }
    for (key, fields) in [
        (
            "regions",
            &["id", "name", "parent", "bounds", "placement", "contents"][..],
        ),
        (
            "controls",
            &[
                "id",
                "label",
                "role",
                "region",
                "placement",
                "appearance",
                "value",
                "action",
            ][..],
        ),
        ("checks", &["ref", "given", "probe", "expect"][..]),
    ] {
        let rows = view[key]
            .as_array_mut()
            .context("Expected a list of observations")?;
        ensure!(
            rows.len() <= 80 && (key == "controls" || !rows.is_empty()),
            "Invalid {key} in visual contract"
        );
        for row in rows {
            exact(row, fields)?;
            for &f in fields {
                let v = &row[f];
                match f {
                    "bounds" => ensure!(
                        v.is_null()
                            || (v.items().len() == 4
                                && v.items()
                                    .iter()
                                    .all(|n| n.as_u64().is_some_and(|n| n <= 100))),
                        "Invalid bounds"
                    ),
                    "id" | "region" | "parent" | "ref" => ensure!(
                        v.text().len() <= 96 && ID.is_match(v.text()),
                        "Invalid visual ID"
                    ),
                    "value" if v.is_null() => {}
                    "value" if v.is_string() && v.text().trim().is_empty() => {
                        row[f] = json!("Empty")
                    }
                    _ => row[f] = json!(bounded(v)?),
                }
            }
        }
    }
    crate::surface::screen("observation", &view)
        .map_err(|_| anyhow::anyhow!("Invalid region hierarchy, bounds or check reference"))?;
    ensure!(
        !view["controls"]
            .items()
            .iter()
            .any(|c| c["region"] == "viewport")
            && !view["checks"]
                .items()
                .iter()
                .any(|c| c["ref"] == "viewport"),
        "Expected a visible region or control"
    );
    ensure!(
        view["targets"].is_object()
            && view["targets"].obj().len() == targets.len()
            && targets.keys().all(|k| view["targets"].has(k)),
        "Omitted or invented hotspot"
    );
    for value in view["targets"].obj().values() {
        ensure!(
            value.is_null() || view["controls"].items().iter().any(|c| c["id"] == *value),
            "Hotspot references an unknown control"
        );
    }
    let questions = view["unknowns"]
        .as_array_mut()
        .context("Missing implementation questions")?;
    ensure!(questions.len() <= 20, "Too many implementation questions");
    for q in questions {
        *q = json!(bounded(q)?);
    }
    Ok(view)
}

pub struct Vision {
    pub base: String,
    pub model: String,
    pub settings: Value,
    pub usage: Usage,
    client: Client,
}

impl Vision {
    pub fn new(base: &str, model: &str) -> Result<Self> {
        let url = private_url(base)?;
        ensure!(
            matches!(url.scheme(), "http" | "https"),
            "Expected a local inference endpoint"
        );
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(300))
            .build()?;
        Ok(Self {
            base: base.trim_end_matches('/').into(),
            model: model.into(),
            client,
            usage: Usage::default(),
            settings: json!({"temperature":0.65,"max_tokens":8192,"reasoning_effort":"xhigh","response_format":{"type":"json_object"}}),
        })
    }

    pub(super) fn parse(&self, data: &[u8], targets: &Targets, guide: &Guide) -> Result<Value> {
        let envelope: Value = serde_json::from_slice(data).context("Invalid response JSON")?;
        self.usage.add("http_responses", 1);
        let usage = &envelope["usage"];
        for key in ["prompt_tokens", "completion_tokens", "reasoning_tokens"] {
            if let Some(n) = usage[key]
                .as_u64()
                .or_else(|| usage["completion_tokens_details"][key].as_u64())
            {
                self.usage.add(key, n);
            }
        }
        let choice = &envelope["choices"][0];
        ensure!(
            choice["finish_reason"] != "length",
            "Model truncated the visual contract"
        );
        let mut content = choice["message"]["content"].text().trim();
        for fence in ["```", "~~~"] {
            if let Some(s) = content
                .strip_prefix(fence)
                .and_then(|s| s.strip_suffix(fence))
            {
                content = s
                    .strip_prefix("json")
                    .or_else(|| s.strip_prefix("JSON"))
                    .unwrap_or(s)
                    .trim();
                break;
            }
        }
        let mut result = contract(
            serde_json::from_str(content).context("Invalid visual contract JSON")?,
            targets,
        )?;
        for k in targets.keys() {
            if !guide.details.contains(k) {
                result["targets"][k] = Value::Null;
            }
        }
        if !guide.has_frame {
            for r in result["regions"].as_array_mut().unwrap() {
                r["bounds"] = Value::Null;
            }
        }
        Ok(result)
    }

    pub fn analyze(
        &self,
        body: &[u8],
        mime: &str,
        targets: &Targets,
        size: Option<Size>,
    ) -> Result<Value> {
        let guide = Guide::new(body, mime, targets, size)?;
        let mut payload = self.settings.clone();
        payload["model"] = json!(self.model);
        payload["messages"] = json!([{"role":"user","content":guide.parts}]);
        for n in 0..3 {
            self.usage.add("http_attempts", 1);
            let response = self
                .client
                .post(format!("{}/chat/completions", self.base))
                .header("Cache-Control", "no-store")
                .json(&payload)
                .send();
            let Ok(response) = response else {
                ensure!(
                    n < 2,
                    "Local inference connection failure after three attempts"
                );
                delay(n, None)?;
                continue;
            };
            let code = response.status().as_u16();
            if !response.status().is_success() {
                ensure!(
                    n < 2 && matches!(code, 408 | 429 | 500 | 502 | 503 | 504),
                    "Local inference returned HTTP {code}"
                );
                delay(n, response.headers().get("retry-after"))?;
                continue;
            }
            match limited(response, 1_000_000).and_then(|data| self.parse(&data, targets, &guide)) {
                Ok(result) => return Ok(result),
                Err(e) if n == 2 => bail!("{e} after three attempts"),
                Err(e) => {
                    let parts = payload["messages"][0]["content"].as_array_mut().unwrap();
                    parts.truncate(guide.parts.len());
                    parts.push(json!({"type":"text","text":format!("The previous attempt failed validation ({e}). Return a complete compact JSON object. Use fewer rows for secondary UI. Check IDs and parent references before submitting.")}));
                    delay(n, None)?;
                }
            }
        }
        bail!("Incomplete vision pass")
    }
}
