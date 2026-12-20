//! Turn a reviewed example into one independent call. Only the compiler resolves
//! action templates, checks types and decides whether the resulting flow is valid.
use super::{Rule, Topic};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spec::{Fields, Spec};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Case {
    perform: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    values: BTreeMap<String, Value>,
    expect: Expect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    declare: Option<Declaration>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Expect {
    Result(Value),
    Error(String),
    Success(bool),
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Declaration {
    kind: String,
    inputs: BTreeMap<String, String>,
    result: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    changes: Vec<Value>,
}

// An effective signature could reveal a locked action template several edges away.
fn visible(doc: &Value, action: &Value) -> bool {
    let mut pending = vec![action];
    let mut seen = BTreeSet::new();
    while let Some(item) = pending.pop() {
        if item["lock"] == true {
            return false;
        }
        for parent in item.get("extends").into_iter().chain(item["with"].items()) {
            if seen.insert(parent.text()) {
                pending.push(&doc["model"]["action_templates"][parent.text()]);
            }
        }
    }
    true
}

pub(super) fn prepare(doc: &Value, topics: &mut [Topic]) -> Result<String> {
    let spec = Spec::resolve(doc.clone(), Path::new("."))?;
    let types = &doc["model"]["types"];
    let storage = &doc["model"]["storage"];
    let mut resources = json!({});
    for resource in storage["resources"].items() {
        let name = resource.text();
        let keys = storage["keys"]
            .get(name)
            .cloned()
            .unwrap_or_else(|| json!([storage["key"]]));
        resources[name] = json!({"keys": keys, "fields": types[name]["properties"].obj().keys().collect::<Vec<_>>()});
    }
    for topic in topics {
        let flow = &doc["features"][&topic.feature]["flows"][&topic.flow];
        let mut actions = json!({});
        for (name, action) in flow["actions"].obj() {
            if visible(doc, action) {
                let effective = &spec.actions()[name];
                actions[name] = json!({
                    "kind":effective["kind"], "inputs":effective["inputs"].obj(),
                    "result":effective["result"], "errors":effective["errors"].obj().keys().collect::<Vec<_>>()
                });
            }
        }
        topic.signatures = json!({"role":flow["as"],"actions":actions});
    }
    Ok(json!({"types":types.obj().keys().collect::<Vec<_>>(), "resources":resources}).to_string())
}

impl Case {
    // Changes are local to a new command. Derive the guard and evidence from
    // the reviewed rule. Never accept arbitrary links or annotations.
    fn action(&self, decl: &Declaration, role: &str, id: &str, rule: &Rule) -> Result<Value> {
        let mut action = json!({"kind":decl.kind,"inputs":decl.inputs,"result":decl.result,
            "allow":[role],"checks":[id]});
        if let Expect::Error(code) = &self.expect {
            action["errors"][code] = json!(id);
        }
        if !decl.changes.is_empty() {
            ensure!(decl.kind == "command", "only a command can change state");
            let mut changes = decl.changes.clone();
            for change in &mut changes {
                ensure!(
                    change.has("field")
                        && change.has("target")
                        && !change.has("when")
                        && !change.has("links"),
                    "invalid change"
                );
                change["when"] = json!(rule.when);
            }
            action["changes"] = Value::Array(changes);
        }
        Ok(action)
    }

    pub(super) fn install(
        &self,
        doc: &mut Value,
        topic: &Topic,
        rule: &Rule,
        id: &str,
        check: &Value,
    ) -> Result<String> {
        let mut trial = doc.clone();
        let flows = &mut trial["features"][&topic.feature]["flows"];
        let focus = &mut flows[&topic.flow];
        let mut flow = json!({"when":rule.when,"checks":{(id):check}});
        let name;
        let params = match (&self.declare, &rule.new_flow) {
            (Some(decl), Some(new)) => {
                name = new.id.clone();
                flow["as"] = json!(new.role);
                flow["story"] = json!(new.story);
                flow["actions"][&self.perform] = self.action(decl, &new.role, id, rule)?;
                json!(decl.inputs)
            }
            (None, None) => {
                let signatures = &topic.signatures["actions"];
                signatures.knows(&self.perform, "focus action")?;
                name = format!("case.{id}");
                flow["as"] = focus["as"].clone();
                flow["story"] = focus["story"].clone();
                if let Some(guard) = focus["when"].as_str() {
                    flow["when"] = json!(format!("{guard} {}", rule.when));
                }
                if let Some(scope) = focus.get("platforms") {
                    flow["platforms"] = scope.clone();
                }
                // A focus flow can own several unrelated operations. Keep the
                // example's check on the sibling and select it only on the
                // named action. Preserve the action's earlier selection, or
                // the local checks it previously inherited by default.
                let selected = &focus["actions"][&self.perform]["checks"];
                let mut ids = match selected.as_array() {
                    Some(ids) => ids.clone(),
                    None => focus["checks"]
                        .obj()
                        .keys()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                };
                ids.push(json!(id));
                focus["actions"][&self.perform]["checks"] = Value::Array(ids);
                signatures[&self.perform]["inputs"].clone()
            }
            _ => anyhow::bail!("new action and new flow must be proposed together"),
        };
        ensure!(!flows.has(&name), "case would replace a flow");
        let mut call =
            json!({"perform":self.perform, "expect":self.expect, "links":check["links"]});
        for (arg, value) in &self.values {
            params.knows(arg, "argument")?;
            call["inputs"][arg] = json!({"value":value});
        }
        for (arg, ty) in params.obj() {
            if !self.values.contains_key(arg) {
                flow["inputs"][arg] = ty.clone();
                call["inputs"][arg] = json!({"input":arg});
            }
        }
        flow["steps"] = json!([{"invoke":call}]);
        if matches!(self.expect, Expect::Result(_) | Expect::Success(true)) {
            flow["returns"] = json!("invoke");
        }
        flows[&name] = flow;
        // Validate in isolation so one bad proposal cannot leave a partial
        // declaration, affect coverage, or discard a valid neighboring rule.
        let compiled = Spec::resolve(trial, Path::new("."))?;
        *doc = compiled.state().clone();
        Ok(name)
    }

    pub(super) fn changes(&self) -> usize {
        self.declare.as_ref().map_or(0, |d| d.changes.len())
    }
}
