use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use spec::Fields;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Web,
    Ios,
}

impl Platform {
    pub fn id(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Ios => "ios",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Selected,
    Disabled,
    Checked,
    Expanded,
    Pressed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub role: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<State>,
}

impl Node {
    pub fn field(&self) -> bool {
        matches!(self.role.as_str(), "textbox" | "searchbox")
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.role == other.role && self.label == other.label
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub role: String,
    pub label: String,
    pub state: Option<State>,
}

impl Condition {
    pub fn matches(&self, node: &Node) -> bool {
        self.role == node.role
            && self.label == node.label
            && self.state.as_ref().is_none_or(|s| node.states.contains(s))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedAction {
    pub role: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanStep {
    pub action: PlannedAction,
    pub after: Condition,
}

type Scope = BTreeMap<String, Vec<String>>;
pub type Inputs = BTreeMap<String, String>;

/// A single explicit position in the iOS accessibility tree. All other
/// duplicate labels still have to resolve to a unique control.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occurrence {
    pub role: String,
    pub label: String,
    pub index: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedControl {
    pub role: String,
    pub label: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub product: String,
    pub role: String,
    pub feature: String,
    pub flow: String,
    pub goal: Option<String>,
    pub expect: Option<Condition>,
    pub allow: Scope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<PlanStep>>,
    #[serde(default)]
    pub observe: Scope,
    #[serde(default)]
    pub inputs: Inputs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ios_occurrence: Option<Occurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ios_named: Option<NamedControl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_start: Option<Condition>,
    /// Optional step-to-observation matches for an existing flow.
    #[serde(default)]
    pub anchors: BTreeMap<String, Condition>,
}

fn includes(scope: &Scope, role: &str, label: &str) -> bool {
    scope
        .get(role)
        .is_some_and(|names| names.iter().any(|n| n == "*" || n == label))
}

fn id(name: &str) -> bool {
    let mut chars = name.bytes();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
        && chars.all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

pub fn short(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 240 && !text.contains(char::is_control)
}

impl Task {
    pub fn check_scope(&self) -> Result<()> {
        ensure!(
            short(&self.product)
                && [&self.role, &self.feature, &self.flow]
                    .iter()
                    .all(|s| id(s) && s.len() <= 80),
            "Invalid product name or ID"
        );
        ensure!(
            self.goal.as_deref().is_none_or(short)
                && (self.goal.is_some() || self.expect.is_none()),
            "An expected result requires a goal. Omit both for exploration"
        );
        ensure!(
            !self.allow.is_empty()
                && self.allow.keys().all(|r| matches!(
                    r.as_str(),
                    "button"
                        | "link"
                        | "tab"
                        | "menuitem"
                        | "checkbox"
                        | "radio"
                        | "switch"
                        | "textbox"
                        | "searchbox"
                        | "option"
                )),
            "List allowed interactive roles and labels"
        );
        for (role, labels) in self.allow.iter().chain(&self.observe) {
            ensure!(
                id(role) && !labels.is_empty() && labels.iter().all(|s| short(s)),
                "Invalid scope"
            );
        }
        if let Some(pick) = &self.ios_occurrence {
            ensure!(
                (1..=128).contains(&pick.index)
                    && matches!(pick.role.as_str(), "button" | "link" | "option")
                    && pick.label != "*"
                    && self
                        .allow
                        .get(&pick.role)
                        .is_some_and(|names| names.contains(&pick.label)),
                "Choose an explicit allowed iOS button, link or option and a one-based index"
            );
        }
        if let Some(target) = &self.ios_named {
            ensure!(
                self.ios_occurrence.is_none()
                    && matches!(target.role.as_str(), "button" | "link" | "option")
                    && short(&target.label)
                    && target.label != "*"
                    && target.label != target.name
                    && target.name != "*"
                    && self
                        .allow
                        .get(&target.role)
                        .is_some_and(|names| names.contains(&target.name)
                            && !names.contains(&target.label)
                            && !names.iter().any(|s| s == "*")),
                "Allow the exact named iOS control without an index, wildcard or generic label"
            );
        }
        for name in self.inputs.keys() {
            ensure!(
                short(name)
                    && ["textbox", "searchbox"]
                        .iter()
                        .any(|r| includes(&self.allow, r, name)),
                "Each input must identify a permitted field"
            );
        }
        for test in self
            .expect
            .iter()
            .chain(&self.require_start)
            .chain(self.anchors.values())
        {
            ensure!(
                short(&test.label) && self.in_scope(&test.role, &test.label),
                "Start condition, expected control or anchor outside the visible scope"
            );
        }
        if let Some(plan) = &self.plan {
            ensure!((1..=64).contains(&plan.len()), "Plan requires 1..64 steps");
            ensure!(
                self.goal.is_some() && self.expect.is_some(),
                "Plan requires goal and expect"
            );
            ensure!(
                self.inputs.is_empty() && self.ios_occurrence.is_none() && self.ios_named.is_none(),
                "Plan does not permit inputs or iOS aliases"
            );
            ensure!(
                self.allow
                    .iter()
                    .chain(&self.observe)
                    .all(|(_, labels)| !labels.iter().any(|label| label.contains('*'))),
                "Plan scope must be exact"
            );
            ensure!(
                self.allow
                    .keys()
                    .all(|role| matches!(role.as_str(), "button" | "link")),
                "Ordered allow scope supports only buttons and links"
            );
            let mut identities = std::collections::BTreeSet::new();
            for step in plan {
                let action = &step.action;
                ensure!(
                    matches!(action.role.as_str(), "button" | "link")
                        && short(&action.label)
                        && self
                            .allow
                            .get(&action.role)
                            .is_some_and(|labels| labels.contains(&action.label))
                        && identities.insert((&action.role, &action.label)),
                    "Plan actions must be distinct exact allowed buttons or links"
                );
                ensure!(
                    short(&step.after.label) && self.in_scope(&step.after.role, &step.after.label),
                    "Plan result outside scope"
                );
            }
            ensure!(
                Some(&plan.last().unwrap().after) == self.expect.as_ref(),
                "Last plan result must equal expect"
            );
        }
        Ok(())
    }

    pub fn check(&self, platform: Platform, seed: Option<&Value>) -> Result<()> {
        self.check_scope()?;
        ensure!(
            matches!(platform, Platform::Ios)
                || (self.ios_occurrence.is_none() && self.ios_named.is_none()),
            "ios_occurrence and ios_named apply only to iOS"
        );
        let empty = Value::Null;
        let root = seed.unwrap_or(&empty);
        let feature = &root["features"][&self.feature];
        let flow = &feature["flows"][&self.flow];
        if seed.is_some() {
            ensure!(
                root["product"]["name"] == self.product && root["product"]["roles"].has(&self.role),
                "Product name or role differs from the seed"
            );
            ensure!(
                root["product"]["lock"] != true && feature["lock"] != true && flow["lock"] != true,
                "Cannot reconcile a locked product, feature or flow"
            );
            for owner in [feature, flow] {
                ensure!(
                    !owner.has("platforms")
                        || owner["platforms"]
                            .items()
                            .contains(&Value::from(platform.id())),
                    "Platform outside seed scope"
                );
            }
            ensure!(
                !flow.is_null()
                    || !root["features"]
                        .obj()
                        .values()
                        .any(|f| f["flows"].has(&self.flow)),
                "Flow belongs to another feature"
            );
            ensure!(
                flow.is_null() || flow["as"] == self.role,
                "Flow role differs from the seed"
            );
        }
        for step in self.anchors.keys() {
            ensure!(
                flow["steps"].items().iter().any(|s| s.has(step)),
                "Unknown seed step {step}"
            );
        }
        Ok(())
    }

    pub fn in_scope(&self, role: &str, label: &str) -> bool {
        includes(&self.allow, role, label) || includes(&self.observe, role, label)
    }

    pub fn visible(&self, node: &Node) -> bool {
        short(&node.label)
            && self.in_scope(&node.role, &node.label)
            && !node.label.contains("://")
            && !node.label.contains('@')
    }

    pub fn occurrence(&self, node: &Node) -> Option<u8> {
        self.ios_occurrence
            .as_ref()
            .filter(|occ| occ.role == node.role && occ.label == node.label)
            .map(|occ| occ.index)
    }

    pub fn permitted(&self, node: &Node) -> bool {
        includes(&self.allow, &node.role, &node.label)
            && !node.states.contains(&State::Disabled)
            && !(matches!(node.role.as_str(), "tab" | "radio" | "option")
                && node.states.contains(&State::Selected))
            && (!node.field() || self.inputs.contains_key(&node.label))
    }

    // Keep just field names for policy checks on replay. Values stay in the driver.
    pub fn take_inputs(&mut self) -> Inputs {
        self.inputs
            .iter_mut()
            .map(|(k, v)| (k.clone(), std::mem::take(v)))
            .collect()
    }
}
