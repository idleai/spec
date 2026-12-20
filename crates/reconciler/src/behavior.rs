//! A source excerpt can support checks on existing product flows. Neither
//! declarations nor the static extractor's implementation facts become flows.
use crate::{coverage::Coverage, model::Batch, search::Outcome, source::Files};
use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spec::Fields;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    flow: String,
    id: String,
    when: String,
    expect: String,
    support: Vec<(usize, String)>,
}

type Sites = BTreeSet<(String, usize)>;

struct Supported {
    flow: String,
    when: String,
    expect: String,
    sites: Sites,
}

pub struct Catalog {
    pub prompt: String,
    owners: BTreeMap<String, String>,
    checks: BTreeSet<String>,
    pending: BTreeMap<String, Supported>,
}

pub(super) fn readable(s: &str) -> bool {
    prose(s, 240)
}
pub(super) fn prose(s: &str, limit: usize) -> bool {
    // Reject recognizable transcripts even if the model ignores the prompt.
    // Passing this guard is never sufficient to mark a proposal as reviewed.
    static INTERNAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\bon (this|the) [^.!?]{0,35}path\b|\bon the branch where\b",
            r"|\b(invoke|propagate the error|ready queue|map entry|goroutine|call site)\b",
            r"|\breturn (nil|no value)\b|[, ]nil\b|\w+\(|\w+\[[\w.]+\]",
            r"|!=|==|:=|->|\+=|-=|://|\x60\x60\x60"
        ))
        .unwrap()
    });
    (8..=limit).contains(&s.trim().len())
        && s.chars().any(char::is_alphabetic)
        && !s.chars().any(char::is_control)
        && !INTERNAL.is_match(s)
}

impl Catalog {
    pub fn new(doc: &Value) -> Self {
        let mut flows = json!({});
        let mut owners = BTreeMap::new();
        let mut checks = BTreeSet::new();
        let mut reserve = |owner: &Value| checks.extend(owner["checks"].obj().keys().cloned());
        reserve(&doc["product"]);
        for template in doc["model"]["action_templates"].obj().values() {
            reserve(template);
        }
        for (name, feature) in doc["features"].obj() {
            reserve(feature);
            for (id, flow) in feature["flows"].obj() {
                reserve(flow);
                if name.starts_with("source.")
                    || name.starts_with("interface.")
                    || [&doc["product"], feature, flow]
                        .iter()
                        .any(|x| x["lock"] == true)
                {
                    continue;
                }
                owners.insert(id.clone(), name.clone());
                // Explicit allowlist. Notes, raw links and locked material are private.
                flows[id] = json!([
                    flow["story"],
                    flow["checks"].obj().keys().collect::<Vec<_>>()
                ]);
            }
        }
        Self {
            prompt: flows.to_string(),
            owners,
            checks,
            pending: BTreeMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.owners.is_empty()
    }

    pub fn accept(&mut self, rule: &Rule, batch: &Batch, files: &Files) -> bool {
        static ID: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("^[a-z][a-z0-9]*(-[a-z0-9]+)*$").unwrap());
        if !self.owners.contains_key(&rule.flow)
            || rule.id.len() > 60
            || !ID.is_match(&rule.id)
            || !readable(&rule.when)
            || !readable(&rule.expect)
            || rule.when == rule.expect
            || !(1..=6).contains(&rule.support.len())
        {
            return false;
        }
        let id = format!("{}.{}", rule.flow, rule.id);
        if self.checks.contains(&id) {
            return false;
        }
        let file = &files[&batch.path];
        let mut sites = Sites::new();
        for (part, quote) in &rule.support {
            let Some(unit) = part.checked_sub(1).and_then(|i| batch.units.get(i)) else {
                return false;
            };
            let quote = quote.trim();
            if !(8..=120).contains(&quote.len())
                || !quote.chars().any(char::is_alphabetic)
                || quote == unit.symbol
                || quote == rule.expect
                || quote == rule.when
                || matches!(
                    quote,
                    "return true"
                        | "return false"
                        | "return nil"
                        | "return nil, err"
                        | "return null"
                        | "return None"
                )
            {
                return false;
            }
            let mut matches = file
                .extract(unit.first, unit.last)
                .lines()
                .enumerate()
                .filter(|(_, line)| line.contains(quote));
            let Some((offset, line)) = matches.next() else {
                return false;
            };
            let n = unit.first + offset;
            if matches.next().is_some()
                || !file.eligible(n - 1)
                || line.trim_start().starts_with("func ")
            {
                return false;
            }
            sites.insert((batch.path.clone(), n));
        }
        let entry = self.pending.entry(id).or_insert_with(|| Supported {
            flow: rule.flow.clone(),
            when: rule.when.clone(),
            expect: rule.expect.clone(),
            sites: Sites::new(),
        });
        if entry.flow != rule.flow || entry.when != rule.when || entry.expect != rule.expect {
            return false;
        }
        entry.sites.extend(sites);
        true
    }

    pub fn publish(
        self,
        mut doc: Value,
        files: &Files,
        base: &str,
        target: u8,
        rounds: u8,
    ) -> Result<Outcome> {
        let total: usize = files.values().map(|f| f.measured()).sum();
        let goal = (total * target as usize).div_ceil(100);
        let seed = Coverage::from_spec(files, base, &doc)?.count;
        let mut points = Coverage::default();
        let mut added = 0;
        for (
            id,
            Supported {
                flow,
                when,
                expect,
                sites,
            },
        ) in self.pending
        {
            let checks = &mut doc["features"][&self.owners[&flow]]["flows"][&flow]["checks"];
            if checks
                .obj()
                .values()
                .any(|c| c.get("expect").unwrap_or(c) == &expect && c["when"].text() == when)
            {
                continue;
            }
            let mut links = vec![];
            for (path, line) in sites {
                points.mark(files, &path, line, line)?;
                links.push(json!({"code":format!("{base}{path}#L{line}")}));
            }
            checks[id] = json!({"when":when,"expect":expect,"basis":"proposed","links":links});
            added += 1;
        }
        let coverage = Coverage::from_spec(files, base, &doc)?;
        let report = json!({"publication":"behavior-v1","implementation_lines":total,
            "baseline_lines":seed,"target_percent":target,"max_rounds":rounds,"target_lines":goal,
            "linked_lines":coverage.count,"percent":(coverage.count as f64)*100.0/(total as f64),
            "target_met":coverage.count>=goal,"unlinked_lines":total-coverage.count,
            "witness_lines":points.count,"added_features":0,"added_flows":0,"added_checks":added,
            "checks_by_extractor":{"inference":added}});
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
    use crate::source::{File, inventory};

    #[test]
    fn implementation_transcripts_are_never_product_prose() {
        for text in [
            "On this path through composeService.listPreStartRunners",
            "On the update path in reconciler.visitVertices",
            "Invoke f.Add(\"status\", \"created\")",
            "Decrement pending[successor.Key] by one",
            "The successor is added to the ready queue.",
            "Propagate the error to the caller",
            "Return runners, nil",
            "The later runner overwrites the map entry.",
        ] {
            assert!(!readable(text), "{text}");
        }
        assert!(readable("Keep the failed container for inspection."));
    }

    #[test]
    fn all_support_must_resolve_and_conflicts_never_overwrite() -> Result<()> {
        let files = Files::from([("pkg/helper.go".to_owned(),File::new(
            "package demo\nfunc Accept(n int) bool {\n if n > 0 {\n return true\n }\n return false\n}\n".into()
        ))]);
        let units = inventory(&files)?;
        let batch = Batch {
            path: "pkg/helper.go".into(),
            units: units["pkg/helper.go"].iter().collect(),
        };
        let doc =
            json!({"features":{"orders":{"flows":{"choose":{"story":"Choose a quantity."}}}}});
        let mut catalog = Catalog::new(&doc);
        let mut rule = Rule {
            flow: "choose".into(),
            id: "positive".into(),
            when: "The order has a positive quantity.".into(),
            expect: "Accept the order.".into(),
            support: vec![(1, "if n > 0".into()), (1, "absent text".into())],
        };
        assert!(!catalog.accept(&rule, &batch, &files));
        rule.support.pop();
        assert!(catalog.accept(&rule, &batch, &files));
        assert!(catalog.accept(&rule, &batch, &files));
        rule.expect = "Reject the order.".into();
        assert!(!catalog.accept(&rule, &batch, &files));
        let result = catalog.publish(doc, &files, "https://example.org/", 95, 1)?;
        assert_eq!(result.report["added_checks"], 1);
        assert_eq!(result.coverage.count, 1);
        Ok(())
    }
}
