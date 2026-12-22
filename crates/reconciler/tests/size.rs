use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn compare(entry: &Path, base: &Path) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_spec-reconciler"))
        .arg("size")
        .arg(entry)
        .arg("--baseline")
        .arg(base)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn size_ignores_unrelated_files_and_only_credits_equivalent_specs() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("before.yaml");
    let new = dir.path().join("main.yaml");
    let model = "types: {Count: {type: integer}}\n";
    let product = r#"format: idle-spec/0.1.1/product
product: {name: Café, purpose: Serve coffee., roles: {guest: A visitor.}}
model: {file: types.yaml}
features:
  order:
    goal: Place an order.
    flows:
      buy:
        as: guest
        story: Order coffee.
        steps: [{select: Choose a drink.}]
        checks: {ready: Serve the selected drink.}
"#;
    fs::write(dir.path().join("types.yaml"), model).unwrap();
    fs::write(dir.path().join("notes.yaml"), "unrelated").unwrap();
    fs::write(&old, format!("# note\n{product}")).unwrap();
    fs::write(&new, product).unwrap();
    let report = compare(&new, &old);
    assert_eq!(report["product"]["yaml_bytes"], product.len() + model.len());
    assert_eq!(report["product"]["documents"], 2);
    assert_eq!(report["yaml_bytes_saved"], 7);
    assert!(report["product"]["gzip_bytes"].as_u64().unwrap() > 0);
    assert!(report["median_peer_yaml_bytes_per_flow"].is_null());
    fs::write(&new, product.split("        checks:").next().unwrap()).unwrap();
    let changed = compare(&new, &old);
    assert_eq!(changed["same_resolved_spec"], false);
    assert!(changed.get("yaml_bytes_saved").is_none());
}

#[test]
fn size_accepts_visual_and_nonvisual_products() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let result = Command::new(env!("CARGO_BIN_EXE_spec-reconciler"))
        .arg("size")
        .arg(dir.join("tests/fixtures/desk-booking/main.yaml"))
        .arg("--peer")
        .arg(dir.join("examples/redis/main.yaml"))
        .arg("--peer")
        .arg(dir.join("examples/pandas/main.yaml"))
        .output()
        .unwrap();
    assert!(result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["product"]["documents"], 4);
    assert_eq!(report["peers"][0]["documents"], 2);
    let mean = report["peers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["yaml_bytes_per_flow"].as_f64().unwrap())
        .sum::<f64>()
        / 2.;
    assert!((report["median_peer_yaml_bytes_per_flow"].as_f64().unwrap() - mean).abs() < 1e-8);
}
