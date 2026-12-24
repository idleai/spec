mod ios;
mod web;

pub use ios::{Device, Ios};
pub use web::Web;

use crate::{
    explore::{Decision, Surface, Visit},
    task::{Inputs, Node, Task},
    visual::{Frame, Picture, Recorder},
};
use anyhow::{Result, ensure};
use std::{
    process::Child,
    thread,
    time::{Duration, Instant},
};

fn wait_for_exit(child: &mut Child, name: &str) -> Result<()> {
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait()? {
            ensure!(exit.success(), "{name} failed ({exit})");
            return Ok(());
        }
        ensure!(
            start.elapsed() < Duration::from_secs(30),
            "{name} did not finish"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn reap(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub trait Driver {
    fn observe(&mut self) -> Result<Vec<Node>>;
    fn screenshot(&mut self) -> Result<Option<Picture>> {
        anyhow::bail!("This driver does not support screenshots")
    }
    fn reveal(&mut self, _node: &Node) -> Result<bool> {
        Ok(false)
    }
    fn perform(&mut self, node: &Node, input: Option<&str>) -> Result<()>;
    fn finish(&mut self) -> Result<()> {
        Ok(())
    }
}

pub struct Live<'a> {
    driver: &'a mut dyn Driver,
    inputs: Inputs,
    recorder: Option<Recorder>,
    indices: Vec<usize>,
}

impl<'a> Live<'a> {
    pub fn new(driver: &'a mut dyn Driver, inputs: Inputs) -> Self {
        Self {
            driver,
            inputs,
            recorder: None,
            indices: vec![],
        }
    }

    pub fn record(&mut self) {
        self.recorder = Some(Recorder::default());
    }

    pub fn frames(self, visits: &[Visit]) -> Result<Vec<Frame>> {
        match self.recorder {
            Some(recorder) => recorder.finish(visits),
            None => Ok(vec![]),
        }
    }

    fn snapshot(&mut self, task: &Task) -> Result<Vec<Node>> {
        let mut nodes = self.driver.observe()?;
        self.indices.clear();
        let mut index = 0;
        nodes.retain(|n| {
            let visible = task.visible(n)
                && !self
                    .inputs
                    .values()
                    .any(|v| !v.is_empty() && n.label.contains(v));
            if visible && self.recorder.is_some() {
                self.indices.push(index);
            }
            index += 1;
            visible
        });
        ensure!(
            nodes.len() <= 128,
            "More than 128 elements in scope. Narrow the task labels"
        );
        Ok(nodes)
    }

    // Wait for two matching in-scope reads after a change. A quiet no-op also
    // gets recorded, so the planner can choose another route.
    fn settle(&mut self, task: &Task, old: &[Node], seconds: u64) -> Result<Vec<Node>> {
        let start = Instant::now();
        let mut previous = None;
        loop {
            let nodes = self.snapshot(task)?;
            let expired = start.elapsed() >= Duration::from_secs(seconds);
            if previous.as_ref() == Some(&nodes) && (expired || (!nodes.is_empty() && nodes != old))
            {
                if self.recorder.is_none() {
                    return Ok(nodes);
                }
                // Allow the view to paint. Re-read the controls across the image
                // boundary so a late navigation cannot be attached to this visit.
                if start.elapsed() >= Duration::from_millis(500) {
                    let indices = self.indices.clone();
                    let picture = self.driver.screenshot()?;
                    if self.snapshot(task)? == nodes {
                        self.recorder.as_mut().unwrap().push(picture, &indices)?;
                        return Ok(nodes);
                    }
                }
            }
            // A slow first read still needs a second sample. A single frame
            // at the deadline cannot establish a new state for a check.
            ensure!(
                !expired || previous.is_none(),
                "The visible controls kept changing. Narrow the task scope and try again"
            );
            previous = Some(nodes);
            thread::sleep(Duration::from_millis(180));
        }
    }
}

impl Surface for Live<'_> {
    fn start(&mut self, task: &Task) -> Result<Vec<Node>> {
        self.settle(task, &[], 15)
    }
    fn advance(&mut self, task: &Task, current: &[Node], action: Decision) -> Result<Visit> {
        if let Some(target) = action.target() {
            ensure!((1..=current.len()).contains(&target), "Unknown control");
            let node = &current[target - 1];
            ensure!(
                task.visible(node)
                    && task.permitted(node)
                    && current.iter().filter(|n| n.matches(node)).count() == 1
                    && node.field() == matches!(action, Decision::Fill { .. }),
                "Control or action is outside the allowed scope"
            );
            let mut fresh = self.snapshot(task)?;
            // Playwright can scroll to a link before clicking it. If the
            // link is below the fold, retain that viewport for this visit.
            if fresh == current
                && self.recorder.as_ref().is_some_and(|r| r.outside(target))
                && self.driver.reveal(node)?
            {
                fresh = self.settle(task, &[], 3)?;
                self.recorder
                    .as_mut()
                    .unwrap()
                    .after_scroll(fresh == current);
            }
            if fresh != current {
                let fresh = if self.recorder.is_some() {
                    self.settle(task, current, 2)?
                } else {
                    fresh
                };
                return Ok(Visit {
                    nodes: fresh,
                    via: None,
                });
            }
            let text = self
                .inputs
                .get(&node.label)
                .filter(|_| node.field())
                .map(String::as_str);
            ensure!(node.field() == text.is_some(), "Missing local field input");
            self.driver.perform(node, text)?;
        }
        let nodes = self.settle(task, current, 2)?;
        Ok(Visit {
            nodes,
            via: Some(action),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Headings(std::vec::IntoIter<&'static str>);

    impl Driver for Headings {
        fn observe(&mut self) -> Result<Vec<Node>> {
            Ok(vec![Node {
                role: "heading".into(),
                label: self.0.next().unwrap().into(),
                states: vec![],
            }])
        }

        fn perform(&mut self, _: &Node, _: Option<&str>) -> Result<()> {
            unreachable!()
        }
    }

    #[test]
    fn even_at_the_deadline_a_change_needs_two_matching_reads() -> Result<()> {
        let task: Task = serde_yaml_ng::from_str(include_str!("../../examples/goal.yaml"))?;
        for (second, stable) in [("Loading", false), ("Complete", true)] {
            let mut driver = Headings(vec!["Complete", second].into_iter());
            let mut live = Live::new(&mut driver, Inputs::new());
            assert_eq!(live.settle(&task, &[], 0).is_ok(), stable);
        }
        Ok(())
    }
}
