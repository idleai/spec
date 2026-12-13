use crate::{Fields, Spec, unique};
use anyhow::{Result, anyhow, ensure};
use petgraph::{
    algo::toposort,
    graph::{DiGraph, NodeIndex},
    visit::{Dfs, Reversed},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Edges point from a flow to the components it calls. A feature's uses are membership, not calls.
pub(super) struct FlowGraph {
    graph: DiGraph<String, ()>,
    ids: HashMap<String, NodeIndex>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Impact {
    pub flow: String,
    pub features: Vec<String>,
    pub flows: Vec<String>,
    pub cases: Vec<String>,
    pub platforms: Vec<String>,
}

impl Spec {
    /// Reverse reachability, ordered by declaration. Cases are related, not proof of coverage.
    pub fn impact(&self, flow: &str) -> Result<Impact> {
        let start = *self
            .graph
            .ids
            .get(flow)
            .ok_or_else(|| anyhow!("Unknown flow {flow}"))?;
        let reverse = Reversed(&self.graph.graph);
        let mut search = Dfs::new(reverse, start);
        let mut affected = HashSet::new();
        while let Some(n) = search.next(reverse) {
            affected.insert(self.graph.graph[n].as_str());
        }
        let mut cases = HashSet::new();
        let mut platforms = HashSet::new();
        let mut flows = vec![];
        for (id, f) in self.view["flows"].obj() {
            if affected.contains(id.as_str()) {
                flows.push(id.clone());
                cases.extend(f["cases"].items().iter().map(Fields::text));
                platforms.extend(f["variants"].items().iter().map(|v| v["platform"].text()));
            }
        }
        let features = self.view["features"]
            .obj()
            .iter()
            .filter(|(_, f)| {
                f["flows"]
                    .items()
                    .iter()
                    .any(|id| affected.contains(id.text()))
            })
            .map(|(key, _)| key.clone())
            .collect();
        Ok(Impact {
            flow: flow.into(),
            features,
            flows,
            cases: self.view["cases"]
                .items()
                .iter()
                .map(|c| c["id"].text())
                .filter(|c| cases.contains(c))
                .map(str::to_owned)
                .collect(),
            platforms: self.view["platforms"]
                .obj()
                .keys()
                .filter(|p| platforms.contains(p.as_str()))
                .cloned()
                .collect(),
        })
    }
}

fn collect_checks(checks: &mut Value, owner: &Value) -> Result<()> {
    for (key, check) in owner["checks"].obj() {
        ensure!(!checks.has(key), "Duplicate check: {key}");
        let mut entry = json!({"promise":check.get("expect").unwrap_or(check),"actions":[]});
        for (k, v) in check.obj() {
            if k != "expect" {
                entry[k] = v.clone();
            }
        }
        checks[key] = entry;
    }
    Ok(())
}

fn compatible(left: &Value, right: &Value, label: &str) -> Result<()> {
    if left.has("platforms") && right.has("platforms") {
        ensure!(
            left["platforms"]
                .items()
                .iter()
                .any(|v| right["platforms"].items().contains(v)),
            "{label}: no common platform"
        );
    }
    Ok(())
}

fn declarations(root: &Value, model: &Value, view: &mut Value) -> Result<HashMap<String, String>> {
    let mut owners = HashMap::new();
    collect_checks(&mut view["checks"], &root["product"])?;
    for (name, feature) in root["features"].obj() {
        let mut members: Vec<Value> = feature["flows"]
            .obj()
            .keys()
            .cloned()
            .map(Value::String)
            .collect();
        for fid in feature["uses"].items() {
            ensure!(!members.contains(fid), "Duplicate flow in feature {name}");
            members.push(fid.clone());
        }
        let mut record = json!({"goal":feature["goal"],"flows":members});
        for field in ["platforms", "checks"] {
            if feature.has(field) {
                record[field] = feature[field].clone();
            }
        }
        for p in feature["platforms"].items() {
            root["platforms"].knows(p.text(), name)?;
        }
        view["features"][name] = record;
        collect_checks(&mut view["checks"], feature)?;
        for (id, flow) in feature["flows"].obj() {
            ensure!(
                owners.insert(id.clone(), name.clone()).is_none(),
                "Duplicate shared flow: {id}"
            );
            root["product"]["people"].knows(flow["actor"].text(), "flow actor")?;
            if let Some(service) = flow.get("service") {
                model["services"].knows(service.text(), "flow service")?;
            }
            let mut built = flow.clone();
            let scope = feature.get("platforms").unwrap_or(&root["platforms"]);
            for p in flow["platforms"].items() {
                scope.knows(p.text(), id)?;
            }
            if feature.has("platforms") && !flow.has("platforms") {
                built["platforms"] = feature["platforms"].clone();
            }
            let steps: Vec<_> = flow["steps"]
                .items()
                .iter()
                .map(|s| {
                    let (key, body) = s.obj().iter().next().unwrap();
                    let mut step = json!({"id":key});
                    if body.is_string() {
                        step["intent"] = body.clone();
                    } else {
                        step.as_object_mut().unwrap().extend(body.obj().clone());
                    }
                    step
                })
                .collect();
            built["steps"] = Value::Array(steps);
            unique(&built["steps"], &format!("{id} step"))?;
            view["flows"][id] = built;
            collect_checks(&mut view["checks"], flow)?;
        }
    }
    for (name, feature) in view["features"].obj() {
        for f in feature["flows"].items() {
            view["flows"].knows(f.text(), name)?;
            compatible(feature, &view["flows"][f.text()], name)?;
        }
    }
    Ok(owners)
}

fn actions(model: &Value, view: &mut Value, owners: &HashMap<String, String>) -> Result<Value> {
    let mut actions = json!({});
    for (name, action) in model["actions"].obj() {
        let fid = action["flow"].text();
        view["flows"].knows(fid, "owning flow")?;
        let owner = &owners[fid];
        ensure!(
            action["kind"] != "query" || action["changes"].items().is_empty(),
            "Query {name} cannot change stored state"
        );
        if let Some(service) = action.get("service") {
            model["services"].knows(service.text(), name)?;
        }
        actions[name] = json!({"feature":owner});
        actions[name]
            .as_object_mut()
            .unwrap()
            .extend(action.obj().clone());
        if let Some(platforms) = view["flows"][fid].get("platforms") {
            actions[name]["platforms"] = platforms.clone();
        }
        view["features"][owner]["actions"][name] = action.clone();
        for check in action["checks"].items() {
            view["checks"].knows(check.text(), "action check")?;
            view["checks"][check.text()]["actions"]
                .as_array_mut()
                .unwrap()
                .push(json!(name));
        }
        for check in action["errors"].obj().values() {
            action["checks"].knows(check.text(), "failure check")?;
        }
        for change in action["changes"].items() {
            let mut item = json!({"action":name});
            item.as_object_mut().unwrap().extend(change.obj().clone());
            view["changes"].as_array_mut().unwrap().push(item);
        }
    }
    Ok(actions)
}

fn evidence(model: &Value, checks: &Value) -> Result<()> {
    let mut sourced = HashSet::new();
    for source in model["sources"].obj().values() {
        for c in source["supports"].items() {
            checks.knows(c.text(), "evidence check")?;
            if source.has("url") && (!source.has("basis") || source["basis"] == "documented") {
                sourced.insert(c.text());
            }
        }
    }
    for (key, check) in checks.obj() {
        ensure!(
            check["basis"] != "documented" || sourced.contains(key.as_str()),
            "Documented check {key} needs a source URL and supports link"
        );
    }
    Ok(())
}

impl FlowGraph {
    fn build(view: &Value, actions: &Value) -> Result<Self> {
        let mut graph = DiGraph::new();
        let flows = &view["flows"];
        let ids: HashMap<_, _> = flows
            .obj()
            .keys()
            .map(|k| (k.clone(), graph.add_node(k.clone())))
            .collect();
        for (id, flow) in flows.obj() {
            for step in flow["steps"].items() {
                if let Some(actor) = step.get("actor") {
                    view["product"]["people"].knows(actor.text(), "step actor")?;
                }
                if let Some(a) = step.get("perform") {
                    actions.knows(a.text(), "step action")?;
                    compatible(flow, &actions[a.text()], id)?;
                }
                if let Some(child) = step.get("use").and_then(Value::as_str) {
                    flows.knows(child, "component flow")?;
                    compatible(flow, &flows[child], id)?;
                    graph.update_edge(ids[id], ids[child], ());
                }
            }
        }
        Ok(Self { graph, ids })
    }

    fn link_cases(&self, view: &mut Value) -> Result<()> {
        let order = toposort(&self.graph, None).map_err(|cycle| {
            anyhow!(
                "Recursive flow composition at {}",
                self.graph[cycle.node_id()]
            )
        })?;
        let mut related = vec![HashSet::new(); self.graph.node_count()];
        let cases = view["cases"].clone();
        unique(&cases, "case")?;
        let direct = |record: &Value| -> HashSet<usize> {
            cases
                .items()
                .iter()
                .enumerate()
                .filter(|(_, case)| {
                    case["covers"]
                        .items()
                        .iter()
                        .any(|c| record["checks"].has(c.text()))
                        || record["steps"].items().iter().any(|s| {
                            s.has("perform")
                                && case["steps"]
                                    .items()
                                    .iter()
                                    .any(|cs| cs["perform"] == s["perform"])
                        })
                })
                .map(|(i, _)| i)
                .collect()
        };
        let attach = |record: &mut Value, set: &HashSet<usize>| {
            if !set.is_empty() {
                record["cases"] = Value::Array(
                    cases
                        .items()
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| set.contains(i))
                        .map(|(_, c)| c["id"].clone())
                        .collect(),
                );
            }
        };
        for n in order.into_iter().rev() {
            let flow = &mut view["flows"][&self.graph[n]];
            let mut found = direct(flow);
            for child in self.graph.neighbors(n) {
                found.extend(&related[child.index()]);
            }
            attach(flow, &found);
            related[n.index()] = found;
        }
        for feature in view["features"].as_object_mut().unwrap().values_mut() {
            let mut found = direct(feature);
            for id in feature["flows"].items() {
                found.extend(&related[self.ids[id.text()].index()]);
            }
            attach(feature, &found);
        }
        Ok(())
    }
}

pub(super) fn index(root: &Value) -> Result<(Value, Value, FlowGraph)> {
    let model = &root["includes"]["model"]["document"];
    let examples = &root["includes"]["examples"]["document"];
    let mut view = json!({"product":root["product"],"features":{},"flows":{},"checks":{},
        "types":{},"storage":{"resources":[]},"services":{},"context":{},"bindings":[],"changes":[],
        "cases":[],"fixtures":{},"platforms":root["platforms"]});
    for key in ["types", "storage", "services", "context"] {
        if model.has(key) {
            view[key] = model[key].clone();
        }
    }
    for key in ["cases", "fixtures"] {
        if examples.has(key) {
            view[key] = examples[key].clone();
        }
    }
    let owners = declarations(root, model, &mut view)?;
    evidence(model, &view["checks"])?;
    let actions = actions(model, &mut view, &owners)?;
    let graph = FlowGraph::build(&view, &actions)?;
    graph.link_cases(&mut view)?;
    crate::surface::index(&mut view, &root["platforms"])?;
    Ok((view, actions, graph))
}

impl Spec {
    /// Collect the operations reachable through explicit steps and composed flows.
    /// A declaration of action ownership alone does not establish a call.
    pub fn reachable_actions(&self, flow: &str) -> Result<std::collections::BTreeSet<&str>> {
        let start = *self
            .graph
            .ids
            .get(flow)
            .ok_or_else(|| anyhow!("Unknown flow {flow}"))?;
        let mut search = Dfs::new(&self.graph.graph, start);
        let mut actions = std::collections::BTreeSet::new();
        while let Some(index) = search.next(&self.graph.graph) {
            let id = &self.graph.graph[index];
            for step in self.view["flows"][id]["steps"].items() {
                if let Some(action) = step["perform"].as_str() {
                    actions.insert(action);
                }
            }
        }
        Ok(actions)
    }
}
