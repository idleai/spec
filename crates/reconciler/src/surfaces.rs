//! Audit an external register independently of case and source-line counts.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use spec::{Fields, Spec};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Path,
};

#[derive(Deserialize)]
struct Surface {
    surface: String,
    group: String,
    arguments: String,
    reviewed_checks: String,
}

// Within each priority take one item per group before revisiting a group.
#[derive(Default)]
struct Queue(BTreeMap<u8, BTreeMap<String, VecDeque<Value>>>);
impl Queue {
    fn add(&mut self, priority: u8, group: &str, item: Value) {
        self.0
            .entry(priority)
            .or_default()
            .entry(group.into())
            .or_default()
            .push_back(item);
    }

    fn take(self, limit: usize) -> Vec<Value> {
        let mut suggestions = vec![];
        for mut tier in self.0.into_values() {
            while !tier.is_empty() {
                for items in tier.values_mut() {
                    if suggestions.len() == limit {
                        return suggestions;
                    }
                    if let Some(item) = items.pop_front() {
                        suggestions.push(item);
                    }
                }
                tier.retain(|_, items| !items.is_empty());
            }
        }
        suggestions
    }
}

pub fn review(spec: &Spec, report: &mut Value, path: Option<&Path>, limit: usize) -> Result<()> {
    let mut queue = Queue::default();
    let mut linked = BTreeMap::<&str, Vec<&Value>>::new();
    for row in report["cases"].items() {
        // Report a missing binding in the queue, but never attach its evidence
        // to an unrelated flow with a check of the same name.
        if row["status"] != "missing"
            && let Some(check) = row["check"].as_str()
        {
            linked.entry(check).or_default().push(row);
        }
        let (priority, task) = match row["status"].text() {
            "failed" => (0, "investigate-failure"),
            "changed" | "missing" => (1, "review-binding"),
            "unmapped" => (2, "map-case"),
            "unobserved" => (3, "collect-observation"),
            _ => continue,
        };
        queue.add(
            priority,
            row["group"].text(),
            json!({"task":task,"group":row["group"],"case":row["id"]}),
        );
    }
    // Never use the package as its own external denominator. These are authoring hints only.
    let checks = &spec.view()["checks"];
    let mut no_local_outcome = vec![];
    for (feature_id, feature) in spec.state()["features"].obj() {
        for (id, flow) in feature["flows"].obj() {
            if flow["checks"].obj().is_empty()
                && !flow["steps"]
                    .items()
                    .iter()
                    .any(|step| step.obj().values().any(|body| body.has("expect")))
            {
                no_local_outcome.push(id);
                queue.add(
                    5,
                    feature_id,
                    json!({"task":"inspect-flow","feature":feature_id,"flow":id}),
                );
            }
        }
    }
    let mut platforms = BTreeMap::new();
    for (id, platform) in spec.state()["platforms"].obj() {
        let screens = platform["document"]["screens"].obj();
        let mut missing = vec![];
        for (name, screen) in screens {
            if screen["checks"].items().is_empty() {
                missing.push(name);
                queue.add(
                    5,
                    id,
                    json!({"task":"inspect-screen","platform":id,"screen":name}),
                );
            }
        }
        platforms.insert(
            id,
            json!({"screens":screens.len(),"without_inspection":missing}),
        );
    }
    let declared = json!({"named_checks":checks.obj().len(),"flows_without_local_outcome":no_local_outcome,
        "platforms":platforms});
    if let Some(path) = path {
        let raw = fs::read(path)?;
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(b'\t')
            .trim(csv::Trim::All)
            .from_reader(raw.as_slice());

        let mut groups = BTreeMap::<String, BTreeMap<&str, usize>>::new();
        let mut counts = BTreeMap::<&str, usize>::new();
        let mut rows = vec![];
        let mut linked_rows = 0;
        let mut unbound_rows = 0;
        for (index, record) in reader.deserialize::<Surface>().enumerate() {
            let s = record?;
            let ordinal = index + 1;
            ensure!(
                !s.group.is_empty() && !s.surface.is_empty(),
                "blank group or surface at record {ordinal}"
            );
            let names: Vec<_> = s
                .reviewed_checks
                .split_whitespace()
                .filter(|n| *n != "-")
                .collect();
            ensure!(
                names.iter().collect::<BTreeSet<_>>().len() == names.len()
                    && (names.is_empty()
                        || !s.reviewed_checks.split_whitespace().any(|n| n == "-")),
                "ambiguous check list at record {ordinal}"
            );
            let unknown: Vec<_> = names.iter().filter(|n| !checks.has(n)).collect();
            let mut cases = BTreeMap::new();
            let mut unbound = vec![];
            for name in &names {
                if let Some(items) = linked.get(name) {
                    for row in items {
                        cases.insert(row["id"].text(), row["status"].text());
                    }
                } else if checks.has(name) {
                    unbound.push(name);
                }
            }
            if !cases.is_empty() {
                linked_rows += 1;
            }
            if !unbound.is_empty() {
                unbound_rows += 1;
            }
            let (status, task) = if names.is_empty() {
                ("unmapped", Some((3, "map-surface")))
            } else if !unknown.is_empty() {
                ("stale", Some((1, "repair-reference")))
            } else if !unbound.is_empty() && report.get("cases").is_some() {
                ("mapped", Some((4, "bind-evidence")))
            } else {
                ("mapped", None)
            };
            if let Some((priority, action)) = task {
                queue.add(
                    priority,
                    &s.group,
                    json!({"task":action,"record":ordinal,"surface":s.surface,"group":s.group}),
                );
            }
            *counts.entry(status).or_default() += 1;
            *groups
                .entry(s.group.clone())
                .or_default()
                .entry(status)
                .or_default() += 1;
            rows.push(
                json!({"record":ordinal,"surface":s.surface,"group":s.group,"arguments":s.arguments,
                "checks":names,"unknown_checks":unknown,"status":status,"cases":cases,
                "checks_without_case":unbound}),
            );
        }
        ensure!(!rows.is_empty(), "empty surface register");
        report["surfaces"] = json!({"sha256":crate::model::digest(&raw),"total":rows.len(),
            "counts":counts,"groups":groups,"rows":rows,
            "records_with_case":linked_rows,"records_with_unbound_check":unbound_rows});
    }
    report["declared"] = declared;
    report["review"] = json!(queue.take(limit));
    Ok(())
}
