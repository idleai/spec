use anyhow::Result;
use serde_json::{Value, json};
use spec::{Spec, convert, parse_yaml, read_yaml};
use std::{fs, path::Path, process::Command};

const ENTRY: &str = "examples/desk-booking/main.yaml";
fn desk() -> Spec {
    Spec::load(Path::new(ENTRY)).unwrap()
}
fn state() -> Value {
    desk().state().clone()
}
fn resolve(doc: Value) -> Result<Spec> {
    Spec::resolve(doc, Path::new("."))
}
fn reject(doc: Value, expected: &str) {
    let err = resolve(doc).err().expect("invalid product accepted");
    assert!(
        format!("{err:#}").contains(expected),
        "expected {expected:?}, got {err:#}"
    );
}
fn invalid_at(changes: &[(&str, Value, &str)]) {
    let doc = state();
    for (pointer, value, msg) in changes {
        let mut copy = doc.clone();
        *copy.pointer_mut(pointer).unwrap() = value.clone();
        reject(copy, msg);
    }
}
fn cli(args: &[&str], valid: bool) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_spec"))
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.success(), valid, "{text}");
    text
}

#[test]
fn examples_work_without_private_data() {
    let output = cli(&["check", "--pairs"], true);
    assert!(output.contains("Daydesk") && output.contains("Later"));
    assert_eq!(
        cli(&["convert", ENTRY], true),
        include_str!("../examples/desk-booking/main.md")
    );
}

#[test]
fn smallest_product_and_reuse() -> Result<()> {
    let mut root = read_yaml(Path::new("examples/reading-list/main.yaml"))?;
    root["features"]["history"] = json!({"goal":"Read it later.","uses":["save-article"]});
    let spec = resolve(root)?;
    assert_eq!(spec.actions(), &json!({}));
    assert_eq!(spec.state()["includes"], json!({}));
    assert_eq!(spec.view()["flows"].as_object().unwrap().len(), 1);
    assert_eq!(
        spec.impact("save-article")?.features,
        ["reading-list", "history"]
    );
    Ok(())
}

#[test]
fn graph_reuse_and_reverse_impact() -> Result<()> {
    let product = desk();
    let impacted = product.impact("read-booking")?;
    assert_eq!(impacted.features, ["reserve", "release"]);
    assert_eq!(
        impacted.flows,
        ["book-desk", "read-booking", "cancel-booking"]
    );
    assert_eq!(impacted.cases, ["release-and-rebook", "other-member"]);
    assert_eq!(impacted.platforms, ["web", "ios"]);
    assert_eq!(product.impact("cancel-booking")?.features, ["release"]);
    assert_eq!(
        product
            .reachable_actions("book-desk")?
            .into_iter()
            .collect::<Vec<_>>(),
        ["readBooking", "reserveDesk"]
    );
    assert!(product.impact("absent").is_err());
    assert_eq!(
        serde_json::from_str::<Value>(&cli(&["impact", ENTRY, "read-booking"], true))?,
        json!(impacted)
    );
    for p in ["web", "ios"] {
        assert!(
            product.platform_links(p)["features"]["release"]
                .as_array()
                .unwrap()
                .contains(&json!("read-booking"))
        );
    }
    Ok(())
}

#[test]
fn nested_flow_closure_and_check_ownership() -> Result<()> {
    let mut root = state();
    root["features"]["preview"] = json!({"goal":"Check a desk","flows":{
        "preview-booking":{"actor":"member","story":"Preview.","steps":[{"book":{"use":"book-desk"}}]},
        "isolated":{"actor":"member","story":"Inspect.","steps":[{"see":"Look."}]}
    }});
    root["product"]["checks"] = json!({"global":"Every member can preview."});
    root["includes"]["examples"]["document"]["cases"][0]["covers"]
        .as_array_mut()
        .unwrap()
        .push(json!("global"));
    let spec = resolve(root)?;
    assert_eq!(
        spec.impact("read-booking")?.flows.last().unwrap(),
        "preview-booking"
    );
    assert!(spec.view()["flows"]["isolated"].get("cases").is_none());
    assert!(spec.view()["features"]["preview"].get("checks").is_none());
    assert_eq!(
        spec.view()["flows"]["preview-booking"]["cases"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    Ok(())
}

#[test]
fn recursive_composition_and_duplicates_are_rejected() {
    let mut root = state();
    root["features"]["reserve"]["flows"]["read-booking"]["steps"][0]["open"] =
        json!({"use":"book-desk"});
    reject(root, "Recursive");
    let mut root = state();
    root["features"]["release"]["flows"]["book-desk"] =
        root["features"]["reserve"]["flows"]["book-desk"].clone();
    reject(root, "Duplicate shared flow");
    let mut root = state();
    root["product"]["checks"] = json!({"confirmed":"Duplicate."});
    reject(root, "Duplicate check");
}

#[test]
fn named_references_and_exclusive_steps() {
    invalid_at(&[
        (
            "/features/reserve/flows/book-desk/actor",
            json!("missing"),
            "actor",
        ),
        (
            "/features/release/uses",
            json!(["absent"]),
            "unknown reference",
        ),
        (
            "/features/release/uses",
            json!(["cancel-booking"]),
            "Duplicate flow",
        ),
        (
            "/features/reserve/flows/book-desk/steps",
            json!([{"a":"one"},{"a":"two"}]),
            "duplicate",
        ),
        (
            "/features/reserve/flows/book-desk/steps/0/choose",
            json!({"actor":"unknown","intent":"Read"}),
            "step actor",
        ),
        (
            "/features/reserve/flows/book-desk/steps/1/confirm/perform",
            json!("unknown"),
            "step action",
        ),
        (
            "/features/reserve/flows/book-desk/steps/2/verify/use",
            json!("unknown"),
            "component flow",
        ),
        (
            "/features/reserve/flows/book-desk/steps/2/verify",
            json!({"use":"read-booking","perform":"readBooking"}),
            "/features",
        ),
        (
            "/includes/model/document/actions/readBooking/errors/unavailable",
            json!("conflict"),
            "failure check",
        ),
    ]);
}

#[test]
fn scope_is_enforced_for_composition_bindings_and_cases() {
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["platforms"] = json!(["web"]);
    doc["features"]["reserve"]["flows"]["read-booking"]["platforms"] = json!(["ios"]);
    reject(doc, "no common platform");
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["platforms"] = json!(["web"]);
    doc["includes"]["examples"]["document"]["cases"][0]["steps"][0]["platform"] = json!("ios");
    reject(doc, "action platform");
    let mut doc = state();
    doc["features"]["release"]["platforms"] = json!(["android"]);
    reject(doc, "unknown reference");
}

#[test]
fn surface_hierarchy_anchors_and_triggers() {
    invalid_at(&[
        (
            "/platforms/ios/document/flows/booking-details/implements/cancel-booking/find",
            json!(2),
            "invalid visit",
        ),
        (
            "/platforms/ios/document/flows/booking-details/implements/cancel-booking",
            json!({"missing":1}),
            "step anchor",
        ),
        (
            "/platforms/ios/document/flows/booking-details/implements/cancel-booking",
            json!({}),
            "/platforms",
        ),
        (
            "/platforms/ios/document/flows/booking-details/visits/1/via/control",
            json!("missing"),
            "incoming trigger",
        ),
        (
            "/platforms/ios/document/screens/detail/regions/0/parent",
            json!("card"),
            "Region cycle",
        ),
        (
            "/platforms/web/document/screens/map/controls/0/region",
            json!("absent"),
            "control region",
        ),
        (
            "/platforms/web/document/screens/map/controls/0/id",
            json!("selection"),
            "Ambiguous",
        ),
        (
            "/platforms/web/document/screens/map/checks/0/ref",
            json!("absent"),
            "screen check",
        ),
        (
            "/platforms/web/document/screens/map/bindings/0/control",
            json!("absent"),
            "bound control",
        ),
        (
            "/platforms/web/document/screens/map/bindings/0/inputs",
            json!({}),
            "screen inputs",
        ),
    ]);
}

#[test]
fn unsupported_sources_and_documented_claims() -> Result<()> {
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["checks"]["confirmed"] =
        json!({"basis":"documented","expect":"Desk held."});
    reject(doc.clone(), "source URL");
    doc["includes"]["model"]["document"]["sources"] = json!({"guide":{"title":"Desk policy","url":"https://example.org/desk","supports":["confirmed"]}});
    resolve(doc.clone())?;
    doc["includes"]["model"]["document"]["sources"]["guide"]["basis"] = json!("proposed");
    reject(doc, "source URL");
    Ok(())
}

#[test]
fn types_storage_and_state_transitions() {
    invalid_at(&[
        (
            "/includes/model/document/types/Booking/properties/id/$ref",
            json!("#/$defs/Unknown"),
            "Unknown domain reference",
        ),
        (
            "/includes/model/document/types/Booking/properties/id/$ref",
            json!("https://example.org/definition"),
            "must be local",
        ),
        (
            "/includes/model/document/storage/keys/Booking",
            json!(["unknown"]),
            "Unknown field",
        ),
        (
            "/includes/model/document/context/bookingId/type",
            json!("Day"),
            "context type",
        ),
        (
            "/includes/model/document/actions/cancelBooking/changes/0/to",
            json!("missing"),
            "Booking.status",
        ),
        (
            "/includes/model/document/actions/cancelBooking/changes/0/field",
            json!("missing"),
            "Booking.missing",
        ),
        (
            "/includes/model/document/actions/cancelBooking/kind",
            json!("query"),
            "cannot change",
        ),
        (
            "/includes/model/document/actions/cancelBooking/changes/0/from",
            json!([]),
            "origin",
        ),
    ]);
}

#[test]
fn inherited_properties_and_nested_relationships() -> Result<()> {
    let mut root = state();
    let model = &mut root["includes"]["model"]["document"];
    model["types"]["Identity"] = json!({"type":"object","properties":{"id":{"type":"string"}}});
    model["types"]["Booking"]["allOf"] = json!([{"$ref":"#/$defs/Identity"}]);
    model["types"]["Booking"]["properties"]
        .as_object_mut()
        .unwrap()
        .shift_remove("id");
    model["types"]["Booking"]["properties"]["office"] = json!({"$ref":"#/$defs/Identity"});
    model["storage"]["relationships"] =
        json!([{"parent":"Booking","child":"Booking","field":"office.id","key":"id"}]);
    resolve(root.clone())?;
    root["includes"]["model"]["document"]["storage"]["relationships"][0]["field"] =
        json!("office.unknown");
    reject(root, "Unknown relationship field");
    Ok(())
}

#[test]
fn cases_saved_results_and_expected_fields() {
    invalid_at(&[
        (
            "/includes/examples/document/cases/0/steps/0/with/day",
            json!("2030-02-30"),
            "Day",
        ),
        (
            "/includes/examples/document/cases/0/steps/0/expect/fields/status",
            json!("missing"),
            "Booking.status",
        ),
        (
            "/includes/examples/document/cases/0/steps/0/expect/fields",
            json!({}),
            "/includes",
        ),
        (
            "/includes/examples/document/cases/0/steps/0/save/first",
            json!("missing"),
            "Booking.missing",
        ),
        (
            "/includes/examples/document/cases/0/steps/1/with/id/saved",
            json!("absent"),
            "unknown reference",
        ),
        (
            "/includes/examples/document/cases/0/steps/1/as",
            json!("absent"),
            "unknown reference",
        ),
        (
            "/includes/examples/document/cases/0/steps",
            json!([]),
            "/includes",
        ),
        (
            "/includes/examples/document/cases/0/covers",
            json!([]),
            "/includes",
        ),
        (
            "/includes/examples/document/cases/1/id",
            json!("release-and-rebook"),
            "duplicate case",
        ),
    ]);
}

#[test]
fn case_must_exercise_checked_action() {
    let mut root = state();
    let case = &mut root["includes"]["examples"]["document"]["cases"][0];
    case["steps"].as_array_mut().unwrap().truncate(1);
    case["covers"] = json!(["owner-only"]);
    reject(root, "no action exercises");
}

#[test]
fn yaml_is_strict_and_preserves_text() {
    assert_eq!(
        parse_yaml("id: on\ndate: 2026-01-01\nflag: false\nalias: no").unwrap(),
        json!({"id":"on","date":"2026-01-01","flag":false,"alias":"no"})
    );
    for s in [
        "id: a\nid: b",
        "outer: {1: one}",
        "x: .inf",
        "x: .nan",
        "true: false",
        "a: 1\n---\nb: 2",
    ] {
        assert!(parse_yaml(s).is_err(), "{s}");
    }
}

#[test]
fn dotted_filename_and_markdown_literals() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let entry = tmp.path().join("test.entry.yaml");
    let mut root = state();
    let feature = &mut root["features"]["reserve"];
    feature["goal"] = json!("Return to `D7` and compare **two** dates.");
    let flow = &mut feature["flows"]["book-desk"];
    flow["story"] = json!("Find a desk | café Δ");
    for i in 0..11 {
        flow["steps"]
            .as_array_mut()
            .unwrap()
            .push(json!({(format!("item-{i}")):{"intent":"Look at #3."}}));
    }
    fs::write(&entry, serde_yaml_ng::to_string(&root)?)?;
    let text = convert(&entry, true)?;
    cli(&["check", entry.to_str().unwrap(), "--pairs"], true);
    let peer = entry.with_extension("md");
    assert_eq!(Spec::load(&peer)?.state(), &root);
    for changed in [
        text.replace("# Daydesk", "# Another"),
        format!("{text}## Unnamed notes\n"),
    ] {
        fs::write(&peer, changed)?;
        assert!(Spec::load(&peer).is_err());
    }
    Ok(())
}

#[test]
fn authoritative_peer_update_is_atomic() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let yaml = tmp.path().join("main.yaml");
    let md = yaml.with_extension("md");
    fs::copy("examples/reading-list/main.yaml", &yaml)?;
    let dir = tmp.path().to_str().unwrap();
    cli(&["check", dir], true);
    assert!(cli(&["check", dir, "--pairs"], false).contains("Missing partner"));
    let text = convert(&yaml, true)?.replace("Later", "Notebook");
    fs::write(&md, &text)?;
    assert!(cli(&["check", dir], false).contains("disagree"));
    convert(&md, true)?;
    assert_eq!(Spec::load(&yaml)?.state()["product"]["name"], "Notebook");
    fs::write(&yaml, "format: unknown")?;
    assert!(convert(&yaml, true).is_err());
    assert_eq!(fs::read_to_string(md)?, text);
    Ok(())
}

#[test]
fn mapping_order_is_meaningful_only_for_features_and_flows() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let yaml = tmp.path().join("main.yaml");
    let mut doc = state();
    fs::write(&yaml, serde_yaml_ng::to_string(&doc)?)?;
    convert(&yaml, true)?;
    let reverse = |v: &mut Value| {
        *v = Value::Object(v.as_object().unwrap().clone().into_iter().rev().collect());
    };
    reverse(&mut doc["product"]);
    fs::write(&yaml, serde_yaml_ng::to_string(&doc)?)?;
    Spec::load(&yaml)?;
    reverse(&mut doc["features"]["reserve"]["flows"]);
    fs::write(&yaml, serde_yaml_ng::to_string(&doc)?)?;
    assert!(Spec::load(&yaml).is_err());
    reverse(&mut doc["features"]["reserve"]["flows"]);
    reverse(&mut doc["features"]);
    fs::write(&yaml, serde_yaml_ng::to_string(&doc)?)?;
    assert!(Spec::load(&yaml).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn local_files_cannot_escape_via_symlink() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("product");
    fs::create_dir(&root)?;
    fs::write(tmp.path().join("outside.yaml"), "{}")?;
    std::os::unix::fs::symlink(tmp.path().join("outside.yaml"), root.join("model.yaml"))?;
    let mut doc = state();
    doc["includes"]["model"] = json!({"file":"model.yaml"});
    assert!(
        Spec::resolve(doc, &root)
            .err()
            .unwrap()
            .to_string()
            .contains("outside package")
    );
    Ok(())
}

#[test]
fn projection_is_detached_and_never_overwritten() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let out = temp.path().join("starter");
    let path = out.to_str().unwrap();
    cli(&["project", ENTRY, "--out", path], true);
    assert!(cli(&["project", ENTRY, "--out", path], false).contains("already exists"));
    assert!(out.join("platforms/web/map.html").is_file());
    assert!(out.join("platforms/ios/detail.swift").is_file());
    let entry = temp.path().join("state.yaml");
    fs::copy(out.join("state.yaml"), &entry)?;
    assert_eq!(Spec::load(&entry)?.state(), desk().state());
    convert(&entry, true)?;
    Spec::load(&entry.with_extension("md"))?;
    Ok(())
}

#[test]
fn adapter_accepts_daydesk_and_detects_authorization_fault() -> Result<()> {
    if Command::new("node").arg("--version").output().is_err() {
        return Ok(());
    }
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("starter");
    desk().project(&out)?;
    let file = tmp.path().join("adapter.mjs");
    let source = include_str!("../examples/desk-booking/adapter.mjs");
    fs::write(&file, source)?;
    let run = || Command::new("node").arg(&file).arg(&out).output();
    let good = run()?;
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    assert_eq!(
        String::from_utf8(good.stdout)?.lines().collect::<Vec<_>>(),
        ["PASS release-and-rebook", "PASS other-member"]
    );
    fs::write(&file, source.replace("value.owner !== actor", "false"))?;
    let bad = run()?;
    assert!(!bad.status.success());
    assert!(String::from_utf8(bad.stderr)?.contains("other-member / readBooking"));
    Ok(())
}

#[cfg(feature = "capture")]
#[test]
fn capture_rejects_bad_arguments_before_any_network_call() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("inventory.json");
    fs::write(&path, "{}")?;
    let file = path.to_str().unwrap();
    for jobs in ["0", "9"] {
        cli(&["capture", "--inventory", file, "--jobs", jobs], false);
    }
    cli(
        &["capture", "--listing", "invalid", "--inventory", file],
        false,
    );
    assert!(
        cli(
            &[
                "capture",
                "--inventory",
                file,
                "--base-url",
                "http://127.0.0.1:8000/v1"
            ],
            false
        )
        .contains("Release inventory")
    );
    assert!(
        cli(
            &[
                "capture",
                "--inventory",
                file,
                "--base-url",
                "https://example.com/v1"
            ],
            false
        )
        .contains("local endpoint")
    );
    Ok(())
}
