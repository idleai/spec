use crate::{Fields, indexed, unique};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Check region hierarchy, bounds and local references on a structurally valid screen.
pub fn screen(id: &str, screen: &Value) -> Result<()> {
    let regions = unique(&screen["regions"], "region")?;
    let controls = unique(&screen["controls"], "control")?;
    ensure!(
        regions.is_disjoint(&controls)
            && !regions.contains("viewport")
            && !controls.contains("viewport"),
        "Ambiguous screen reference in {id}"
    );
    let mut parents = HashMap::new();
    for r in screen["regions"].items() {
        let p = r["parent"].text();
        ensure!(
            p == "viewport" || regions.contains(p),
            "unknown region parent {p}"
        );
        parents.insert(r["id"].text(), p);
        if let Some(b) = r.get("bounds").filter(|v| !v.is_null()) {
            let num = |i: usize| b[i].as_f64().unwrap_or_default();
            ensure!(num(0) < num(2) && num(1) < num(3), "Invalid bounds on {id}");
        }
    }
    for &start in &regions {
        let mut seen = HashSet::new();
        let mut cur = start;
        while cur != "viewport" {
            ensure!(seen.insert(cur), "Region cycle on {id} at {cur}");
            cur = parents[cur];
        }
    }
    for control in screen["controls"].items() {
        let r = control["region"].text();
        ensure!(
            r == "viewport" || regions.contains(r),
            "Unknown control region {r}"
        );
    }
    for check in screen["checks"].items() {
        let r = check["ref"].text();
        ensure!(
            r == "viewport" || regions.contains(r) || controls.contains(r),
            "Unknown screen check {r}"
        );
    }
    Ok(())
}

fn visits(name: &str, trace: &Value, screens: &Value) -> Result<()> {
    let mut previous: Option<&Value> = None;
    for visit in trace["visits"].items() {
        let id = visit["screen"].text();
        screens.knows(id, name)?;
        if let Some(prev) = previous
            && visit["via"]["kind"] == "control"
        {
            ensure!(
                prev["controls"]
                    .items()
                    .iter()
                    .any(|c| c["id"] == visit["via"]["control"]),
                "Unknown incoming trigger on previous screen in {name}"
            );
        }
        previous = Some(&screens[id]);
    }
    Ok(())
}

fn anchors(id: &str, flow: &Value, platform: &str, anchors: &Value, visits: usize) -> Result<()> {
    if let Some(scope) = flow.get("platforms") {
        scope.knows(platform, "variant platform")?;
    }
    let mut pending: HashMap<_, _> = anchors.obj().iter().map(|(k, v)| (k.as_str(), v)).collect();
    let mut last = 1;
    for step in flow["steps"].items() {
        if let Some(n) = pending.remove(step["id"].text()) {
            let index = n.as_u64().unwrap_or(0);
            ensure!(
                (last..=visits as u64).contains(&index),
                "{id} / {platform}: invalid visit {n} for {}",
                step["id"]
            );
            last = index;
        }
    }
    if let Some(unknown) = pending.keys().min() {
        bail!("{id} step anchor: unknown reference {unknown}");
    }
    Ok(())
}

fn binding(
    b: &Value,
    platform: &str,
    screen: &Value,
    actions: &Value,
    context: &Value,
) -> Result<()> {
    let name = b["action"].text();
    actions.knows(name, "bound product action")?;
    let action = &actions[name];
    if let Some(scope) = action.get("platforms") {
        scope.knows(platform, "bound feature scope")?;
    }
    if let Some(control) = b.get("control") {
        ensure!(
            screen["controls"]
                .items()
                .iter()
                .any(|c| c["id"] == *control),
            "Unknown bound control {control}"
        );
    } else {
        ensure!(
            action["kind"] == "query",
            "A screen load must reference a query: {name}"
        );
    }
    ensure!(
        action["inputs"]
            .obj()
            .iter()
            .all(|(key, input)| input["required"] == false || b["inputs"].has(key)),
        "Invalid screen inputs for {name}"
    );
    for (key, slot) in b["inputs"].obj() {
        context.knows(slot.text(), "screen context")?;
        ensure!(
            crate::contracts::input_type(&action["inputs"][key]) == &context[slot.text()]["type"],
            "Invalid context type for {name} / {key}"
        );
    }
    Ok(())
}

pub(super) fn index(view: &mut Value, platforms: &Value, actions: &Value) -> Result<()> {
    for (platform, part) in platforms.obj() {
        let doc = &part["document"];
        for (id, target) in doc["screens"].obj() {
            screen(id, target)?;
            for b in target["bindings"].items() {
                binding(b, platform, target, actions, &view["context"])?;
                let record = indexed(json!({"platform":platform,"screen":id}), b);
                view["bindings"].as_array_mut().unwrap().push(record);
            }
        }
        for (local, trace) in doc["flows"].obj() {
            visits(local, trace, &doc["screens"])?;
            for (id, mapping) in trace["implements"].obj() {
                view["flows"].knows(id, "shared flow")?;
                let flow = &mut view["flows"][id];
                anchors(id, flow, platform, mapping, trace["visits"].items().len())?;
                if !flow.has("variants") {
                    flow["variants"] = json!([]);
                }
                flow["variants"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"platform":platform,"flow":local,"visits":mapping}));
            }
        }
    }
    Ok(())
}
