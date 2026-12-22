use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(entry: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spec-reconciler"))
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args(["assess", entry])
        .args(args)
        .output()
        .unwrap()
}
fn report(entry: &str, args: &[&str]) -> Value {
    let result = run(entry, args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn declared_checks_cannot_supply_their_own_independent_score() {
    let data = report("tutorial/matchday/main.yaml", &[]);
    assert_eq!(data["declared"]["platforms"]["web"]["screens"], 2);
    assert!(data["declared"]["named_checks"].as_u64().unwrap() > 0);
    for key in ["counts", "total", "surfaces", "observations_passed"] {
        assert!(data.get(key).is_none());
    }
}

#[test]
fn preserve_occurrences_and_prioritize_stale_then_balance_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("register.tsv");
    let header = "surface\tgroup\targuments\treviewed_checks\n";
    let text = "one\ta\t-\t-\none\ta\t-\t-\ntwo\tb\t-\t-\nthree\tb\t-\toffline retired\nfour\tc\t-\toffline\n";
    fs::write(&path, format!("{header}{text}")).unwrap();
    let args = ["--surfaces", path.to_str().unwrap(), "--review-limit", "3"];
    let data = report("tutorial/matchday/main.yaml", &args);
    assert_eq!(data["surfaces"]["total"], 5);
    assert_eq!(data["surfaces"]["counts"]["mapped"], 1);
    assert_eq!(data["surfaces"]["counts"]["stale"], 1);
    assert_eq!(data["surfaces"]["rows"][3]["unknown_checks"][0], "retired");
    assert_eq!(data["review"][0]["record"], 4);
    assert_eq!(data["review"][1]["record"], 1);
    assert_eq!(data["review"][2]["record"], 3);
    assert_eq!(data["review"].as_array().unwrap().len(), 3);
    fs::write(&path, format!("{header}a\tg\t-\toffline offline\n")).unwrap();
    assert!(!run("tutorial/matchday/main.yaml", &args).status.success());
}

#[test]
fn evidence_attaches_only_to_named_cases() {
    let temp = tempfile::tempdir().unwrap();
    let entry = temp.path().join("main.yaml");
    let scope = temp.path().join("scope.yaml");
    let register = temp.path().join("coverage.tsv");
    let batch = temp.path().join("observations.json");
    fs::write(
        &entry,
        r#"format: idle-spec/0.1.1/product
product: {name: Sample, purpose: Preview an item., roles: {reader: A visitor.}}
features:
  catalog:
    goal: Inspect an item.
    flows:
      preview:
        as: reader
        story: Open the preview.
        steps: [{open: Select the item.}]
        checks: {title: Show the title., price: Show the price., stock: Show stock.}
"#,
    )
    .unwrap();
    fs::write(&scope, r#"product: Sample
revision: demo
cases:
  - id: heading
    group: catalog
    binding: {flow: preview, target: {kind: check, name: title, expect: Show the title., expected: true}}
  - id: pricing
    group: catalog
    binding: {flow: preview, target: {kind: check, name: price, expect: Show the price., expected: true}}
"#).unwrap();
    fs::write(&register, "surface\tgroup\targuments\treviewed_checks\npreview\tcatalog\t-\ttitle stock\npricing\tcatalog\t-\tprice\nsearch\tcatalog\t-\t-\n").unwrap();
    let entry = entry.to_str().unwrap();
    let scope = scope.to_str().unwrap();
    let digest = report(entry, &["--inventory", scope])["inventory_sha256"].clone();
    fs::write(
        &batch,
        serde_json::json!({
            "revision":"demo", "inventory_sha256":digest,
            "results":[{"id":"heading","actual":true,"evidence":"mock heading"}]
        })
        .to_string(),
    )
    .unwrap();
    let data = report(
        entry,
        &[
            "--surfaces",
            register.to_str().unwrap(),
            "--inventory",
            scope,
            "--observations",
            batch.to_str().unwrap(),
            "--review-limit",
            "0",
        ],
    );
    assert!(data["review"].as_array().unwrap().is_empty());
    assert_eq!(data["surfaces"]["total"], 3);
    assert_eq!(data["surfaces"]["records_with_case"], 2);
    assert_eq!(data["surfaces"]["counts"]["unmapped"], 1);
    assert_eq!(data["observations_passed"], 1);
    let rows = &data["surfaces"]["rows"];
    assert_eq!(rows[0]["cases"]["heading"], "passed");
    assert_eq!(rows[0]["checks_without_case"][0], "stock");
    assert_eq!(rows[1]["cases"]["pricing"], "unobserved");
}

#[test]
fn missing_binding_does_not_credit_a_different_flow() {
    let dir = tempfile::tempdir().unwrap();
    let scope = dir.path().join("scope.yaml");
    let register = dir.path().join("coverage.tsv");
    fs::write(
        &scope,
        r#"
product: Matchday
revision: demo
cases:
  - id: wrong-flow
    group: web
    binding:
      flow: absent
      target: {kind: check, name: offline, expect: Label the last score as reconnecting until a fresh read succeeds., expected: true}
"#,
    )
    .unwrap();
    fs::write(
        &register,
        "surface\tgroup\targuments\treviewed_checks\noffline\tweb\t-\toffline\n",
    )
    .unwrap();
    let data = report(
        "tutorial/matchday/main.yaml",
        &[
            "--inventory",
            scope.to_str().unwrap(),
            "--surfaces",
            register.to_str().unwrap(),
        ],
    );
    assert_eq!(data["counts"]["missing"], 1);
    assert_eq!(data["surfaces"]["records_with_case"], 0);
    assert_eq!(data["surfaces"]["records_with_unbound_check"], 1);
}
