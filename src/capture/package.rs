//! Turn observed visits into provisional stories. A standalone screen never implies navigation.
use super::{Fields, inventory::Front, read_json, source::reference};
use crate::Spec;
use anyhow::{Context, Result, ensure};
use indexmap::IndexSet;
use regex::Regex;
use serde_json::{Value, json};
use std::{fs, path::Path, sync::LazyLock};

fn identifier(label: &str, used: &Value) -> String {
    static OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^a-z0-9]+").unwrap());
    let ascii = OTHER
        .replace_all(&label.to_lowercase(), "-")
        .trim_matches('-')
        .to_owned();
    let base = ascii[..ascii.len().min(60)].trim_end_matches('-');
    let base = if base.is_empty() { "task" } else { base };
    let mut key = base.to_owned();
    let mut n = 1;
    while used.has(&key) {
        n += 1;
        key = format!("{base}-{n}");
    }
    key
}

fn task(label: &str, first: &Value, last: &Value, people: &mut Value, key: &str) -> Value {
    let actor = people
        .obj()
        .iter()
        .find(|(_, v)| **v == first["actor"])
        .map(|(k, _)| k.clone())
        .unwrap_or_else(|| identifier(first["actor"].text().split(" or ").next().unwrap(), people));
    people[&actor] = first["actor"].clone();
    json!({"actor":actor,"story":label,"when":first["state"],"steps":[{"start":first["intent"]}],
        "checks":{(format!("{key}-visible")):{"basis":"observed","expect":last["state"]}}})
}

fn visits(ids: &Value, moves: &Value) -> Result<Value> {
    ensure!(
        ids.items().len() == moves.items().len() + 1,
        "Incorrect number of triggers"
    );
    let mut visits = vec![json!({"screen":ids[0]})];
    for (id, m) in ids.items()[1..].iter().zip(moves.items()) {
        let via = if !m["control"].is_null() {
            json!({"kind":"control","control":m["operation"].text().strip_prefix("control.").context("Invalid control operation")?})
        } else if m["basis"] == "sequence-only" {
            json!({"kind":"sequence-only"})
        } else {
            json!({"kind":"unresolved-hotspot"})
        };
        visits.push(json!({"screen":id,"via":via}));
    }
    Ok(Value::Array(visits))
}

pub fn trigger_counts(moves: &Value) -> Value {
    let (mut total, mut named, mut unknown) = (0, 0, 0);
    for m in moves.obj().values().flat_map(Fields::items) {
        total += 1;
        if m["control"].is_string() {
            named += 1;
        } else if m["basis"] == "recorded-hotspot" {
            unknown += 1;
        }
    }
    json!({"recorded_transitions":total,"identified_controls":named,"unresolved_hotspots":unknown,"unrecorded_gestures":total-named-unknown})
}

pub fn triggers(front: &Front, records: &Value) -> Value {
    let mut result = json!({});
    for (fid, positions) in &front.moves {
        let mut moves = vec![];
        for (i, rect) in positions.iter().enumerate() {
            let id = front.flows[fid]["screens"][i].text();
            let view = &records[id]["view"];
            let mut item = json!({"basis":"sequence-only","control":null});
            if let Some(rect) = rect {
                item["basis"] = json!("recorded-hotspot");
                let target = front.media[id]
                    .targets
                    .iter()
                    .find(|(_, r)| *r == rect)
                    .unwrap()
                    .0;
                let control = &view["targets"][target];
                if let Some(c) = view["controls"]
                    .items()
                    .iter()
                    .find(|c| c["id"] == *control)
                {
                    let region = view["regions"]
                        .items()
                        .iter()
                        .find(|r| r["id"] == c["region"])
                        .unwrap();
                    item = json!({"basis":"recorded-hotspot","control":c["label"],"operation":format!("control.{}",control.text()),"action":c["action"],"region":region["name"]});
                }
            }
            moves.push(item);
        }
        result[fid] = Value::Array(moves);
    }
    result
}

pub fn write(dir: &Path, r: &Value, records: &Value) -> Result<()> {
    let pf = r["platform"].text();
    let release = r["release"].text();
    let mut screens = json!({});
    for (id, record) in records.obj() {
        let mut observation = record["view"].clone();
        observation.as_object_mut().unwrap().shift_remove("targets");
        observation["evidence"] =
            json!({"release":release,"checked":record["checked"],"url":reference("screens",id)});
        screens[id] = observation;
    }
    let (mut people, mut flows, mut traces) = (json!({}), json!({}), json!({}));
    for (fid, flow) in r["flows"].obj() {
        let label = flow["name"].text();
        let ids = &flow["screens"];
        let key = identifier(label, &flows);
        let n = ids.items().len();
        let last = &screens[ids[n - 1].text()];
        let mut story = task(label, &screens[ids[0].text()], last, &mut people, &key);
        let mut anchors = json!({"start":1});
        let moves = &r["flow_triggers"][fid];
        if n > 1 {
            let steps = story["steps"].as_array_mut().unwrap();
            if let Some(action) = moves[n - 2].get("action") {
                steps.push(json!({"act":action}));
                anchors["act"] = json!(n - 1);
            }
            steps.push(json!({"inspect":last["title"]}));
            anchors["inspect"] = json!(n);
        }
        flows[&key] = story;
        traces[&key] = json!({"title":label,"source_id":fid,"release":release,"source_url":reference("flows",fid),
            "visits":visits(ids,moves)?,"implements":{(key.clone()):anchors}});
    }
    if flows.obj().is_empty() {
        for screen in screens.obj().values() {
            let key = identifier(screen["title"].text(), &flows);
            flows[&key] = task(screen["intent"].text(), screen, screen, &mut people, &key);
        }
    }
    let coverage = json!({"basis":r["inventory_basis"],"status":r["status"],"release_totals":r["release_totals"],"standalone_screens":r["outside_listed_flows"]});
    let mut details = coverage.clone();
    details["flows"] = json!(traces.obj().keys().collect::<Vec<_>>());
    details["screens"] = json!(screens.obj().len());
    let doc = json!({"platform":pf,"listing":r["listing"],"coverage":coverage,"releases":{(release):details},"flows":traces,"screens":screens});
    let file = format!("{pf}.yaml");
    let tasks = flows
        .obj()
        .values()
        .map(|v| v["story"].text().trim_end_matches('.'))
        .collect::<IndexSet<_>>()
        .into_iter()
        .take(3)
        .collect::<Vec<_>>();
    let purpose = if tasks.len() == 1 {
        tasks[0].to_owned()
    } else {
        format!(
            "Tasks in scope include {}",
            tasks
                .iter()
                .map(|t| format!("“{t}”"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let goal = if flows.obj().len() == 1 {
        flows.obj().values().next().unwrap()["steps"][0]["start"]
            .text()
            .into()
    } else {
        tasks.join(" · ")
    };
    let entry = json!({"format":"spec/product","product":{"name":r["product"],"purpose":purpose,
        "scope":"Observed tasks in one release. Roles and business effects still need review.","people":people},
        "features":{"observed-tasks":{"goal":goal,"flows":flows}},
        "platforms":{(pf):{"file":file,"view_format":if pf=="web"{"html"}else{"swiftui"}}}});
    fs::write(dir.join(file), serde_yaml_ng::to_string(&doc)?)?;
    fs::write(dir.join("main.yaml"), serde_yaml_ng::to_string(&entry)?)?;
    fs::write(dir.join("main.md"), crate::markdown::render(&entry))?;
    Ok(())
}

pub fn verify(dir: &Path, expected: &Value, refs: &Value) -> Result<Value> {
    let r = read_json(&dir.join("coverage.json"))?;
    ensure!(
        expected.obj().iter().all(|(k, v)| r.get(k) == Some(v)),
        "Published coverage differs from references"
    );
    ensure!(
        read_json(&dir.join("references.json"))? == *refs,
        "Published references differ from inventory"
    );
    let moves = &r["flow_triggers"];
    ensure!(
        moves.obj().len() == r["flows"].obj().len() && r["triggers"] == trigger_counts(moves),
        "Incorrect trigger counts"
    );
    ensure!(dir.join("main.md").is_file(), "Missing Markdown partner");
    let spec = Spec::load(&dir.join("main.yaml"))?;
    let root = spec.state();
    let doc = &root["platforms"][r["platform"].text()]["document"];
    ensure!(
        root["platforms"].obj().len() == 1
            && root["product"]["name"] == r["product"]
            && doc["listing"] == r["listing"]
            && doc["releases"].obj().len() == 1
            && doc["releases"].has(r["release"].text()),
        "Product or release differs from inventory"
    );
    ensure!(
        doc["screens"].obj().len() == r["screens"].items().len(),
        "Changed screen inventory"
    );
    for id in r["screens"].items() {
        let e = &doc["screens"][id.text()]["evidence"];
        chrono::NaiveDate::parse_from_str(e["checked"].text(), "%Y-%m-%d")?;
        ensure!(
            e["url"] == reference("screens", id.text()) && e["release"] == r["release"],
            "Changed screen evidence"
        );
    }
    ensure!(
        doc["flows"].obj().len() == r["flows"].obj().len(),
        "Changed flow inventory"
    );
    for (id, flow) in r["flows"].obj() {
        let trace = doc["flows"]
            .obj()
            .values()
            .find(|t| t["source_id"] == *id)
            .context("Missing trace")?;
        ensure!(
            moves[id].is_array()
                && trace["release"] == r["release"]
                && trace["source_url"] == reference("flows", id)
                && trace["visits"] == visits(&flow["screens"], &moves[id])?
                && !trace["implements"].obj().is_empty(),
            "Changed trace order, mapping or gesture"
        );
    }
    Ok(r)
}
