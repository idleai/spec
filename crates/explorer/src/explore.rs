//! The live driver and offline verifier run the same decision and publication policy.
use crate::{
    model::{self, Answer, Effort, Model, Reply},
    task::{Node, Platform, State, Task, short},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;

// The menu and the review history are part of each archived request hash.
// Older runs used the first eight changes in tree order and had no version.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    #[default]
    V1,
    V2,
    // Keep a pending action eligible for one passive read when the
    // expected result has not appeared and there is no control left.
    V3,
    V4,
    V5,
}

impl Policy {
    pub const CURRENT: Self = Self::V3;

    pub fn delayed_results(self) -> bool {
        matches!(self, Self::V3)
    }

    fn unversioned(&self) -> bool {
        *self == Self::V1
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Policy::unversioned")]
    pub policy: Policy,
    pub platform: Platform,
    pub model: String,
    pub effort: Effort,
    pub max_steps: u8,
    pub max_requests: u8,
}

impl Settings {
    pub fn check_task(&self, task: &Task) -> Result<()> {
        self.check()?;
        if self.policy == Policy::V5 {
            task.check_scope()?;
            ensure!(
                self.model == "discover" && matches!(self.effort, Effort::Disabled),
                "V5 requires discover with disabled effort"
            );
            ensure!(
                self.max_steps <= 8 && self.max_requests <= 10,
                "Discovery budget exceeds 8 steps or 10 requests"
            );
            ensure!(
                task.goal.is_none()
                    && task.expect.is_none()
                    && task.plan.is_none()
                    && task.inputs.is_empty()
                    && task.ios_occurrence.is_none()
                    && task.ios_named.is_none(),
                "Discover requires an exploratory task without inputs, plan or iOS aliases"
            );
            ensure!(
                task.allow.keys().all(|role| role == "link")
                    && task
                        .allow
                        .iter()
                        .chain(&task.observe)
                        .all(|(_, labels)| labels.iter().all(|label| !label.contains('*'))),
                "Discover requires exact allowed links and observation scope"
            );
        } else if self.policy == Policy::V4 {
            task.check_scope()?;
            let plan = task.plan.as_ref().context("V4 requires an ordered plan")?;
            ensure!(
                self.model == "ordered" && matches!(self.effort, Effort::Disabled),
                "V4 requires ordered planner with disabled effort"
            );
            ensure!(
                plan.len() <= self.max_steps as usize && plan.len() <= self.max_requests as usize,
                "Plan exceeds action or request budget"
            );
        } else {
            ensure!(task.plan.is_none(), "Ordered plan requires V4");
            ensure!(self.model != "discover", "Discover requires V5");
        }
        Ok(())
    }

    pub fn check(&self) -> Result<()> {
        ensure!(short(&self.model), "Choose a nonempty model name");
        ensure!(
            (1..=64).contains(&self.max_steps) && (1..=128).contains(&self.max_requests),
            "Invalid exploration budget"
        );
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum Decision {
    Click { target: usize },
    Fill { target: usize },
    Wait,
    Stop,
}

impl Decision {
    pub fn target(self) -> Option<usize> {
        match self {
            Self::Click { target } | Self::Fill { target } => Some(target),
            Self::Wait | Self::Stop => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub story: String,
    pub facts: Vec<usize>,
    pub reached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visit {
    pub nodes: Vec<Node>,
    // Absence after the first visit means the screen changed during inference.
    pub via: Option<Decision>,
}

pub trait Surface {
    fn start(&mut self, task: &Task) -> Result<Vec<Node>>;
    fn advance(&mut self, task: &Task, current: &[Node], action: Decision) -> Result<Visit>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub number: usize,
    pub visit: usize,
    pub node: usize,
    pub expect: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub task: Task,
    pub settings: Settings,
    pub visits: Vec<Visit>,
    pub answers: Vec<Answer>,
    pub facts: Vec<Fact>,
    pub selected: Vec<usize>,
    pub stop: String,
    pub story: Option<String>,
    // Image metadata is independent of the observations that drive inference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screenshots: Vec<crate::visual::Frame>,
}

impl Run {
    fn ask(&mut self, model: &mut impl Model, prompt: &str, body: Value) -> Result<Reply> {
        ensure!(
            self.answers.len() < self.settings.max_requests as usize,
            "Request budget exceeded"
        );
        let request = model::request(&self.settings, prompt, body);
        let answer = model.complete(&request)?;
        ensure!(
            answer.request_sha256 == model::digest(&serde_json::to_vec(&request)?),
            "Replay request differs at call {}",
            self.answers.len() + 1
        );
        if self.settings.policy == Policy::V4 {
            let expected = model::SingleChoice.complete(&request)?;
            ensure!(
                json!(answer) == json!(expected),
                "Ordered answer must be deterministic with zero tokens"
            );
        }
        if self.settings.policy == Policy::V5 {
            let expected = model::Discover.complete(&request)?;
            ensure!(
                json!(answer) == json!(expected),
                "Discover answer must be deterministic with zero tokens"
            );
        }
        let reply = answer.reply.clone();
        self.answers.push(answer);
        Ok(reply)
    }

    fn add(&mut self, visit: Visit) -> Result<()> {
        let view = &visit.nodes;
        ensure!(
            view.len() <= 128 && view.iter().all(|node| self.task.visible(node)),
            "Invalid or out-of-scope observation"
        );
        // A passive refresh before the first interaction, or after a stale
        // view, cannot establish the effect of a control.
        let follows_action = visit.via != Some(Decision::Wait)
            || self.settings.policy == Policy::V1
            || self
                .visits
                .iter()
                .rev()
                .find(|v| v.via != Some(Decision::Wait))
                .is_some_and(|v| v.via.and_then(Decision::target).is_some());
        if visit.via.is_some() && follows_action {
            let previous = &self.visits.last().unwrap().nodes;
            for (index, node) in view.iter().enumerate() {
                // A repeated label could refer to a different row. Avoid attributing a change.
                if view.iter().filter(|n| n.matches(node)).count() != 1 {
                    continue;
                }
                let mut old = previous.iter().filter(|n| n.matches(node));
                let before = old.next();
                if old.next().is_some() {
                    continue;
                }
                let mut changes: Vec<_> = node
                    .states
                    .iter()
                    .filter(|s| before.is_none_or(|n| !n.states.contains(s)))
                    .map(|state| match state {
                        State::Selected => "selected",
                        State::Disabled => "disabled",
                        State::Expanded => "expanded",
                        State::Pressed => "pressed",
                        State::Checked => "checked",
                    })
                    .collect();
                if before.is_none() && changes.is_empty() {
                    changes.push("visible");
                }
                if changes.is_empty() {
                    continue;
                }
                self.facts.push(Fact {
                    number: self.facts.len() + 1,
                    visit: self.visits.len() + 1,
                    node: index + 1,
                    expect: format!(
                        "The “{}” {} is {}.",
                        node.label,
                        node.role,
                        changes.join(" and ")
                    ),
                });
            }
        }
        self.visits.push(visit);
        Ok(())
    }

    fn highlights(&self, visit: usize) -> impl Iterator<Item = &Fact> {
        let mut facts: Vec<_> = self.facts.iter().filter(|f| f.visit == visit).collect();
        if self.settings.policy != Policy::V1 {
            let nodes = &self.visits[visit - 1].nodes;
            // UIKit often exposes both a menu item and its text child. Keep
            // the item, and put state changes ahead of plain appearances.
            facts.retain(|fact| {
                let node = &nodes[fact.node - 1];
                node.role != "text"
                    || !nodes
                        .iter()
                        .any(|other| other.role != "text" && other.label == node.label)
            });
            facts.sort_by_key(|fact| {
                let node = &nodes[fact.node - 1];
                (node.states.is_empty(), node.role == "text")
            });
        }
        facts.into_iter().take(8)
    }

    fn history(&self) -> Vec<Value> {
        self.visits
            .windows(2)
            .enumerate()
            .map(|(i, pair)| {
                let target = pair[1]
                    .via
                    .and_then(Decision::target)
                    .map(|n| &pair[0].nodes[n - 1]);
                let outcomes: Vec<_> = self.highlights(i + 2).collect();
                json!({"visit":i+2,"via":pair[1].via,"control":target,"changes":outcomes})
            })
            .collect()
    }

    fn untried(&self, current: &[Node]) -> Vec<Decision> {
        current
            .iter()
            .enumerate()
            .filter_map(|(i, node)| {
                if !self.task.permitted(node)
                    || current.iter().filter(|n| n.matches(node)).count() != 1
                {
                    return None;
                }
                let action = if node.field() {
                    Decision::Fill { target: i + 1 }
                } else {
                    Decision::Click { target: i + 1 }
                };
                let tried = self
                    .visits
                    .windows(2)
                    .any(|p| p[0].nodes == *current && p[1].via == Some(action));
                (!tried).then_some(action)
            })
            .collect()
    }

    fn ordered_progress(&self) -> Result<usize> {
        let plan = self.task.plan.as_ref().context("Missing ordered plan")?;
        let mut progress = 0;
        for pair in self.visits.windows(2) {
            match pair[1].via {
                Some(Decision::Click { target }) => {
                    let step = plan.get(progress).context("Action after completed plan")?;
                    let node = pair[0]
                        .nodes
                        .get(target.wrapping_sub(1))
                        .context("Invalid ordered target")?;
                    ensure!(
                        node.role == step.action.role
                            && node.label == step.action.label
                            && self.task.permitted(node)
                            && pair[0]
                                .nodes
                                .iter()
                                .filter(|other| other.matches(node))
                                .count()
                                == 1,
                        "Action violates ordered plan"
                    );
                    ensure!(
                        pair[1]
                            .nodes
                            .iter()
                            .filter(|node| node.role == step.after.role
                                && node.label == step.after.label)
                            .count()
                            == 1
                            && pair[1].nodes.iter().any(|node| step.after.matches(node)),
                        "Ordered action result absent"
                    );
                    progress += 1;
                }
                None | Some(Decision::Wait) => {}
                _ => anyhow::bail!("Ordered plan permits only clicks"),
            }
        }
        Ok(progress)
    }

    fn ordered_choices(&self, progress: usize) -> Result<Vec<Decision>> {
        let step = self
            .task
            .plan
            .as_ref()
            .unwrap()
            .get(progress)
            .context("Plan complete without attributed result")?;
        let current = &self.visits.last().unwrap().nodes;
        let targets: Vec<_> = current
            .iter()
            .enumerate()
            .filter(|(_, node)| node.role == step.action.role && node.label == step.action.label)
            .collect();
        ensure!(
            targets.len() == 1 && self.task.permitted(targets[0].1),
            "Next ordered action must be unique, present and enabled"
        );
        Ok(vec![Decision::Click {
            target: targets[0].0 + 1,
        }])
    }

    fn choices(&self) -> Vec<Decision> {
        let current = &self.visits.last().unwrap().nodes;
        let choices = self.untried(current);
        if self.task.goal.is_some() {
            return choices;
        }
        // Explore controls revealed by the last interaction before returning
        // to navigation that was already available on earlier views.
        let new: Vec<_> = choices
            .iter()
            .copied()
            .filter(|d| {
                let node = &current[d.target().unwrap() - 1];
                !self.visits[..self.visits.len() - 1]
                    .iter()
                    .any(|v| v.nodes.iter().any(|n| n.matches(node)))
            })
            .collect();
        if !new.is_empty() {
            return new;
        }
        if !choices.is_empty() {
            return choices;
        }

        // Walk previously observed tab/link edges to the nearest view that
        // still has an untried choice. Never repeat form entry to backtrack.
        let mut queue = VecDeque::from([(current, None)]);
        let mut seen = vec![current];
        while let Some((nodes, first)) = queue.pop_front() {
            // The same tab can subsequently restore a different selection.
            // Use its latest destination so a stale route cannot loop forever.
            let mut followed = vec![];
            for pair in self
                .visits
                .windows(2)
                .rev()
                .filter(|p| &p[0].nodes == nodes)
            {
                let Some(action @ Decision::Click { target }) = pair[1].via else {
                    continue;
                };
                if followed.contains(&target) {
                    continue;
                }
                followed.push(target);
                let next = &pair[1].nodes;
                if !matches!(nodes[target - 1].role.as_str(), "tab" | "link")
                    || seen.contains(&next)
                {
                    continue;
                }
                let entry = first.unwrap_or(action);
                if !self.untried(next).is_empty() {
                    return vec![entry];
                }
                seen.push(next);
                queue.push_back((next, Some(entry)));
            }
        }
        Vec::new()
    }

    fn advance(&mut self, surface: &mut impl Surface, action: Decision) -> Result<()> {
        let current = &self.visits.last().unwrap().nodes;
        let next = surface.advance(&self.task, current, action)?;
        ensure!(
            next.via == Some(action) || (next.via.is_none() && next.nodes != *current),
            "Action does not match the recorded transition"
        );
        self.add(next)
    }

    fn navigate(
        &mut self,
        model: &mut impl Model,
        surface: &mut impl Surface,
    ) -> Result<&'static str> {
        let mut bad_choice = false;
        loop {
            let current = &self.visits.last().unwrap().nodes;
            if let Some(start) = &self.task.require_start
                && !self
                    .visits
                    .iter()
                    .any(|v| v.via.and_then(Decision::target).is_some())
            {
                ensure!(
                    current.iter().any(|node| start.matches(node)),
                    "The required starting view is absent. No control was activated"
                );
            }
            if self.settings.policy == Policy::V4
                && !self
                    .visits
                    .iter()
                    .any(|visit| visit.via.and_then(Decision::target).is_some())
                && self
                    .task
                    .expect
                    .as_ref()
                    .is_some_and(|test| current.iter().any(|node| test.matches(node)))
            {
                return Ok("already-visible");
            }
            let ordered_progress = if self.settings.policy == Policy::V4 {
                Some(self.ordered_progress()?)
            } else {
                None
            };
            if let Some(test) = &self.task.expect
                && ordered_progress
                    .is_none_or(|progress| progress == self.task.plan.as_ref().unwrap().len())
                && let Some(i) = current.iter().position(|n| test.matches(n))
            {
                if self.visits.len() == 1 {
                    return Ok("already-visible");
                }
                if let Some(fact) = self
                    .facts
                    .iter()
                    .find(|f| f.visit == self.visits.len() && f.node == i + 1)
                    && self
                        .visits
                        .iter()
                        .any(|v| v.via.and_then(Decision::target).is_some())
                {
                    self.selected.push(fact.number);
                    self.story = self.task.goal.clone();
                    return Ok("matched");
                }
                return Ok("unattributed");
            }
            if self.visits.len() > self.settings.max_steps as usize {
                return Ok("step-limit");
            }
            let choices = if let Some(progress) = ordered_progress {
                self.ordered_choices(progress)?
            } else {
                self.choices()
            };
            if choices.is_empty()
                && self.settings.policy.delayed_results()
                && self.task.expect.is_some()
                && self
                    .visits
                    .last()
                    .unwrap()
                    .via
                    .and_then(Decision::target)
                    .is_some()
            {
                // A disabled or disappearing button can precede its result.
                // One wait counts as a step and never repeats the interaction.
                self.advance(surface, Decision::Wait)?;
                continue;
            }
            let reserve = usize::from(self.task.expect.is_none());
            if self.answers.len() + reserve >= self.settings.max_requests as usize {
                return Ok("request-limit");
            }
            if choices.is_empty() {
                return Ok("no-new-controls");
            }
            let menu: Vec<_> = choices
                .iter()
                .map(|d| {
                    let mut item = json!(d);
                    let node = &current[d.target().unwrap() - 1];
                    item["label"] = json!(node.label);
                    item["role"] = json!(node.role);
                    if let Some(index) = self.task.occurrence(node) {
                        item["occurrence"] = json!(index);
                    }
                    item
                })
                .collect();
            let mut body = json!({
                "product":self.task.product,"role":self.task.role,"platform":self.settings.platform,
                "mode":if self.task.goal.is_some() {"goal"} else {"explore"},
                "goal":self.task.goal,"expect":self.task.expect,
                "observation":current,"choices":menu,"history":self.history(),
                "remaining_steps":self.settings.max_steps as usize+1-self.visits.len(),
                "previous_choice_invalid":bad_choice,
            });
            if let Some(progress) = ordered_progress {
                body["plan"] = json!(self.task.plan);
                body["completed_steps"] = json!(progress);
            }
            let Reply::Decision(action) = self.ask(model, include_str!("navigate.txt"), body)?
            else {
                anyhow::bail!("Expected one navigation decision")
            };
            if self.settings.policy == Policy::V4 {
                ensure!(
                    choices.contains(&action),
                    "Ordered planner must choose the next click"
                );
            }
            match action {
                Decision::Stop => return Ok("stopped"),
                Decision::Wait => {
                    if self
                        .visits
                        .iter()
                        .rev()
                        .take_while(|v| v.via == Some(Decision::Wait))
                        .count()
                        >= 2
                    {
                        return Ok("wait-limit");
                    }
                }
                _ if !choices.contains(&action) => {
                    if bad_choice {
                        return Ok("invalid-choice");
                    }
                    bad_choice = true;
                    continue;
                }
                _ => {}
            }
            bad_choice = false;
            self.advance(surface, action)?;
        }
    }

    fn eligible_facts(&self) -> Vec<&Fact> {
        let mut facts: Vec<_> = (1..=self.visits.len())
            .flat_map(|visit| self.highlights(visit))
            .collect();
        facts.sort_by_key(|fact| fact.number);
        facts
    }

    fn review(&mut self, model: &mut impl Model) -> Result<()> {
        if self.task.expect.is_some()
            || self.facts.is_empty()
            || !self
                .visits
                .iter()
                .any(|v| v.via.and_then(Decision::target).is_some())
        {
            return Ok(());
        }
        let mut body = json!({"product":self.task.product,"role":self.task.role,
            "goal":self.task.goal,"history":self.history(),"stop":self.stop});
        if self.settings.policy == Policy::V5 {
            body["eligible"] = json!(
                self.eligible_facts()
                    .iter()
                    .map(|fact| {
                        let node = &self.visits[fact.visit - 1].nodes[fact.node - 1];
                        json!({"number":fact.number,"role":node.role,"label":node.label,"expect":fact.expect})
                    })
                    .collect::<Vec<_>>()
            );
        }
        let Reply::Review(review) = self.ask(model, include_str!("review.txt"), body)? else {
            anyhow::bail!("Expected a journey review")
        };
        if !review.reached || !short(&review.story) || !(1..=8).contains(&review.facts.len()) {
            return Ok(());
        }
        let mut selected = review.facts;
        selected.sort_unstable();
        if selected.windows(2).any(|w| w[0] == w[1])
            || selected
                .iter()
                .any(|n| !self.eligible_facts().iter().any(|fact| fact.number == *n))
        {
            return Ok(());
        }
        self.selected = selected;
        self.story = Some(self.task.goal.clone().unwrap_or(review.story));
        Ok(())
    }
}

pub fn run(
    task: Task,
    settings: Settings,
    model: &mut impl Model,
    surface: &mut impl Surface,
) -> Result<Run> {
    settings.check_task(&task)?;
    ensure!(
        task.inputs.values().all(String::is_empty),
        "Field values must remain with the live driver"
    );
    let start = surface.start(&task)?;
    let mut session = Run {
        task,
        settings,
        visits: vec![],
        answers: vec![],
        facts: vec![],
        selected: vec![],
        stop: String::new(),
        story: None,
        screenshots: vec![],
    };
    session.add(Visit {
        nodes: start,
        via: None,
    })?;
    session.stop = session.navigate(model, surface)?.into();
    session.review(model)?;
    Ok(session)
}

impl Surface for VecDeque<Visit> {
    fn start(&mut self, _: &Task) -> Result<Vec<Node>> {
        Ok(self.pop_front().context("Missing initial view")?.nodes)
    }
    fn advance(&mut self, _: &Task, _: &[Node], _: Decision) -> Result<Visit> {
        self.pop_front().context("Missing recorded visit")
    }
}

impl Model for VecDeque<Answer> {
    fn complete(&mut self, _: &Value) -> Result<Answer> {
        self.pop_front().context("Missing recorded answer")
    }
}

pub fn verify(saved: Run, seed: Option<&Value>) -> Result<Run> {
    saved.task.check(saved.settings.platform, seed)?;
    let mut visits = VecDeque::from(saved.visits.clone());
    let mut answers = VecDeque::from(saved.answers.clone());
    let mut replay = run(
        saved.task.clone(),
        saved.settings.clone(),
        &mut answers,
        &mut visits,
    )?;
    // Replay checks the policy. Publication separately checks the image bytes.
    replay.screenshots = saved.screenshots.clone();
    ensure!(json!(saved) == json!(replay), "Run differs from replay");
    Ok(replay)
}
