use anyhow::Result;
use serde_json::{Value, json};
use spec::{Spec, protected_paths};
use std::path::Path;

fn fixture() -> Result<Value> {
    Ok(
        Spec::load(Path::new("tests/fixtures/desk-booking/main.yaml"))?
            .state()
            .clone(),
    )
}

#[test]
fn locks_follow_ownership_and_ignore_payload_keys() -> Result<()> {
    let mut doc = fixture()?;
    doc["model"]["notes"] = json!({"lock":true, "note":"Data supplied by the product."});
    doc["model"]["types"]["Payload"] =
        json!({"type":"object","properties":{"lock":{"type":"boolean"}}});
    doc["features"]["reserve"]["checks"]["limit"] =
        json!({"expect":"One desk per member.","metric":{"lock":true,"note":"Measurement label."}});
    assert!(protected_paths(&doc).is_empty());

    doc["product"]["note"] = json!("Ask the office manager.");
    doc["features"]["reserve"]["flows"]["book-desk"]["lock"] = json!(true);
    doc["features"]["reserve"]["flows"]["read-booking"]["note"] = json!("Shared with release.");
    doc["features"]["release"]["lock"] = json!(true);
    doc["features"]["release"]["flows"]["cancel-booking"]["lock"] = json!(false);
    doc["platforms"]["web"]["document"]["screens"]["map"]["lock"] = json!(true);
    let spec = Spec::resolve(doc.clone(), Path::new("."))?;
    assert_eq!(spec.state(), &doc);
    assert_eq!(
        protected_paths(spec.state()),
        [
            "/product/note",
            "/features/reserve/flows/book-desk",
            "/features/reserve/flows/read-booking/note",
            "/features/release",
            "/platforms/web/document/screens/map",
        ]
    );
    assert_eq!(spec.view()["features"]["release"]["lock"], true);
    assert!(spec.view()["flows"]["read-booking"].get("lock").is_none());
    doc["product"]["lock"] = json!(true);
    assert_eq!(protected_paths(&doc), [""]);
    Ok(())
}

#[test]
fn annotations_are_optional_and_limited_to_reviewable_declarations() -> Result<()> {
    let doc = fixture()?;
    assert!(protected_paths(&doc).is_empty());
    for (parent, key, value) in [
        ("/product", "lock", json!("true")),
        ("/features/release", "note", json!("   ")),
        (
            "/features/reserve/flows/book-desk/steps/1/confirm",
            "lock",
            json!(true),
        ),
        (
            "/features/reserve/flows/book-desk/actions/reserveDesk",
            "note",
            json!("Detail."),
        ),
        (
            "/platforms/web/document/screens/map/controls/0",
            "lock",
            json!(false),
        ),
    ] {
        let mut bad = doc.clone();
        bad.pointer_mut(parent).unwrap()[key] = value;
        assert!(
            Spec::resolve(bad, Path::new(".")).is_err(),
            "{parent}/{key}"
        );
    }
    Ok(())
}
