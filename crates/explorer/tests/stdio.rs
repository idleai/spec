use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

struct Fixture {
    child: Child,
    requests: Receiver<String>,
    temp: tempfile::TempDir,
}

impl Fixture {
    fn new(extra: &[&str], goal: bool) -> Self {
        Self::configured(extra, goal, false)
    }

    fn configured(extra: &[&str], goal: bool, ordered: bool) -> Self {
        Self::mode(extra, goal, ordered, false)
    }

    fn mode(extra: &[&str], goal: bool, ordered: bool, discover: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let task = temp.path().join("task.yaml");
        fs::write(&task, if goal {
            "product: Board\nfeature: tasks\nflow: open\nrole: member\ngoal: Open editor\nexpect: {role: dialog, label: Editor}\nallow: {button: [Edit]}\nobserve: {dialog: [Editor]}\n"
        } else {
            "product: Board\nfeature: tasks\nflow: open\nrole: member\nallow: {button: [Edit]}\n"
        }).unwrap();
        if ordered {
            fs::write(&task, "product: Board\nfeature: tasks\nflow: ordered\nrole: member\ngoal: Open editor through list\nexpect: {role: dialog, label: Editor}\nallow: {link: [List], button: [Edit]}\nobserve: {heading: [List], dialog: [Editor]}\n").unwrap();
        }
        if ordered {
            fs::write(task.with_extension("plan.json"), r#"[
                {"action":{"role":"link","label":"List"},"after":{"role":"heading","label":"List"}},
                {"action":{"role":"button","label":"Edit"},"after":{"role":"dialog","label":"Editor"}}
            ]"#).unwrap();
        }
        if discover {
            fs::write(&task, "product: Board\nfeature: routes\nflow: discover\nrole: member\nallow: {link: [A, B]}\nobserve: {heading: [A, B]}\n").unwrap();
        }
        let child = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
            .args([
                "web",
                task.to_str().unwrap(),
                "--url",
                "http://127.0.0.1:8765/",
                "--driver-stdio",
                "--planner",
                if discover {
                    "discover"
                } else if ordered {
                    "ordered"
                } else {
                    "single-choice"
                },
                "--out",
            ])
            .arg(temp.path().join("out"))
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(temp.path().join("stderr")).unwrap())
            .spawn()
            .unwrap();
        let mut fixture = Self {
            child,
            requests: mpsc::channel().1,
            temp,
        };
        let stdout = fixture.child.stdout.take().unwrap();
        let (send, requests) = mpsc::channel();
        fixture.requests = requests;
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if send.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        fixture
    }

    fn request(&self) -> Value {
        serde_json::from_str(
            &self
                .requests
                .recv_timeout(Duration::from_secs(10))
                .expect("driver request deadline"),
        )
        .expect("stdout must contain only protocol JSON")
    }

    fn reply(&mut self, value: Value) {
        let input = self.child.stdin.as_mut().unwrap();
        writeln!(input, "{value}").unwrap();
        input.flush().unwrap();
    }

    fn finish(&mut self, success: bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert_eq!(
                    status.success(),
                    success,
                    "{}",
                    fs::read_to_string(self.temp.path().join("stderr")).unwrap()
                );
                break;
            }
            assert!(Instant::now() < deadline, "child deadline");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            self.requests.try_recv().is_err(),
            "unexpected stdout after protocol"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn assert_planner_summary(fixture: &Fixture, verified: &std::process::Output, calls: usize) {
    let expected = format!("{calls} planner call{}", if calls == 1 { "" } else { "s" });
    let run_summary = fs::read_to_string(fixture.temp.path().join("stderr")).unwrap();
    let verify_summary = String::from_utf8_lossy(&verified.stdout);
    assert!(run_summary.contains(&expected), "{run_summary}");
    assert!(verify_summary.contains(&expected), "{verify_summary}");
    assert!(!run_summary.contains("model call"), "{run_summary}");
    assert!(!verify_summary.contains("model call"), "{verify_summary}");
}

#[test]
fn parent_owned_protocol_click_and_offline_verify() {
    run_protocol(&[], &[]);
}

fn run_protocol(extra: &[&str], verify_args: &[&str]) -> Fixture {
    let mut fixture = Fixture::new(extra, true);
    let open = fixture.request();
    assert_eq!(open["op"], "open");
    assert_eq!(open["headed"], false);
    assert_eq!(open["signIn"], false);
    assert_eq!(open["screenshots"], false);
    fixture.reply(json!({"ok":true}));
    let mut clicked = false;
    let mut clicks = 0;
    loop {
        let request = fixture.request();
        match request["op"].as_str().unwrap() {
            "observe" => fixture.reply(json!({"ok":true,"nodes": if clicked {
                json!([{"role":"button","label":"Edit"},{"role":"dialog","label":"Editor"}])
            } else {json!([{"role":"button","label":"Edit"}])}})),
            "perform" => {
                assert_eq!(request["node"]["role"], "button");
                assert_eq!(request["node"]["label"], "Edit");
                assert!(request["input"].is_null());
                clicks += 1;
                clicked = true;
                fixture.reply(json!({"ok":true}));
                break;
            }
            other => panic!("unexpected operation {other}"),
        }
    }
    assert!(clicked);
    loop {
        match fixture.requests.recv_timeout(Duration::from_secs(10)) {
            Ok(line) => {
                let request: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(request["op"], "observe");
                fixture.reply(json!({"ok":true,"nodes":[{"role":"button","label":"Edit"},{"role":"dialog","label":"Editor"}]}));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(error) => panic!("protocol deadline: {error}"),
        }
    }
    fixture.finish(true);
    assert_eq!(clicks, 1);
    let result = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
        .arg("verify")
        .arg(fixture.temp.path().join("out"))
        .args(verify_args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_planner_summary(&fixture, &result, 1);
    fixture
}

#[test]
fn modular_seed_split_output_and_bare_entry_verify() {
    let seed_fixture = run_protocol(&[], &[]);
    let source = seed_fixture.temp.path().join("out");
    let entry = source.join("main.yaml");
    let mut product: Value = serde_yaml_ng::from_str(&fs::read_to_string(&entry).unwrap()).unwrap();
    let web = product["platforms"]["web"]["document"].take();
    product["platforms"]["web"]
        .as_object_mut()
        .unwrap()
        .remove("document");
    product["platforms"]["web"]["file"] = json!("web.yaml");
    product["model"] = json!({"file":"model.yaml"});
    fs::write(&entry, serde_yaml_ng::to_string(&product).unwrap()).unwrap();
    fs::write(
        source.join("web.yaml"),
        serde_yaml_ng::to_string(&web).unwrap(),
    )
    .unwrap();
    fs::write(source.join("model.yaml"), "types: {}\n").unwrap();
    let source_text = source.to_str().unwrap();
    let split = run_protocol(
        &["--seed", source_text, "--split-web"],
        &["--seed", source_text, "--split-web"],
    );
    let out = split.temp.path().join("out");
    for name in ["main.yaml", "model.yaml", "web.yaml"] {
        assert!(out.join(name).is_file());
    }
    let result = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
        .current_dir(&source)
        .arg("verify")
        .arg(&out)
        .args(["--seed", "main.yaml", "--split-web"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn malformed_failed_eof_and_oversize_replies_fail_closed() {
    for reply in [
        Some("{\"ok\":false}\n".to_string()),
        Some("not-json\n".to_string()),
        Some("{\"ok\":true,\"status\":403}\n".to_string()),
        Some("x".repeat(4_000_002)),
        None,
    ] {
        let mut fixture = Fixture::new(&[], true);
        assert_eq!(fixture.request()["op"], "open");
        if let Some(reply) = reply {
            let input = fixture.child.stdin.as_mut().unwrap();
            let _ = input.write_all(reply.as_bytes());
            let _ = input.flush();
        }
        fixture.child.stdin.take();
        fixture.finish(false);
    }
}

#[test]
fn incompatible_options_and_open_ended_tasks_fail_before_driver() {
    for extra in [
        vec!["--split-web"],
        vec!["--headed"],
        vec!["--sign-in"],
        vec!["--base-url", "http://127.0.0.1:1/v1"],
        vec!["--model", "unused"],
        vec!["--reasoning-effort", "disabled"],
    ] {
        let mut fixture = Fixture::new(&extra, true);
        fixture.finish(false);
        assert!(fixture.requests.try_recv().is_err());
    }
    let mut fixture = Fixture::new(&[], false);
    fixture.finish(false);
}

#[test]
fn ordered_stdio_two_steps_modular_archive_and_offline_verify() {
    let seed_fixture = run_protocol(&[], &[]);
    let source = seed_fixture.temp.path().join("out");
    let entry = source.join("main.yaml");
    let mut product: Value = serde_yaml_ng::from_str(&fs::read_to_string(&entry).unwrap()).unwrap();
    let web = product["platforms"]["web"]["document"].take();
    product["platforms"]["web"]
        .as_object_mut()
        .unwrap()
        .remove("document");
    product["platforms"]["web"]["file"] = json!("web.yaml");
    product["model"] = json!({"file":"model.yaml"});
    fs::write(&entry, serde_yaml_ng::to_string(&product).unwrap()).unwrap();
    fs::write(
        source.join("web.yaml"),
        serde_yaml_ng::to_string(&web).unwrap(),
    )
    .unwrap();
    fs::write(source.join("model.yaml"), "types: {}\n").unwrap();
    let mut fixture = Fixture::configured(
        &["--seed", source.to_str().unwrap(), "--split-web"],
        true,
        true,
    );
    assert_eq!(fixture.request()["op"], "open");
    fixture.reply(json!({"ok":true}));
    let mut clicks = 0;
    loop {
        match fixture.requests.recv_timeout(Duration::from_secs(10)) {
            Ok(line) => {
                let request: Value = serde_json::from_str(&line).unwrap();
                match request["op"].as_str().unwrap() {
                    "observe" => {
                        let mut nodes = vec![json!({"role":"link","label":"List"})];
                        if clicks >= 1 {
                            nodes.extend([
                                json!({"role":"heading","label":"List"}),
                                json!({"role":"button","label":"Edit"}),
                            ]);
                        }
                        if clicks >= 2 {
                            nodes.push(json!({"role":"dialog","label":"Editor"}));
                        }
                        fixture.reply(json!({"ok":true,"nodes":nodes}));
                    }
                    "perform" => {
                        assert!(request["input"].is_null());
                        assert_eq!(
                            request["node"]["label"],
                            if clicks == 0 { "List" } else { "Edit" }
                        );
                        clicks += 1;
                        assert!(clicks <= 2);
                        fixture.reply(json!({"ok":true}));
                    }
                    other => panic!("unexpected operation {other}"),
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(error) => panic!("protocol deadline: {error}"),
        }
    }
    fixture.finish(true);
    assert_eq!(clicks, 2);
    let out = fixture.temp.path().join("out");
    let run: Value = serde_json::from_slice(&fs::read(out.join("run.json")).unwrap()).unwrap();
    assert_eq!(run["settings"]["policy"], "v4");
    assert_eq!(run["settings"]["model"], "ordered");
    assert_eq!(run["stop"], "matched");
    assert_eq!(run["visits"].as_array().unwrap().len(), 3);
    for name in ["main.yaml", "model.yaml", "web.yaml"] {
        assert!(out.join(name).is_file());
    }
    fs::remove_file(fixture.temp.path().join("task.yaml")).unwrap();
    fs::remove_file(fixture.temp.path().join("task.plan.json")).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
        .arg("verify")
        .arg(&out)
        .args(["--seed", source.to_str().unwrap(), "--split-web"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_planner_summary(&fixture, &result, 2);
}

#[test]
fn ordered_incompatible_options_rejected_before_open() {
    for extra in [
        vec!["--base-url", "http://127.0.0.1:1/v1"],
        vec!["--model", "unused"],
        vec!["--reasoning-effort", "disabled"],
        vec!["--max-steps", "1"],
        vec!["--max-requests", "1"],
    ] {
        let mut fixture = Fixture::configured(&extra, true, true);
        fixture.finish(false);
    }
    let mut fixture = Fixture::configured(&["--planner", "ordered"], true, false);
    fixture.finish(false);
}

#[test]
fn discover_stdio_real_menu_order_archive_and_offline_verify() {
    let mut fixture = Fixture::mode(&[], false, false, true);
    assert_eq!(fixture.request()["op"], "open");
    fixture.reply(json!({"ok":true}));
    let mut clicked = false;
    loop {
        match fixture.requests.recv_timeout(Duration::from_secs(10)) {
            Ok(line) => {
                let request: Value = serde_json::from_str(&line).unwrap();
                match request["op"].as_str().unwrap() {
                    "observe" => fixture.reply(json!({"ok":true,"nodes":if clicked {
                        json!([{"role":"heading","label":"B"}])
                    } else { json!([{"role":"link","label":"B"},{"role":"link","label":"A"}]) }})),
                    "perform" => {
                        assert!(!clicked);
                        assert!(request["input"].is_null());
                        assert_eq!(request["node"]["label"], "B");
                        clicked = true;
                        fixture.reply(json!({"ok":true}));
                    }
                    other => panic!("unexpected operation {other}"),
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(error) => panic!("protocol deadline: {error}"),
        }
    }
    fixture.finish(true);
    assert!(clicked);
    let out = fixture.temp.path().join("out");
    let run: Value = serde_json::from_slice(&fs::read(out.join("run.json")).unwrap()).unwrap();
    assert_eq!(run["settings"]["policy"], "v5");
    assert_eq!(run["settings"]["model"], "discover");
    assert_eq!(run["settings"]["max_steps"], 8);
    assert_eq!(run["settings"]["max_requests"], 10);
    assert_eq!(run["stop"], "no-new-controls");
    assert_eq!(run["answers"].as_array().unwrap().len(), 2);
    assert!(!run["selected"].as_array().unwrap().is_empty());
    let result = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
        .arg("verify")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_planner_summary(&fixture, &result, 2);
}

#[test]
fn discover_inference_options_fail_before_open() {
    for extra in [
        vec!["--base-url", "http://127.0.0.1:1/v1"],
        vec!["--model", "unused"],
        vec!["--reasoning-effort", "disabled"],
    ] {
        let mut fixture = Fixture::mode(&extra, false, false, true);
        fixture.finish(false);
    }
    let mut fixture = Fixture::configured(&["--planner", "discover"], true, false);
    fixture.finish(false);
}
