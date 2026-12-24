use super::*;
use crate::{
    driver::{Driver, Live},
    explore::{Decision, Run as Journey, Settings, Surface, Visit},
    model::{Answer, Model, Reply, digest, local_base},
    task::{Node, Platform, Task},
};
use serde_json::json;
use std::collections::VecDeque;

#[derive(Default)]
struct Script {
    replies: VecDeque<Value>,
    calls: Vec<Value>,
}

impl Model for Script {
    fn complete(&mut self, request: &Value) -> Result<Answer> {
        self.calls.push(request.clone());
        Ok(Answer {
            request_sha256: digest(&serde_json::to_vec(request)?),
            reply: serde_json::from_value(self.replies.pop_front().context("Unexpected request")?)?,
            prompt_tokens: 1,
            completion_tokens: 2,
            reasoning_tokens: 0,
        })
    }
}

fn task() -> Task {
    serde_json::from_value(json!({
        "product":"Taskboard","feature":"tasks","flow":"assigned","role":"member",
        "goal":"See the assignments.","expect":{"role":"tab","label":"Assigned","state":"selected"},
        "allow":{"tab":["Assigned","Private"],"button":["More"]},
        "observe":{"heading":["*"],"button":["Delete"]}
    }))
    .unwrap()
}

fn settings() -> Settings {
    Settings {
        policy: explore::Policy::CURRENT,
        platform: Platform::Web,
        model: "test".into(),
        effort: Effort::Disabled,
        max_steps: 8,
        max_requests: 8,
    }
}

fn visit(nodes: Value, via: Option<usize>) -> Visit {
    Visit {
        nodes: serde_json::from_value(nodes).unwrap(),
        via: via.map(|target| Decision::Click { target }),
    }
}

fn start() -> Visit {
    visit(
        json!([
            {"role":"tab","label":"Private","states":["selected"]},
            {"role":"tab","label":"Assigned"},
            {"role":"button","label":"Delete"}
        ]),
        None,
    )
}

fn assigned() -> Visit {
    visit(
        json!([
            {"role":"tab","label":"Private"},
            {"role":"tab","label":"Assigned","states":["selected"]},
            {"role":"button","label":"More"}
        ]),
        Some(2),
    )
}

fn journey() -> Result<Journey> {
    let mut model = Script::default();
    model
        .replies
        .push_back(json!({"action":"click","target":2}));
    explore::run(
        task(),
        settings(),
        &mut model,
        &mut VecDeque::from([start(), assigned()]),
    )
}

#[test]
fn example_tasks_load_with_the_cli_parser_and_validate_for_their_platform() -> Result<()> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for (platform, names) in [
        (Platform::Web, &["goal", "explore", "search", "planner"][..]),
        (
            Platform::Ios,
            &["planner-ios", "planner-ios-explore", "plan-options-ios"][..],
        ),
    ] {
        for name in names {
            read_task(&examples.join(format!("{name}.yaml")))?
                .check(platform, None)
                .with_context(|| format!("Invalid example {name}"))?;
        }
    }
    Ok(())
}

#[test]
fn observed_checks_require_a_new_postcondition_and_a_real_interaction() -> Result<()> {
    let result = journey()?;
    assert_eq!(result.stop, "matched");
    assert_eq!(result.selected, [1]);
    let mut model = Script::default();
    let mut initial = assigned();
    initial.via = None;
    let mut views = VecDeque::from([initial.clone()]);
    let same = explore::run(task(), settings(), &mut model, &mut views)?;
    assert_eq!(same.stop, "already-visible");
    assert!(same.answers.is_empty() && same.selected.is_empty());
    model
        .replies
        .push_back(json!({"action":"click","target":2}));
    let refresh = explore::run(
        task(),
        settings(),
        &mut model,
        &mut VecDeque::from([start(), initial]),
    )?;
    assert_eq!(refresh.stop, "unattributed");
    assert!(refresh.story.is_none());
    model.replies.push_back(json!({"action":"stop"}));
    let stop = explore::run(
        task(),
        settings(),
        &mut model,
        &mut VecDeque::from([start()]),
    )?;
    assert!(stop.selected.is_empty());
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("partial");
    assert_eq!(package::publish(&out, None, None, &stop, false)?, 3);
    assert!(!out.join("main.yaml").exists());
    Ok(())
}

#[test]
fn delayed_results_keep_the_trigger_and_use_no_extra_model_request() -> Result<()> {
    let mut pending = start();
    pending.via = Some(Decision::Click { target: 2 });
    let mut result = assigned();
    result.via = Some(Decision::Wait);
    let mut cfg = settings();
    cfg.max_steps = 2;
    cfg.max_requests = 1;
    let mut model = Script::default();
    model
        .replies
        .push_back(json!({"action":"click","target":2}));
    let mut views = VecDeque::from([start(), pending.clone(), result.clone()]);
    let run = explore::run(task(), cfg.clone(), &mut model, &mut views)?;
    assert_eq!(run.stop, "matched");
    assert_eq!(run.answers.len(), 1);
    assert_eq!(run.visits.len(), 3);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("delayed");
    package::publish(&path, None, None, &run, false)?;
    let doc = seed(Some(&path))?.unwrap();
    let flow = &doc["features"]["tasks"]["flows"]["assigned"];
    assert_eq!(flow["steps"][0]["act-1"], "Choose the “Assigned” tab.");
    let when = flow["checks"]["seen.web.assigned.1"]["when"]
        .as_str()
        .unwrap();
    assert!(when.contains("Assigned") && when.contains("wait"));
    package::publish(&path, None, None, &explore::verify(run, None)?, true)?;

    // Do not overrun the step budget or add an unrecorded wait on old archives.
    for (policy, steps, stop) in [
        (cfg.policy, 1, "step-limit"),
        (explore::Policy::V2, 2, "request-limit"),
    ] {
        let settings = Settings {
            policy,
            max_steps: steps,
            ..cfg.clone()
        };
        model
            .replies
            .push_back(json!({"action":"click","target":2}));
        let mut views = VecDeque::from([start(), pending.clone(), result.clone()]);
        let limited = explore::run(task(), settings, &mut model, &mut views)?;
        assert_eq!(limited.stop, stop);
        assert!(limited.story.is_none());
        assert_eq!(views.len(), 1);
        explore::verify(limited, None)?;
    }
    Ok(())
}

#[test]
fn invalid_action_cannot_cross_the_driver_boundary_and_uses_a_request() -> Result<()> {
    let mut model = Script::default();
    for target in [3, 999] {
        model
            .replies
            .push_back(json!({"action":"click","target":target}));
    }
    let result = explore::run(
        task(),
        settings(),
        &mut model,
        &mut VecDeque::from([start()]),
    )?;
    assert_eq!(result.stop, "invalid-choice");
    assert_eq!(result.visits.len(), 1);
    assert_eq!(result.answers.len(), 2);
    assert!(
        serde_json::from_value::<Reply>(json!({"action":"click","target":2,"url":"test"})).is_err()
    );
    let mut limits = settings();
    limits.max_requests = 1;
    model.replies.push_back(json!({"action":"fill","target":2}));
    let capped = explore::run(task(), limits, &mut model, &mut VecDeque::from([start()]))?;
    assert_eq!(capped.stop, "request-limit");
    let ambiguous = visit(
        json!([
            {"role":"tab","label":"Assigned"},{"role":"tab","label":"Assigned"},
            {"role":"button","label":"More","states":["disabled"]}
        ]),
        None,
    );
    let run = explore::run(
        task(),
        settings(),
        &mut model,
        &mut VecDeque::from([ambiguous]),
    )?;
    assert!(run.answers.is_empty());
    Ok(())
}

#[test]
fn exploration_follows_new_controls_and_reviews_only_numbered_changes() -> Result<()> {
    let mut free = task();
    free.goal = None;
    free.expect = None;
    let mut limits = settings();
    limits.max_requests = 3;
    let mut model = Script::default();
    for number in [3, 999] {
        model.replies.extend([
            json!({"action":"click","target":2}),
            json!({"action":"click","target":3}),
            json!({"story":"Review my assignments.","facts":[number],"reached":true}),
        ]);
        let mut views = VecDeque::from([
            start(),
            assigned(),
            visit(json!([{"role":"heading","label":"Details"}]), Some(3)),
        ]);
        let result = explore::run(free.clone(), limits.clone(), &mut model, &mut views)?;
        assert_eq!(result.answers.len(), 3);
        assert_eq!(result.story.is_some(), number == 3);
        assert_eq!(result.facts[2].expect, "The “Details” heading is visible.");
        explore::verify(result, None)?;
    }
    Ok(())
}

#[test]
fn replay_rechecks_actions_and_published_bytes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("new");
    let run = journey()?;
    package::publish(&path, None, None, &run, false)?;
    let doc = seed(Some(&path))?.unwrap();
    let trace = &doc["platforms"]["web"]["document"]["flows"]["explorer.assigned"];
    assert_eq!(
        trace["implements"]["assigned"],
        json!({"act-1":1,"inspect":2})
    );
    assert_eq!(trace["visits"][1]["via"]["control"], "item-2");
    let check = &doc["features"]["tasks"]["flows"]["assigned"]["checks"]["seen.web.assigned.1"];
    assert_eq!(check["basis"], "observed");
    assert_eq!(check["expect"], "The “Assigned” tab is selected.");
    let copy = explore::verify(run.clone(), None)?;
    package::publish(&path, None, None, &copy, true)?;
    let repeat = dir.path().join("repeat");
    package::publish(&repeat, Some(&doc), Some(&path), &run, false)?;
    assert_eq!(
        fs::read(path.join("main.yaml"))?,
        fs::read(repeat.join("main.yaml"))?
    );
    let mut modified = run.clone();
    modified.visits[1].via = Some(Decision::Click { target: 1 });
    assert!(explore::verify(modified, None).is_err());
    let mut modified = run.clone();
    modified.visits[1].nodes[1].states.clear();
    assert!(explore::verify(modified, None).is_err());
    fs::write(path.join("main.yaml"), "changed")?;
    assert!(package::publish(&path, None, None, &run, true).is_err());
    Ok(())
}

#[test]
fn a_new_flow_can_reuse_a_screen_with_an_author_note_or_lock() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    let mut run = journey()?;
    package::publish(&first, None, None, &run, false)?;
    let mut doc = seed(Some(&first))?.unwrap();
    let screens = &mut doc["platforms"]["web"]["document"]["screens"];
    for screen in screens.as_object_mut().unwrap().values_mut() {
        screen["note"] = json!("Keep the reviewed layout.");
        screen["lock"] = json!(true);
    }
    run.task.flow = "also-assigned".into();
    run.task.check(Platform::Web, Some(&doc))?;
    package::publish(&second, Some(&doc), Some(&first), &run, false)?;
    assert_eq!(
        seed(Some(&second))?.unwrap()["platforms"]["web"]["document"]["screens"],
        doc["platforms"]["web"]["document"]["screens"]
    );
    let first_screen = doc["platforms"]["web"]["document"]["screens"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    first_screen["title"] = json!("A different screen");
    let conflict = dir.path().join("conflict");
    assert!(package::publish(&conflict, Some(&doc), Some(&first), &run, false).is_err());
    assert!(!conflict.exists());
    Ok(())
}

#[test]
fn reconcile_preserves_authored_notes_actions_and_step_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut original = json!({
        "format":spec::PRODUCT_FORMAT,"version":"authored",
        "product":{"name":"Taskboard","roles":{"member":"Member"},"purpose":"Manage work."},
        "features":{"tasks":{"goal":"Track tasks.","flows":{
            "assigned":{"as":"member","story":"Review assignments.","note":"private human note",
                "steps":[{"list":"List assignments."}],"checks":{"mine":"Only my assignments appear."},
                "actions":{"listTasks":{"kind":"query","result":"Tasks"}}},
            "other":{"as":"member","story":"Browse.","lock":true,"checks":{"other":"Keep this."}}
        }}},
        "model":{"types":{"Tasks":{"type":"array"}}}
    });
    let mut run = journey()?;
    run.task
        .anchors
        .insert("list".into(), run.task.expect.clone().unwrap());
    run.task.check(Platform::Web, Some(&original))?;
    let path = dir.path().join("merge");
    package::publish(&path, Some(&original), Some(dir.path()), &run, false)?;
    let checked = Spec::load(&path.join("main.yaml"))?;
    assert_eq!(checked.state()["features"], original["features"]);
    assert_eq!(checked.actions()["listTasks"]["checks"], json!(["mine"]));
    assert_eq!(
        checked.state()["platforms"]["web"]["document"]["flows"]["explorer.assigned"]["implements"]
            ["assigned"]["list"],
        2
    );
    assert!(!fs::read_to_string(path.join("run.json"))?.contains("private human note"));
    for target in [
        "/product",
        "/features/tasks",
        "/features/tasks/flows/assigned",
    ] {
        original.pointer_mut(target).unwrap()["lock"] = json!(true);
        assert!(run.task.check(Platform::Web, Some(&original)).is_err());
        original.pointer_mut(target).unwrap()["lock"] = json!(false);
    }
    Ok(())
}

struct Changing(Vec<Node>);
impl Driver for Changing {
    fn observe(&mut self) -> Result<Vec<Node>> {
        Ok(self.0.clone())
    }
    fn perform(&mut self, _: &Node, _: Option<&str>) -> Result<()> {
        panic!("stale action")
    }
}

#[test]
fn refreshed_view_is_filtered_and_cannot_be_clicked() -> Result<()> {
    let mut driver = Changing(visit(json!([
        {"role":"heading","label":"Updated"}, {"role":"heading","label":"user@example.com"},
        {"role":"heading","label":"Echo of fixture-value"}, {"role":"link","label":"Out of scope"}
    ]),None).nodes);
    let mut live = Live::new(
        &mut driver,
        [("Search".into(), "fixture-value".into())].into(),
    );
    let visit = live.advance(&task(), &start().nodes, Decision::Click { target: 2 })?;
    assert_eq!(visit.nodes.len(), 1);
    assert_eq!(visit.via, None);
    Ok(())
}

#[test]
fn private_endpoints_and_both_reasoning_modes() -> Result<()> {
    for url in [
        "https://public.example/v1",
        "http://x@localhost/v1",
        "file:///tmp",
        "http://127.0.0.1/?key=x",
    ] {
        assert!(local_base(url).is_err());
    }
    for url in [
        "http://localhost/v1",
        "http://192.168.1.2:8000/v1",
        "https://[::1]/v1",
    ] {
        local_base(url)?;
    }
    let mut cfg = settings();
    let plain = model::request(&cfg, "system", json!({}));
    assert_eq!(plain["thinking"]["type"], "disabled");
    cfg.effort = Effort::Xhigh;
    let high = model::request(&cfg, "system", json!({}));
    assert_eq!(high["reasoning_effort"], "xhigh");
    assert!(high.get("thinking").is_none());
    Ok(())
}

#[test]
fn ios_can_extend_a_web_flow_and_report_drift_without_overwriting_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let web = dir.path().join("web");
    let both = dir.path().join("both");
    let drift = dir.path().join("drift");
    package::publish(&web, None, None, &journey()?, false)?;
    let seed_web = seed(Some(&web))?.unwrap();

    let native = |title: &str| -> Result<Journey> {
        let mut cfg = settings();
        cfg.platform = Platform::Ios;
        let mut model = Script::default();
        model
            .replies
            .push_back(json!({"action":"click","target":2}));
        let mut task = task();
        task.anchors
            .insert("inspect".into(), task.expect.clone().unwrap());
        task.check(Platform::Ios, Some(&seed_web))?;
        let mut end = assigned();
        end.nodes.push(Node {
            role: "heading".into(),
            label: title.into(),
            states: vec![],
        });
        explore::run(task, cfg, &mut model, &mut VecDeque::from([start(), end]))
    };
    let run = native("Assignments")?;
    assert_eq!(
        package::publish(&both, Some(&seed_web), Some(&web), &run, false)?,
        0
    );
    let product = seed(Some(&both))?.unwrap();
    assert_eq!(product["platforms"]["web"], seed_web["platforms"]["web"]);
    let flow = &product["features"]["tasks"]["flows"]["assigned"];
    assert_eq!(
        flow["steps"],
        seed_web["features"]["tasks"]["flows"]["assigned"]["steps"]
    );
    assert_eq!(flow["checks"]["seen.ios.assigned.1"]["basis"], "observed");
    let ios = &product["platforms"]["ios"]["document"]["flows"]["explorer.assigned"];
    assert_eq!(ios["implements"]["assigned"]["inspect"], 2);
    assert_eq!(fs::read_dir(both.join("observations"))?.count(), 2);
    let changed = native("My assignments")?;
    let replay = explore::verify(changed, Some(&product))?;
    assert_eq!(
        package::publish(&drift, Some(&product), Some(&both), &replay, false)?,
        3
    );
    assert_eq!(
        fs::read(both.join("main.yaml"))?,
        fs::read(drift.join("main.yaml"))?
    );
    assert_eq!(fs::read_dir(drift.join("observations"))?.count(), 3);
    let report: Value = serde_json::from_slice(&fs::read(drift.join("report.json"))?)?;
    assert_eq!(report["status"], "drift");
    Ok(())
}

#[test]
fn field_values_stay_out_of_requests_and_the_saved_run() -> Result<()> {
    let mut task: Task = serde_yaml_ng::from_str(include_str!("../examples/search.yaml"))?;
    let secret = "synthetic-keyword";
    task.inputs
        .insert("Search assignments".into(), secret.into());
    task.check(Platform::Web, None)?;
    let inputs = task.take_inputs();
    assert_eq!(inputs["Search assignments"], secret);

    let mut model = Script::default();
    model.replies.push_back(json!({"action":"fill","target":1}));
    let start = visit(
        json!([{"role":"searchbox","label":"Search assignments"}]),
        None,
    );
    let mut end = visit(
        json!([{"role":"status","label":"One matching assignment"}]),
        None,
    );
    end.via = Some(Decision::Fill { target: 1 });
    let run = explore::run(
        task,
        settings(),
        &mut model,
        &mut VecDeque::from([start, end]),
    )?;
    assert_eq!(run.stop, "matched");
    assert!(!json!(model.calls).to_string().contains(secret));
    assert!(!json!(run).to_string().contains(secret));
    explore::verify(run, None)?;
    Ok(())
}

#[test]
fn required_start_survives_a_refresh_before_the_first_tap() -> Result<()> {
    let mut task = task();
    task.require_start = Some(serde_json::from_value(
        json!({"role":"heading","label":"Example plan"}),
    )?);
    task.check(Platform::Ios, None)?;
    let mut cfg = settings();
    cfg.platform = Platform::Ios;
    let mut model = Script::default();
    assert!(
        explore::run(
            task.clone(),
            cfg.clone(),
            &mut model,
            &mut VecDeque::from([start()])
        )
        .is_err()
    );
    assert!(model.calls.is_empty());

    let mut original = start();
    original.nodes.push(serde_json::from_value(
        json!({"role":"heading","label":"Example plan"}),
    )?);
    model
        .replies
        .push_back(json!({"action":"click","target":2}));
    let result = explore::run(
        task,
        cfg,
        &mut model,
        &mut VecDeque::from([original, start()]),
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("required starting view")
    );
    assert_eq!(model.calls.len(), 1);
    Ok(())
}

#[test]
fn review_exposes_selected_options_even_after_many_text_children() -> Result<()> {
    use explore::Policy;
    let menu: Task = serde_json::from_value(json!({
        "product":"Board","role":"member","feature":"display","flow":"group",
        "allow":{"button":["Group By"]},"observe":{"option":["*"],"text":["*"]}
    }))?;
    let button = visit(json!([{"role":"button","label":"Group By"}]), None);
    let mut choices = vec![];
    for label in [
        "Priority",
        "Labels",
        "Due date",
        "Progress",
        "Assigned to",
        "Bucket",
    ] {
        let states = if label == "Bucket" {
            vec!["selected"]
        } else {
            vec![]
        };
        choices.push(json!({"role":"option","label":label,"states":states}));
        choices.push(json!({"role":"text","label":label}));
    }
    let options = visit(json!(choices), Some(1));
    for policy in [Policy::V1, Policy::V2, Policy::CURRENT] {
        let mut cfg = settings();
        cfg.policy = policy;
        let mut model = Script::default();
        model.replies.extend([
            json!({"action":"click","target":1}),
            json!({"story":"Check task grouping.","facts":[11],"reached":true}),
        ]);
        let session = explore::run(
            menu.clone(),
            cfg,
            &mut model,
            &mut VecDeque::from([button.clone(), options.clone()]),
        )?;
        let review = model.calls[1]["messages"][1]["content"].as_str().unwrap();
        if policy != Policy::V1 {
            assert_eq!(session.selected, [11]);
            assert!(review.contains("“Bucket” option is selected"));
            assert!(!review.contains("“Priority” text"));
        } else {
            assert!(session.selected.is_empty());
            assert!(json!(session.settings).get("policy").is_none());
        }
        let saved = serde_json::from_value(json!(session))?;
        explore::verify(saved, None)?;
    }
    Ok(())
}

#[test]
fn a_refresh_before_the_first_click_does_not_supply_a_check() -> Result<()> {
    let mut free = task();
    free.goal = None;
    free.expect = None;
    let mut waited = start();
    waited.via = Some(Decision::Wait);
    waited.nodes.push(serde_json::from_value(
        json!({"role":"heading","label":"Refreshed"}),
    )?);
    let mut after = waited.clone();
    after.via = Some(Decision::Click { target: 2 });
    let mut model = Script::default();
    model.replies.extend([
        json!({"action":"wait"}),
        json!({"action":"click","target":2}),
    ]);
    let session = explore::run(
        free,
        settings(),
        &mut model,
        &mut VecDeque::from([start(), waited, after]),
    )?;
    assert!(session.facts.is_empty() && session.story.is_none());
    explore::verify(session, None)?;
    Ok(())
}

#[test]
fn live_driver_rechecks_control_and_operation_before_acting() {
    let current = start();
    let mut raw = Changing(current.nodes.clone());
    let mut live = Live::new(&mut raw, Default::default());
    for action in [
        Decision::Click { target: 0 },
        Decision::Click { target: 99 },
        Decision::Click { target: 1 },
        Decision::Click { target: 3 },
        Decision::Fill { target: 2 },
    ] {
        assert!(live.advance(&task(), &current.nodes, action).is_err());
    }
}

#[test]
#[ignore = "requires Node.js, Playwright and Chromium"]
fn chromium_fixture_scopes_controls_and_fills_local_input() -> Result<()> {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };
    let server = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/", server.local_addr()?);
    let handle = thread::spawn(move || -> Result<()> {
        let (mut stream, _) = server.accept()?;
        for line in BufReader::new(&stream).lines() {
            if line?.is_empty() {
                break;
            }
        }
        // The assigned tab starts below the viewport. Capturing it must
        // refresh the first picture without inserting a synthetic visit.
        let page = include_str!("../examples/board/index.html")
            .replace("</h1>", "</h1><div style='height:1500px'></div><style>input{position:fixed;top:20px;left:30px;width:180px;height:28px}</style>");
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
            page.len()
        )?;
        Ok(())
    });
    let mut task: Task = serde_yaml_ng::from_str(include_str!("../examples/search.yaml"))?;
    let inputs = task.take_inputs();
    let mut browser = driver::Web::open(&url, false, false, &task, true)?;
    handle.join().unwrap()?;
    let first = browser.observe()?;
    assert!(first.iter().all(|node| task.visible(node)));
    assert!(!json!(first).to_string().contains("Delete everything"));
    let assert_mask = |browser: &mut driver::Web| -> Result<()> {
        let image = browser.screenshot()?.unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(image.png)).read_info()?;
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf)?;
        // Both the password and the filled search box occupy this rectangle.
        let start = info.line_size * 30;
        for x in 35..205 {
            let i = start + x * info.color_type.samples();
            assert_eq!(buf[i..i + 3], [0xe2, 0xe5, 0xe9]);
        }
        Ok(())
    };
    assert_mask(&mut browser)?;
    let mut live = Live::new(&mut browser, inputs);
    live.record();
    let target = |view: &[Node], role: &str| view.iter().position(|n| n.role == role).unwrap() + 1;
    let view = live.start(&task)?;
    let next = live.advance(
        &task,
        &view,
        Decision::Click {
            target: target(&view, "tab"),
        },
    )?;
    let result = live.advance(
        &task,
        &next.nodes,
        Decision::Fill {
            target: target(&next.nodes, "searchbox"),
        },
    )?;
    assert!(
        result
            .nodes
            .iter()
            .any(|n| task.expect.as_ref().unwrap().matches(n))
    );
    assert!(!json!(result).to_string().contains("example"));
    let frames = live.frames(&[
        Visit {
            nodes: view,
            via: None,
        },
        next,
        result,
    ])?;
    assert_eq!(frames.len(), 3);
    assert!(frames.iter().all(visual::Frame::saved));
    let data = json!(frames);
    assert!(data[0]["target"].is_array());
    assert!(data[1]["target"].is_array());
    assert!(data[2].get("target").is_none());
    assert!(!data.to_string().contains("example"));
    assert_mask(&mut browser)?;
    browser.finish()
}

fn sample_picture(shade: u8) -> Result<visual::Picture> {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&[shade])?;
        writer.finish()?;
    }
    Ok(visual::Picture {
        png,
        points: vec![Some([100, 200]), None, Some([3456, 7890]), None],
    })
}

fn pictured() -> Result<Journey> {
    let mut run = journey()?;
    let mut recorder = visual::Recorder::default();
    // The driver sees one extra control which is filtered from the task.
    for color in [0, 1] {
        recorder.push(Some(sample_picture(color)?), &[0, 2, 3])?;
    }
    run.screenshots = recorder.finish(&run.visits)?;
    Ok(run)
}

fn review_data(path: &Path) -> Result<Value> {
    let html = fs::read_to_string(path.join("review.html"))?;
    let json = html
        .split_once(r#"id="record">"#)
        .context("Missing recording")?
        .1
        .split_once("</script>")
        .context("Incomplete recording")?
        .0;
    Ok(serde_json::from_str(json)?)
}

fn shared_gallery(base: &Path) -> Result<PathBuf> {
    let web = base.join("web");
    let both = base.join("both");
    let first = pictured()?;
    package::publish(&web, None, None, &first, false)?;
    let spec = seed(Some(&web))?.unwrap();
    let mut cfg = settings();
    cfg.platform = Platform::Ios;
    let mut model = Script::default();
    model
        .replies
        .push_back(json!({"action":"click","target":2}));
    let mut ios = explore::run(
        task(),
        cfg,
        &mut model,
        &mut VecDeque::from([start(), assigned()]),
    )?;
    ios.screenshots = first.screenshots;
    package::publish(&both, Some(&spec), Some(&web), &ios, false)?;
    Ok(both)
}

#[test]
fn checks_stay_on_the_linked_visit_even_without_manual_step_anchors() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let data = review_data(&shared_gallery(temp.path())?)?;
    let flows = data["flows"].as_array().unwrap();
    assert_eq!(flows.len(), 2);
    for flow in flows {
        let initial = &flow["steps"][0]["related"];
        assert!(
            initial
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["checks"] == json!([]))
        );
        let result = &flow["steps"][1]["related"][0];
        assert_eq!(result["id"], "assigned");
        assert_eq!(result["checks"], json!(["The “Assigned” tab is selected."]));
    }
    Ok(())
}

#[test]
fn pictures_use_source_control_positions_and_replay_without_the_driver() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("visual");
    let run = pictured()?;
    let plain = journey()?;
    assert_eq!(json!(run.answers), json!(plain.answers));
    assert_eq!(json!(run.visits), json!(plain.visits));
    assert!(json!(plain).get("screenshots").is_none());
    let frames = json!(run.screenshots);
    assert_eq!(frames[0]["target"], json!([3456, 7890]));
    assert!(frames[1].get("target").is_none());
    assert!(frames[0].get("bytes").is_none());

    package::publish(&path, None, None, &run, false)?;
    let saved = serde_json::from_slice(&fs::read(path.join("run.json"))?)?;
    let replay = explore::verify(saved, None)?;
    let verify = || package::publish(&path, None, None, &replay, true);
    verify()?;
    let report: Value = serde_json::from_slice(&fs::read(path.join("report.json"))?)?;
    assert_eq!(report["screenshots"], 2);
    let id = format!("obs-{}", digest(&package::json_bytes(&plain.visits)?));
    assert_eq!(report["source_id"], id);
    let html = fs::read_to_string(path.join("review.html"))?;
    assert!(html.contains("The “Assigned” tab is selected."));
    assert!(!html.contains("__EXPLORER_DATA__"));
    let png = path
        .join("screenshots")
        .join(format!("{}.png", frames[0]["sha256"].as_str().unwrap()));
    let data = fs::read(&png)?;
    fs::write(&png, sample_picture(9)?.png)?;
    assert!(verify().is_err());
    let bad = dir.path().join("bad");
    assert!(visual::combine(std::slice::from_ref(&path), None, &bad).is_err());
    assert!(!bad.exists());
    fs::remove_file(&png)?;
    assert!(verify().is_err());
    fs::write(&png, data)?;
    fs::write(path.join("visuals.json"), b"{}")?;
    assert!(verify().is_err());
    Ok(())
}

#[test]
fn repeated_recordings_and_seeded_reviews_keep_prior_captures() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let plain = dir.path().join("plain");
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    let inherited = dir.path().join("inherited");
    let review = inherited.join("visuals");
    let run = journey()?;
    package::publish(&plain, None, None, &run, false)?;
    assert!(!plain.join("visuals.json").exists());
    let doc = seed(Some(&plain))?.unwrap();
    package::publish(&first, Some(&doc), Some(&plain), &pictured()?, false)?;
    let a = seed(Some(&first))?.unwrap();
    assert_eq!(a["features"], doc["features"]);
    let trace = &a["platforms"]["web"]["document"]["flows"]["explorer.assigned"];
    assert_eq!(trace["links"][2]["url"], "review.html#web.assigned");
    let next = pictured()?;
    package::publish(&second, Some(&a), Some(&first), &next, false)?;
    let b = seed(Some(&second))?.unwrap();
    assert_eq!(a, b);
    package::publish(&inherited, Some(&b), Some(&second), &run, false)?;
    package::publish(&inherited, Some(&b), Some(&second), &run, true)?;
    let mut manifest: Value = serde_json::from_slice(&fs::read(second.join("visuals.json"))?)?;
    assert_eq!(manifest["journeys"].as_array().unwrap().len(), 2);
    visual::combine(
        &[first.clone(), inherited.clone()],
        Some(&inherited),
        &review,
    )?;
    let merged: Value = serde_json::from_slice(&fs::read(review.join("visuals.json"))?)?;
    assert_eq!(manifest, merged);
    assert_eq!(fs::read_dir(review.join("screenshots"))?.count(), 2);
    let view = fs::read_to_string(review.join("review.html"))?;
    assert!(view.contains("../main.yaml"));
    assert!(visual::combine(&[first], None, &review).is_err());
    manifest["journeys"] = json!([]);
    fs::write(second.join("visuals.json"), package::json_bytes(&manifest)?)?;
    assert!(package::publish(&inherited, Some(&b), Some(&second), &run, true).is_err());
    Ok(())
}

#[test]
fn an_imported_menu_preserves_controls_without_claiming_a_screenshot() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut cfg = task();
    cfg.expect = Some(serde_json::from_value(
        json!({"role":"option","label":"Priority"}),
    )?);
    cfg.observe.insert("option".into(), vec!["Priority".into()]);
    let mut model = Script::default();
    model
        .replies
        .push_back(json!({"action":"click","target":3}));
    let mut initial = assigned();
    initial.via = None;
    let popup = visit(json!([{"role":"option","label":"Priority"}]), Some(3));
    let mut run = explore::run(
        cfg,
        settings(),
        &mut model,
        &mut VecDeque::from([initial, popup]),
    )?;
    run.screenshots = pictured()?.screenshots;
    run.screenshots[1] = serde_json::from_value(json!({
        "captured_ms":123, "sha256":null, "omitted":"native-menu"
    }))?;
    let out = dir.path().join("menu");
    package::publish(&out, None, None, &run, false)?;
    let saved = serde_json::from_slice(&fs::read(out.join("run.json"))?)?;
    package::publish(&out, None, None, &explore::verify(saved, None)?, true)?;
    let html = fs::read_to_string(out.join("review.html"))?;
    assert!(html.contains(r#""menu":[{"role":"option","label":"Priority"}]"#));
    assert_eq!(fs::read_dir(out.join("screenshots"))?.count(), 1);
    let mut other = pictured()?;
    other.screenshots[1] = run.screenshots[1].clone();
    assert!(package::publish(&dir.path().join("page"), None, None, &other, false).is_err());
    for meta in [json!({"target":[0,0]}), json!({"sha256":"0".repeat(64)})] {
        let mut frame = json!(run.screenshots[1]);
        frame
            .as_object_mut()
            .unwrap()
            .extend(meta.as_object().unwrap().clone());
        let mut bad = run.clone();
        bad.screenshots[1] = serde_json::from_value(frame)?;
        assert!(package::publish(&dir.path().join("invalid"), None, None, &bad, false).is_err());
    }
    Ok(())
}

#[test]
fn withheld_native_visits_and_partial_runs_do_not_invent_images_or_a_spec() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut cfg = settings();
    cfg.platform = Platform::Ios;
    let mut model = Script::default();
    model.replies.push_back(json!({"action":"stop"}));
    let mut private = task();
    private.goal = Some("Review </script><b>tasks</b>.".into());
    let mut run = explore::run(private, cfg, &mut model, &mut VecDeque::from([start()]))?;
    let mut recorder = visual::Recorder::default();
    recorder.push(None, &[0, 1, 2])?;
    run.screenshots = recorder.finish(&run.visits)?;
    let path = dir.path().join("partial");
    assert_eq!(package::publish(&path, None, None, &run, false)?, 3);
    assert!(!path.join("main.yaml").exists());
    assert_eq!(fs::read_dir(path.join("screenshots"))?.count(), 0);
    let html = fs::read_to_string(path.join("review.html"))?;
    assert!(!html.contains("</script><b>tasks"));
    assert!(html.contains(r"\u003c/script>"));
    assert_eq!(json!(run.screenshots)[0]["sha256"], Value::Null);
    run.settings.platform = Platform::Web;
    assert!(package::publish(&dir.path().join("missing"), None, None, &run, false).is_err());
    assert!(visual::Recorder::default().finish(&run.visits).is_err());
    let mut bad = sample_picture(1)?;
    bad.png.truncate(12);
    assert!(visual::Recorder::default().push(Some(bad), &[]).is_err());
    Ok(())
}

#[test]
#[ignore = "requires Node.js, Playwright and Chromium"]
fn offline_review_switches_between_platforms_and_round_trips_step_links() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let both = shared_gallery(temp.path())?;
    let status = std::process::Command::new("node")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/web/review.test.mjs"))
        .arg(both.join("review.html"))
        .status()?;
    assert!(status.success());
    Ok(())
}

#[test]
fn a_later_capture_keeps_its_actual_start_when_the_same_action_has_another_origin() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let original = tmp.path().join("original");
    let later = tmp.path().join("later");
    let output = original.join("visuals");
    package::publish(&original, None, None, &journey()?, false)?;
    let yaml = fs::read(original.join("main.yaml"))?;
    let mut initial = start();
    initial.nodes[0] = serde_json::from_value(json!({"role":"heading","label":"Other list"}))?;
    let mut result = assigned();
    result.nodes.push(serde_json::from_value(
        json!({"role":"heading","label":"Current assignments"}),
    )?);
    let mut model = Script::default();
    model
        .replies
        .push_back(json!({"action":"click","target":2}));
    let mut recording = explore::run(
        task(),
        settings(),
        &mut model,
        &mut VecDeque::from([initial, result]),
    )?;
    recording.screenshots = pictured()?.screenshots;
    package::publish(&later, None, None, &recording, false)?;
    visual::combine(&[later], Some(&original), &output)?;
    let data = review_data(&output)?;
    let flow = &data["flows"][0];
    assert_eq!(flow["exact"], false);
    assert_eq!(flow["steps"][0]["title"], "Other list");
    assert_eq!(flow["steps"][0]["related"], json!([]));
    assert_eq!(flow["steps"][1]["title"], "Current assignments");
    assert_eq!(flow["steps"][1]["related"][0]["id"], "assigned");
    assert_eq!(fs::read(original.join("main.yaml"))?, yaml);
    Ok(())
}

fn single_choice_settings() -> Settings {
    Settings {
        model: "single-choice".into(),
        effort: Effort::Disabled,
        ..settings()
    }
}

fn planner_request(choices: Value) -> Value {
    model::request(
        &single_choice_settings(),
        "Navigate.",
        json!({
            "mode":"goal", "goal":"See assignments.",
            "expect":{"role":"tab","label":"Assigned","state":"selected"},
            "choices":choices
        }),
    )
}

#[test]
fn single_choice_selects_exact_offered_click_or_fill_and_hashes_original_request() -> Result<()> {
    for action in ["click", "fill"] {
        let request = planner_request(json!([
            {"action":action,"target":7,"role":"tab","label":"Assigned","occurrence":2}
        ]));
        let answer = model::SingleChoice.complete(&request)?;
        assert_eq!(
            answer.request_sha256,
            digest(&serde_json::to_vec(&request)?)
        );
        let Reply::Decision(decision) = answer.reply else {
            panic!("Expected decision")
        };
        assert_eq!(json!(decision), json!({"action":action,"target":7}));
        assert_eq!(
            (
                answer.prompt_tokens,
                answer.completion_tokens,
                answer.reasoning_tokens
            ),
            (0, 0, 0)
        );
    }
    Ok(())
}

#[test]
fn single_choice_rejects_ambiguity_and_malformed_or_non_action_choices() {
    for choices in [
        json!([]),
        json!([{"action":"click","target":1},{"action":"click","target":2}]),
        json!([{"action":"stop"}]),
        json!([{"action":"wait","target":1}]),
        json!([{"action":"click","target":0}]),
        json!([{"action":"click","target":-1}]),
        json!([{"action":"fill","target":1.5}]),
        json!([{"action":"click","target":"1"}]),
        json!([{"action":"click"}]),
        json!({"action":"click","target":1}),
    ] {
        assert!(
            model::SingleChoice
                .complete(&planner_request(choices))
                .is_err()
        );
    }
    for body in [
        json!({"mode":"explore","choices":[{"action":"click","target":1}]}),
        json!({"mode":"goal","goal":"Explore.","choices":[{"action":"click","target":1}]}),
        json!({"mode":"goal","goal":" ","expect":{},"choices":[{"action":"click","target":1}]}),
    ] {
        let request = model::request(&single_choice_settings(), "Navigate.", body);
        assert!(model::SingleChoice.complete(&request).is_err());
    }
    for content in [
        "not-json\nReturn only JSON.",
        "{}",
        "{}\nReturn only JSON. trailing",
    ] {
        assert!(
            model::SingleChoice
                .complete(&json!({"messages":[{}, {"content":content}]}))
                .is_err()
        );
    }
    assert!(model::SingleChoice.complete(&json!({})).is_err());
}

#[test]
fn single_choice_goal_replays_and_rejects_archive_tampering() -> Result<()> {
    let saved = explore::run(
        task(),
        single_choice_settings(),
        &mut model::SingleChoice,
        &mut VecDeque::from([start(), assigned()]),
    )?;
    assert_eq!(saved.stop, "matched");
    assert_eq!(saved.answers.len(), 1);
    assert_eq!(saved.settings.model, "single-choice");
    let replay = explore::verify(saved.clone(), None)?;
    assert_eq!(json!(saved), json!(replay));
    for field in ["decision", "observation", "hash", "product"] {
        let mut changed = saved.clone();
        match field {
            "decision" => changed.answers[0].reply = Reply::Decision(Decision::Click { target: 1 }),
            "observation" => changed.visits[1].nodes[1].states.clear(),
            "hash" => changed.answers[0].request_sha256 = "0".repeat(64),
            "product" => changed.task.product = "Altered product".into(),
            _ => unreachable!(),
        }
        assert!(
            explore::verify(changed, None).is_err(),
            "Accepted tampered {field}"
        );
    }
    Ok(())
}

#[test]
fn single_choice_respects_existing_step_and_request_budgets() -> Result<()> {
    let mut second = assigned();
    second.nodes[1].states.clear();
    second.nodes.retain(|node| node.label != "More");
    for (max_steps, max_requests, expected) in [(1, 8, "step-limit"), (8, 1, "request-limit")] {
        let cfg = Settings {
            max_steps,
            max_requests,
            ..single_choice_settings()
        };
        let saved = explore::run(
            task(),
            cfg,
            &mut model::SingleChoice,
            &mut VecDeque::from([start(), second.clone()]),
        )?;
        assert_eq!(saved.stop, expected);
        assert!(saved.selected.is_empty());
        explore::verify(saved, None)?;
    }
    Ok(())
}

fn modular_seed(directory: &Path) -> Result<Value> {
    package::publish(directory, None, None, &journey()?, false)?;
    let mut document = seed(Some(directory))?.unwrap();
    document["model"] = json!({"types":{"TaskId":{"type":"string","minLength":1}}});
    document["platforms"]["web"]["view_format"] = json!("html");
    for (name, bytes) in split::files(&document)? {
        fs::write(directory.join(name), bytes)?;
    }
    assert_eq!(Spec::load(&directory.join("main.yaml"))?.state(), &document);
    Ok(document)
}

#[test]
fn split_web_preserves_state_and_verifies_each_file_and_mode() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("seed");
    let document = modular_seed(&source)?;
    let run = journey()?;
    let out = root.path().join("split");
    package::publish_output(
        &out,
        Some(&document),
        Some(&source),
        &run,
        false,
        false,
        true,
    )?;
    let replay = explore::verify(run, Some(&document))?;
    let verify = || {
        package::publish_output(
            &out,
            Some(&document),
            Some(&source),
            &replay,
            true,
            false,
            true,
        )
    };
    verify()?;
    let resolved = Spec::load(&out.join("main.yaml"))?;
    assert_eq!(resolved.state()["model"], document["model"]);
    assert_eq!(resolved.state()["features"], document["features"]);
    assert_eq!(resolved.state()["platforms"]["web"]["view_format"], "html");
    assert_eq!(resolved.state()["model"]["types"]["TaskId"]["minLength"], 1);
    let report: Value = serde_json::from_slice(&fs::read(out.join("report.json"))?)?;
    assert_eq!(report["artifact_format"], "split-web-v1");
    assert_eq!(report["artifact_sha256"].as_object().unwrap().len(), 3);
    assert!(package::publish(&out, Some(&document), Some(&source), &replay, true).is_err());
    for name in ["main.yaml", "model.yaml", "web.yaml", "report.json"] {
        let path = out.join(name);
        let original = fs::read(&path)?;
        fs::write(&path, [original.as_slice(), b"\n"].concat())?;
        assert!(verify().is_err(), "tampered {name}");
        fs::write(&path, original)?;
    }
    verify()?;
    Ok(())
}

#[test]
fn split_web_rejects_unsafe_seed_shapes_and_destinations() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("seed");
    modular_seed(&source)?;
    let entry = source.join("main.yaml");
    let original: Value = spec::read_yaml(&entry)?;
    let out = root.path().join("out");
    split::validate(Some(&source), &out, false)?;
    assert!(split::validate(None, &out, false).is_err());
    assert!(split::validate(Some(&source), &source.join("new"), false).is_err());
    for change in ["absolute", "traversal", "hybrid", "multiple-platforms"] {
        let mut invalid = original.clone();
        match change {
            "absolute" => invalid["model"]["file"] = json!("/tmp/model.yaml"),
            "traversal" => invalid["platforms"]["web"]["file"] = json!("../web.yaml"),
            "hybrid" => invalid["model"]["types"] = json!({}),
            _ => invalid["platforms"]["ios"] = json!({}),
        }
        fs::write(&entry, serde_yaml_ng::to_string(&invalid)?)?;
        assert!(
            split::validate(Some(&source), &out, false).is_err(),
            "{change}"
        );
    }
    fs::write(&entry, serde_yaml_ng::to_string(&original)?)?;
    for name in ["model.yaml", "web.yaml"] {
        let path = source.join(name);
        let bytes = fs::read(&path)?;
        fs::write(&path, "file: nested.yaml\n")?;
        assert!(
            split::validate(Some(&source), &out, false).is_err(),
            "nested {name}"
        );
        fs::write(&path, bytes)?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn split_web_rejects_symlinked_seed_and_artifact_files() -> Result<()> {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir()?;
    let source = root.path().join("seed");
    let document = modular_seed(&source)?;
    let out = root.path().join("split");
    package::publish_output(
        &out,
        Some(&document),
        Some(&source),
        &journey()?,
        false,
        false,
        true,
    )?;
    for (directory, verify) in [(&source, false), (&out, true)] {
        let model = directory.join("model.yaml");
        let real = directory.join("real-model.yaml");
        fs::rename(&model, &real)?;
        symlink(&real, &model)?;
        assert!(split::validate(Some(&source), &out, verify).is_err());
        fs::remove_file(&model)?;
        fs::rename(&real, &model)?;
    }
    Ok(())
}

#[test]
fn split_web_partial_seed_retains_existing_product_without_observation_promotion() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("seed");
    let document = modular_seed(&source)?;
    let mut planner = Script::default();
    planner.replies.push_back(json!({"action":"stop"}));
    let run = explore::run(
        task(),
        settings(),
        &mut planner,
        &mut VecDeque::from([start()]),
    )?;
    assert!(run.selected.is_empty());
    let out = root.path().join("partial");
    assert_eq!(
        package::publish_output(
            &out,
            Some(&document),
            Some(&source),
            &run,
            false,
            false,
            true
        )?,
        3
    );
    assert_eq!(Spec::load(&out.join("main.yaml"))?.state(), &document);
    let replay = explore::verify(run, Some(&document))?;
    assert_eq!(
        package::publish_output(
            &out,
            Some(&document),
            Some(&source),
            &replay,
            true,
            false,
            true
        )?,
        3
    );
    Ok(())
}
