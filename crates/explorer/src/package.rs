//! Compile deterministic controls, visits and checks. Model prose can name an
//! exploratory story, but cannot supply an observed result or an action binding.
use crate::{
    explore::{Decision, Run},
    model::digest,
    task::{Node, State},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use spec::{Fields, Spec};
use std::{collections::BTreeSet, fs, path::Path};

fn screen(nodes: &[Node], product: &str) -> Value {
    let title = nodes
        .iter()
        .rev()
        .find(|n| n.role == "heading")
        .or_else(|| nodes.iter().find(|n| n.states.contains(&State::Selected)))
        .map_or(product, |n| &n.label);
    let mut regions = vec![json!({"id":"content","name":title,"parent":"viewport"})];
    let mut controls = vec![];
    let mut checks = vec![];
    for (i, node) in nodes.iter().enumerate() {
        let id = format!("item-{}", i + 1);
        let state = node
            .states
            .iter()
            .map(|s| json!(s).text().to_owned())
            .collect::<Vec<_>>()
            .join(", ");
        if matches!(
            node.role.as_str(),
            "heading" | "alert" | "status" | "region" | "text" | "dialog"
        ) {
            regions
                .push(json!({"id":id,"name":node.label,"parent":"content","contents":node.role}));
        } else {
            let mut control =
                json!({"id":id,"label":node.label,"role":node.role,"region":"content"});
            if !state.is_empty() {
                control["value"] = json!(state);
            }
            controls.push(control);
        }
        if !state.is_empty()
            || matches!(node.role.as_str(), "heading" | "alert" | "status" | "text")
        {
            let visible = if state.is_empty() { "visible" } else { &state };
            checks.push(
                json!({"ref":id,"given":format!("The “{title}” view is open."),
                "probe":format!("Inspect the {}.",node.role),
                "expect":format!("“{}” is {visible}.",node.label)}),
            );
        }
    }
    json!({"title":title,"regions":regions,"controls":controls,"checks":checks})
}

fn instruction(run: &Run, from: usize, target: usize) -> String {
    let node = &run.visits[from].nodes[target - 1];
    if node.field() {
        format!("Fill in “{}”.", node.label)
    } else if let Some(index) = run.task.occurrence(node) {
        format!(
            "Choose the “{}” {} at position {index} among visible matches.",
            node.label, node.role
        )
    } else {
        format!("Choose the “{}” {}.", node.label, node.role)
    }
}

// Facts use one-based visit numbers. Trace a delayed change back through
// waits, stopping at the first action or unrelated screen refresh.
fn trigger(run: &Run, visit: usize) -> Option<(usize, usize)> {
    let (i, arrival) = run.visits[..visit]
        .iter()
        .enumerate()
        .rev()
        .find(|(_, v)| !run.settings.policy.delayed_results() || v.via != Some(Decision::Wait))?;
    Some((i, arrival.via?.target()?))
}

fn condition(run: &Run, visit: usize) -> String {
    let action = if let Some((i, target)) = trigger(run, visit) {
        let mut text = instruction(run, i - 1, target);
        text[..1].make_ascii_lowercase();
        if i + 1 < visit {
            text.pop();
            text.push_str(" and wait for the view to update.");
        }
        text
    } else {
        "wait for the view to update.".into()
    };
    let platform = match run.settings.platform {
        crate::task::Platform::Web => "the web",
        crate::task::Platform::Ios => "iOS",
    };
    format!("On {platform}, I {action}")
}

fn anchors(run: &Run, flow: &Value) -> Result<Value> {
    let mut anchors = json!({});
    let mut start = 0;
    for step in flow["steps"].items() {
        let name = step.obj().keys().next().unwrap();
        if let Some(test) = run.task.anchors.get(name) {
            let offset = run.visits[start..]
                .iter()
                .position(|v| v.nodes.iter().any(|n| test.matches(n)))
                .with_context(|| format!("No ordered observation for step {name}"))?;
            start += offset;
            anchors[name] = json!(start + 1);
        }
    }
    Ok(anchors)
}

fn link_visuals(trace: &mut Value, run: &Run) {
    if run.screenshots.is_empty() {
        return;
    }
    let url = format!(
        "review.html#{}.{}",
        run.settings.platform.id(),
        run.task.flow
    );
    let mut links = trace["links"].items().to_vec();
    if !links.iter().any(|l| l == "visuals.json") {
        links.push(json!("visuals.json"));
    }
    if !links.iter().any(|l| l == &url || l["url"] == url) {
        links.push(json!({"title":"Review screenshots","url":url}));
    }
    trace["links"] = Value::Array(links);
}

fn reconcile(
    run: &Run,
    seed: Option<&Value>,
    source: &str,
) -> Result<(Option<Value>, &'static str)> {
    let Some(story) = &run.story else {
        return Ok((seed.cloned(), "partial"));
    };
    let task = &run.task;
    let platform = run.settings.platform.id();
    let trace_id = format!("explorer.{}", task.flow);
    let mut root = seed.cloned().unwrap_or_else(|| {
        json!({
            "format":spec::PRODUCT_FORMAT,
            "product":{"name":task.product,"purpose":story,
                "roles":{(&task.role):format!("A person using {}.",task.product)}},
            "features":{},"platforms":{}
        })
    });
    let part = &mut root["platforms"][platform];
    if part.is_null() {
        *part = json!({"document":{"platform":platform,"flows":{},"screens":{}}});
    }
    let doc = &mut part["document"];
    if let Some(old) = doc["flows"].get_mut(&trace_id) {
        if old["source_id"] != source {
            return Ok((Some(root), "drift"));
        }
        // Repeating the same observations can add a first set of pictures
        // without replacing the recorded steps or the author's checks.
        link_visuals(old, run);
        return Ok((Some(root), "unchanged"));
    }
    let path = format!("observations/{source}.json");
    let mut visits = vec![];
    let mut steps = vec![];
    let mut mapping = json!({});
    let last = &run.facts[run.selected.last().unwrap() - 1];
    let triggers: BTreeSet<_> = run
        .selected
        .iter()
        .filter_map(|&n| trigger(run, run.facts[n - 1].visit).map(|(i, _)| i))
        .collect();
    for (i, visit) in run.visits.iter().enumerate() {
        let view = screen(&visit.nodes, &task.product);
        let id = format!("view-{}", &digest(&serde_json::to_vec(&view)?)[..16]);
        if let Some(existing) = doc["screens"].get(&id) {
            // A reviewer may have added a note, lock or other metadata. Reuse
            // the whole record only when every observed field still matches.
            ensure!(
                view.obj()
                    .iter()
                    .all(|(key, value)| existing.get(key) == Some(value)),
                "Screen {id} differs from its recorded view"
            );
        } else {
            doc["screens"][&id] = view;
        }
        let mut entry = json!({"screen":id});
        if let Some(n) = visit.via.and_then(Decision::target) {
            entry["via"] = json!({"kind":"control","control":format!("item-{n}")});
            if i < last.visit
                && (triggers.contains(&i)
                    || visit.nodes != run.visits[i - 1].nodes
                    || run.visits[i - 1].nodes[n - 1].field())
            {
                let step = format!("act-{}", steps.len() + 1);
                steps.push(json!({(&step):instruction(run,i-1,n)}));
                mapping[step] = json!(i);
            }
        } else if i > 0 {
            entry["via"] = json!({"kind":"sequence-only"});
        }
        visits.push(entry);
    }

    let feature = &mut root["features"][&task.feature];
    if feature.is_null() {
        *feature = json!({"goal":story,"flows":{}});
    }
    let flow = &mut feature["flows"][&task.flow];
    let mut trace = json!({"title":story,"links":[path],"source_id":source,"visits":visits});
    link_visuals(&mut trace, run);
    if flow.is_null() {
        let node = &run.visits[last.visit - 1].nodes[last.node - 1];
        steps.push(json!({"inspect":format!("Inspect the “{}” {}.",node.label,node.role)}));
        mapping["inspect"] = json!(last.visit);
        *flow = json!({"as":task.role,"story":story,"steps":steps});
    } else {
        mapping = anchors(run, flow)?;
    }
    if !mapping.obj().is_empty() {
        trace["implements"] = json!({(&task.flow):mapping});
    }
    // UI observations must not silently become requirements on an API action.
    if !flow["actions"].obj().values().any(|a| !a.has("checks")) {
        for &number in &run.selected {
            let fact = &run.facts[number - 1];
            let key = format!("seen.{platform}.{}.{}", task.flow, number);
            ensure!(!flow["checks"].has(&key), "Check {key} already exists");
            flow["checks"][key] = json!({"basis":"observed","when":condition(run,fact.visit),
                "expect":fact.expect,"links":[format!("{path}#/{}/nodes/{}",fact.visit-1,fact.node-1)]});
        }
    }
    root["platforms"][platform]["document"]["flows"][trace_id] = trace;
    if let Some(original) = seed {
        for path in spec::protected_paths(original) {
            ensure!(
                original.pointer(&path) == root.pointer(&path),
                "Protected field changed at {path}"
            );
        }
    }
    Ok((
        Some(root),
        if seed.is_some() {
            "reconciled"
        } else {
            "generated"
        },
    ))
}

pub(crate) fn json_bytes(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub(crate) fn file(path: &Path, data: &[u8], verify: bool) -> Result<()> {
    if verify {
        ensure!(
            fs::read(path)? == data,
            "Replay mismatch in {}",
            path.display()
        );
    } else {
        spec::atomic_write(path, data)?;
    }
    Ok(())
}

fn count(n: usize, unit: &str) -> String {
    let suffix = if n == 1 { "" } else { "s" };
    format!("{n} {unit}{suffix}")
}

// A new output directory must still contain the earlier explorer records cited
// by its seed. Only copy content-addressed JSON that matches its file name.
fn previous(seed: &Value, base: &Path, dest: &Path, verify: bool) -> Result<()> {
    let mut seen = BTreeSet::new();
    for part in seed["platforms"].obj().values() {
        for (id, trace) in part["document"]["flows"].obj() {
            let name = trace["source_id"].text();
            if !id.starts_with("explorer.")
                || !name.starts_with("obs-")
                || name.len() != 68
                || !name[4..].bytes().all(|c| c.is_ascii_hexdigit())
                || !seen.insert(name)
            {
                continue;
            }
            let relative = format!("observations/{name}.json");
            let data =
                fs::read(base.join(&relative)).with_context(|| format!("Missing {relative}"))?;
            ensure!(digest(&data) == name[4..], "Changed observation {name}");
            file(&dest.join(relative), &data, verify)?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub fn publish(
    out: &Path,
    seed: Option<&Value>,
    input: Option<&Path>,
    run: &Run,
    verify: bool,
) -> Result<u8> {
    publish_output(out, seed, input, run, verify, false, false)
}

pub fn publish_output(
    out: &Path,
    seed: Option<&Value>,
    input: Option<&Path>,
    run: &Run,
    verify: bool,
    protocol: bool,
    split_web: bool,
) -> Result<u8> {
    if split_web {
        crate::split::validate(input, out, verify)?;
    }
    let observations = json_bytes(&run.visits)?;
    let name = format!("obs-{}", digest(&observations));
    let (doc, status) = reconcile(run, seed, &name)?;
    let partial = matches!(status, "partial" | "drift");
    let archive = json_bytes(run)?;
    let yaml = doc.as_ref().map(serde_yaml_ng::to_string).transpose()?;
    let split_files = if split_web {
        doc.as_ref().map(crate::split::files).transpose()?
    } else {
        None
    };
    let actions = run
        .visits
        .iter()
        .filter(|v| v.via.and_then(Decision::target).is_some())
        .count();
    let views = run
        .visits
        .iter()
        .map(|v| json!(v.nodes).to_string())
        .collect::<BTreeSet<_>>()
        .len();
    let mut report = json!({
        "status":status,"stop":run.stop,"model":run.settings.model,"platform":run.settings.platform,
        "seed_sha256":seed.map(|s|digest(s.to_string().as_bytes())),
        "package_sha256":yaml.as_ref().map(|s|digest(s.as_bytes())),
        "run_sha256":digest(&archive),"source_id":name,
        "visits":run.visits.len(),
        "actions":actions, "distinct_views":views,
        "selected_facts":run.selected,"requests":run.answers.len(),
        "prompt_tokens":run.answers.iter().map(|a|a.prompt_tokens).sum::<u64>(),
        "completion_tokens":run.answers.iter().map(|a|a.completion_tokens).sum::<u64>(),
        "reasoning_tokens":run.answers.iter().map(|a|a.reasoning_tokens).sum::<u64>()
    });
    if split_web {
        report["artifact_format"] = json!("split-web-v1");
        if let Some(files) = &split_files {
            let (hash, hashes) = crate::split::hashes(files);
            report["package_sha256"] = json!(hash);
            report["artifact_sha256"] = hashes;
        }
    }
    if !run.screenshots.is_empty() {
        report["screenshots"] = json!(run.screenshots.iter().filter(|f| f.saved()).count());
    }
    let temp;
    let dir = if verify {
        out
    } else {
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        temp = tempfile::tempdir_in(parent)?;
        fs::create_dir(temp.path().join("observations"))?;
        temp.path()
    };
    let previous_package = seed.zip(input.map(|path| {
        if path.is_dir() {
            path
        } else {
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
        }
    }));
    if let Some((original, base)) = previous_package {
        previous(original, base, dir, verify)?;
    }
    file(
        &dir.join(format!("observations/{name}.json")),
        &observations,
        verify,
    )?;
    file(&dir.join("run.json"), &archive, verify)?;
    crate::visual::publish(
        dir,
        previous_package,
        doc.as_ref(),
        run,
        &name,
        status,
        verify,
    )?;
    file(&dir.join("report.json"), &json_bytes(&report)?, verify)?;
    let entry = dir.join("main.yaml");
    if let Some(yaml) = yaml {
        if let Some(files) = &split_files {
            for (name, data) in files {
                file(&dir.join(name), data, verify)?;
            }
        } else {
            file(&entry, yaml.as_bytes(), verify)?;
        }
        ensure!(
            Some(Spec::load(&entry)?.state()) == doc.as_ref(),
            "Package changed on serialization"
        );
    } else {
        for name in if split_web {
            &crate::split::NAMES[..]
        } else {
            &["main.yaml"][..]
        } {
            ensure!(
                !dir.join(name).try_exists()?,
                "Unexpected product for an incomplete journey"
            );
        }
    }
    if !verify {
        ensure!(!out.try_exists()?, "Output appeared during exploration");
        fs::rename(dir, out)?;
    }
    let summary = format!(
        "{}{} | {} | {} | {} | {}",
        if verify { "verified " } else { "" },
        status,
        count(actions, "action"),
        count(views, "view"),
        count(
            run.answers.len(),
            if run.settings.model == "single-choice"
                || matches!(
                    run.settings.policy,
                    crate::explore::Policy::V4 | crate::explore::Policy::V5
                )
            {
                "planner call"
            } else {
                "model call"
            }
        ),
        out.display()
    );
    if protocol {
        eprintln!("{summary}");
    } else {
        println!("{summary}");
    }
    let viewer = out.join("review.html");
    if !verify && viewer.is_file() {
        if protocol {
            eprintln!("Visual review  {}", viewer.display());
        } else {
            println!("Visual review  {}", viewer.display());
        }
    }
    Ok(if partial { 3 } else { 0 })
}
