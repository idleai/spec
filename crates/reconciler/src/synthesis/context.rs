//! Start from a user's goal. Follow pinned ranges into callers and callees
//! across files. Hold back related paths for the counterexample search.
use crate::{
    learn::Stats,
    source::{Files, Inventory},
};
use anyhow::{Result, ensure};
use regex::Regex;
use serde_json::{Value, json};
use spec::Fields;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    sync::LazyLock,
};

#[derive(Clone, Debug)]
pub struct Excerpt {
    pub path: String,
    pub declaration: usize,
    pub lo: usize,
    pub hi: usize,
    pub name: String,
}

pub struct Topic {
    pub feature: String,
    pub flow: String,
    pub signatures: Value,
    catalog: String,
    pub excerpts: Vec<Excerpt>,
    draft_count: usize,
}

impl Topic {
    pub fn body(&self, files: &Files, review: bool) -> String {
        let mut text = self.catalog.clone();
        for (i, section) in self.sections(review).iter().enumerate() {
            if i == self.draft_count {
                text.push_str("\nAdditional paths for counterexample search\n");
            }
            writeln!(
                text,
                "\nEXCERPT {} | {} | {}",
                i + 1,
                section.path,
                section.name
            )
            .unwrap();
            let file = &files[&section.path];
            for n in section.lo..=section.hi {
                if file.eligible(n - 1) {
                    writeln!(text, "{n} {}", file.extract(n, n).trim_end()).unwrap();
                }
            }
        }
        text
    }

    pub fn sections(&self, review: bool) -> &[Excerpt] {
        if review {
            &self.excerpts
        } else {
            &self.excerpts[..self.draft_count]
        }
    }

    pub fn record(&self, stats: &mut Stats, review: bool) {
        for section in self.sections(review) {
            stats
                .input_ranges
                .entry(section.path.clone())
                .or_default()
                .insert((section.lo, section.hi));
        }
    }
}

type Terms = BTreeSet<String>;
fn terms(text: &str) -> Terms {
    static WORDS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("[A-Z]?[a-z]{2,}|[A-Z]{2,}").unwrap());
    WORDS
        .find_iter(text)
        .map(|m| m.as_str().to_lowercase())
        .filter(|x| {
            x.len() > 2
                && !matches!(
                    x.as_str(),
                    "the"
                        | "and"
                        | "for"
                        | "with"
                        | "from"
                        | "when"
                        | "that"
                        | "this"
                        | "then"
                        | "service"
                        | "compose"
                        | "docker"
                        | "command"
                )
        })
        .collect()
}

pub(super) struct Part {
    section: Excerpt,
    symbol: String,
    calls: Terms,
    keywords: Terms,
    size: usize,
}

pub(super) fn index(files: &Files, inventory: &Inventory, named_c: bool) -> Vec<Part> {
    static CALL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b([a-zA-Z_]\w{3,})\s*\(").unwrap());
    let mut parts = Vec::new();
    for (path, units) in inventory {
        let file = &files[path];
        for u in units {
            let mut calls = Terms::new();
            let mut size = 0;
            for n in u.first..=u.last {
                if !file.eligible(n - 1) {
                    continue;
                }
                let line = file.extract(n, n);
                size += line.len() + 6;
                for cap in CALL.captures_iter(line) {
                    let word = &cap[1];
                    if word != u.symbol
                        && !matches!(
                            word,
                            "Error"
                                | "Errorf"
                                | "append"
                                | "make"
                                | "string"
                                | "Printf"
                                | "Sprintf"
                                | "Warnf"
                                | "Infof"
                                | "Debugf"
                                | "Join"
                                | "WithContext"
                                | "FromContext"
                                | "Close"
                                | "Done"
                                | "Context"
                        )
                    {
                        calls.insert(word.to_owned());
                    }
                }
            }
            if size < 25 {
                continue;
            }
            // C places the identifier inside a declarator. The old hint was
            // often just "function definition", so caller edges never matched.
            let symbol = if named_c && (path.ends_with(".c") || path.ends_with(".h")) {
                &u.name
            } else {
                &u.symbol
            };
            parts.push(Part {
                section: Excerpt {
                    path: path.clone(),
                    declaration: u.declaration,
                    lo: u.first,
                    hi: u.last,
                    name: u.name.clone(),
                },
                symbol: symbol.clone(),
                calls,
                keywords: terms(&format!("{path} {symbol}")),
                size,
            });
        }
    }
    parts
}

#[derive(Default)]
struct Goal {
    flow: String,
    feature: String,
    anchors: Vec<(String, usize, usize)>,
    query: Terms,
}
impl Goal {
    fn link(&mut self, base: &str, url: &str) {
        let Some((path, span)) = url.strip_prefix(base).and_then(|x| x.split_once("#L")) else {
            return;
        };
        let (a, b) = span.split_once("-L").unwrap_or((span, span));
        if let (Ok(lo), Ok(hi)) = (a.parse(), b.parse()) {
            self.anchors.push((path.into(), lo, hi));
        }
    }
    fn direct(&self, p: &Part) -> bool {
        self.anchors
            .iter()
            .any(|(path, a, b)| *path == p.section.path && *a <= p.section.hi && *b >= p.section.lo)
    }
}

// Only human-facing promises and identifiers enter a prompt. Never serialize
// the seed wholesale, including its notes, locked subtrees or arbitrary metadata.
fn promises(owner: &Value) -> Value {
    let mut map = json!({});
    for (id, c) in owner["checks"].obj() {
        map[id] = json!([c["when"].text(), c.get("expect").unwrap_or(c).text()]);
    }
    map
}

// Keep inherited promises scoped to the actions that actually use them.
// A diamond can introduce the same check more than once. A locked
// declaration is opaque, including its parents when reached through that path.
fn shared_checks<'a>(doc: &'a Value, flow: &'a Value) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut checks = BTreeMap::<_, Vec<_>>::new();
    for (action_id, action) in flow["actions"].obj() {
        if action["lock"] == true {
            continue;
        }
        let mut pending = vec![action];
        let mut seen = BTreeSet::new();
        while let Some(item) = pending.pop() {
            for id in item.get("extends").into_iter().chain(item["with"].items()) {
                let template = &doc["model"]["action_templates"][id.text()];
                if template["lock"] == true || !seen.insert(id.text()) {
                    continue;
                }
                pending.push(template);
                if !template["checks"].obj().is_empty() {
                    checks
                        .entry(id.text())
                        .or_default()
                        .push(action_id.as_str());
                }
            }
        }
    }
    checks
}

fn locate(goal: &Goal, parts: &[Part]) -> Vec<Excerpt> {
    let mut direct = Terms::new();
    let mut calls = Terms::new();
    let mut declarations = BTreeSet::new();
    for p in parts.iter().filter(|p| goal.direct(p)) {
        direct.insert(p.symbol.clone());
        calls.extend(p.calls.iter().cloned());
        declarations.insert((&p.section.path, p.section.declaration));
    }
    // Lexical edges provide retrieval hints only. They never justify a link.
    let mut ranked = Vec::new();
    for p in parts {
        let mut score = goal.query.intersection(&p.keywords).count().min(8);
        if goal.direct(p) {
            score += 100
        } else if declarations.contains(&(&p.section.path, p.section.declaration)) {
            score += 13
        }
        if calls.contains(&p.symbol) {
            score += 8
        }
        if !p.calls.is_disjoint(&direct) {
            score += 10
        }
        if score > 0 || parts.len() <= 10 {
            ranked.push((Reverse(score), p))
        }
    }
    ranked.sort_by_key(|p| p.0);
    let mut selected = vec![];
    let mut seen = BTreeSet::new();
    // Diversify the first few excerpts before taking more from a large file.
    let mut ordered = vec![];
    let mut rest = vec![];
    for (Reverse(score), p) in ranked {
        if score >= 8 && seen.len() < 5 && seen.insert(&p.section.path) {
            ordered.push(p)
        } else {
            rest.push(p)
        }
    }
    ordered.extend(rest);
    let mut bytes = 0;
    for p in ordered {
        if bytes + p.size > 40_000 || selected.len() >= 28 {
            continue;
        }
        if bytes + p.size > 24_000 && selected.len() >= 2 {
            break;
        }
        bytes += p.size;
        selected.push(p.section.clone());
    }
    selected
}

// Expand from the *claim*, after the draft is frozen. A caller may never
// supply a value that a helper appears to handle. Look two calls upstream,
// and also check sibling paths that make a different choice for this input.
pub(super) fn challenge(topic: &mut Topic, rules: &[super::Rule], parts: &[Part]) {
    if rules.is_empty() {
        return;
    }
    let mut cited = BTreeSet::new();
    let mut query = Terms::new();
    for r in rules {
        query.extend(terms(&r.when));
        query.extend(terms(&r.expect));
        for &(i, _, _) in &r.support {
            let s = &topic.excerpts[i - 1];
            cited.insert((s.path.as_str(), s.declaration));
        }
    }
    let original: BTreeSet<_> = topic
        .excerpts
        .iter()
        .map(|s| (s.path.as_str(), s.lo))
        .collect();
    let mut targets = Terms::new();
    let mut callees = Terms::new();
    for p in parts
        .iter()
        .filter(|p| cited.contains(&(p.section.path.as_str(), p.section.declaration)))
    {
        targets.insert(p.symbol.clone());
        callees.extend(p.calls.iter().cloned());
    }
    let callers: Terms = parts
        .iter()
        .filter(|p| !p.calls.is_disjoint(&targets))
        .map(|p| p.symbol.clone())
        .collect();
    let mut ranked = Vec::new();
    for p in parts {
        if original.contains(&(p.section.path.as_str(), p.section.lo)) {
            continue;
        }
        let mut score = query.intersection(&p.keywords).count().min(10);
        if cited.contains(&(p.section.path.as_str(), p.section.declaration)) {
            score += 45;
        }
        if !p.calls.is_disjoint(&targets) {
            score += 42;
        }
        if !p.calls.is_disjoint(&callers) {
            score += 30;
        }
        if callees.contains(&p.symbol) {
            score += 18;
        }
        if score > 0 {
            ranked.push((Reverse(score), p))
        }
    }
    ranked.sort_by_key(|p| p.0);
    let mut remaining = 16_000;
    let mut extra = Vec::new();
    for (_, p) in ranked {
        if extra.len() >= 16 {
            break;
        }
        if p.size <= remaining {
            remaining -= p.size;
            extra.push(p.section.clone());
        }
    }
    topic.excerpts.extend(extra);
}

pub fn plan(
    doc: &Value,
    parts: &[Part],
    base: &str,
    focus: &[String],
    decisions: bool,
) -> Result<Vec<Topic>> {
    let mut goals = vec![];
    let mut catalog = json!({});
    for (fid, feature) in doc["features"].obj() {
        if doc["product"]["lock"] == true
            || feature["lock"] == true
            || fid.starts_with("source.")
            || fid.starts_with("interface.")
        {
            continue;
        }
        let mut siblings = json!({});
        for (id, flow) in feature["flows"].obj() {
            if flow["lock"] == true {
                continue;
            }
            let mut goal = Goal {
                feature: fid.clone(),
                flow: id.clone(),
                query: terms(&format!(
                    "{} {} {}",
                    id,
                    flow["story"].text(),
                    flow["when"].text()
                )),
                ..Default::default()
            };
            let shared = if decisions {
                shared_checks(doc, flow)
            } else {
                BTreeMap::new()
            };
            let inherited = shared
                .keys()
                .map(|key| &doc["model"]["action_templates"][*key]);
            let mut ids = BTreeSet::new();
            for (check, node) in inherited.flat_map(|c| c["checks"].obj()) {
                ids.insert(check.as_str());
                for link in node["links"].items() {
                    goal.link(base, link["code"].text());
                }
            }
            for node in std::iter::once(flow)
                .chain(flow["checks"].obj().values())
                .chain(
                    flow["actions"]
                        .obj()
                        .values()
                        .filter(|a| !decisions || a["lock"] != true),
                )
            {
                for l in node["links"].items() {
                    goal.link(base, l["code"].text());
                }
            }
            for src in doc["model"]["sources"].obj().values() {
                if src["kind"] != "test"
                    && src["supports"]
                        .items()
                        .iter()
                        .any(|c| flow["checks"].has(c.text()) || ids.contains(c.text()))
                {
                    goal.link(base, src["url"].text());
                }
            }
            siblings[id] =
                json!({"story":flow["story"],"when":flow["when"].text(),"checks":promises(flow)});
            for (template, actions) in shared {
                // Archived decisions-v3 responses are keyed by the exact prompt, including "contracts".
                let checks = promises(&doc["model"]["action_templates"][template]);
                siblings[id]["contracts"][template] = json!({"actions":actions, "checks":checks});
            }
            goals.push(goal);
        }
        if !siblings.obj().is_empty() {
            catalog[fid] =
                json!({"goal":feature["goal"],"checks":promises(feature),"flows":siblings});
        }
    }
    for flow in focus {
        ensure!(
            goals.iter().any(|g| &g.flow == flow),
            "Unknown or locked focus flow {flow}"
        );
    }
    if focus.is_empty() {
        // Give each feature a turn before revisiting the same goal family.
        goals.sort_by_key(|g| Reverse(g.anchors.len()));
        let mut visits = BTreeMap::<String, usize>::new();
        goals.sort_by_cached_key(|g| {
            let v = visits.entry(g.feature.clone()).or_default();
            *v += 1;
            *v
        });
    } else {
        goals.retain(|g| focus.contains(&g.flow));
        goals.sort_by_key(|g| focus.iter().position(|x| x == &g.flow));
    }
    let mut topics = vec![];
    for g in goals {
        let excerpts = locate(&g, parts);
        let draft_count = excerpts.len();
        if excerpts.is_empty() {
            continue;
        }
        let body = json!({"product":doc["product"]["name"],"roles":doc["product"]["roles"],"purpose":doc["product"]["purpose"],
            "product_checks":promises(&doc["product"]),"feature":g.feature,"focus":g.flow,
            "current_feature":catalog[&g.feature]});
        topics.push(Topic {
            feature: g.feature,
            flow: g.flow,
            signatures: Value::Null,
            catalog: body.to_string(),
            excerpts,
            draft_count,
        });
    }
    Ok(topics)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{File, sections};

    #[test]
    fn c_anchors_reach_callers_and_keep_the_legacy_index_for_replay() {
        let files = Files::from([(
            "counter.c".to_owned(),
            File::new(
                "int adjustBalance(int old, int delta) {
    int next = old + delta;
    return next;
}
int addBalance(int old) {
    int next = adjustBalance(old, 1);
    return next;
}
"
                .into(),
            ),
        )]);
        let inventory = sections(&files).unwrap();
        let revised = index(&files, &inventory, true);
        let old = index(&files, &inventory, false);
        assert_eq!(revised[0].symbol, "adjustBalance");
        assert!(revised[1].calls.contains(&revised[0].symbol));
        assert!(!old[1].calls.contains(&old[0].symbol));
    }

    #[test]
    fn shared_promises_follow_the_action_and_only_expose_public_checks() {
        let files: Files = (0..12).map(|n| (
            format!("option{n}.go"),
            File::new(format!("package flags\nfunc Accept{n}(duration int) bool {{\n    nonnegative := duration >= 0\n    return nonnegative\n}}\n")),
        )).collect();
        let parts = index(&files, &sections(&files).unwrap(), true);
        let doc = json!({
            "model":{
                "sources":{"options":{"kind":"code","url":"repo/option7.go#L3","supports":["timeout"]}},
                "action_templates":{
                    "options":{"note":"human only","checks":{"timeout":{"when":"A time is supplied.","expect":"Reject negative values."}}},
                    "common":{"with":["options"]},
                    "frozen":{"lock":true,"checks":{"unrelated":"Locked promise."}}
                }
            },
            "features":{"commands":{"flows":{"validate":{
                "story":"Review options.",
                "actions":{"start":{"extends":"common","with":["options","frozen"]},
                           "private":{"lock":true,"with":["options"]}}
            }}}}
        });
        assert_eq!(parts.len(), 12);
        assert_eq!(
            shared_checks(&doc, &doc["features"]["commands"]["flows"]["validate"]).len(),
            1
        );
        let topics = plan(&doc, &parts, "repo/", &[], true).unwrap();
        assert_eq!(topics.len(), 1);
        let topic = &topics[0];
        assert_eq!(topic.excerpts[0].path, "option7.go");
        assert_eq!(topic.catalog.matches("Reject negative values.").count(), 1);
        assert!(topic.catalog.contains("start"));
        for hidden in ["human only", "Locked promise.", "private"] {
            assert!(!topic.catalog.contains(hidden));
        }
    }

    #[test]
    fn challenge_finds_callers_outside_the_draft_without_renumbering_support() {
        let files = Files::from([
            (
                "a.go".into(),
                File::new(
                    "package a\nfunc ShouldBuild(local bool) bool {\n    present := local\n    return !present\n}\n".into(),
                ),
            ),
            (
                "b.go".into(),
                File::new(
                    "package a\nfunc BuildImages(found bool) bool {\n    return ShouldBuild(found)\n}\n"
                        .into(),
                ),
            ),
            (
                "c.go".into(),
                File::new(
                    "package a\nfunc PrintPlan() bool {\n    plan := BuildImages(false)\n    return plan\n}\n".into(),
                ),
            ),
            (
                "d.go".into(),
                File::new("package a\nfunc Download() bool {\n    downloaded := true\n    return downloaded\n}\n".into()),
            ),
        ]);
        let parts = index(&files, &sections(&files).unwrap(), true);
        assert_eq!(parts.len(), 4);
        let mut topic = Topic {
            flow: "build".into(),
            feature: "images".into(),
            catalog: String::new(),
            signatures: Value::Null,
            excerpts: vec![parts[0].section.clone()],
            draft_count: 1,
        };
        let rule = super::super::Rule {
            id: "skip-local".into(),
            when: "An image is local.".into(),
            expect: "Skip the build.".into(),
            support: vec![(1, 2, 2)],
            new_flow: None,
            case: None,
        };
        let before = topic.body(&files, false);
        challenge(&mut topic, &[rule], &parts);
        assert_eq!(topic.body(&files, false), before);
        let review = topic.body(&files, true);
        assert!(review.starts_with(&before));
        assert!(review.contains("BuildImages(found") && review.contains("BuildImages(false)"));
        assert!(!review.contains("Download()"));
    }
}
