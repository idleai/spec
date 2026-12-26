use super::{Driver, Node, Task};
use crate::visual::{MAX_PNG, Picture};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
};
use url::Url;

pub struct Web {
    child: Option<Child>,
    input: Option<Box<dyn Write>>,
    output: Box<dyn BufRead>,
}

impl Web {
    pub fn open(
        url: &str,
        headed: bool,
        sign_in: bool,
        task: &Task,
        screenshots: bool,
    ) -> Result<Self> {
        Self::validate_url(url)?;
        let mut child = Command::new("node")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/web/driver.mjs"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("Install Node.js and the explorer's Playwright dependency")?;
        let output = Box::new(BufReader::new(child.stdout.take().unwrap()));
        let input = Some(Box::new(child.stdin.take().unwrap()) as Box<dyn Write>);
        let mut driver = Self {
            child: Some(child),
            input,
            output,
        };
        driver.initialize(url, headed, sign_in, task, screenshots)?;
        Ok(driver)
    }

    fn validate_url(url: &str) -> Result<()> {
        let target = Url::parse(url)?;
        ensure!(
            matches!(target.scheme(), "http" | "https")
                && target.username().is_empty()
                && target.password().is_none(),
            "Use an HTTP(S) start URL without credentials"
        );
        Ok(())
    }

    pub fn stdio(url: &str, task: &Task, screenshots: bool) -> Result<Self> {
        Self::validate_url(url)?;
        let mut driver = Self {
            child: None,
            input: Some(Box::new(io::stdout())),
            output: Box::new(BufReader::new(io::stdin())),
        };
        driver.initialize(url, false, false, task, screenshots)?;
        Ok(driver)
    }

    fn initialize(
        &mut self,
        url: &str,
        headed: bool,
        sign_in: bool,
        task: &Task,
        screenshots: bool,
    ) -> Result<()> {
        self.call(json!({
            "op":"open", "url":url, "headed":headed || sign_in, "signIn":sign_in,
            "allow":task.allow, "observe":task.observe, "screenshots":screenshots
        }))?;
        if sign_in {
            eprintln!(
                "Sign in in the temporary browser. Return to the product, then press Enter here."
            );
            ensure!(
                io::stdin().read_line(&mut String::new())? > 0,
                "Login canceled"
            );
            self.call(json!({"op":"ready"}))?;
        }
        Ok(())
    }

    fn call(&mut self, message: Value) -> Result<Value> {
        let input = self.input.as_mut().context("Web transport closed")?;
        writeln!(input, "{message}")?;
        input.flush()?;
        let mut line = String::new();
        let picture = message["op"] == "screenshot";
        let limit = if picture {
            MAX_PNG * 4 / 3 + 32768
        } else {
            4_000_001
        };
        self.output
            .by_ref()
            .take(limit as u64)
            .read_line(&mut line)?;
        ensure!(
            line.ends_with('\n'),
            "Playwright exited or returned too many elements"
        );
        let mut result: Value = serde_json::from_str(&line)
            .map_err(|_| anyhow::anyhow!("Invalid web driver response"))?;
        if let Some(status) = result["status"].as_u64() {
            anyhow::bail!("The start page returned HTTP {status}. No controls were activated");
        }
        ensure!(
            result["ok"] == true,
            "Playwright failed during {}. Check the origin, labels and number of scoped controls",
            message["op"]
        );
        Ok(result[if picture { "picture" } else { "nodes" }].take())
    }
}

impl Driver for Web {
    fn reveal(&mut self, node: &Node) -> Result<bool> {
        self.call(json!({"op":"reveal","node":node}))?;
        Ok(true)
    }

    fn screenshot(&mut self) -> Result<Option<Picture>> {
        let mut image = self.call(json!({"op":"screenshot"}))?;
        Ok(Some(Picture {
            png: STANDARD.decode(image["png"].as_str().context("Missing browser image")?)?,
            points: serde_json::from_value(image["points"].take())?,
        }))
    }
    fn observe(&mut self) -> Result<Vec<Node>> {
        Ok(serde_json::from_value(self.call(json!({"op":"observe"}))?)?)
    }
    fn perform(&mut self, node: &Node, input: Option<&str>) -> Result<()> {
        self.call(json!({"op":"perform","node":node,"input":input}))?;
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        drop(self.input.take());
        if let Some(child) = &mut self.child {
            super::wait_for_exit(child, "Playwright")?;
        }
        Ok(())
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        if self.input.is_some() {
            let _ = self.finish();
        }
        if let Some(child) = &mut self.child {
            super::reap(child);
        }
    }
}
