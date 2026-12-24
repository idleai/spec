use crate::explore::{Decision, Review, Settings};
use anyhow::{Context, Result, ensure};
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path, time::Duration};
use url::{Host, Url};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Disabled,
    Xhigh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    Decision(Decision),
    Review(Review),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub request_sha256: String,
    pub reply: Reply,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
}

pub trait Model {
    fn complete(&mut self, request: &Value) -> Result<Answer>;
}

/// Selects the sole offered action without inference or endpoint configuration.
pub struct SingleChoice;

impl Model for SingleChoice {
    fn complete(&mut self, request: &Value) -> Result<Answer> {
        let content = request["messages"][1]["content"]
            .as_str()
            .context("Expected navigation request")?;
        let raw = content
            .strip_suffix("\nReturn only JSON.")
            .context("Expected navigation request suffix")?;
        let body: Value = serde_json::from_str(raw).context("Invalid navigation request")?;
        ensure!(
            body["mode"] == "goal"
                && body["goal"]
                    .as_str()
                    .is_some_and(|goal| !goal.trim().is_empty())
                && body["expect"].is_object(),
            "Single-choice requires a goal and exact expectation"
        );
        let choices = body["choices"].as_array().context("Missing choices")?;
        ensure!(
            choices.len() == 1,
            "Single-choice requires exactly one offered action"
        );
        let choice = &choices[0];
        let target = choice["target"]
            .as_u64()
            .and_then(|target| usize::try_from(target).ok())
            .filter(|target| *target > 0)
            .context("Expected a positive integer target")?;
        let decision = match choice["action"].as_str() {
            Some("click") => Decision::Click { target },
            Some("fill") => Decision::Fill { target },
            _ => anyhow::bail!("Single-choice requires an offered click or fill"),
        };
        Ok(Answer {
            request_sha256: digest(&serde_json::to_vec(request)?),
            reply: Reply::Decision(decision),
            prompt_tokens: 0,
            completion_tokens: 0,
            reasoning_tokens: 0,
        })
    }
}

/// Deterministic bounded exploration using the existing traversal menu.
pub struct Discover;

impl Model for Discover {
    fn complete(&mut self, request: &Value) -> Result<Answer> {
        let content = request["messages"][1]["content"]
            .as_str()
            .context("Expected planner request")?;
        let raw = content
            .strip_suffix("\nReturn only JSON.")
            .context("Expected planner request suffix")?;
        let body: Value = serde_json::from_str(raw)?;
        let reply = if let Some(choices) = body["choices"].as_array() {
            ensure!(
                body["mode"] == "explore" && body["goal"].is_null() && body["expect"].is_null(),
                "Discover requires exploration"
            );
            let choice = choices
                .first()
                .context("Discover requires an eligible choice")?;
            ensure!(
                choice["action"] == "click" && choice["role"] == "link",
                "Discover permits only links"
            );
            let target = choice["target"]
                .as_u64()
                .and_then(|target| usize::try_from(target).ok())
                .filter(|target| *target > 0)
                .context("Invalid discover target")?;
            Reply::Decision(Decision::Click { target })
        } else {
            let eligible = body["eligible"]
                .as_array()
                .context("Missing eligible review facts")?;
            let mut facts = Vec::new();
            let mut labels = Vec::new();
            let mut outcomes = Vec::new();
            for fact in eligible {
                let number = fact["number"]
                    .as_u64()
                    .and_then(|number| usize::try_from(number).ok())
                    .filter(|number| *number > 0)
                    .context("Invalid eligible fact")?;
                let role = fact["role"].as_str().context("Missing fact role")?;
                let label = fact["label"].as_str().context("Missing fact label")?;
                let effect = fact["expect"].as_str().context("Missing fact effect")?;
                let outcome = (role, label, effect);
                if facts.contains(&number) || outcomes.contains(&outcome) {
                    continue;
                }
                facts.push(number);
                outcomes.push(outcome);
                if !labels.contains(&label) {
                    labels.push(label);
                }
                if facts.len() == 8 {
                    break;
                }
            }
            let title = format!("Observed {}.", labels.join(", "));
            let story = if crate::task::short(&title) {
                title
            } else {
                format!("Observed {} distinct outcomes.", facts.len())
            };
            Reply::Review(Review {
                story,
                reached: !facts.is_empty(),
                facts,
            })
        };
        Ok(Answer {
            request_sha256: digest(&serde_json::to_vec(request)?),
            reply,
            prompt_tokens: 0,
            completion_tokens: 0,
            reasoning_tokens: 0,
        })
    }
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn request(settings: &Settings, prompt: &str, body: Value) -> Value {
    let mut payload = json!({
        "model":settings.model,
        "messages":[
            {"role":"system","content":prompt.replace("\r\n","\n")},
            {"role":"user","content":format!("{body}\nReturn only JSON.")}
        ],
        "response_format":{"type":"json_object"}
    });
    match settings.effort {
        Effort::Disabled => {
            payload["thinking"] = json!({"type":"disabled"});
            payload["temperature"] = json!(0.15);
            payload["max_tokens"] = json!(1024);
        }
        Effort::Xhigh => {
            payload["reasoning_effort"] = json!("xhigh");
            payload["max_tokens"] = json!(8192);
        }
    }
    payload
}

pub fn local_base(base: &str) -> Result<String> {
    let url = Url::parse(base).map_err(|_| anyhow::anyhow!("Invalid local endpoint"))?;
    let local = match url.host() {
        Some(Host::Domain("localhost")) => true,
        Some(Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_unique_local() || ip.is_loopback(),
        _ => false,
    };
    ensure!(
        local
            && matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Expected a local endpoint without credentials or query parameters"
    );
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn client(seconds: u64) -> Result<Client> {
    Ok(Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(seconds))
        .build()?)
}

fn read_json(input: impl Read, limit: u64) -> Result<Value> {
    let mut bytes = vec![];
    input.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "Oversized response");
    Ok(serde_json::from_slice(&bytes)?)
}

pub struct Inference {
    http: Client,
    endpoint: String,
}

impl Inference {
    pub fn new(base: Option<String>) -> Result<Self> {
        let file = Path::new("data/inference-url.txt");
        let base = match base.or_else(|| std::env::var("SPEC_INFERENCE_URL").ok()) {
            Some(base) => base,
            None if file.is_file() => fs::read_to_string(file)?.trim().to_owned(),
            None => "http://127.0.0.1:8000/v1".into(),
        };
        Ok(Self {
            http: client(300)?,
            endpoint: format!("{}/chat/completions", local_base(&base)?),
        })
    }
}

impl Model for Inference {
    fn complete(&mut self, request: &Value) -> Result<Answer> {
        let response = self
            .http
            .post(&self.endpoint)
            .json(request)
            .header("Cache-Control", "no-store")
            .send()
            .map_err(|e| e.without_url())?;
        ensure!(
            response.status().is_success(),
            "Inference HTTP {}",
            response.status()
        );
        let data = read_json(response, 1_000_000)?;
        let choice = &data["choices"][0];
        ensure!(choice["finish_reason"] == "stop", "Incomplete model answer");
        let raw = choice["message"]["content"]
            .as_str()
            .context("Missing answer")?
            .trim();
        let text = raw
            .strip_prefix("```json")
            .and_then(|s| s.strip_suffix("```"))
            .unwrap_or(raw);
        let usage = &data["usage"];
        Ok(Answer {
            request_sha256: digest(&serde_json::to_vec(request)?),
            reply: serde_json::from_str(text).context("Invalid explorer answer")?,
            prompt_tokens: usage["prompt_tokens"].as_u64().unwrap_or(0),
            completion_tokens: usage["completion_tokens"].as_u64().unwrap_or(0),
            reasoning_tokens: usage["reasoning_tokens"]
                .as_u64()
                .or_else(|| usage["completion_tokens_details"]["reasoning_tokens"].as_u64())
                .unwrap_or(0),
        })
    }
}
