use crate::source::{Files, Inventory, Unit};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use url::{Host, Url};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Effort {
    Disabled,
    Xhigh,
}

#[derive(Clone, Debug)]
pub struct Batch<'a> {
    pub path: String,
    pub units: Vec<&'a Unit>,
}
impl Batch<'_> {
    pub fn size(&self) -> usize {
        self.units.iter().map(|u| u.last - u.first + 1).sum()
    }
    pub fn payload(
        &self,
        files: &Files,
        product: &Value,
        model: &str,
        feedback: &str,
        effort: Effort,
        catalog: Option<&str>,
    ) -> Value {
        let mut body = format!(
            "Product: {}\nRoles: {}\nFile: {}\n{}",
            product["name"], product["roles"], self.path, feedback
        );
        if let Some(flows) = catalog {
            writeln!(body, "Editable flows and existing checks: {flows}").unwrap();
        }
        for (i, u) in self.units.iter().enumerate() {
            let text = files[&self.path].extract(u.first, u.last);
            writeln!(
                body,
                "\nPART {} | {} | lines {}-{}\n{}",
                i + 1,
                u.symbol,
                u.first,
                u.last,
                text
            )
            .unwrap();
        }
        let prompt = match (catalog, effort) {
            (Some(_), _) => include_str!("behavior.txt"),
            (None, Effort::Xhigh) => include_str!("extract-xhigh.txt"),
            (None, Effort::Disabled) => include_str!("extract.txt"),
        };
        request(model, effort, prompt, body)
    }
}

pub fn request(model: &str, effort: Effort, prompt: &str, body: String) -> Value {
    if effort == Effort::Xhigh {
        return json!({"model":model,"messages":[{"role":"system","content":prompt},{"role":"user","content":body}],
                "reasoning_effort":"xhigh","max_tokens":24576,"response_format":{"type":"json_object"}});
    }
    json!({"model":model,"messages":[{"role":"system","content":prompt},{"role":"user","content":body}],
            "thinking":{"type":"disabled"},"max_tokens":4096,"temperature":0.15,"response_format":{"type":"json_object"}})
}

pub fn batches<'a>(files: &Files, inventory: &'a Inventory, effort: Effort) -> Vec<Batch<'a>> {
    let (unit_limit, byte_limit) = match effort {
        Effort::Disabled => (10, 32_000),
        Effort::Xhigh => (4, 22_000),
    };
    let mut all = vec![];
    for (path, parts) in inventory {
        let mut units = vec![];
        let mut len = 0;
        for u in parts {
            if u.last - u.first + 1 < 8 {
                continue;
            }
            let excerpt = files[path].extract(u.first, u.last);
            // Spend the source study budget on concrete outcomes and decisions.
            // Catalog entries, passive data tables and imports are handled locally.
            if effort == Effort::Xhigh
                && !(["if ", "if(", "case ", "except ", "catch ", "switch "]
                    .iter()
                    .any(|k| excerpt.contains(k))
                    && [
                        "return ", "raise ", "throw ", "yield ", "addReply", "Errorf(", "Write(",
                        "Send(",
                    ]
                    .iter()
                    .any(|k| excerpt.contains(k)))
            {
                continue;
            }
            let n = excerpt.len();
            if !units.is_empty() && (units.len() >= unit_limit || len + n > byte_limit) {
                all.push(Batch {
                    path: path.clone(),
                    units: std::mem::take(&mut units),
                });
                len = 0;
            }
            units.push(u);
            len += n;
        }
        if !units.is_empty() {
            all.push(Batch {
                path: path.clone(),
                units,
            })
        }
    }
    all.sort_by_key(|x| std::cmp::Reverse(x.size()));
    all
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "lowercase")]
pub enum Proposal {
    Flows(Vec<Behavior>),
    Checks(Vec<crate::behavior::Rule>),
    Rules(Vec<crate::synthesis::Rule>),
    Reviews(Vec<crate::synthesis::Review>),
}
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Behavior {
    pub role: String,
    pub story: String,
    pub cases: Vec<(usize, String, String, String)>,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Answer {
    pub proposal: Proposal,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
}
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn key(payload: &Value) -> String {
    digest(payload.to_string().as_bytes())
}

pub struct Inference {
    client: Client,
    endpoint: String,
}
impl Inference {
    pub fn new() -> Result<Self> {
        let path = Path::new("data/inference-url.txt");
        let base = match std::env::var("SPEC_INFERENCE_URL") {
            Ok(url) => url,
            _ if path.is_file() => fs::read_to_string(path)?.trim().to_owned(),
            _ => "http://127.0.0.1:8000/v1".into(),
        };
        let url = Url::parse(&base).context("invalid inference URL")?;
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
            "Use a local inference endpoint without credentials or query parameters"
        );
        Ok(Self {
            client: Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .timeout(Duration::from_secs(780))
                .build()?,
            endpoint: format!("{}/chat/completions", base.trim_end_matches('/')),
        })
    }
    pub fn propose(&self, payload: &Value) -> Result<Answer> {
        let response = self
            .client
            .post(&self.endpoint)
            .json(payload)
            .send()
            .map_err(|e| e.without_url())?;
        if !response.status().is_success() {
            bail!("inference HTTP {}", response.status())
        }
        let mut bytes = vec![];
        response.take(1_000_001).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 1_000_000, "oversized response");
        let obj: Value = serde_json::from_slice(&bytes)?;
        let choice = &obj["choices"][0];
        ensure!(choice["finish_reason"] != "length", "inference truncated");
        let raw = choice["message"]["content"]
            .as_str()
            .context("missing model answer")?
            .trim();
        let text = raw
            .strip_prefix("```json")
            .and_then(|s| s.strip_suffix("```"))
            .unwrap_or(raw);
        Ok(Answer {
            proposal: serde_json::from_str(text)?,
            reasoning_tokens: obj["usage"]["reasoning_tokens"]
                .as_u64()
                .or_else(|| obj["usage"]["completion_tokens_details"]["reasoning_tokens"].as_u64()),
            prompt_tokens: obj["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            completion_tokens: obj["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        })
    }
}
pub fn cache_file(cache: &Path, hash: &str) -> PathBuf {
    cache.join(format!("{hash}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effort_partitions_the_cache_and_keeps_the_original_protocol() {
        let files = Files::new();
        let batch = Batch {
            path: "file".to_owned(),
            units: vec![],
        };
        let product = json!({"name":"test","roles":{"client":"Read things."}});
        let old = batch.payload(
            &files,
            &product,
            "deepseek-v4-flash",
            "",
            Effort::Disabled,
            None,
        );
        let new = batch.payload(
            &files,
            &product,
            "deepseek-v4-flash",
            "",
            Effort::Xhigh,
            None,
        );
        assert_eq!(old["thinking"]["type"], "disabled");
        assert!(new.get("thinking").is_none());
        assert_eq!(new["reasoning_effort"], "xhigh");
        assert_ne!(key(&old), key(&new));
        assert_eq!(old["messages"][1], new["messages"][1]);
    }
}
