use anyhow::Result;
use serde_json::{Value, json};
use spec::{Spec, parse_yaml};
use std::path::Path;

fn fixture() -> Value {
    parse_yaml(
        r#"
format: idle-spec/0.1.1/product
product:
  name: Catalog
  purpose: Look up products.
  roles: {reader: Reads products., staff: Maintains products.}
  checks: {isolate: Keep accounts separate.}
features:
  catalog:
    goal: Search for an item.
    checks: {current: Exclude expired products.}
    flows:
      find:
        as: reader
        story: Find items by name.
        inputs: {size: Count}
        returns: matches
        checks: {exact: Match the complete name.}
        steps:
          - matches: {perform: list, inputs: {limit: {input: size}}, expect: {check: bounded}}
          - refusal: {perform: list, expect: {error: blocked}}
        actions:
          list: {extends: search, with: [filter, page], checks: []}
          more: {extends: readable, with: [page]}
model:
  types:
    Count: {type: integer}
    Name: {type: string}
  action_templates:
    page:
      inputs: {limit: Count}
      checks: {bounded: The response contains at most limit entries.}
    filter:
      with: [page]
      inputs: {name: Name}
    readable:
      kind: query
      allow: [reader]
      result: 'Name[]'
      checks: {denied: A blocked account cannot read the catalog.}
      errors: {blocked: denied}
    search:
      extends: readable
      with: [page]
"#,
    )
    .unwrap()
}

fn compile(doc: Value) -> Result<Spec> {
    Spec::resolve(doc, Path::new("."))
}

#[test]
fn annotations_do_not_travel_through_extends_or_with() -> Result<()> {
    let mut doc = fixture();
    doc["model"]["action_templates"]["readable"]["lock"] = json!(true);
    doc["model"]["action_templates"]["page"]["note"] = json!("Keep this limit under review.");
    let spec = compile(doc.clone())?;
    assert_eq!(
        spec::protected_paths(spec.state()),
        [
            "/model/action_templates/page/note",
            "/model/action_templates/readable"
        ]
    );
    assert_eq!(spec.actions(), compile(fixture())?.actions());
    doc["model"]["action_templates"]["empty"] = json!({"lock":true,"note":"No fields yet."});
    assert!(compile(doc).is_err());
    Ok(())
}

#[test]
fn redis_measures_and_indexed_reads_share_only_the_right_checks() -> Result<()> {
    let spec = Spec::load(Path::new("tools/reuse/redis/main.yaml"))?;
    let actions = spec.actions();
    assert_eq!(
        actions["ARGET"]["checks"],
        json!(["wrong-type", "absent-position"])
    );
    assert_eq!(
        actions["ARLEN"]["checks"],
        json!(["length-includes-holes", "wrong-type", "absent-count"])
    );
    assert_eq!(
        actions["ARCOUNT"]["checks"],
        json!(["occupied-only", "wrong-type", "absent-count"])
    );
    assert_eq!(
        actions["ARGET"]["inputs"],
        json!({"key":"Key","index":"Index"})
    );
    assert_eq!(actions["ARCOUNT"]["inputs"], json!({"key":"Key"}));
    Ok(())
}

#[test]
fn inherited_signature_checks_and_errors_preserve_the_source() -> Result<()> {
    let spec = compile(fixture())?;
    let list = &spec.actions()["list"];
    assert_eq!(list["inputs"], json!({"limit":"Count", "name":"Name"}));
    assert_eq!(list["errors"]["blocked"], "denied");
    assert_eq!(spec.view()["flows"]["find"]["result"], "Name[]");
    assert_eq!(
        list["checks"],
        json!(["isolate", "current", "denied", "bounded"])
    );
    assert_eq!(
        spec.actions()["more"]["checks"],
        json!(["isolate", "current", "exact", "denied", "bounded"])
    );
    assert_eq!(
        spec.view()["checks"]["bounded"]["actions"],
        json!(["list", "more"])
    );
    let source = &spec.state()["features"]["catalog"]["flows"]["find"]["actions"]["list"];
    assert_eq!(source["extends"], "search");
    assert_eq!(source["with"], json!(["filter", "page"]));
    assert_eq!(
        spec.state()["model"]["action_templates"]["search"]["with"],
        json!(["page"])
    );
    let reloaded = compile(spec.state().clone())?;
    assert_eq!(spec.view(), reloaded.view());
    assert_eq!(spec.actions(), reloaded.actions());
    Ok(())
}

fn reject(pointer: &str, update: Value, fragment: &str) {
    let mut doc = fixture();
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    doc.pointer_mut(parent).unwrap()[key] = update;
    let err = compile(doc)
        .err()
        .unwrap_or_else(|| panic!("accepted {pointer}"));
    assert!(format!("{err:#}").contains(fragment), "{pointer}: {err:#}");
}

#[test]
fn misplaced_templates_point_to_the_model() {
    for path in ["/contracts", "/model/contracts", "/action_templates"] {
        reject(
            path,
            json!({"read":{"kind":"query"}}),
            &format!("Move {path} to /model/action_templates"),
        );
    }
}

#[test]
fn flows_cannot_inherit_or_call_templates() {
    let flow = "/features/catalog/flows/find";
    reject(&format!("{flow}/extends"), json!("readable"), "extends");
    reject(&format!("{flow}/with"), json!(["page"]), "with");
    reject(
        &format!("{flow}/steps"),
        json!([{"read":{"perform":"readable"}}]),
        "step action: unknown reference readable",
    );
    reject(
        &format!("{flow}/steps"),
        json!([{"read":{"use":"readable"}}]),
        "component flow: unknown reference readable",
    );
}

#[test]
fn invalid_graphs_and_silent_overrides_are_rejected() {
    reject(
        "/model/action_templates/unused",
        json!({"extends":"unknown"}),
        "unknown",
    );
    reject(
        "/model/action_templates/unused",
        json!({"inputs":{"n":"Missing"}}),
        "Missing",
    );
    reject(
        "/model/action_templates/page/with",
        json!(["filter"]),
        "cycle",
    );
    reject(
        "/model/action_templates/readable/extends",
        json!("search"),
        "cycle",
    );
    reject(
        "/model/action_templates/filter/with",
        json!(["search"]),
        "'with' accepts only",
    );
    reject(
        "/model/action_templates/filter/inputs/limit",
        json!("Name"),
        "conflicting inputs.limit",
    );
    reject(
        "/model/action_templates/search/errors",
        json!({"blocked":"bounded"}),
        "conflicting errors.blocked",
    );
    reject(
        "/model/action_templates/search/allow",
        json!(["reader", "staff"]),
        "conflicting allow",
    );
    reject(
        "/model/action_templates/search/kind",
        json!("command"),
        "conflicting kind",
    );
    reject(
        "/model/action_templates/search/result",
        json!("Name"),
        "conflicting result",
    );
    reject(
        "/model/action_templates/search/checks",
        json!({"exact":"Also exact."}),
        "Duplicate check",
    );
    reject(
        "/model/action_templates/page/checks/bounded",
        json!({"basis":"documented","expect":"Limit applies."}),
        "needs a source",
    );
    reject(
        "/model/action_templates/page/errors",
        json!({"bad":"exact"}),
        "failure check",
    );
    reject(
        "/model/action_templates/unused",
        json!({}),
        "empty action template",
    );
}

#[test]
fn effective_action_is_validated_at_every_call() {
    let list = "/features/catalog/flows/find/actions/list";
    reject(
        &format!("{list}/extends"),
        json!("missing"),
        "unknown action template",
    );
    reject(&format!("{list}/extends"), json!("page"), "effective kind");
    reject(
        &format!("{list}/changes"),
        json!([{"entity":"Product","from":null,"to":"new"}]),
        "query cannot change",
    );
    reject(
        "/features/catalog/flows/find/as",
        json!("staff"),
        "role staff",
    );
    reject(
        "/features/catalog/flows/find/inputs/size",
        json!("Name"),
        "Count",
    );
}

#[test]
fn visual_bindings_and_effects_survive_factoring() -> Result<()> {
    // Exercise both mechanisms against every checked-in visual package without
    // rewriting the original specs or changing presentation data.
    let mut products = 0;
    for entry in std::fs::read_dir("examples")? {
        let path = entry?.path().join("main.yaml");
        if !path.is_file() || spec::read_yaml(&path)?["platforms"].is_null() {
            continue;
        }
        let original = Spec::load(&path)?;
        let mut root = original.state().clone();
        let mut templates = json!({});
        for feature in root["features"].as_object_mut().unwrap().values_mut() {
            let Some(flows) = feature.get_mut("flows") else {
                continue;
            };
            for flow in flows.as_object_mut().unwrap().values_mut() {
                let Some(actions) = flow.get_mut("actions") else {
                    continue;
                };
                for (name, action) in actions.as_object_mut().unwrap() {
                    let record = action.as_object_mut().unwrap();
                    let kind = record.shift_remove("kind").unwrap();
                    templates[kind.as_str().unwrap()] = json!({"kind":kind});
                    record.insert("extends".into(), kind);
                    if let Some(inputs) = record.shift_remove("inputs") {
                        let part = format!("params.{name}");
                        templates[&part] = json!({"inputs":inputs});
                        record.insert("with".into(), json!([part]));
                    }
                }
            }
        }
        root["model"]["action_templates"] = templates;
        let compact = compile(root)?;
        assert_eq!(compact.actions(), original.actions(), "{}", path.display());
        assert_eq!(compact.view(), original.view(), "{}", path.display());
        products += 1;
    }
    assert_eq!(products, 10);
    Ok(())
}
