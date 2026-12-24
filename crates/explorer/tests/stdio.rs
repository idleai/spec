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
        let temp = tempfile::tempdir().unwrap();
        let task = temp.path().join("task.yaml");
        fs::write(&task, if goal {
            "product: Board\nfeature: tasks\nflow: open\nrole: member\ngoal: Open editor\nexpect: {role: dialog, label: Editor}\nallow: {button: [Edit]}\nobserve: {dialog: [Editor]}\n"
        } else {
            "product: Board\nfeature: tasks\nflow: open\nrole: member\nallow: {button: [Edit]}\n"
        }).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
            .args([
                "web",
                task.to_str().unwrap(),
                "--url",
                "http://127.0.0.1:8765/",
                "--driver-stdio",
                "--planner",
                "single-choice",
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
