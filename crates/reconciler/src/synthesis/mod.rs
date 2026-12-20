//! Reconcile product decisions across implementations. A first pass proposes
//! generalizations. Only an independently challenged rule may enter the YAML.
mod context;
mod publish;
mod typed;
use crate::{
    learn::{Responses, Settings, Stats},
    model::{self, Answer, Inference, Proposal},
    search::Outcome,
    source::{Files, Inventory},
};
use anyhow::{Result, ensure};
use context::Topic;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NewFlow {
    id: String,
    role: String,
    story: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    id: String,
    when: String,
    expect: String,
    support: Vec<(usize, usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    new_flow: Option<NewFlow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    case: Option<typed::Case>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "lowercase")]
enum Decision {
    Keep,
    Revise,
    Drop,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Review {
    id: String,
    decision: Decision,
    challenge: String,
    #[serde(default)]
    prediction: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision: Option<Rule>,
}

struct Session<'a> {
    settings: Settings<'a>,
    decisions: bool,
    domain: Option<String>,
    pool: rayon::ThreadPool,
    used: Responses,
    stats: Stats,
    requests: Value,
}

impl Session<'_> {
    fn record(&mut self, topic: &Topic, review: bool, key: &str) {
        topic.record(&mut self.stats, review);
        // The archive stores compact numeric references. Preserve the
        // ordering used in each prompt so rejected proposals are auditable.
        let item = &mut self.requests[&topic.flow];
        if !review {
            item["draft_excerpts"] = json!(topic.sections(false).len());
        }
        item[if review { "review" } else { "draft" }] = json!(key);
        item["excerpts"] = json!(
            topic
                .sections(review)
                .iter()
                .map(|p| format!("{}#L{}-L{}", p.path, p.lo, p.hi))
                .collect::<Vec<_>>()
        );
    }

    fn ask(
        &mut self,
        topics: &[Topic],
        files: &Files,
        drafts: Option<&[Vec<Rule>]>,
    ) -> Result<Vec<Option<Proposal>>> {
        let mut responses = vec![None; topics.len()];
        let mut pending = vec![];
        let reviewing = drafts.is_some();
        let left = self.settings.requests - self.stats.requests;
        // Leave room for a challenge even with a small request budget.
        let budget = if reviewing { left } else { left.div_ceil(2) };
        for (i, topic) in topics.iter().enumerate() {
            if drafts.is_some_and(|d| d[i].is_empty()) {
                continue;
            }
            let mut body = topic.body(files, reviewing);
            if let Some(domain) = &self.domain {
                body.push_str("\nDomain identifiers and storage\n");
                body.push_str(domain);
                body.push_str("\nAvailable actions on the focus flow\n");
                body.push_str(&topic.signatures.to_string());
            }
            let prompt = match drafts {
                Some(rules) => {
                    body.push_str("\nCandidates to challenge\n");
                    body.push_str(&serde_json::to_string(&rules[i])?);
                    include_str!("challenge.txt")
                }
                None => include_str!("draft.txt"),
            };
            // The local JSON-mode endpoint checks for this literal even when
            // the prompt already supplies the entire JSON output structure.
            if !body.to_ascii_lowercase().contains("json") {
                body.push_str("\nReturn only JSON.\n");
            }
            let mut instructions = prompt.to_owned();
            if self.decisions {
                instructions.push('\n');
                instructions.push_str(include_str!("decisions.txt"));
            }
            if self.domain.is_some() {
                instructions.push('\n');
                instructions.push_str(include_str!("typed.txt"));
            }
            // Archived request keys use LF, including on checkouts with CRLF prompts.
            let request = model::request(
                self.settings.model,
                self.settings.effort,
                &instructions.replace("\r\n", "\n"),
                body,
            );
            let key = model::key(&request);
            let path = model::cache_file(self.settings.cache, &key);
            let cached = match self.settings.replay {
                Some(answers) => answers.get(&key).cloned(),
                None if path.is_file() => Some(serde_json::from_slice(&fs::read(&path)?)?),
                None => None,
            };
            if let Some(answer) = cached {
                self.stats.hits += 1;
                self.record(topic, reviewing, &key);
                responses[i] = Some(answer.proposal.clone());
                self.used.insert(key, answer);
            } else if pending.len() < budget && self.settings.replay.is_none() {
                pending.push((i, key, path, request));
            }
        }
        if pending.is_empty() {
            return Ok(responses);
        }
        fs::create_dir_all(self.settings.cache)?;
        let client = Inference::new()?;
        let results = self.pool.install(|| {
            pending
                .par_iter()
                .map(|(_, _, path, request)| -> Result<Answer> {
                    let answer = client.propose(request)?;
                    spec::atomic_write(path, &serde_json::to_vec(&answer)?)?;
                    Ok(answer)
                })
                .collect::<Vec<_>>()
        });
        for ((i, key, _, _), result) in pending.into_iter().zip(results) {
            self.stats.requests += 1;
            match result {
                Ok(answer) => {
                    self.stats.prompt_tokens += answer.prompt_tokens;
                    self.stats.completion_tokens += answer.completion_tokens;
                    self.stats.reasoning_tokens += answer.reasoning_tokens.unwrap_or_default();
                    self.record(&topics[i], reviewing, &key);
                    responses[i] = Some(answer.proposal.clone());
                    self.used.insert(key, answer);
                }
                Err(e) => {
                    self.stats.failures += 1;
                    eprintln!("{}: inference failed: {e}", topics[i].flow);
                }
            }
        }
        Ok(responses)
    }
}

pub struct Pass<'a> {
    pub files: &'a Files,
    pub inventory: &'a Inventory,
    pub base: &'a str,
    pub target: u8,
    pub rounds: u8,
    pub focus: &'a [String],
    pub strategy: Option<&'a str>,
}

impl Pass<'_> {
    pub fn run(&self, doc: Value, settings: Settings<'_>) -> Result<(Outcome, Stats, Responses)> {
        let decisions = self.strategy.is_some();
        let named_c = match self.strategy {
            Some("decisions-v2" | "decisions-v3") => true,
            Some("decisions-v1") | None => false,
            Some(other) => anyhow::bail!("Unknown synthesis strategy {other}"),
        };
        let parts = context::index(self.files, self.inventory, named_c);
        let mut topics = context::plan(&doc, &parts, self.base, self.focus, decisions)?;
        let domain = (self.strategy == Some("decisions-v3") && !topics.is_empty())
            .then(|| typed::prepare(&doc, &mut topics))
            .transpose()?;
        let mut session = Session {
            pool: rayon::ThreadPoolBuilder::new()
                .num_threads(settings.jobs)
                .build()?,
            stats: Stats::default(),
            requests: json!({}),
            used: Responses::new(),
            decisions,
            domain,
            settings,
        };
        let answers = session.ask(&topics, self.files, None)?;
        let mut drafts = vec![];
        let mut explored = vec![];
        for (topic, answer) in topics.iter().zip(answers) {
            let mut batch = vec![];
            if let Some(Proposal::Rules(rules)) = answer {
                explored.push(topic.flow.clone());
                for mut rule in rules {
                    publish::trim(&mut rule, topic, self.files);
                    if batch.len() < 2
                        && !batch.iter().any(|r: &Rule| r.id == rule.id)
                        && (rule.case.is_none() || session.domain.is_some())
                        && publish::valid(&rule, topic, self.files, false, &doc)
                    {
                        batch.push(rule)
                    } else {
                        session.stats.rejected_cases += 1;
                    }
                }
            } else if answer.is_some() {
                session.stats.rejected_cases += 1;
            }
            drafts.push(batch);
        }
        for (topic, rules) in topics.iter_mut().zip(&drafts) {
            context::challenge(topic, rules, &parts);
        }
        let reviews = session.ask(&topics, self.files, Some(&drafts))?;
        ensure!(
            session.stats.requests <= session.settings.requests,
            "request budget exceeded"
        );
        let mut output = self.publish(doc, &topics, &drafts, reviews, &mut session.stats)?;
        if let Some(strategy) = self.strategy {
            output.report["strategy"] = json!(strategy);
        }
        output.report["focus"] = json!(self.focus);
        output.report["topics"] = session.requests;
        output.report["explored"] = json!(explored);
        Ok((output, session.stats, session.used))
    }
}
