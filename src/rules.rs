//! An optional Datalog experiment. All input relations come from a validated spec.
//! Absence here means "missing in this package", never "impossible in the real product".
use crate::{Fields, Spec};
use anyhow::{Result, ensure};
use ascent::ascent;
use serde_json::{Value, json};
use std::collections::BTreeSet;

ascent! {
    struct Review;
    relation flow(String);
    relation uses(String, String);
    relation performs(String, String);
    relation command(String);
    relation bound(String);
    relation mapped(String);
    relation has_case(String);

    relation reaches(String, String);
    reaches(f, a) <-- performs(f, a);
    reaches(f, a) <-- uses(f, g), reaches(g, a);

    relation unbound(String, String);
    unbound(f, a) <-- reaches(f, a), command(a), !bound(a);

    relation missing_trace(String);
    missing_trace(f) <-- flow(f), !mapped(f);

    relation missing_case(String);
    missing_case(f) <-- flow(f), !has_case(f);

    relation needs_review(String);
    needs_review(f) <-- missing_trace(f), !has_case(f);
}

pub fn review(spec: &Spec) -> Result<Value> {
    let mut facts = Review::default();
    let view = spec.view();
    let flows = view["flows"].obj();
    for (id, flow) in flows {
        facts.flow.push((id.clone(),));
        if !flow["variants"].items().is_empty() {
            facts.mapped.push((id.clone(),));
        }
        if !flow["cases"].items().is_empty() {
            facts.has_case.push((id.clone(),));
        }
        for step in flow["steps"].items() {
            if let Some(child) = step["use"].as_str() {
                facts.uses.push((id.clone(), child.into()));
            }
            if let Some(action) = step["perform"].as_str() {
                facts.performs.push((id.clone(), action.into()));
            }
        }
    }
    for (id, action) in spec.actions().obj() {
        if action["kind"] == "command" {
            facts.command.push((id.clone(),));
        }
    }
    for binding in view["bindings"].items() {
        facts.bound.push((binding["action"].text().into(),));
    }
    facts.run();

    // Independent implementations must agree on every flow, including empty ones.
    for id in flows.keys() {
        let derived = facts
            .reaches
            .iter()
            .filter(|(f, _)| f == id)
            .map(|(_, a)| a.as_str())
            .collect::<BTreeSet<_>>();
        ensure!(
            derived == spec.reachable_actions(id)?,
            "Inconsistent reachability for {id}"
        );
    }
    let sorted = |rows: Vec<(String,)>| rows.into_iter().map(|(id,)| id).collect::<BTreeSet<_>>();
    let unbound = facts.unbound.into_iter().collect::<BTreeSet<_>>();
    Ok(json!({
        "product":view["product"]["name"],
        "flows":flows.len(),
        "reachable_flow_action_pairs":facts.reaches.into_iter().collect::<BTreeSet<_>>().len(),
        "without_trace":sorted(facts.missing_trace),
        "without_case":sorted(facts.missing_case),
        "without_trace_or_case":sorted(facts.needs_review),
        "flow_command_pairs_without_binding":unbound
    }))
}

#[test]
fn partial_evidence_is_reported_per_flow() -> Result<()> {
    use std::path::Path;
    let small = Spec::load(Path::new("tests/fixtures/reading-list/main.yaml"))?;
    assert_eq!(
        review(&small)?["without_trace_or_case"],
        json!(["save-article"])
    );
    let desk = Spec::load(Path::new("tests/fixtures/desk-booking/main.yaml"))?;
    let mut doc = desk.state().clone();
    doc["platforms"]["web"]["document"]["screens"]["map"]["bindings"] = json!([]);
    let spec = Spec::resolve(doc, Path::new("."))?;
    let result = review(&spec)?;
    assert_eq!(result["reachable_flow_action_pairs"], 5);
    assert_eq!(
        result["flow_command_pairs_without_binding"],
        json!([["book-desk", "reserveDesk"]])
    );
    Ok(())
}
