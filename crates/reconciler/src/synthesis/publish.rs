use super::*;
use crate::{behavior::readable, coverage::Coverage};
use regex::Regex;
use spec::Fields;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

fn slug(s: &str) -> bool {
    static ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[a-z][a-z0-9]*(-[a-z0-9]+)*$").unwrap());
    s.len() <= 60 && ID.is_match(s)
}

// Model ranges can include a trailing empty or comment-only line. Shrink
// within the supplied excerpt only. Never search elsewhere for a better anchor.
pub(super) fn trim(rule: &mut Rule, topic: &Topic, files: &Files) {
    for (index, lo, hi) in &mut rule.support {
        let Some(part) = index.checked_sub(1).and_then(|i| topic.excerpts.get(i)) else {
            continue;
        };
        if *lo < part.lo || *hi > part.hi || *hi < *lo || *hi - *lo >= 12 {
            continue;
        }
        let file = &files[&part.path];
        while *lo < *hi && !file.eligible(*lo - 1) {
            *lo += 1
        }
        while *hi > *lo && !file.eligible(*hi - 1) {
            *hi -= 1
        }
    }
}

pub(super) fn valid(rule: &Rule, topic: &Topic, files: &Files, review: bool, doc: &Value) -> bool {
    let limit = if review { 240 } else { 360 };
    if !slug(&rule.id)
        || !crate::behavior::prose(&rule.when, limit)
        || !crate::behavior::prose(&rule.expect, limit)
        || rule.when == rule.expect
        || !(2..=5).contains(&rule.support.len())
    {
        return false;
    }
    if let Some(flow) = &rule.new_flow
        && (!slug(&flow.id)
            || !readable(&flow.story)
            || !doc["product"]["roles"].has(&flow.role)
            || !review
                && doc["features"]
                    .obj()
                    .values()
                    .any(|f| f["flows"].has(&flow.id)))
    {
        return false;
    }
    let mut declarations = BTreeSet::new();
    for &(part, lo, hi) in &rule.support {
        let Some(section) = part
            .checked_sub(1)
            .and_then(|i| topic.sections(review).get(i))
        else {
            return false;
        };
        if lo < section.lo || hi > section.hi || hi < lo || hi - lo >= 12 {
            return false;
        }
        let file = &files[&section.path];
        if !file.eligible(lo - 1)
            || !file.eligible(hi - 1)
            || !(lo..=hi).any(|n| {
                let s = file.extract(n, n).trim();
                file.eligible(n - 1)
                    && !s.starts_with("func ")
                    && s.chars().any(char::is_alphabetic)
            })
        {
            return false;
        }
        declarations.insert((&section.path, section.declaration));
    }
    declarations.len() >= 2
}

// The same promise can surface under two goals with different wording.
// Shared code can also implement distinct decisions, so only flag a pair
// for review. A source overlap alone cannot justify erasing either rule.
#[derive(Default)]
struct Overlaps<'a> {
    lines: BTreeMap<(&'a str, usize), Vec<usize>>,
    rules: Vec<(String, String, usize)>,
    pairs: Vec<Value>,
}

impl<'a> Overlaps<'a> {
    fn add(&mut self, owner: &str, id: &str, lines: BTreeSet<(&'a str, usize)>) {
        let mut shared = BTreeMap::<usize, usize>::new();
        let size = lines.len();
        for loc in lines {
            let others = self.lines.entry(loc).or_default();
            for &other in others.iter() {
                *shared.entry(other).or_default() += 1;
            }
            others.push(self.rules.len());
        }
        for (index, count) in shared {
            let (flow, other, total) = &self.rules[index];
            if flow != owner && count * 3 >= 2 * size.min(*total) {
                self.pairs
                    .push(json!({"checks":[other,id], "shared_lines":count}));
            }
        }
        self.rules.push((owner.into(), id.into(), size));
    }
}

impl Pass<'_> {
    pub(super) fn publish(
        &self,
        mut doc: Value,
        topics: &[Topic],
        drafts: &[Vec<Rule>],
        reviews: Vec<Option<Proposal>>,
        stats: &mut Stats,
    ) -> Result<Outcome> {
        let total: usize = self.files.values().map(|f| f.measured()).sum();
        let goal = (total * self.target as usize).div_ceil(100);
        let seed = Coverage::from_spec(self.files, self.base, &doc)?.count;
        let mut points = Coverage::default();
        let mut checks = 0;
        let mut flows = 0;
        let mut cases = 0;
        let mut actions = 0;
        let mut changes = 0;
        let mut reviewed = 0;
        let mut decisions = vec![];
        let mut overlaps = Overlaps::default();
        for ((topic, batch), answer) in topics.iter().zip(drafts).zip(reviews) {
            let Some(Proposal::Reviews(mut verdicts)) = answer else {
                continue;
            };
            // A typed case can make an implicit selection explicit. Remember
            // which actions should still inherit later rules in this batch.
            let implicit: Vec<_> = doc["features"][&topic.feature]["flows"][&topic.flow]["actions"]
                .obj()
                .iter()
                .filter(|(_, action)| !action.has("checks"))
                .map(|(name, _)| name.clone())
                .collect();
            for v in &mut verdicts {
                if let Some(rule) = &mut v.revision {
                    trim(rule, topic, self.files);
                }
            }
            for candidate in batch {
                let mut matches = verdicts.iter().filter(|v| v.id == candidate.id);
                let Some(v) = matches.next() else { continue };
                if matches.next().is_some() {
                    stats.rejected_cases += 1;
                    continue;
                }
                reviewed += 1;
                let chosen = match (&v.decision, &v.revision) {
                    (Decision::Keep, None) => Some(candidate),
                    (Decision::Revise, Some(r))
                        if r.id == candidate.id
                            && r.case == candidate.case
                            && r.new_flow.as_ref().map(|f| (&f.id, &f.role))
                                == candidate.new_flow.as_ref().map(|f| (&f.id, &f.role)) =>
                    {
                        Some(r)
                    }
                    _ => None,
                };
                let rejection = |reason: &str| json!({"flow":topic.flow,"id":candidate.id,"accepted":false,"verdict":v.decision,"reason":reason});
                let Some(rule) = chosen else {
                    stats.rejected_cases += 1;
                    decisions.push(rejection(match v.decision {
                        Decision::Drop => "declined by reviewer",
                        _ => "inconsistent revision",
                    }));
                    continue;
                };
                if v.challenge.trim().is_empty() || v.prediction.trim().is_empty() {
                    stats.rejected_cases += 1;
                    decisions.push(rejection("missing challenge or prediction"));
                    continue;
                }
                if !valid(rule, topic, self.files, true, &doc) {
                    stats.rejected_cases += 1;
                    decisions.push(rejection(
                        if !readable(&rule.when) || !readable(&rule.expect) {
                            "prose exceeds 240 bytes or contains implementation detail"
                        } else {
                            "invalid check, goal or citations"
                        },
                    ));
                    continue;
                }
                let owner = rule.new_flow.as_ref().map_or(&topic.flow, |f| &f.id);
                let id = format!("{owner}.{}", rule.id);
                let same = |node: &Value| {
                    node["checks"].has(&id)
                        || node["checks"].obj().values().any(|c| {
                            c.get("expect").unwrap_or(c) == &rule.expect
                                && c["when"].text() == rule.when
                        })
                };
                if same(&doc["product"])
                    || doc["model"]["action_templates"].obj().values().any(same)
                    || doc["features"]
                        .obj()
                        .values()
                        .any(|f| same(f) || f["flows"].obj().values().any(same))
                {
                    stats.rejected_cases += 1;
                    decisions.push(rejection("duplicate check"));
                    continue;
                }
                if let Some(new) = &rule.new_flow
                    && rule.case.is_none()
                {
                    // The draft was checked against every seed flow. Share a new
                    // goal only when both proposals agree on its owner and meaning.
                    if let Some((feature, existing)) = doc["features"]
                        .obj()
                        .iter()
                        .find_map(|(f, node)| node["flows"].get(owner).map(|v| (f, v)))
                    {
                        if feature != &topic.feature
                            || existing.has("steps")
                            || existing["as"] != new.role
                            || existing["story"] != new.story
                        {
                            stats.rejected_cases += 1;
                            decisions.push(rejection("conflicting new goal"));
                            continue;
                        }
                    } else {
                        doc["features"][&topic.feature]["flows"][owner] =
                            json!({"as":new.role,"story":new.story});
                        flows += 1;
                    }
                }
                let mut links = vec![];
                let mut lines = BTreeSet::new();
                for &(part, lo, hi) in &rule.support {
                    let path = &topic.excerpts[part - 1].path;
                    lines.extend(
                        (lo..=hi)
                            .filter(|n| self.files[path].eligible(n - 1))
                            .map(|n| (path.as_str(), n)),
                    );
                    let suffix = if lo == hi {
                        String::new()
                    } else {
                        format!("-L{hi}")
                    };
                    let link = json!({"code":format!("{}{path}#L{lo}{suffix}",self.base)});
                    if !links.contains(&link) {
                        links.push(link)
                    }
                }
                let check =
                    json!({"when":rule.when,"expect":rule.expect,"basis":"proposed","links":links});
                let mut decision = json!({"flow":topic.flow,"id":candidate.id,"accepted":true,"verdict":v.decision,"published":id});
                if let Some(case) = &rule.case {
                    let flow = match case.install(&mut doc, topic, rule, &id, &check) {
                        Ok(flow) => flow,
                        Err(error) => {
                            stats.rejected_cases += 1;
                            let mut rejected = rejection("invalid typed case");
                            rejected["diagnostic"] = json!(error.to_string());
                            decisions.push(rejected);
                            continue;
                        }
                    };
                    decision["case_flow"] = json!(flow);
                    cases += 1;
                    flows += 1;
                    actions += usize::from(rule.new_flow.is_some());
                    changes += case.changes();
                } else {
                    let flow = &mut doc["features"][&topic.feature]["flows"][owner];
                    flow["checks"][&id] = check;
                    if rule.new_flow.is_none() {
                        for name in &implicit {
                            if let Some(ids) = flow["actions"][name]
                                .get_mut("checks")
                                .and_then(Value::as_array_mut)
                            {
                                ids.push(json!(id));
                            }
                        }
                    }
                }
                for &(part, lo, hi) in &rule.support {
                    points.mark(self.files, &topic.excerpts[part - 1].path, lo, hi)?;
                }
                overlaps.add(owner, &id, lines);
                checks += 1;
                decisions.push(decision);
            }
        }
        let coverage = Coverage::from_spec(self.files, self.base, &doc)?;
        let count: usize = drafts.iter().map(Vec::len).sum();
        let mut report = json!({"publication":"synthesis-v2","implementation_lines":total,
            "baseline_lines":seed,"target_percent":self.target,"max_rounds":self.rounds,"target_lines":goal,
            "linked_lines":coverage.count,"percent":100.*coverage.count as f64/total as f64,
            "target_met":coverage.count>=goal,"unlinked_lines":total-coverage.count,
            "witness_lines":points.count,"added_features":0,"added_flows":flows,"added_checks":checks,
            "checks_by_extractor":{"synthesis":checks},"draft_rules":count,"reviewed_rules":reviewed,
            "unreviewed_rules":count-reviewed,"decisions":decisions,"review_overlaps":overlaps.pairs});
        if self.strategy == Some("decisions-v3") {
            report["added_calls"] = json!(cases);
            report["added_actions"] = json!(actions);
            report["added_changes"] = json!(changes);
        }
        Ok(Outcome {
            doc,
            coverage,
            points,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_cross_flow_overlap_only_on_the_same_production_lines() {
        let mut overlaps = Overlaps::default();
        let a = BTreeSet::from([("a", 1), ("a", 2), ("b", 3)]);
        overlaps.add("start", "start.health", a.clone());
        overlaps.add(
            "start",
            "start.completion",
            BTreeSet::from([("a", 1), ("b", 3)]),
        );
        overlaps.add(
            "stop",
            "stop.services",
            BTreeSet::from([("b", 1), ("b", 2)]),
        );
        overlaps.add(
            "wait",
            "wait.readiness",
            BTreeSet::from([("a", 1), ("a", 2), ("b", 4)]),
        );
        assert_eq!(
            overlaps.pairs,
            vec![json!({"checks":["start.health","wait.readiness"],"shared_lines":2})]
        );
    }
}
