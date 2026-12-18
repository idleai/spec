//! Apply contract edits to frozen reconciler output and compare the compiled
//! products. The Python experiment chooses candidate contracts, never the verdict.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde_json::{Value, json};
use spec::{Fields, Spec};
use std::{fs, path::PathBuf};

#[derive(Parser)]
struct Args {
    input: PathBuf,
    /// Write a study catalog with the original YAML serializer.
    #[arg(long, conflicts_with = "plan")]
    render: bool,
    /// Print the inventory when no plan is supplied.
    #[arg(long, requires = "output")]
    plan: Option<PathBuf>,
    #[arg(long)]
    output: Option<PathBuf>,
}

fn inventory(doc: &Value) -> Result<Value> {
    let mut actions = json!({});
    for group in doc["features"].obj().values() {
        for flow in group["flows"].obj().values() {
            for (id, item) in flow["actions"].obj() {
                ensure!(!actions.has(id), "duplicate {id}");
                actions[id] = item.clone();
            }
        }
    }
    Ok(actions)
}

// Old grammar control. Declare the rule once in the first applicable operation
// flow, then refer to its ID from the other actions. Preserve all flow defaults.
fn selectors(flow_id: &str, flow: &mut Value, plan: &Value) -> Result<()> {
    let mut ids: Vec<Value> = flow["checks"].obj().keys().map(|k| json!(k)).collect();
    let mut added = false;
    for (key, spec) in plan["additions"].obj() {
        if spec["targets"].items().iter().any(|k| k == flow_id) {
            ensure!(
                flow["actions"].has(flow_id) && !flow["actions"][flow_id].has("checks"),
                "expected one operation with the default checks"
            );
            if spec["targets"][0] == flow_id {
                flow["checks"][key] = spec["rule"].clone();
            }
            ids.push(json!(key));
            added = true;
        }
    }
    if added
        && !flow["checks"]
            .obj()
            .keys()
            .map(String::as_str)
            .eq(ids.iter().map(Fields::text))
    {
        flow["actions"][flow_id]["checks"] = json!(ids);
    }
    Ok(())
}

fn apply(mut doc: Value, plan: &Value) -> Result<Value> {
    ensure!(!doc.has("contracts"), "expected an unfactored spec");
    let mut count = 0;
    for group in doc["features"].as_object_mut().unwrap().values_mut() {
        let Some(flows) = group.get_mut("flows") else {
            continue;
        };
        for (flow_id, flow) in flows.as_object_mut().unwrap() {
            let Some(actions) = flow.get_mut("actions") else {
                continue;
            };
            for (id, item) in actions.as_object_mut().unwrap() {
                if let Some(updated) = plan["actions"].get(id) {
                    *item = updated.clone();
                    count += 1;
                }
            }
            if plan["selectors"] == true && flow_id.starts_with("api.") {
                selectors(flow_id, flow, plan)?;
            }
        }
    }
    ensure!(count == plan["actions"].obj().len(), "unmatched action ID");
    if !plan["contracts"].obj().is_empty() {
        let mut head =
            json!({"format":doc["format"],"product":doc["product"],"contracts":plan["contracts"]});
        head.as_object_mut()
            .unwrap()
            .append(doc.as_object_mut().unwrap());
        doc = head;
    }
    Ok(doc)
}

// For the additional behavioral experiment, build the precise expected delta
// from a separate list of target action IDs and rule bodies. Every old field,
// local exception, reverse association and ordered step must still agree.
fn expected(base: &Spec, plan: &Value) -> Result<(Value, Value)> {
    let mut view = base.view().clone();
    let mut actions = base.actions().clone();
    for (id, spec) in plan["additions"].obj() {
        ensure!(!view["checks"].has(id), "shadowed check {id}");
        if plan["selectors"] == true {
            view["flows"][spec["targets"][0].text()]["checks"][id] = spec["rule"].clone();
        }
        let mut definition = spec["rule"].clone();
        definition["promise"] = definition
            .as_object_mut()
            .unwrap()
            .shift_remove("expect")
            .context("expected outcome")?;
        definition["actions"] = json!([]);
        for (key, action) in actions.as_object_mut().unwrap() {
            if spec["targets"].items().iter().any(|x| x == key) {
                let flow = action["flow"].text().to_owned();
                let mut ids = action["checks"].items().to_vec();
                ids.push(json!(id));
                action["checks"] = json!(ids);
                view["flows"][flow]["actions"][key]["checks"] = json!(ids);
                definition["actions"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(key));
            }
        }
        ensure!(
            definition["actions"].items().len() == spec["targets"].items().len(),
            "unknown target in {id}"
        );
        view["checks"][id] = definition;
    }
    Ok((view, actions))
}

fn main() -> Result<()> {
    let args = Args::parse();
    let original = fs::read(&args.input)?;
    if args.render {
        let value: Value = serde_json::from_slice(&original)?;
        let text = serde_yaml_ng::to_string(&value)?;
        ensure!(
            serde_yaml_ng::from_str::<Value>(&text)? == value,
            "catalog changed"
        );
        print!("{text}");
        return Ok(());
    }
    let doc: Value = serde_yaml_ng::from_slice(&original)?;
    ensure!(
        serde_yaml_ng::to_string(&doc)?.as_bytes() == original,
        "baseline serialization changed"
    );
    let Some(file) = args.plan else {
        let data = if doc.has("interfaces") {
            doc
        } else {
            inventory(&doc)?
        };
        serde_json::to_writer(std::io::stdout(), &data)?;
        return Ok(());
    };
    let plans: Value = serde_json::from_slice(&fs::read(file)?)?;
    let output = args.output.context("output")?;
    let base = Spec::resolve(doc.clone(), args.input.parent().unwrap())?;
    let mut stats = json!({});
    for (mode, plan) in plans.obj() {
        let changed = apply(doc.clone(), plan)?;
        let data = serde_yaml_ng::to_string(&changed)?;
        let dir = output
            .join(mode)
            .join(args.input.parent().unwrap().file_name().unwrap());
        fs::create_dir_all(&dir)?;
        let path = dir.join("main.yaml");
        spec::atomic_write(&path, data.as_bytes())?;
        drop(changed);
        let parsed: Value = serde_yaml_ng::from_slice(&fs::read(&path)?)?;
        let verified = Spec::resolve(parsed, &dir).with_context(|| format!("checking {mode}"))?;
        let modified;
        let (view, actions) = if plan["additions"].obj().is_empty() {
            (base.view(), base.actions())
        } else {
            modified = expected(&base, plan)?;
            (&modified.0, &modified.1)
        };
        ensure!(
            actions == verified.actions(),
            "{mode}: compiled actions differ"
        );
        ensure!(
            view == verified.view(),
            "{mode}: compiled flows, checks or model differ"
        );
        stats[mode] = json!({"bytes":data.len(),"checks":view["checks"].obj().len(),
            "flows":view["flows"].obj().len(),"actions":actions.obj().len(),"equal":true});
        eprintln!(
            "{} {mode}: verified {} bytes",
            args.input.display(),
            data.len()
        );
    }
    serde_json::to_writer(std::io::stdout(), &stats)?;
    Ok(())
}
