use crate::{Fields, unique};
use anyhow::{Result, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

pub(super) fn index(view: &mut Value, platforms: &Value) -> Result<()> {
    for (platform, part) in platforms.obj() {
        let doc = &part["document"];
        for (local, trace) in doc["flows"].obj() {
            for (fid, anchors) in trace["implements"].obj() {
                view["flows"].knows(fid, "shared flow")?;
                let flow = &mut view["flows"][fid];
                if !flow.has("variants") {
                    flow["variants"] = json!([]);
                }
                flow["variants"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"platform":platform,"flow":local,"visits":anchors}));
            }
        }
        for (id, screen) in doc["screens"].obj() {
            for binding in screen["bindings"].items() {
                let mut record = json!({"platform":platform,"screen":id});
                record
                    .as_object_mut()
                    .unwrap()
                    .extend(binding.obj().clone());
                view["bindings"].as_array_mut().unwrap().push(record);
            }
        }
    }
    Ok(())
}

pub(crate) fn screen(id: &str, screen: &Value) -> Result<()> {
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

fn traces(doc: &Value) -> Result<()> {
    static SLUG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[a-z0-9]+(-[a-z0-9]+)*$").unwrap());
    let screens = &doc["screens"];
    for (id, s) in screens.obj() {
        ensure!(SLUG.is_match(id), "Invalid screen filename component {id}");
        screen(id, s)?;
    }
    for (name, flow) in doc["flows"].obj() {
        let mut previous: Option<&Value> = None;
        for visit in flow["visits"].items() {
            let id = visit["screen"].text();
            screens.knows(id, name)?;
            if let Some(prev) = previous {
                ensure!(visit.has("via"), "Missing navigation trigger in {name}");
                if visit["via"]["kind"] == "control" {
                    ensure!(
                        prev["controls"]
                            .items()
                            .iter()
                            .any(|c| c["id"] == visit["via"]["control"]),
                        "Unknown incoming trigger on previous screen in {name}"
                    );
                }
            } else {
                ensure!(!visit.has("via"), "Invalid entry visit in {name}");
            }
            previous = Some(&screens[id]);
        }
    }
    Ok(())
}

fn anchors(view: &Value) -> Result<()> {
    for (id, flow) in view["flows"].obj() {
        let steps = unique(&flow["steps"], "step")?;
        for variant in flow["variants"].items() {
            let platform = variant["platform"].text();
            flow.get("platforms")
                .unwrap_or(&view["platforms"])
                .knows(platform, "variant platform")?;
            let trace = &view["platforms"][platform]["document"]["flows"][variant["flow"].text()];
            let anchors = &variant["visits"];
            for s in anchors.obj().keys() {
                ensure!(
                    steps.contains(s.as_str()),
                    "{id} step anchor: unknown reference {s}"
                );
            }
            let mut last = 1;
            for step in flow["steps"].items() {
                if let Some(n) = anchors.get(step["id"].text()) {
                    let index = n.as_u64().unwrap_or(0);
                    ensure!(
                        (last..=trace["visits"].items().len() as u64).contains(&index),
                        "{id} / {platform}: invalid visit {n} for {}",
                        step["id"]
                    );
                    last = index;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn validate(view: &Value, actions: &Value) -> Result<()> {
    static PLATFORM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[a-z][a-z0-9]*(-[a-z0-9]+)*$").unwrap());
    for (p, part) in view["platforms"].obj() {
        ensure!(PLATFORM.is_match(p), "Invalid platform ID {p}");
        traces(&part["document"])?;
    }
    anchors(view)?;
    for b in view["bindings"].items() {
        let platform = b["platform"].text();
        let name = b["action"].text();
        actions.knows(name, "bound product action")?;
        let action = &actions[name];
        action
            .get("platforms")
            .unwrap_or(&view["platforms"])
            .knows(platform, "bound feature scope")?;
        let target = &view["platforms"][platform]["document"]["screens"][b["screen"].text()];
        if let Some(control) = b.get("control") {
            ensure!(
                target["controls"]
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
            b["inputs"].obj().len() == action["inputs"].obj().len(),
            "Invalid screen inputs for {name}"
        );
        for (key, slot) in b["inputs"].obj() {
            view["context"].knows(slot.text(), "screen context")?;
            ensure!(
                action["inputs"][key] == view["context"][slot.text()]["type"],
                "Invalid context type for {name} / {key}"
            );
        }
    }
    Ok(())
}
