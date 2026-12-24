//! Native XCUITest session over the paired device's CoreDevice tunnel.
mod xcode;

use super::{Driver, Node, Task};
use crate::model::digest;
use crate::visual::{MAX_PNG, Picture, Point};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

#[derive(clap::Args)]
pub struct Device {
    /// Bundle identifier of an already installed app.
    #[arg(long)]
    bundle_id: String,
    /// Hardware UDID of the paired device.
    #[arg(long)]
    udid: String,
    /// Apple development team for signing the separate UI test runner.
    #[arg(long)]
    team: String,
}

impl Device {
    fn check(&self) -> Result<()> {
        ensure!(
            self.udid.len() <= 64
                && self.udid.starts_with(|c: char| c.is_ascii_hexdigit())
                && self
                    .udid
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() || b == b'-'),
            "Expected an iOS UDID"
        );
        ensure!(
            self.team.len() == 10
                && self
                    .team
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()),
            "Expected a ten-character development team ID"
        );
        ensure!(
            self.bundle_id.contains('.')
                && self.bundle_id.len() <= 255
                && self.bundle_id.split('.').all(|s| !s.is_empty()
                    && !s.starts_with('-')
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            "Invalid app bundle identifier"
        );
        Ok(())
    }

    fn destination(&self) -> String {
        format!("platform=iOS,id={}", self.udid)
    }
}

const MAX_SIZE: usize = 256 * 1024;

fn send(output: &mut impl Write, data: &[u8]) -> Result<()> {
    ensure!(
        (1..=MAX_SIZE).contains(&data.len()),
        "Invalid Explorer request size"
    );
    output.write_all(&(data.len() as u32).to_be_bytes())?;
    output.write_all(data)?;
    Ok(())
}

fn receive(input: &mut impl Read) -> Result<Vec<u8>> {
    receive_bounded(input, MAX_SIZE)
}

fn receive_bounded(input: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut header = [0; 4];
    input
        .read_exact(&mut header)
        .context("Explorer disconnected")?;
    let size = u32::from_be_bytes(header) as usize;
    ensure!(
        (1..=limit).contains(&size),
        "Invalid Explorer response size"
    );
    let mut data = vec![0; size];
    input.read_exact(&mut data)?;
    Ok(data)
}

fn authenticate(io: &mut (impl Read + Write), phone: &str, host: &str) -> Result<()> {
    ensure!(
        receive(io)? == phone.as_bytes(),
        "Unexpected Explorer session"
    );
    send(io, host.as_bytes())
}

fn scope(task: Option<&Task>) -> Value {
    match task {
        Some(task) => {
            let mut scope = json!({"allow":task.allow,"observe":task.observe});
            if let Some(pick) = &task.ios_occurrence {
                scope["occurrence"] = json!(pick);
            }
            if let Some(named) = &task.ios_named {
                scope["named"] = json!(named);
            }
            scope
        }
        None => json!({"allow":{},"observe":{"tab":["*"]}}),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    error: Option<String>,
    nodes: Vec<Node>,
    points: Option<Vec<Option<Point>>>,
}

fn call(io: &mut (impl Read + Write), msg: Value) -> Result<Vec<Node>> {
    Ok(exchange(io, msg)?.nodes)
}

fn exchange(io: &mut (impl Read + Write), msg: Value) -> Result<Response> {
    send(io, &serde_json::to_vec(&msg)?)?;
    let response: Response = serde_json::from_slice(&receive(io)?)?;
    if let Some(reason) = response.error {
        bail!(
            "{}",
            match reason.as_str() {
                "foreground" => "Left the selected app",
                "alert" => "A system or app alert interrupted Explorer",
                "stale" => "The controls changed before the tap",
                "moved" => "The target's frame changed before the tap",
                "unavailable" => "The target is disabled or cannot be tapped",
                "blocked" => "The target is ambiguous, disabled or outside the permitted controls",
                "field" => "Explorer needs an empty, focused and editable field",
                "tooMany" => "Narrow the task to at most 128 controls",
                _ => "Explorer could not inspect the app",
            }
        );
    }
    ensure!(response.nodes.len() <= 128, "Too many Explorer controls");
    Ok(response)
}

fn screenshot(io: &mut (impl Read + Write)) -> Result<Option<Picture>> {
    let Some(points) = exchange(io, json!({"op":"screenshot"}))?.points else {
        return Ok(None);
    };
    ensure!(points.len() <= 128, "Too many screenshot coordinates");
    Ok(Some(Picture {
        png: receive_bounded(io, MAX_PNG)?,
        points,
    }))
}

fn action(nodes: &[Node], node: &Node, input: Option<&str>) -> Result<Value> {
    let mut matches = nodes.iter().enumerate().filter(|(_, n)| n.matches(node));
    let (position, observed) = matches.next().context("Missing Explorer control")?;
    ensure!(
        matches.next().is_none() && observed == node && input.is_some() == node.field(),
        "Invalid or ambiguous Explorer control"
    );
    let target = position + 1;
    Ok(match input {
        Some(text) => json!({"op":"fill","target":target,"input":text}),
        None => json!({"op":"tap","target":target}),
    })
}

pub struct Ios {
    runner: xcode::Runner,
    stream: TcpStream,
    nodes: Vec<Node>,
    closed: bool,
}

impl Ios {
    pub fn open(device: &Device, task: Option<&Task>) -> Result<Self> {
        let mut random = [0; 66];
        getrandom::fill(&mut random)
            .map_err(|_| anyhow::anyhow!("Could not initialize the iOS session"))?;
        let phone = digest(&random[..32]);
        let host = digest(&random[32..64]);
        let port = 49152 + u16::from_be_bytes([random[64], random[65]]) % 16384;
        let (runner, mut stream) = xcode::Runner::launch(device, &phone, &host, port)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        authenticate(&mut stream, &phone, &host).context("Starting the paired Explorer session")?;
        stream.set_read_timeout(Some(Duration::from_secs(60)))?;
        call(&mut stream, scope(task)).context("Activating the requested app")?;
        Ok(Self {
            runner,
            stream,
            nodes: vec![],
            closed: false,
        })
    }
}

impl Driver for Ios {
    fn screenshot(&mut self) -> Result<Option<Picture>> {
        screenshot(&mut self.stream).context("Capturing the app viewport")
    }
    fn observe(&mut self) -> Result<Vec<Node>> {
        self.nodes =
            call(&mut self.stream, json!({"op":"observe"})).context("Reading the app controls")?;
        Ok(self.nodes.clone())
    }

    fn perform(&mut self, node: &Node, input: Option<&str>) -> Result<()> {
        let msg = action(&std::mem::take(&mut self.nodes), node, input)?;
        // XCTest can spend a minute waiting for animations to settle on
        // either side of a tap. Don't retry an action that may have landed.
        // A fill both focuses the field and types into it.
        let timeout = if input.is_some() { 260 } else { 130 };
        self.stream
            .set_read_timeout(Some(Duration::from_secs(timeout)))?;
        call(&mut self.stream, msg).context("Performing the iOS action")?;
        self.stream
            .set_read_timeout(Some(Duration::from_secs(60)))?;
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        if !self.closed {
            self.closed = true;
            send(&mut self.stream, br#"{"op":"close"}"#)?;
            self.runner.finish()?;
        }
        Ok(())
    }
}

impl Drop for Ios {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::{Occurrence, Platform, State};
    use std::io::{self, Cursor};

    #[derive(Default)]
    struct Wire {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Read for Wire {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Wire {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.output.write(data)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn screenshots_follow_metadata_in_a_separate_bounded_frame() -> Result<()> {
        let mut wire = Wire::default();
        let data = wire.input.get_mut();
        send(data, br#"{"nodes":[]}"#)?;
        send(data, br#"{"nodes":[],"points":[null,[12,345]]}"#)?;
        let size = MAX_SIZE + 1;
        data.extend((size as u32).to_be_bytes());
        data.extend(vec![1; size]);
        send(data, br#"{"nodes":[],"points":[]}"#)?;
        data.extend(((MAX_PNG + 1) as u32).to_be_bytes());
        assert!(screenshot(&mut wire)?.is_none());
        let image = screenshot(&mut wire)?.unwrap();
        assert_eq!(image.points, [None, Some([12, 345])]);
        assert_eq!(image.png, vec![1; size]);
        assert!(screenshot(&mut wire).is_err());
        let mut sent = Cursor::new(wire.output);
        for _ in 0..3 {
            assert_eq!(receive(&mut sent)?, br#"{"op":"screenshot"}"#);
        }
        Ok(())
    }

    #[test]
    fn session_verifies_phone_before_sending_anything() -> Result<()> {
        let mut wire = Wire::default();
        send(wire.input.get_mut(), b"wrong")?;
        assert!(authenticate(&mut wire, "phone", "host").is_err());
        assert!(wire.output.is_empty());
        send(wire.input.get_mut(), b"phone")?;
        authenticate(&mut wire, "phone", "host")?;
        assert_eq!(wire.output, b"\0\0\0\x04host");
        for bytes in [b"\0\0\0\0".as_slice(), b"\0\0\0\x03a", b"\xff\xff\xff\xff"] {
            assert!(receive(&mut Cursor::new(bytes)).is_err());
        }
        Ok(())
    }

    #[test]
    fn scope_and_observations_exclude_values_and_unknown_fields() -> Result<()> {
        let mut task: Task = serde_yaml_ng::from_str(include_str!("../../examples/search.yaml"))?;
        task.inputs
            .insert("Search assignments".into(), "private input".into());
        let allowed = scope(Some(&task));
        assert_eq!(allowed, json!({"allow":task.allow,"observe":task.observe}));
        assert_eq!(scope(None), json!({"allow":{},"observe":{"tab":["*"]}}));
        let mut wire = Wire::default();
        for response in [
            json!({"error":"alert","nodes":[]}),
            json!({"nodes":[{"role":"textbox","label":"Search","value":"private"}]}),
            json!({"nodes":[{"role":"tab","label":"Home","states":["unknown"]}]}),
        ] {
            send(wire.input.get_mut(), &serde_json::to_vec(&response)?)?;
            assert!(call(&mut wire, allowed.clone()).is_err());
        }
        assert!(!String::from_utf8_lossy(&wire.output).contains("private input"));
        Ok(())
    }

    #[test]
    fn tap_uses_the_original_snapshot_index_and_rejects_ambiguity() -> Result<()> {
        let nodes: Vec<Node> = serde_json::from_value(json!([
            {"role":"heading","label":"Planner Hub"},
            {"role":"tab","label":"Assigned to me"},
            {"role":"tab","label":"Planner Hub","states":["selected"]}
        ]))?;
        let assigned = &nodes[1];
        assert_eq!(
            action(&nodes, assigned, None)?,
            json!({"op":"tap","target":2})
        );
        assert!(action(&nodes, assigned, Some("input")).is_err());
        assert!(action(&[assigned.clone(), assigned.clone()], assigned, None).is_err());
        let mut stale = assigned.clone();
        stale.states.push(State::Disabled);
        assert!(action(&nodes, &stale, None).is_err());
        assert!(action(&[], assigned, None).is_err());
        Ok(())
    }

    #[test]
    fn explicit_occurrence_is_scoped_and_cannot_refer_to_a_field_or_wildcard() -> Result<()> {
        let mut task: Task = serde_json::from_value(json!({
            "product":"Board", "role":"member","feature":"plans","flow":"open",
            "allow":{"button":["Plan"],"textbox":["Name"],"link":["*"]},
            "ios_occurrence":{"role":"button","label":"Plan","index":1}
        }))?;
        task.check(Platform::Ios, None)?;
        assert!(task.check(Platform::Web, None).is_err());
        assert_eq!(
            scope(Some(&task))["occurrence"],
            json!({"role":"button","label":"Plan","index":1})
        );
        let plan: Node = serde_json::from_value(json!({"role":"button","label":"Plan"}))?;
        assert_eq!(task.occurrence(&plan), Some(1));
        assert!(action(&[plan.clone(), plan.clone()], &plan, None).is_err());
        for (role, label, index) in [
            ("button", "Plan", 0),
            ("button", "Plan", 129),
            ("button", "Other", 1),
            ("textbox", "Name", 1),
            ("link", "Other", 1),
            ("link", "*", 1),
        ] {
            task.ios_occurrence = Some(Occurrence {
                role: role.into(),
                label: label.into(),
                index,
            });
            assert!(task.check(Platform::Ios, None).is_err());
        }
        Ok(())
    }

    #[test]
    fn names_exclude_broad_matching_and_index_fallback() -> Result<()> {
        let mut task: Task = serde_json::from_value(json!({
            "product":"Board","role":"member","feature":"plans","flow":"open",
            "allow":{"button":["Example plan"]},
            "ios_named":{"role":"button","label":"Plan","name":"Example plan"}
        }))?;
        task.check(Platform::Ios, None)?;
        assert!(task.check(Platform::Web, None).is_err());
        assert!(!task.in_scope("button", "Plan"));
        assert_eq!(scope(Some(&task))["named"]["name"], "Example plan");
        for label in ["*", "Plan"] {
            let labels = task.allow.get_mut("button").unwrap();
            labels.push(label.into());
            assert!(task.check(Platform::Ios, None).is_err());
            task.allow.get_mut("button").unwrap().pop();
        }
        task.ios_occurrence = Some(serde_json::from_value(
            json!({"role":"button","label":"Example plan","index":1}),
        )?);
        assert!(task.check(Platform::Ios, None).is_err());
        Ok(())
    }
}
