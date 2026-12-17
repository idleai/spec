use super::*;
use super::{
    inventory::Targets,
    source::*,
    vision::{bounded, contract},
};
use std::{
    io::{BufRead, BufReader, Cursor, Write},
    net::TcpListener,
    thread,
};

const APP: &str = "00000000-0000-0000-0000-000000000000";
const RELEASE: &str = "00000000-0000-0000-0000-000000000001";
const A: &str = "00000000-0000-0000-0000-000000000002";
const B: &str = "00000000-0000-0000-0000-000000000003";
const C: &str = "00000000-0000-0000-0000-000000000004";
const F: &str = "00000000-0000-0000-0000-000000000005";
const G: &str = "00000000-0000-0000-0000-000000000006";
pub(super) fn manifest() -> Value {
    json!({"listing":format!("https://mobbin.com/apps/example-web-{APP}"),"release":RELEASE,"screens":[A,B,C],"flows":[F,G],"totals":{"flows":2,"screens":3}})
}
pub(super) fn settings(dir: &Path) -> Settings {
    Settings {
        output_root: dir.into(),
        base_url: Some("http://127.0.0.1:8000/v1".into()),
        model: "deepseek-v4-flash".into(),
        jobs: 3,
    }
}

struct Fixture {
    fail: bool,
}
impl Source for Fixture {
    fn detail(&self, kind: &str, key: &str) -> Result<Value> {
        let media = |id: &str| json!({"screenId":id,"width":32,"height":32,"screenCdnImgSources":{"src":format!("https://cdn.mobbin.com/{id}?token=secret-fixture")},"hotspotX":0.1,"hotspotY":0.2,"hotspotWidth":0.1,"hotspotHeight":0.1});
        let mut rec = media(key);
        rec["appId"] = json!(APP);
        rec["platform"] = json!("web");
        rec["appVersionId"] = json!(RELEASE);
        rec["appName"] = json!("Example");
        if kind == "flows" {
            rec["name"] = json!("Edit a record");
            rec["screens"] = if key == F {
                json!([media(A), media(B), media(A)])
            } else {
                json!([media(B), media(A)])
            };
        }
        Ok(rec)
    }
    fn image(&self, url: &str) -> Result<(Vec<u8>, String)> {
        if self.fail && url.contains(C) {
            bail!("synthetic interruption");
        }
        let mut buf = Cursor::new(Vec::new());
        image::RgbImage::new(32, 32).write_to(&mut buf, image::ImageFormat::Png)?;
        Ok((buf.into_inner(), "image/png".into()))
    }
}

fn view(targets: Value) -> Value {
    json!({"title":"Details","actor":"Member","intent":"Edit a record","state":"The draft is open.",
        "regions":[{"id":"details","name":"Details","parent":"viewport","bounds":[50,0,100,100],"placement":"At the right","contents":"Summary and actions"}],
        "controls":[{"id":"edit","label":"Edit","role":"button","region":"details","placement":"At the top","appearance":"Dark button","value":null,"action":"Choose Edit."}],
        "checks":[{"ref":"details","given":"The details are open.","probe":"Read the action.","expect":"Edit appears above the item summary."}],
        "targets":targets,"unknowns":["Does saving survive a reload?"]})
}

// A real loopback HTTP exchange exercises the OpenAI-compatible wire format.
fn server(calls: usize, invalid_first: bool) -> (Vision, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let vision = Vision::new(
        &format!("http://{}/v1", listener.local_addr().unwrap()),
        "deepseek-v4-flash",
    )
    .unwrap();
    let handle = thread::spawn(move || {
        for i in 0..calls {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut header = String::new();
            let mut len = 0;
            loop {
                header.clear();
                reader.read_line(&mut header).unwrap();
                if header == "\r\n" || header.is_empty() {
                    break;
                }
                if header.starts_with("POST ") {
                    assert!(header.starts_with("POST /v1/chat/completions "));
                }
                if let Some(n) = header.to_lowercase().strip_prefix("content-length: ") {
                    len = n.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; len];
            reader.read_exact(&mut bytes).unwrap();
            let payload: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(payload["max_tokens"], 8192);
            assert_eq!(payload["reasoning_effort"], "xhigh");
            assert_eq!(payload["model"], "deepseek-v4-flash");
            let parts = &payload["messages"][0]["content"];
            assert!(
                parts[1]["image_url"]["url"]
                    .text()
                    .starts_with("data:image/png;base64,")
            );
            assert!(parts[2]["text"].text().starts_with("Coordinate guide"));
            assert!(
                parts[3]["image_url"]["url"]
                    .text()
                    .starts_with("data:image/jpeg;base64,")
            );
            let keys: Vec<String> = serde_json::from_str(
                parts[0]["text"]
                    .text()
                    .split("Target keys: ")
                    .last()
                    .unwrap(),
            )
            .unwrap();
            let mut targets = json!({});
            for (j, k) in keys.iter().enumerate() {
                assert!(
                    parts[5 + 2 * j]["image_url"]["url"]
                        .text()
                        .starts_with("data:image/png;base64,")
                );
                targets[k] = json!("edit");
            }
            let content = if invalid_first && i == 0 {
                String::from("{}")
            } else {
                format!("```json\n{}\n```", view(targets))
            };
            let data=json!({"choices":[{"message":{"content":content,"reasoning_content":"private-fixture"}}],"usage":{"prompt_tokens":10,"completion_tokens":15,"completion_tokens_details":{"reasoning_tokens":4}}}).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                data.len(),
                data
            )
            .unwrap();
        }
    });
    (vision, handle)
}

#[test]
fn partial_run_resumes_and_publishes_without_media() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let cfg = settings(temp.path());
    let selection = Selection::inventory(manifest())?;
    let (vision, thread) = server(3, false);
    assert!(build(&selection, &cfg, &Fixture { fail: true }, &vision).is_err());
    let (dir, r, fresh) = build(&selection, &cfg, &Fixture { fail: false }, &vision)?;
    thread.join().unwrap();
    assert_eq!(fresh, 1);
    assert_eq!(r["flows"][F]["screens"], json!([A, B, A]));
    assert_eq!(r["outside_listed_flows"], json!([C]));
    assert_eq!(r["position_count"], 5);
    assert_eq!(r["triggers"]["identified_controls"], 3);
    assert_eq!(r["status"], "complete");
    assert_eq!(vision.usage.snapshot()["reasoning_tokens"], 12);
    let state = spec::Spec::load(&dir.join("main.yaml"))?;
    assert!(!dir.join("main.md").exists());
    assert_eq!(state.view()["product"]["roles"], json!({"member":"Member"}));
    assert_eq!(state.view()["flows"].obj().len(), 2);
    assert!(
        state.view()["flows"]
            .obj()
            .values()
            .all(|flow| flow["as"] == "member")
    );
    assert_eq!(
        read_json(&dir.join("run-metrics.json"))?["reused_screen_analyses"],
        2
    );
    assert_eq!(
        build(&selection, &cfg, &Fixture { fail: true }, &vision)?.2,
        0
    );
    for item in walkdir::WalkDir::new(temp.path()) {
        let path = item?.into_path();
        if path.is_file() {
            let text = fs::read_to_string(path)?;
            for marker in [
                "data:image",
                "image_url",
                "secret-fixture",
                "private-fixture",
                "reasoning_content",
                "cdn.mobbin.com",
            ] {
                assert!(!text.contains(marker));
            }
        }
    }
    save_json(&dir.join("references.json"), &json!({}))?;
    assert!(build(&selection, &cfg, &Fixture { fail: false }, &vision).is_err());
    Ok(())
}

#[test]
fn no_order_is_invented_for_standalone_screens() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut inv = manifest();
    inv["flows"] = json!([]);
    inv["totals"] = Value::Null;
    let (vision, thread) = server(3, false);
    let (dir, r, _) = build(
        &Selection::inventory(inv)?,
        &settings(temp.path()),
        &Fixture { fail: false },
        &vision,
    )?;
    thread.join().unwrap();
    assert_eq!(r["status"], "partial");
    assert_eq!(r["flow_count"], 0);
    let p = spec::Spec::load(&dir.join("main.yaml"))?;
    assert_eq!(
        p.state()["platforms"]["web"]["document"]["flows"],
        json!({})
    );
    assert_eq!(p.view()["flows"].obj().len(), 3);
    Ok(())
}

#[test]
fn invalid_response_retries_and_unknown_geometry_is_discarded() -> Result<()> {
    let (vision, thread) = server(2, true);
    let (body, mime) = Fixture { fail: false }.image("local")?;
    vision.analyze(&body, &mime, &Targets::new(), Some((32, 32)))?;
    thread.join().unwrap();
    assert_eq!(vision.usage.snapshot()["http_attempts"], 2);
    let targets = Targets::from([("t1".into(), [1, 1, 1, 1])]);
    let guide = guide::Guide::new(&body, &mime, &targets, None)?;
    let data = json!({"choices":[{"message":{"content":view(json!({"t1":"edit"})).to_string()}}]});
    let parsed = vision.parse(&serde_json::to_vec(&data)?, &targets, &guide)?;
    assert!(parsed["targets"]["t1"].is_null());
    assert!(parsed["regions"][0]["bounds"].is_null());
    Ok(())
}

#[test]
fn malformed_checkpoint_is_rebuilt() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let source = Fixture { fail: false };
    let front = Front::discover(&Selection::inventory(manifest())?, &source)?;
    let (vision, thread) = server(2, false);
    let dir = temp.path();
    checkpoint(dir, &front, A, &source, &vision)?;
    let file = fs::read_dir(dir)?.next().unwrap()?.path();
    let mut saved = read_json(&file)?;
    saved["checked"] = json!("yesterday");
    save_json(&file, &saved)?;
    assert!(checkpoint(dir, &front, A, &source, &vision)?.1);
    thread.join().unwrap();
    assert!(!checkpoint(dir, &front, A, &source, &vision)?.1);
    Ok(())
}

#[test]
fn inventory_and_release_mismatch_fail_before_vision() -> Result<()> {
    for (key, value) in [
        ("screens", json!([A, A, C])),
        ("totals", json!({"flows":2,"screens":4})),
        ("release", json!("bad")),
        ("extra", json!(1)),
    ] {
        let mut inv = manifest();
        inv[key] = value;
        assert!(Selection::inventory(inv).is_err());
    }
    let mut inv = manifest();
    inv["screens"] = json!([A, C]);
    inv["totals"]["screens"] = json!(2);
    assert!(Front::discover(&Selection::inventory(inv)?, &Fixture { fail: false }).is_err());
    let mut inv = manifest();
    inv["release"] = json!(F);
    assert!(Front::discover(&Selection::inventory(inv)?, &Fixture { fail: false }).is_err());
    Ok(())
}

#[test]
fn selection_uses_csv_and_pilot_references() -> Result<()> {
    let d = tempfile::tempdir()?;
    let csv = d.path().join("top.csv");
    let listing = manifest()["listing"].text().to_owned();
    fs::write(
        &csv,
        format!(
            "product,web_listing_url,web_platform,web_flow_url,web_screens\nExample,{listing},web,{F},3\n"
        ),
    )?;
    let mut args = Capture {
        product: Some("EXAMPLE".into()),
        listing: None,
        inventory: None,
        platform: "web".into(),
        csv,
        flow: vec![],
        screen: vec![],
        release: None,
        browser_cdp: Some(String::new()),
        settings: settings(d.path()),
    };
    let source = Fixture { fail: false };
    assert_eq!(inventory::select(&args, &source)?.flows[F], Some(3));
    fs::create_dir(d.path().join("pilot"))?;
    save_json(
        &d.path().join("pilot/example-web-references.json"),
        &manifest(),
    )?;
    args.product = None;
    args.listing = Some(listing);
    assert_eq!(inventory::select(&args, &source)?.screens, [A, B, C]);
    args.flow.push(reference("flows", G));
    assert_eq!(inventory::select(&args, &source)?.flows.len(), 1);
    Ok(())
}

#[test]
fn detail_finds_the_requested_id_across_chunks() -> Result<()> {
    let text = format!(r#"{{"flow":{{"id":"{G}"}},"flow":{{"id":"{F}"}}}}"#);
    let html = [&text[..30], &text[30..]]
        .map(|s| format!("<script>self.__next_f.push({})</script>", json!([1, s])))
        .join("");
    assert_eq!(record(&html, "flow", F)?["id"], F);
    assert!(record(&html, "flow", C).is_err());
    assert!(ref_id("flows", &format!("https://wrong.invalid/flows/{F}")).is_err());
    assert!(
        PublicSource::new()?
            .image("https://wrong.invalid/image")
            .is_err()
    );
    Ok(())
}

#[test]
fn viewport_excludes_mobile_and_scaled_footers() {
    assert_eq!(guide::frame_height((390, 964), Some((390, 844))), Some(844));
    assert_eq!(
        guide::frame_height((1440, 1024), Some((3024, 1898))),
        Some(904)
    );
    assert_eq!(guide::frame_height((1440, 1024), Some((1440, 600))), None);
    let img = image::RgbImage::new(390, 964);
    let detail = guide::crop(&img, 844, [5000, 97000, 5000, 3000]).unwrap();
    assert!(detail.height() < 110);
    assert!(
        detail
            .pixels()
            .any(|p| p[0] > 220 && p[1] < 10 && p[2] > 145)
    );
}

#[test]
fn visual_contract_rejects_invented_references_and_bad_shapes() {
    let targets = Targets::from([("t1".into(), [1, 1, 1, 1])]);
    let original = view(json!({"t1":null}));
    assert!(contract(original.clone(), &targets).is_ok());
    for (key, value) in [
        ("/regions/0/parent", json!("missing")),
        ("/regions/0/parent", json!("details")),
        ("/regions/0/bounds", json!([50, 0, 10, 30])),
        ("/targets/t1", json!("details")),
        ("/checks/0/ref", json!("missing")),
        ("/controls/0/id", json!("details")),
        ("/title", json!("data:image/png;base64,redacted")),
    ] {
        let mut v = original.clone();
        *v.pointer_mut(key).unwrap() = value;
        assert!(contract(v, &targets).is_err(), "{key}");
    }
}

#[test]
fn private_endpoints_and_redaction_are_enforced() -> Result<()> {
    for url in [
        "https://example.org/v1",
        "http://user@127.0.0.1",
        "http://localhost:8000/v1?x=1",
        "http://127.0.0.1/#secret",
        "file:///tmp/foo",
        "http://169.254.169.254",
    ] {
        assert!(Vision::new(url, "local").is_err());
    }
    Vision::new("http://192.168.1.2:8000/v1", "local")?;
    assert!(bounded(&json!("https://cdn.mobbin.com/signed")).is_err());
    let clean = bounded(&json!(
        "Visa Debit 4242, member@example.test, verification code 123456 and order #123456789"
    ))?;
    assert_eq!(
        clean,
        "Visa Debit [last four digits], [email address], verification code [verification code] and order #[reference]"
    );
    assert_eq!(bounded(&json!(clean))?, clean);
    Ok(())
}

#[test]
fn request_counters_contain_only_kinds() -> Result<()> {
    let usage = Usage::default();
    for link in [
        reference("flows", F),
        reference("screens", A),
        "https://mobbin.com/robots.txt".to_owned(),
        format!("https://cdn.mobbin.com/{C}?token=transient"),
    ] {
        usage.add(request_kind(&Url::parse(&link)?), 1);
    }
    assert_eq!(
        usage.snapshot(),
        json!({"flow_details":1,"screen_details":1,"robots":1,"screen_media":1})
    );
    Ok(())
}

#[test]
fn inference_redirect_is_rejected_before_following() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let target = TcpListener::bind("127.0.0.1:0")?;
    let dest = target.local_addr()?;
    let vision = Vision::new(&format!("http://{}/v1", listener.local_addr()?), "fixture")?;
    let handler = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut length = 0;
        for line in reader.by_ref().lines() {
            let line = line.unwrap();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                length = value.parse().unwrap();
            }
        }
        reader.read_exact(&mut vec![0; length]).unwrap();
        write!(stream,"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{dest}/v1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    let (body, mime) = Fixture { fail: false }.image("local")?;
    let err = vision
        .analyze(&body, &mime, &Targets::new(), None)
        .unwrap_err();
    handler.join().unwrap();
    assert!(err.to_string().contains("307"));
    target.set_nonblocking(true)?;
    assert!(matches!(target.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    Ok(())
}
