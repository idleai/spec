//! Proposals cannot choose paths, line ranges, roles outside the seed,
//! or schema fragments. A failed witness can be repaired with feedback.
use crate::{
    facts::Fact,
    model::{self, Answer, Batch, Inference},
    source::{Files, Inventory},
};
use anyhow::{Result, ensure};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::Value;
use spec::Fields;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
pub struct Hypothesis {
    pub role: String,
    pub story: String,
    pub facts: Vec<Fact>,
}
// Keyed by the digest of the complete request. Retain candidate quotes
// and rejected cases so verification can repeat the original decisions.
pub type Responses = BTreeMap<String, Answer>;
pub type Hypotheses = BTreeMap<(String, usize), Hypothesis>;
#[derive(Default, Serialize)]
pub struct Stats {
    pub hits: usize,
    pub requests: usize,
    pub failures: usize,
    pub repairs: usize,
    pub rejected_cases: usize,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    /// Source actually included in requests with usable responses, even when
    /// the model abstained. Distinct from links later emitted by the search.
    #[serde(skip)]
    pub input_ranges: BTreeMap<String, BTreeSet<(usize, usize)>>,
}
fn prose(s: &str, lo: usize, hi: usize) -> bool {
    (lo..=hi).contains(&s.trim().len())
        && s.chars().any(char::is_alphabetic)
        && !s.contains(['\0', '\r', '\n'])
        && !s.contains("://")
        && !s.contains("```")
}
fn validate(
    flows: &[model::Behavior],
    batch: &Batch,
    files: &Files,
    product: &Value,
    out: &mut Hypotheses,
    stats: &mut Stats,
) -> Vec<usize> {
    let mut accepted = vec![false; batch.units.len()];
    let file = &files[&batch.path];
    for flow in flows {
        if !product["roles"].has(&flow.role) || !prose(&flow.story, 10, 320) {
            stats.rejected_cases += flow.cases.len();
            continue;
        }
        for (id, quote, condition, result) in &flow.cases {
            stats.rejected_cases += 1;
            let Some(u) = id.checked_sub(1).and_then(|i| batch.units.get(i)) else {
                continue;
            };
            let proof = quote.trim();
            if !prose(proof, 8, 96)
                || !prose(condition, 5, 320)
                || !prose(result, 9, 500)
                || proof == u.symbol
                || proof == result
                || condition == result
                || matches!(
                    proof,
                    "return true"
                        | "return false"
                        | "return nil"
                        | "return nil, err"
                        | "return null"
                        | "return None"
                )
            {
                continue;
            }
            let mut matches = file
                .extract(u.first, u.last)
                .lines()
                .enumerate()
                .filter(|(_, l)| l.contains(proof));
            let Some((pos, _)) = matches.next() else {
                continue;
            };
            if matches.next().is_some() || !file.eligible(u.first + pos - 1) {
                continue;
            }
            let record = out
                .entry((batch.path.clone(), u.first))
                .or_insert_with(|| Hypothesis {
                    role: flow.role.clone(),
                    story: flow.story.clone(),
                    facts: vec![],
                });
            if record.role != flow.role
                || record
                    .facts
                    .iter()
                    .any(|f| f.result == *result || f.line == u.first + pos)
                || record.facts.len() >= 6
            {
                continue;
            }
            record.facts.push(Fact {
                line: u.first + pos,
                condition: condition.clone(),
                result: result.clone(),
                category: "inference",
            });
            stats.rejected_cases -= 1;
            accepted[id - 1] = true;
        }
    }
    accepted
        .iter()
        .enumerate()
        .filter_map(|(i, ok)| (!ok).then_some(i + 1))
        .collect()
}
#[derive(Clone)]
struct Work {
    idx: usize,
    feedback: String,
}
pub struct Settings<'a> {
    pub cache: &'a Path,
    pub replay: Option<&'a Responses>,
    pub model: &'a str,
    pub effort: model::Effort,
    pub jobs: usize,
    pub requests: usize,
    pub catalog: Option<&'a mut crate::behavior::Catalog>,
}

pub fn learn(
    mut settings: Settings<'_>,
    files: &Files,
    inventory: &Inventory,
    product: &Value,
) -> Result<(Hypotheses, Stats, Responses)> {
    let mut used = Responses::new();
    let batches = model::batches(files, inventory, settings.effort);
    let prompt = settings.catalog.as_ref().map(|c| c.prompt.clone());
    let mut out = Hypotheses::new();
    let mut stats = Stats::default();
    let client = if settings.requests > 0 && settings.replay.is_none() {
        Some(Inference::new()?)
    } else {
        None
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(settings.jobs)
        .build()?;
    let mut tasks: Vec<_> = (0..batches.len())
        .map(|idx| Work {
            idx,
            feedback: String::new(),
        })
        .collect();
    for pass in 0..2 {
        let mut next = vec![];
        let mut pending = vec![];
        let payload = |item: &Work| {
            batches[item.idx].payload(
                files,
                product,
                settings.model,
                &item.feedback,
                settings.effort,
                prompt.as_deref(),
            )
        };
        let mut incorporate = |item: &Work,
                               answer: Answer,
                               stats: &mut Stats,
                               next: &mut Vec<Work>| {
            let batch = &batches[item.idx];
            if settings.effort == model::Effort::Xhigh {
                stats
                    .input_ranges
                    .entry(batch.path.clone())
                    .or_default()
                    .extend(batch.units.iter().map(|u| (u.first, u.last)));
            }
            let missing = match (&answer.proposal, settings.catalog.as_deref_mut()) {
                (model::Proposal::Checks(rules), Some(catalog)) => {
                    for (i, rule) in rules.iter().enumerate() {
                        if i >= 3 || !catalog.accept(rule, batch, files) {
                            stats.rejected_cases += 1;
                        }
                    }
                    // Abstention is a complete answer. Never request a rule per part.
                    Vec::new()
                }
                (model::Proposal::Flows(flows), None) => {
                    validate(flows, batch, files, product, &mut out, stats)
                }
                (model::Proposal::Flows(flows), Some(_)) => {
                    stats.rejected_cases +=
                        flows.iter().map(|flow| flow.cases.len()).sum::<usize>();
                    Vec::new()
                }
                (model::Proposal::Rules(_) | model::Proposal::Reviews(_), _) => {
                    stats.rejected_cases += 1;
                    Vec::new()
                }
                (model::Proposal::Checks(rules), None) => {
                    stats.rejected_cases += rules.len();
                    Vec::new()
                }
            };
            used.insert(model::key(&payload(item)), answer);
            if !missing.is_empty() && pass == 0 {
                let feedback = format!(
                    "Repair only these missing or unsupported part IDs: {missing:?}. Copy a distinctive literal fragment exactly as printed from the same part. Omit unsupported claims.\n"
                );
                next.push(Work {
                    idx: item.idx,
                    feedback,
                });
            }
        };
        for task in &tasks {
            let key = model::key(&payload(task));
            let path = model::cache_file(settings.cache, &key);
            let cached = match settings.replay {
                Some(saved) => saved.get(&key).cloned(),
                None if path.is_file() => Some(serde_json::from_slice(&fs::read(path)?)?),
                None => None,
            };
            if let Some(a) = cached {
                stats.hits += 1;
                incorporate(task, a, &mut stats, &mut next);
            } else if client.is_some() {
                pending.push(task)
            }
        }
        let Some(client) = client.as_ref() else {
            tasks = next;
            continue;
        };
        // When a batch's declarations already have strong local evidence,
        // spend calls first on regions a deterministic pass cannot explain.
        pending.sort_by_key(|w| {
            let b = &batches[w.idx];
            let uncovered = b
                .units
                .iter()
                .filter(|u| {
                    !crate::search::supported(u.first, u.last, u.facts.iter().map(|f| f.line))
                })
                .map(|u| u.last + 1 - u.first)
                .sum::<usize>();
            std::cmp::Reverse((uncovered, b.size()))
        });
        let left = settings.requests - stats.requests;
        let reserve = if prompt.is_some() {
            0
        } else if settings.effort == model::Effort::Xhigh {
            (left / 4).min(left.saturating_sub(settings.jobs))
        } else {
            left / 4
        };
        let budget = if pass == 0 { left - reserve } else { left };
        pending.truncate(budget);
        fs::create_dir_all(settings.cache)?;
        let results = pool.install(|| {
            pending
                .par_iter()
                .map(|task| -> Result<_> {
                    let request = payload(task);
                    let a = client.propose(&request)?;
                    let path = model::cache_file(settings.cache, &model::key(&request));
                    spec::atomic_write(&path, &serde_json::to_vec(&a)?)?;
                    Ok(a)
                })
                .collect::<Vec<_>>()
        });
        for (item, r) in pending.into_iter().zip(results) {
            stats.requests += 1;
            if pass == 1 {
                stats.repairs += 1
            }
            match r {
                Ok(a) => {
                    stats.prompt_tokens += a.prompt_tokens;
                    stats.completion_tokens += a.completion_tokens;
                    stats.reasoning_tokens += a.reasoning_tokens.unwrap_or_default();
                    incorporate(item, a, &mut stats, &mut next)
                }
                Err(e) => {
                    eprintln!("{}: proposal failed: {e}", batches[item.idx].path);
                    stats.failures += 1;
                    if pass == 0 {
                        next.push(item.clone())
                    }
                }
            }
        }
        tasks = next;
    }
    ensure!(
        stats.requests <= settings.requests,
        "request budget exceeded"
    );
    Ok((out, stats, used))
}
