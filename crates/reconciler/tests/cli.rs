use serde_json::{Value, json};
use spec::Spec;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

const GO: &str = r#"package items

func Allowed(count int) bool {
    if count > 0 {
        return true
    }
    if count == 0 {
        return false
    }
    return false
}
"#;

struct Fixture {
    dir: tempfile::TempDir,
    dest: PathBuf,
    trace: bool,
}
impl Fixture {
    fn new() -> Self {
        Self::with_sources(&[("items.go", GO)])
    }
    fn with_sources(sources: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("data/checkouts/docker-compose");
        let seeds = dir.path().join("examples/docker-compose");
        let dest = dir.path().join("build/reconciled/docker-compose");
        let files = checkout.join("pkg");
        fs::create_dir_all(&files).unwrap();
        fs::create_dir_all(&seeds).unwrap();
        for (file, text) in sources {
            fs::write(files.join(file), text).unwrap();
        }
        fs::write(files.join("items_test.go"), GO).unwrap();
        fs::write(
            files.join("generated.go"),
            format!("// Code generated automatically. DO NOT EDIT.\n{GO}"),
        )
        .unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(&checkout)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.org",
            "commit",
            "-qm",
            "initial",
        ]);
        let rev = git(&["rev-parse", "HEAD"]);
        fs::write(files.join("items.go"), "edited working copy").unwrap();
        let seed = json!({"format":spec::PRODUCT_FORMAT,"product":{"name":"Items","purpose":"Select items.","roles":{"user":"Chooses items."}},
            "features":{"existing":{"goal":"Choose.","flows":{"choose":{"as":"user","story":"Select a count.","checks":{"available":"Keep existing items."}}}}},
            "model":{"notes":{"revision":rev}}});
        fs::write(
            seeds.join("main.yaml"),
            serde_yaml_ng::to_string(&seed).unwrap(),
        )
        .unwrap();
        Self {
            dir,
            dest,
            trace: false,
        }
    }
    // Existing trace fixtures still exercise the old format for archived runs.
    fn trace(mut self) -> Self {
        self.trace = true;
        self
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_spec-reconciler"));
        cmd.current_dir(self.dir.path())
            .args(["--project", "docker-compose"])
            .env("SPEC_INFERENCE_URL", "invalid");
        if self.trace {
            cmd.arg("--behavior-only=false");
        }
        cmd
    }
    fn run(&self, args: &[&str], code: i32) {
        assert_exit(self.cmd().args(args).output().unwrap(), code);
    }
    fn report(&self) -> Value {
        serde_json::from_slice(&fs::read(self.dest.join("report.json")).unwrap()).unwrap()
    }
    fn seed(&self) -> PathBuf {
        self.dir.path().join("examples/docker-compose/main.yaml")
    }
    fn entry(&self) -> PathBuf {
        self.dest.join("main.yaml")
    }
}

fn edit(path: PathBuf, change: impl FnOnce(&mut Value)) -> Value {
    let mut data = spec::read_yaml(&path).unwrap();
    change(&mut data);
    fs::write(path, serde_yaml_ng::to_string(&data).unwrap()).unwrap();
    data
}

fn assert_exit(out: Output, code: i32) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn compiled_gains_only_and_pinned_replay() {
    let f = Fixture::new().trace();
    f.run(&["--offline"], 0);
    let report = f.report();
    assert_eq!(report["implementation_lines"], GO.lines().count());
    assert_eq!(report["linked_lines"], 9);
    assert_eq!(report["queries"], 1);
    assert_eq!(report["witness_lines"], 2);
    assert_eq!(report["iterations"][0]["gain"], 9);
    let entry = f.dest.join("main.yaml");
    let spec = Spec::load(&entry).unwrap();
    assert_eq!(
        spec.view()["checks"]["available"]["promise"],
        "Keep existing items."
    );
    f.run(&["--verify"], 0);
    fs::write(&entry, "altered").unwrap();
    f.run(&["--verify"], 1);
    f.run(&["--offline", "--target", "100"], 3);
    assert_eq!(f.report()["target_met"], false);
    f.run(&["--verify"], 3);
    let mut report = f.report();
    report["witness_lines"] = json!(11);
    fs::write(f.dest.join("report.json"), report.to_string()).unwrap();
    f.run(&["--verify"], 1);
    f.run(&["--offline", "--out", "examples"], 1);
}

fn mock_inference(
    count: usize,
    answer: impl Fn(usize, Value) -> Value + Send + 'static,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        for i in 0..count {
            let mut socket = loop {
                if let Ok((s, _)) = listener.accept() {
                    break s;
                }
                assert!(Instant::now() < deadline, "inference request missing");
                thread::sleep(Duration::from_millis(10));
            };
            // Windows inherits the listener's nonblocking mode on accepted sockets.
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut size = 0;
            for line in reader.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some(s) = line.to_lowercase().strip_prefix("content-length: ") {
                    size = s.parse().unwrap();
                }
            }
            let mut data = vec![0; size];
            reader.read_exact(&mut data).unwrap();
            let payload: Value = serde_json::from_slice(&data).unwrap();
            let body = answer(i, payload);
            let response=json!({"choices":[{"message":{"content":body.to_string()},"finish_reason":"stop"}]}).to_string();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",response.len()).unwrap();
        }
    });
    (base, server)
}

#[test]
fn behavior_only_has_no_syntax_fallback_even_when_coverage_is_low() {
    let f = Fixture::new();
    f.run(
        &["--offline", "--implementation-details", "--target", "95"],
        3,
    );
    assert_eq!(f.report()["linked_lines"], 0);
    assert_eq!(f.report()["added_checks"], 0);
    assert_eq!(
        Spec::load(&f.entry()).unwrap().state(),
        Spec::load(&f.seed()).unwrap().state()
    );
    // An incremental rerun without options must keep the selected policy.
    f.run(&["--offline"], 3);
    assert_eq!(f.report()["added_flows"], 0);
    f.run(&["--verify"], 3);
}

fn quantity_fixture() -> Fixture {
    let f = Fixture::with_sources(&[
        ("items.go", GO),
        (
            "orders.go",
            r#"package items

func Reserve(count int) bool {
    return count < 10 && Allowed(count)
}
"#,
        ),
    ]);
    edit(f.seed(), |doc| {
        doc["features"]["existing"]["flows"]["choose"]["note"] = json!("Private reviewer context.");
        doc["features"]["existing"]["flows"]["reserved"] = json!({
            "as":"user", "story":"Locked story.", "lock":true, "checks":{"own":"Keep the reserved items."}
        });
    });
    f
}

fn draft() -> Value {
    json!({"id":"positive-count","when":"The order has a positive quantity.",
           "expect":"Allow the selection.","support":[[1,4,5],[2,4,4]]})
}

fn verdict(decision: &str) -> Value {
    json!({"id":"positive-count","decision":decision,"challenge":"Try to reserve ten items.",
           "prediction":"A quantity of ten exceeds the reservation limit."})
}

fn typed_fixture() -> Fixture {
    let f = quantity_fixture();
    edit(f.seed(), |doc| {
        doc["model"]["types"] = json!({
            "Count":{"type":"integer","minimum":0},"Id":{"type":"string"},"Flag":{"type":"boolean"},
            "Item":{"type":"object","properties":{"key":{"$ref":"#/$defs/Id"},"reserved":{"type":"integer"}}}
        });
        doc["model"]["storage"] = json!({"resources":["Item"],"key":"key"});
        doc["model"]["action_templates"] = json!({
            "visible":{"inputs":{"count":"Count"},"note":"Private note."},
            "hidden":{"lock":true,"inputs":{"privateParam":"Count"}},
            "nested":{"with":["hidden"]}
        });
        doc["features"]["existing"]["flows"]["choose"]["actions"] = json!({
            "allowed":{"kind":"query","inputs":{"key":"Id"},"with":["visible"],"result":"Flag"},
            "privateAction":{"kind":"query","with":["nested"],"result":"Flag"}
        });
    });
    f
}

fn typed_rules() -> [Value; 2] {
    let mut first = draft();
    first["case"] = json!({"perform":"allowed","values":{"count":1},"expect":{"result":true}});
    let mut second = draft();
    second["id"] = json!("reserve-one");
    second["when"] = json!("A customer reserves a single item.");
    second["expect"] = json!("Increase the number of reserved items by one.");
    second["new_flow"] =
        json!({"id":"reserve-items","role":"user","story":"Reserve a batch of items."});
    second["case"] = json!({"perform":"reserve","values":{"count":1},"expect":{"success":true},
        "declare":{"kind":"command","inputs":{"key":"Id","count":"Count"},"result":"Flag",
        "changes":[{"entity":"Item","field":"reserved","target":{"input":"key"},"increment":{"input":"count"}}]}});
    [first, second]
}

fn run_typed(f: &Fixture, rules: [Value; 2], review: Value) {
    let (base, server) = mock_inference(2, move |i, payload| {
        let body = payload["messages"][1]["content"].as_str().unwrap();
        assert!(body.contains(r#""count":"Count""#) && body.contains("reserved"));
        assert!(
            !body.contains("privateParam")
                && !body.contains("Private note.")
                && !body.contains("privateAction")
        );
        if i == 0 {
            json!({"rules":rules})
        } else {
            assert!(body.contains("Candidates to challenge") && body.contains(r#""case""#));
            let mut second = verdict("keep");
            second["id"] = json!("reserve-one");
            json!({"reviews":[review,second]})
        }
    });
    assert_exit(
        f.cmd()
            .env("SPEC_INFERENCE_URL", base)
            .args(["--focus", "choose"])
            .output()
            .unwrap(),
        3,
    );
    server.join().unwrap();
    f.run(&["--verify", "--cache", "empty"], 3);
}

#[test]
fn typed_cases_bind_inherited_inputs_and_scope_changes_to_a_new_command() {
    let f = typed_fixture();
    run_typed(&f, typed_rules(), verdict("keep"));
    let r = f.report();
    assert_eq!(r["added_checks"], 2);
    assert_eq!(r["added_flows"], 2);
    assert_eq!(r["added_calls"], 2);
    assert_eq!(r["added_actions"], 1);
    assert_eq!(r["added_changes"], 1);
    let spec = Spec::load(&f.entry()).unwrap();
    let flows = &spec.view()["flows"];
    let example = &flows["case.choose.positive-count"];
    assert_eq!(example["inputs"], json!({"key":"Id"}));
    assert_eq!(example["result"], "Flag");
    assert_eq!(
        example["checks"]["choose.positive-count"]["basis"],
        "proposed"
    );
    assert_eq!(
        spec.actions()["privateAction"]["checks"],
        json!(["available"])
    );
    assert_eq!(
        example["steps"][0]["inputs"],
        json!({"count":{"value":1},"key":{"input":"key"}})
    );
    assert_eq!(example["steps"][0]["expect"], json!({"result":true}));
    assert_eq!(
        spec.actions()["allowed"]["checks"],
        json!(["available", "choose.positive-count"])
    );
    let command = &spec.actions()["reserve"];
    assert_eq!(command["changes"][0]["target"], json!({"input":"key"}));
    let check = &flows["reserve-items"]["checks"]["reserve-items.reserve-one"];
    assert_eq!(check["basis"], "proposed");
    assert_eq!(command["changes"][0]["when"], check["when"]);
    assert_eq!(flows["reserve-items"]["steps"][0]["links"], check["links"]);
    edit(f.entry(), |doc| {
        doc["features"]["existing"]["flows"]["reserve-items"]["lock"] = json!(true)
    });
    f.run(&["--offline", "--cache", "empty"], 3);
    assert_eq!(
        Spec::load(&f.entry()).unwrap().actions()["reserve"],
        *command
    );
    f.run(&["--verify"], 3);
}

#[test]
fn typing_a_case_keeps_later_flow_rules_and_existing_selections() {
    let f = typed_fixture();
    edit(f.seed(), |doc| {
        doc["features"]["existing"]["flows"]["choose"]["actions"]["limited"] =
            json!({"kind":"query","result":"Flag","checks":["available"]});
    });
    let mut rules = typed_rules();
    rules[1] = json!({"id":"reserve-one","when":"The selection is empty.",
        "expect":"Decline the selection.","support":[[1,4,5],[2,4,4]]});
    run_typed(&f, rules, verdict("keep"));
    let spec = Spec::load(&f.entry()).unwrap();
    assert_eq!(
        spec.actions()["allowed"]["checks"],
        json!(["available", "choose.positive-count", "choose.reserve-one"])
    );
    assert_eq!(
        spec.actions()["privateAction"]["checks"],
        json!(["available", "choose.reserve-one"])
    );
    assert_eq!(spec.actions()["limited"]["checks"], json!(["available"]));
}

#[test]
fn an_invalid_result_only_rejects_its_own_case() {
    let f = typed_fixture();
    let mut rules = typed_rules();
    rules[0]["case"]["expect"] = json!({"result":1});
    run_typed(&f, rules, verdict("keep"));
    let r = f.report();
    assert_eq!(r["added_calls"], 1);
    assert_eq!(r["rejected_cases"], 1);
    let spec = Spec::load(&f.entry()).unwrap();
    assert_eq!(spec.actions()["allowed"]["checks"], json!(["available"]));
    assert!(spec.view()["checks"].get("choose.positive-count").is_none());
    assert_eq!(spec.actions()["reserve"]["kind"], "command");
}

#[test]
fn invalid_typed_cases_leave_no_check_flow_or_coverage() {
    let f = typed_fixture();
    let mut rules = typed_rules();
    rules[0]["case"]["values"]["count"] = json!(-1);
    rules[1]["case"]["declare"]["changes"][0]["target"] = json!({"input":"count"});
    run_typed(&f, rules, verdict("keep"));
    let r = f.report();
    assert_eq!(r["rejected_cases"], 2);
    assert!(
        r["decisions"][0]["diagnostic"]
            .as_str()
            .unwrap()
            .contains("invalid argument for Count")
    );
    assert!(
        r["decisions"][1]["diagnostic"]
            .as_str()
            .unwrap()
            .contains("Invalid target type")
    );
    assert_eq!(r["added_flows"], 0);
    assert_eq!(r["added_checks"], 0);
    assert_eq!(r["witness_lines"], 0);
    assert_eq!(r["linked_lines"], 0);
    assert_eq!(
        Spec::load(&f.entry()).unwrap().state(),
        Spec::load(&f.seed()).unwrap().state()
    );
}

#[test]
fn typed_revisions_cannot_replace_the_case_and_declared_errors_have_no_export() {
    let f = typed_fixture();
    let mut rules = typed_rules();
    let mut review = verdict("revise");
    review["revision"] = rules[0].clone();
    review["revision"]["case"]["expect"] = json!({"result":false});
    rules[1]["case"]["declare"]["changes"] = json!([]);
    rules[1]["case"]["expect"] = json!({"error":"unavailable"});
    rules[1]["expect"] = json!("Refuse the reservation.");
    run_typed(&f, rules, review);
    let r = f.report();
    assert_eq!(r["rejected_cases"], 1);
    assert_eq!(r["added_calls"], 1);
    assert_eq!(r["decisions"][0]["reason"], "inconsistent revision");
    let spec = Spec::load(&f.entry()).unwrap();
    assert!(
        spec.view()["flows"]["reserve-items"]
            .get("returns")
            .is_none()
    );
    assert_eq!(
        spec.actions()["reserve"]["errors"]["unavailable"],
        "reserve-items.reserve-one"
    );
}

#[test]
fn synthesis_corrects_an_overgeneralization_with_a_second_file_and_replays() {
    let f = quantity_fixture();
    let links = json!([
        {"url":"https://design.example/quantity","title":"Quantity selector"},
        "https://issues.example/items/42"
    ]);
    edit(f.seed(), |doc| {
        doc["features"]["existing"]["links"] = links.clone();
    });
    let (base, server) = mock_inference(2, |i, payload| {
        let prompt = payload["messages"][1]["content"].as_str().unwrap();
        assert!(prompt.to_ascii_lowercase().contains("json"));
        assert!(prompt.contains("Select a count.") && prompt.contains("Keep existing items."));
        assert!(prompt.contains("pkg/items.go") && prompt.contains("pkg/orders.go"));
        assert!(!prompt.contains("Private reviewer context.") && !prompt.contains("Locked story."));
        assert!(!prompt.contains("design.example") && !prompt.contains("issues.example"));
        assert!(!prompt.contains("Quantity selector"));
        if i == 0 {
            let mut transcript = draft();
            transcript["id"] = json!("path");
            transcript["when"] = json!("On this path through Allowed");
            let mut single = draft();
            single["id"] = json!("single");
            single["support"] = json!([[1, 4, 5], [1, 7, 8]]);
            return json!({"rules":[draft(),transcript,single]});
        }
        assert!(prompt.contains("Candidates to challenge") && !prompt.contains("On this path"));
        let mut review = verdict("revise");
        review["revision"] = draft();
        review["revision"]["when"] = json!("The order contains one to nine items.");
        json!({"reviews":[review]})
    });
    assert_exit(
        f.cmd()
            .env("SPEC_INFERENCE_URL", base)
            .args(["--focus", "choose", "--max-requests", "2"])
            .output()
            .unwrap(),
        3,
    );
    server.join().unwrap();
    let r = f.report();
    assert_eq!(r["rejected_cases"], 2);
    assert_eq!(r["draft_rules"], 1);
    assert_eq!(r["reviewed_rules"], 1);
    assert_eq!(r["added_checks"], 1);
    assert_eq!(r["linked_lines"], 3);
    assert_eq!(r["witness_lines"], 3);
    let spec = Spec::load(&f.entry()).unwrap();
    let flows = &spec.state()["features"]["existing"]["flows"];
    let c = &flows["choose"]["checks"]["choose.positive-count"];
    assert!(
        c["links"][0]["code"]
            .as_str()
            .unwrap()
            .ends_with("pkg/items.go#L4-L5")
    );
    assert_eq!(c["basis"], "proposed");
    assert_eq!(c["when"], "The order contains one to nine items.");
    assert!(
        c["links"][1]["code"]
            .as_str()
            .unwrap()
            .ends_with("pkg/orders.go#L4")
    );
    assert_eq!(flows["choose"]["note"], "Private reviewer context.");
    assert_eq!(spec.state()["features"]["existing"]["links"], links);
    assert_eq!(
        flows["reserved"]["checks"],
        json!({"own":"Keep the reserved items."})
    );
    assert_eq!(spec.state()["features"].as_object().unwrap().len(), 1);
    assert!(!spec.state().to_string().contains("count > 0"));
    f.run(&["--verify", "--cache", "empty"], 3);
    f.run(&["compress"], 0);
    let lookup = f
        .cmd()
        .args(["explain", "--at", "pkg/items.go:4"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&lookup.stdout).contains("Allow the selection."));
    assert_exit(lookup, 0);
    f.run(&["expand"], 0);
}

#[test]
fn behavior_only_respects_abstention_and_does_not_request_repairs() {
    let f = Fixture::new();
    let (base, server) = mock_inference(1, |_, _| json!({"rules":[]}));
    assert_exit(f.cmd().env("SPEC_INFERENCE_URL", base).output().unwrap(), 3);
    server.join().unwrap();
    let r = f.report();
    assert_eq!(r["inference"]["requests"], 1);
    assert_eq!(r["inference"]["repairs"], 0);
    assert_eq!(r["added_checks"], 0);
    assert_eq!(r["linked_lines"], 0);
    f.run(&["--verify"], 3);
}

#[test]
fn synthesis_never_publishes_unreviewed_or_rejected_claims() {
    let f = quantity_fixture();
    let (base, server) = mock_inference(1, |_, _| json!({"rules":[draft()]}));
    assert_exit(
        f.cmd()
            .env("SPEC_INFERENCE_URL", base)
            .args(["--max-requests", "1"])
            .output()
            .unwrap(),
        3,
    );
    server.join().unwrap();
    assert_eq!(f.report()["unreviewed_rules"], 1);
    assert_eq!(f.report()["added_checks"], 0);
    f.run(&["--verify"], 3);
    let (base, server) = mock_inference(1, |_, _| json!({"reviews":[verdict("drop")]}));
    assert_exit(
        f.cmd()
            .env("SPEC_INFERENCE_URL", base)
            .args(["--max-requests", "1"])
            .output()
            .unwrap(),
        3,
    );
    server.join().unwrap();
    assert_eq!(f.report()["reviewed_rules"], 1);
    assert_eq!(f.report()["rejected_cases"], 1);
    assert_eq!(f.report()["linked_lines"], 0);
    f.run(&["--verify"], 3);
}

#[test]
fn synthesis_allows_a_named_sibling_goal_and_respects_its_lock() {
    let f = quantity_fixture();
    let (base, server) = mock_inference(2, |i, _| {
        let mut rule = draft();
        rule["new_flow"] =
            json!({"id":"reserve-items","role":"user","story":"Reserve a batch of items."});
        rule["when"] = json!("A customer reserves ten or more items.");
        rule["expect"] = json!("Decline the reservation.");
        if i == 0 {
            let mut second = rule.clone();
            second["id"] = json!("empty");
            second["when"] = json!("A customer requests zero items.");
            json!({"rules":[rule,second]})
        } else {
            let mut second = verdict("keep");
            second["id"] = json!("empty");
            json!({"reviews":[verdict("keep"),second]})
        }
    });
    assert_exit(f.cmd().env("SPEC_INFERENCE_URL", base).output().unwrap(), 3);
    server.join().unwrap();
    assert_eq!(f.report()["added_flows"], 1);
    assert_eq!(f.report()["added_checks"], 2);
    let flow = "/features/existing/flows/reserve-items";
    let edited = edit(f.entry(), |doc| {
        assert_eq!(
            doc.pointer(flow).unwrap()["checks"]
                .as_object()
                .unwrap()
                .len(),
            2
        );
        doc.pointer_mut(flow).unwrap()["lock"] = json!(true)
    });
    f.run(&["--offline", "--cache", "empty"], 3);
    assert_eq!(
        spec::read_yaml(&f.entry()).unwrap().pointer(flow),
        edited.pointer(flow)
    );
    f.run(&["--verify"], 3);
}

// Exercise a real HTTP request, strict rejection, guided repair and cold replay
// without depending on a running inference service.
#[test]
fn repair_an_unfounded_case_then_verify_without_cache() {
    let f = Fixture::new().trace();
    edit(f.seed(), |doc| {
        doc["product"]["note"] = json!("Private reviewer context.");
    });
    let (base, server) = mock_inference(2, |i, payload| {
        assert!(!payload.to_string().contains("Private reviewer context."));
        assert_eq!(payload["model"], "deepseek-v4-flash");
        assert_eq!(
            payload["messages"][1]["content"]
                .as_str()
                .unwrap()
                .contains("Repair only"),
            i == 1
        );
        let quote = if i == 0 {
            "invented literal"
        } else {
            "count > 0"
        };
        json!({"flows":[{"role":"user","story":"Select a positive count.","cases":[[1,quote,"A count is positive","The selection is allowed."]]}]})
    });
    assert_exit(
        f.cmd()
            .env("SPEC_INFERENCE_URL", base)
            .args(["--max-requests", "4"])
            .output()
            .unwrap(),
        0,
    );
    server.join().unwrap();
    let r = f.report();
    assert_eq!(r["inference"]["requests"], 2);
    assert_eq!(r["inference"]["repairs"], 1);
    assert_eq!(r["rejected_cases"], 1);
    assert_eq!(r["checks_by_extractor"]["inference"], 1);
    let main = f.dest.join("main.yaml");
    let text = fs::read_to_string(&main).unwrap();
    assert!(text.contains("basis: proposed") && text.contains("The selection is allowed."));
    assert!(!text.contains("invented literal"));
    f.run(&["--offline"], 0);
    assert_eq!(fs::read_to_string(&main).unwrap(), text);
    assert_eq!(f.report()["inference"]["hits"], 2);
    f.run(&["--verify", "--cache", "empty"], 0);
    f.run(&["compress"], 0);
    let compact = f.dir.path().join("build/compact/docker-compose");
    let book = fs::read_to_string(compact.join("cases.yaml")).unwrap();
    assert!(book.contains("Allowed@3") && book.contains("The selection is allowed."));
    assert!(!book.contains("invented literal"));
    let output = f
        .cmd()
        .args(["explain", "--symbol", "Allowed", "--details"])
        .output()
        .unwrap();
    let explanation = String::from_utf8(output.stdout).unwrap();
    assert!(
        explanation.contains("The selection is allowed.")
            && explanation.contains("pkg/items.go#L4")
    );
    f.run(&["expand", "--checkouts", "missing"], 0);
    assert_eq!(
        fs::read_to_string(
            f.dir
                .path()
                .join("build/expanded-reconciled/docker-compose/main.yaml")
        )
        .unwrap(),
        text
    );
    fs::write(
        compact.join("cases.yaml"),
        book.replace("allowed.", "forbidden."),
    )
    .unwrap();
    f.run(&["expand"], 1);
    fs::write(f.dest.join("proposals.json"), "{}").unwrap();
    f.run(&["--verify"], 1);
}

#[test]
fn compact_round_trip_preserves_typed_query_and_rejects_corruption() {
    let f = Fixture::new().trace();
    f.run(&["--offline"], 0);
    let original = fs::read(f.dest.join("main.yaml")).unwrap();
    f.run(&["compress"], 0);
    f.run(&["expand", "--checkouts", "nowhere", "--to", "restored"], 0);
    let entry = f.dir.path().join("restored/docker-compose/main.yaml");
    assert_eq!(fs::read(&entry).unwrap(), original);
    f.run(&["expand", "--from-source", "--to", "regenerated"], 0);
    assert_eq!(
        fs::read(f.dir.path().join("regenerated/docker-compose/main.yaml")).unwrap(),
        original
    );
    let explanation = f
        .cmd()
        .args(["explain", "--at", "pkg/items.go:4"])
        .output()
        .unwrap();
    let md = String::from_utf8(explanation.stdout).unwrap();
    assert!(md.contains("Allowed") && md.contains("#L3-L11") && md.contains("boolean"));
    f.run(&["explain", "--at", "pkg/items.go:1"], 1);
    f.run(&["explain", "--symbol", "Missing"], 1);
    f.run(&["compress", "--compact", "examples"], 1);
    f.run(&["expand", "--to", "build/reconciled"], 1);
    f.run(&["compress", "--source-only", "--compact", "lean"], 0);
    assert!(
        !f.dir
            .path()
            .join("lean/docker-compose/observations.json")
            .exists()
    );
    f.run(&["expand", "--compact", "lean", "--to", "regenerated"], 0);
    f.run(
        &["expand", "--compact", "lean", "--checkouts", "missing"],
        1,
    );
    let compact = f.dir.path().join("build/compact/docker-compose");
    fs::write(compact.join("index.json"), b"{}").unwrap();
    f.run(&["expand", "--to", "restored"], 1);
    assert_eq!(fs::read(&entry).unwrap(), original);
    assert_eq!(fs::read(f.dest.join("main.yaml")).unwrap(), original);
}

#[test]
fn executable_line_scope_survives_replay_and_compression() {
    let f = Fixture::new().trace();
    f.run(
        &[
            "--offline",
            "--jobs",
            "8",
            "--reasoning-effort",
            "xhigh",
            "--implementation-details",
            "--code-lines",
            "--target",
            "95",
        ],
        0,
    );
    let r = f.report();
    assert_eq!(r["scope"], "code");
    assert_eq!(r["physical_lines"], 11);
    assert_eq!(r["implementation_lines"], 10);
    assert_eq!(r["reasoning_effort"], "xhigh");
    assert_eq!(r["implementation_details"], true);
    f.run(&["--verify"], 0);
    f.run(&["compress", "--source-only"], 0);
    f.run(&["expand", "--to", "restored-scope"], 0);
    assert_eq!(
        fs::read(f.dest.join("main.yaml")).unwrap(),
        fs::read(f.dir.path().join("restored-scope/docker-compose/main.yaml")).unwrap()
    );
}

#[test]
fn workspace_counts_overlapping_product_and_module_links_once() {
    let f = Fixture::new().trace();
    let root = f.dir.path();
    let mut product = spec::read_yaml(&root.join("examples/docker-compose/main.yaml")).unwrap();
    let rev = product["model"]["notes"]["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    let base = format!("https://github.com/docker/compose/blob/{rev}/pkg/items.go");
    let put = |file: &str, data: &Value| {
        fs::write(root.join(file), serde_json::to_vec(data).unwrap()).unwrap()
    };
    for (name, lines) in [("a.yaml", "L1-L3"), ("b.yaml", "L4-L5")] {
        product["product"]["links"] =
            json!([{"code":format!("{base}#{lines}")},{"test":format!("{base}#L1-L10")}]);
        put(name, &product);
    }
    put(
        "shared.yaml",
        &json!({"format":spec::MODULE_FORMAT,
            "features":{"limit":{"goal":"Limit the count.","links":[{"code":format!("{base}#L3-L4")}],"uses":["choose"]}}
        }),
    );
    put(
        "workspace.yaml",
        &json!({
            "format":spec::WORKSPACE_FORMAT,"modules":{"shared":{"file":"shared.yaml"}},
            "products":{"a":{"file":"a.yaml","modules":["shared"]},"b":{"file":"b.yaml","modules":["shared"]}}
        }),
    );
    let output = f
        .cmd()
        .args(["coverage", "workspace.yaml", "--revision", &rev])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let r: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(r["implementation_lines"], 10);
    assert_eq!(r["product_linked_lines"], json!({"a":3,"b":3}));
    assert_eq!(r["linked_lines"], 4);
}

#[test]
fn seed_product_lock_skips_inference_and_all_generation_until_unlocked() {
    let f = Fixture::new().trace();
    edit(f.seed(), |doc| {
        doc["product"]["lock"] = json!(true);
        doc["product"]["note"] = json!("Keep the reviewed baseline.");
        doc["features"]["existing"]["lock"] = json!(false);
    });
    // The mock endpoint is intentionally invalid. A locked product never needs it.
    f.run(&[], 3);
    let report = f.report();
    assert_eq!(report["inference"]["requests"], 0);
    assert_eq!(report["added_flows"], 0);
    assert_eq!(report["target_met"], false);
    assert_eq!(
        &spec::read_yaml(&f.entry()).unwrap(),
        Spec::load(&f.seed()).unwrap().state()
    );
    f.run(&["--verify"], 3);

    edit(f.seed(), |doc| {
        doc["product"].as_object_mut().unwrap().shift_remove("lock");
        doc["product"]["note"] = json!("Now open for changes.");
    });
    f.run(&["--offline"], 0);
    assert_eq!(f.report()["added_flows"], 1);
    assert_eq!(
        spec::read_yaml(&f.entry()).unwrap()["product"]["note"],
        "Now open for changes."
    );
    f.run(&["--verify"], 0);
}

#[test]
fn published_feature_lock_keeps_descendants_and_allows_other_seed_updates() {
    let f = Fixture::new().trace();
    f.run(&["--offline"], 0);
    let edited = edit(f.entry(), |doc| {
        doc["product"]["note"] = json!("Human context only.");
        let feature = &mut doc["features"]["existing"];
        feature["lock"] = json!(true);
        feature["goal"] = json!("Choose a specific count.");
        feature["flows"]["choose"]["lock"] = json!(false);
        feature["flows"]["choose"]["checks"]["available"] = json!("Retain this precise wording.");
    });
    edit(f.seed(), |doc| {
        doc["product"]["purpose"] = json!("Choose one or more items.");
        doc["features"]["existing"]["flows"]["choose"]["story"] = json!("An upstream update.");
        doc["features"]["other"] = json!({"goal":"Read the selection.","uses":["choose"]});
    });
    f.run(&["--verify"], 1);
    f.run(&["--offline"], 0);
    let saved = spec::read_yaml(&f.entry()).unwrap();
    assert_eq!(
        saved["features"]["existing"],
        edited["features"]["existing"]
    );
    assert_eq!(saved["product"]["purpose"], "Choose one or more items.");
    assert_eq!(saved["product"]["note"], "Human context only.");
    assert_eq!(saved["features"]["other"]["uses"], json!(["choose"]));
    assert!(!f.report().to_string().contains("Human context only."));
    f.run(&["--verify"], 0);
    edit(f.entry(), |doc| {
        doc["features"]["existing"]["lock"] = json!(false)
    });
    f.run(&["--offline"], 0);
    let saved = spec::read_yaml(&f.entry()).unwrap();
    assert_eq!(
        saved["features"]["existing"]["flows"]["choose"]["story"],
        "An upstream update."
    );
    assert_eq!(saved["product"]["note"], "Human context only.");
    f.run(&["--verify"], 0);
}

fn two_queries() -> String {
    format!(
        "{GO}{}",
        GO.strip_prefix("package items\n")
            .unwrap()
            .replace("Allowed", "Second")
    )
}

#[test]
fn generated_flow_locks_keep_typed_calls_and_only_feature_locks_block_new_siblings() {
    let pair = two_queries();
    for whole_feature in [true, false] {
        let f = Fixture::with_sources(&[("items.go", &pair)]).trace();
        f.run(&["--offline", "--target", "30"], 0);
        assert_eq!(f.report()["added_flows"], 1);
        let before = edit(f.entry(), |doc| {
            let feature = doc["features"]
                .as_object_mut()
                .unwrap()
                .values_mut()
                .last()
                .unwrap();
            if whole_feature {
                feature["lock"] = json!(true);
            }
            let flow = feature["flows"]
                .as_object_mut()
                .unwrap()
                .values_mut()
                .next()
                .unwrap();
            flow["lock"] = json!(!whole_feature);
            flow["note"] = json!("Verified by hand.");
            flow["story"] = json!("Use the reviewed count policy.");
        });
        let (name, feature) = before["features"]
            .as_object()
            .unwrap()
            .iter()
            .next_back()
            .unwrap();
        let (id, flow) = feature["flows"].as_object().unwrap().iter().next().unwrap();
        let status = if whole_feature { 3 } else { 0 };
        if whole_feature {
            f.run(&["--target", "80"], status);
        } else {
            f.run(&["--offline", "--target", "80"], status);
        }
        let saved = spec::read_yaml(&f.entry()).unwrap();
        assert_eq!(&saved["features"][name]["flows"][id], flow);
        let report = f.report();
        assert_eq!(report["baseline_lines"], 9);
        assert_eq!(report["added_features"], 0);
        assert_eq!(report["added_flows"], usize::from(!whole_feature));
        if whole_feature {
            assert_eq!(&saved["features"][name], feature);
            assert_eq!(report["linked_lines"], 9);
        } else {
            assert_eq!(report["linked_lines"], 18);
        }
        f.run(&["--verify"], status);
        f.run(&["compress", "--source-only"], 0);
        let core =
            spec::read_yaml(&f.dir.path().join("build/compact/docker-compose/main.yaml")).unwrap();
        assert_eq!(
            core["features"][name]["flows"].as_object().unwrap().len(),
            1
        );
        assert_eq!(&core["features"][name]["flows"][id], flow);
        f.run(&["expand", "--to", "restored"], 0);
        assert_eq!(
            fs::read(f.entry()).unwrap(),
            fs::read(f.dir.path().join("restored/docker-compose/main.yaml")).unwrap()
        );
    }
}

#[test]
fn a_note_survives_regeneration_without_freezing_the_flow_or_changing_the_search() {
    let pair = two_queries();
    let f = Fixture::with_sources(&[("items.go", &pair), ("other.go", &pair)]).trace();
    f.run(&["--offline", "--target", "80"], 0);
    let original = spec::read_yaml(&f.entry()).unwrap();
    let name = original["features"]
        .as_object()
        .unwrap()
        .keys()
        .next_back()
        .unwrap();
    let id = original["features"][name]["flows"]
        .as_object()
        .unwrap()
        .keys()
        .next_back()
        .unwrap();
    let reviewed = edit(f.entry(), |doc| {
        let flow = &mut doc["features"][name]["flows"][id];
        flow["note"] = json!("Check with the maintainer.\nRetain this text.");
        flow["story"] = json!("Unlocked draft.");
    });
    f.run(&["--offline", "--target", "80"], 0);
    let saved = spec::read_yaml(&f.entry()).unwrap();
    assert_eq!(
        saved["features"][name]["flows"][id]["story"],
        original["features"][name]["flows"][id]["story"]
    );
    assert_eq!(
        saved["features"][name]["flows"][id]["note"],
        reviewed["features"][name]["flows"][id]["note"]
    );
    assert_eq!(f.report()["added_flows"], 4);
    f.run(&["--verify"], 0);
    f.run(&["compress"], 0);
    f.run(&["expand", "--to", "restored"], 0);
    let yaml = fs::read(f.entry()).unwrap();
    assert_eq!(
        yaml,
        fs::read(f.dir.path().join("restored/docker-compose/main.yaml")).unwrap()
    );
    // Reducing the target would drop the annotated flow. Leave the prior file intact.
    f.run(&["--offline", "--target", "20"], 1);
    assert_eq!(yaml, fs::read(f.entry()).unwrap());
    // Removing the note and explicitly unlocking lets the owner disappear.
    edit(f.entry(), |doc| {
        let flow = &mut doc["features"][name]["flows"][id];
        flow.as_object_mut().unwrap().shift_remove("note");
        flow["lock"] = json!(false);
    });
    f.run(&["--offline", "--target", "20"], 0);
    assert_eq!(f.report()["added_flows"], 1);
    f.run(&["--verify"], 0);
}

#[test]
fn feature_with_only_a_goal_and_links_survives_replay_and_compression() {
    let f = Fixture::new().trace();
    let draft = json!({"goal":"Review the count.","links":["https://design.example/items"]});
    edit(f.seed(), |doc| {
        doc["features"]["source.draft"] = draft.clone();
    });
    f.run(&["--offline"], 0);
    assert_eq!(
        Spec::load(&f.entry()).unwrap().state()["features"]["source.draft"],
        draft
    );
    f.run(&["--verify"], 0);
    f.run(&["compress"], 0);
    f.run(&["expand", "--to", "restored"], 0);
    let restored = f.dir.path().join("restored/docker-compose/main.yaml");
    assert_eq!(fs::read(f.entry()).unwrap(), fs::read(restored).unwrap());
}

#[test]
fn locked_screen_and_action_template_survive_seed_changes_and_conflicts_abort_without_writing() {
    let f = Fixture::new().trace();
    edit(f.seed(), |doc| {
        doc["platforms"]["web"]["document"] = json!({
            "platform":"web","flows":{},"screens":{
                "list":{"title":"Items","regions":[],"checks":[],"controls":[
                    {"id":"add","role":"button","region":"viewport","label":"Add"}
                ]},
                "help":{"title":"Help","regions":[],"checks":[],"controls":[]}
            }
        });
        doc["model"]["action_templates"]["read"] = json!({"kind":"query","allow":["user"]});
    });
    f.run(&["--offline"], 0);
    let before = edit(f.entry(), |doc| {
        doc["model"]["action_templates"]["read"]["lock"] = json!(true);
        doc["platforms"]["web"]["document"]["screens"]["list"]["lock"] = json!(true);
    });
    edit(f.seed(), |doc| {
        doc["model"]
            .as_object_mut()
            .unwrap()
            .shift_remove("action_templates");
        let screens = &mut doc["platforms"]["web"]["document"]["screens"];
        screens["list"]["controls"][0]["label"] = json!("Pick");
        screens["help"]["title"] = json!("Support");
    });
    f.run(&["--offline"], 0);
    f.run(&["--verify"], 0);
    let saved = spec::read_yaml(&f.entry()).unwrap();
    let screens = &saved["platforms"]["web"]["document"]["screens"];
    assert_eq!(
        screens["list"],
        before["platforms"]["web"]["document"]["screens"]["list"]
    );
    assert_eq!(screens["help"]["title"], "Support");
    assert_eq!(
        saved["model"]["action_templates"],
        before["model"]["action_templates"]
    );
    edit(f.entry(), |doc| doc["version"] = json!("release-2"));
    f.run(&["--offline"], 0);
    f.run(&["--verify"], 0);
    let saved = spec::read_yaml(&f.entry()).unwrap();
    assert_eq!(saved["version"], "release-2");
    assert_eq!(
        saved["model"]["action_templates"],
        before["model"]["action_templates"]
    );
    edit(f.seed(), |doc| {
        doc["platforms"]["web"]["document"]["screens"]["list"]["lock"] = json!(true);
    });
    f.run(&["--offline"], 1);
    assert_eq!(spec::read_yaml(&f.entry()).unwrap(), saved);
}

#[test]
fn workspace_seeds_resolve_modules_preserve_review_and_replay_for_another_profile() {
    let fixture = Fixture::new();
    let root = fixture.dir.path();
    let checkout = root.join("data/checkouts");
    fs::rename(checkout.join("docker-compose"), checkout.join("kubernetes")).unwrap();
    fs::write(
        root.join("examples/workspace.yaml"),
        "format: idle-spec/0.1.1/workspace\nmodules:\n  shared: {file: shared.yaml}\nproducts:\n  kubernetes: {file: docker-compose/main.yaml, modules: [shared]}\n",
    ).unwrap();
    fs::write(
        root.join("examples/shared.yaml"),
        "format: idle-spec/0.1.1/module\nmodel:\n  action_templates:\n    shared: {kind: query, note: Human only, lock: true}\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_spec-reconciler"))
            .current_dir(root)
            .args(["--seeds", "examples/workspace.yaml"])
            .args(args)
            .output()
            .unwrap()
    };
    assert_exit(run(&["--offline"]), 3);
    let out = root.join("build/reconciled/kubernetes");
    let report: Value =
        serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["publication"], "synthesis-v2");
    assert_eq!(report["strategy"], "decisions-v3");
    let product = Spec::load(&out.join("main.yaml")).unwrap();
    let shared = &product.state()["model"]["action_templates"]["shared"];
    assert_eq!(shared["note"], "Human only");
    assert_eq!(shared["lock"], true);
    assert_exit(run(&["--verify"]), 3);
    assert_exit(run(&["--offline", "--project", "docker-compose"]), 1);
    fs::rename(
        root.join("examples/docker-compose"),
        root.join("examples/kubernetes"),
    )
    .unwrap();
    let entry = root.join("examples/workspace.yaml");
    fs::write(
        &entry,
        fs::read_to_string(&entry)
            .unwrap()
            .replace("docker-compose", "kubernetes"),
    )
    .unwrap();
    let err = run(&["--offline", "--out", "examples"]);
    assert!(String::from_utf8_lossy(&err.stderr).contains("overwrite the seed"));
}
