use crate::{Fields, Spec, indexed, unique};
use anyhow::{Result, anyhow, ensure};
use petgraph::{
    algo::toposort,
    graph::{DiGraph, NodeIndex},
    visit::{Dfs, Reversed, Walker},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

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
    pub platforms: Vec<String>,
}

impl Spec {
    /// Reverse reachability, ordered by declaration.
    pub fn impact(&self, flow: &str) -> Result<Impact> {
        let reverse = Reversed(&self.graph.graph);
        let affected: HashSet<_> = Dfs::new(reverse, self.graph.node(flow)?)
            .iter(reverse)
            .map(|n| self.graph.graph[n].as_str())
            .collect();
        let mut platforms = HashSet::new();
        let mut flows = vec![];
        for (id, f) in self.view["flows"].obj() {
            if affected.contains(id.as_str()) {
                flows.push(id.clone());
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

// Only declarations enter the global index. The compiled view includes parent rules.
fn inherit_checks(child: &mut Value, parent: &Value) {
    if let Some(inherited) = parent.get("checks") {
        let mut checks = inherited.obj().clone();
        if let Some(local) = child["checks"].as_object_mut() {
            checks.append(local);
        }
        child["checks"] = Value::Object(checks);
    }
}

// Explicit action IDs select flow outcomes, but cannot drop product or feature rules.
fn action_checks(feature: &Value, flow: &Value, action: &Value) -> Vec<Value> {
    let parent = if action.has("checks") { feature } else { flow };
    let inherited = &parent["checks"];
    let mut ids: Vec<_> = inherited.obj().keys().cloned().map(Value::String).collect();
    for id in action["checks"].items() {
        if !inherited.has(id.text()) {
            ids.push(id.clone());
        }
    }
    ids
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

fn declarations(root: &Value, view: &mut Value) -> Result<Value> {
    let mut actions = json!({});
    let contracts = crate::contracts::Contracts::resolve(root, view)?;
    for contract in root["contracts"].obj().values() {
        collect_checks(&mut view["checks"], contract)?;
    }
    collect_checks(&mut view["checks"], &root["product"])?;
    for (name, feature) in root["features"].obj() {
        let mut members: Vec<Value> = feature["flows"]
            .obj()
            .keys()
            .cloned()
            .map(Value::String)
            .collect();
        for fid in feature["uses"].items() {
            ensure!(
                !feature["flows"].has(fid.text()),
                "Duplicate flow in feature {name}"
            );
            members.push(fid.clone());
        }
        let mut record = json!({"goal":feature["goal"],"flows":members});
        for field in ["platforms", "checks", "links", "lock", "note"] {
            if feature.has(field) {
                record[field] = feature[field].clone();
            }
        }
        for p in feature["platforms"].items() {
            root["platforms"].knows(p.text(), name)?;
        }
        collect_checks(&mut view["checks"], feature)?;
        inherit_checks(&mut record, &root["product"]);
        for (id, flow) in feature["flows"].obj() {
            ensure!(!view["flows"].has(id), "Duplicate shared flow: {id}");
            root["product"]["roles"].knows(flow["as"].text(), "flow role")?;
            if let Some(service) = flow.get("service") {
                view["services"].knows(service.text(), "flow service")?;
            }
            let mut built = flow.clone();
            collect_checks(&mut view["checks"], flow)?;
            inherit_checks(&mut built, &record);
            let scope = feature.get("platforms").unwrap_or(&root["platforms"]);
            for p in flow["platforms"].items() {
                scope.knows(p.text(), id)?;
            }
            if feature.has("platforms") && !flow.has("platforms") {
                built["platforms"] = feature["platforms"].clone();
            }
            for (key, action) in flow["actions"].obj() {
                ensure!(!actions.has(key), "Duplicate action: {key}");
                let mut checks = action_checks(&record, &built, action);
                contracts.apply(key, &mut built["actions"][key], &mut checks)?;
                if !checks.is_empty() {
                    built["actions"][key]["checks"] = Value::Array(checks);
                }
                let mut entry = indexed(json!({"feature":name,"flow":id}), &built["actions"][key]);
                if let Some(platforms) = built.get("platforms") {
                    entry["platforms"] = platforms.clone();
                }
                actions[key] = entry;
            }
            let steps: Vec<_> = flow["steps"]
                .items()
                .iter()
                .map(|s| {
                    let (key, body) = s.obj().iter().next().unwrap();
                    if body.is_string() {
                        json!({"id":key, "intent":body})
                    } else {
                        indexed(json!({"id":key}), body)
                    }
                })
                .collect();
            built["steps"] = Value::Array(steps);
            unique(&built["steps"], &format!("{id} step"))?;
            view["flows"][id] = built;
        }
        view["features"][name] = record;
    }
    for (name, feature) in view["features"].obj() {
        for f in feature["flows"].items() {
            view["flows"].knows(f.text(), name)?;
            compatible(feature, &view["flows"][f.text()], name)?;
        }
    }
    Ok(actions)
}

// An action can reference checks declared in later flows.
fn link_actions(actions: &Value, view: &mut Value) -> Result<()> {
    for (name, action) in actions.obj() {
        for role in action["allow"].items() {
            ensure!(
                view["product"]["roles"].has(role.text()),
                "{name}.allow: unknown role {}",
                role.text()
            );
        }
        if let Some(service) = action.get("service") {
            view["services"].knows(service.text(), name)?;
        }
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
            let item = indexed(json!({"action":name}), change);
            view["changes"].as_array_mut().unwrap().push(item);
        }
    }
    Ok(())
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
    fn node(&self, flow: &str) -> Result<NodeIndex> {
        self.ids
            .get(flow)
            .copied()
            .ok_or_else(|| anyhow!("Unknown flow {flow}"))
    }

    fn build(view: &mut Value, actions: &Value) -> Result<Self> {
        let mut graph = DiGraph::new();
        let flows = &view["flows"];
        let ids: HashMap<_, _> = flows
            .obj()
            .keys()
            .map(|k| (k.clone(), graph.add_node(k.clone())))
            .collect();
        for (id, flow) in flows.obj() {
            for step in flow["steps"].items() {
                if let Some(role) = step.get("as") {
                    view["product"]["roles"].knows(role.text(), "step role")?;
                }
                if let Some(name) = step["perform"].as_str() {
                    actions.knows(name, "step action")?;
                    let action = &actions[name];
                    if let Some(allow) = action.get("allow") {
                        let role = step.get("as").unwrap_or(&flow["as"]);
                        ensure!(
                            allow.items().contains(role),
                            "{id}.{}: role {} is not allowed to perform {name}",
                            step["id"].text(),
                            role.text()
                        );
                    }
                    compatible(flow, action, id)?;
                }
                if let Some(child) = step.get("use").and_then(Value::as_str) {
                    flows.knows(child, "component flow")?;
                    compatible(flow, &flows[child], id)?;
                    graph.update_edge(ids[id], ids[child], ());
                }
            }
        }
        let order = toposort(&graph, None)
            .map_err(|cycle| anyhow!("Recursive flow composition at {}", graph[cycle.node_id()]))?;
        // Edges point to callees. Infer exports from the leaves upwards, even
        // when a flow delegates its result through several later declarations.
        for node in order.into_iter().rev() {
            let id = &graph[node];
            let flow = &view["flows"][id];
            let Some(export) = flow["returns"].as_str() else {
                continue;
            };
            let step = flow["steps"]
                .items()
                .iter()
                .find(|s| s["id"] == export)
                .ok_or_else(|| anyhow!("{id}.returns: unknown step {export}"))?;
            ensure!(!step.has("when"), "{id}.returns: conditional step {export}");
            let result = call_result(step, &view["flows"], actions)
                .ok_or_else(|| anyhow!("{id}.returns: no result from {export}"))?;
            view["flows"][id]["result"] = json!(result);
        }
        Ok(Self { graph, ids })
    }
}

pub(super) fn call_result<'a>(
    step: &Value,
    flows: &'a Value,
    actions: &'a Value,
) -> Option<&'a str> {
    if step["expect"].has("error") || step["expect"]["success"] == false {
        return None;
    }
    if let Some(action) = step["perform"].as_str() {
        actions[action]["result"].as_str()
    } else {
        flows[step["use"].as_str()?]["result"].as_str()
    }
}

pub(super) fn index(root: &Value) -> Result<(Value, Value, FlowGraph)> {
    let model = &root["model"];
    let mut view = json!({"product":root["product"],"features":{},"flows":{},"checks":{},
        "types":{},"storage":{"resources":[]},"services":{},"context":{},"bindings":[],"changes":[]});
    for key in ["types", "storage", "services", "context"] {
        if model.has(key) {
            view[key] = model[key].clone();
        }
    }
    let actions = declarations(root, &mut view)?;
    for contract in root["contracts"].obj().values() {
        for check in contract["errors"].obj().values() {
            view["checks"].knows(check.text(), "contract error")?;
        }
    }
    evidence(model, &view["checks"])?;
    link_actions(&actions, &mut view)?;
    let graph = FlowGraph::build(&mut view, &actions)?;
    Ok((view, actions, graph))
}

impl Spec {
    /// Collect the operations reachable through explicit steps and composed flows.
    /// A declaration of action ownership alone does not establish a call.
    pub fn reachable_actions(&self, flow: &str) -> Result<BTreeSet<&str>> {
        let graph = &self.graph.graph;
        let mut actions = BTreeSet::new();
        for index in Dfs::new(graph, self.graph.node(flow)?).iter(graph) {
            let id = &graph[index];
            for step in self.view["flows"][id]["steps"].items() {
                if let Some(action) = step["perform"].as_str() {
                    actions.insert(action);
                }
            }
        }
        Ok(actions)
    }
}
