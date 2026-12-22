use serde_json::{Value, json};
use spec::{Spec, parse_yaml};
use std::path::Path;

fn example() -> Value {
    parse_yaml(
        r#"
format: idle-spec/0.1.1/product
product:
  name: Stock
  purpose: Track stock by shop.
  roles: {manager: Own a shop.}
  checks: {isolated: Each shop sees only its own stock.}
features:
  orders:
    goal: Reorder items.
    flows:
      order:
        as: manager
        story: Find the first low item and order more.
        inputs: {id: Shop, request: Request}
        returns: submit
        steps:
          - list: {use: low, inputs: {shop: {input: id}}, expect: {check: isolated}}
          - submit:
              perform: restock
              inputs:
                sku: {step: list, path: /0/s~1k~0u}
                qty: {input: request, path: /count}
              expect: {result: true}
          - retry: {perform: restock, when: On duplicate submission., expect: {error: duplicate}}
        checks: {once: One order per request.}
        actions:
          restock:
            kind: command
            inputs: {shop: Shop, sku: Sku, qty: Qty, request: Request}
            result: Flag
            errors: {duplicate: once}
            changes:
              - entity: Item
                target: {keys: {shop: {input: shop}, sku: {input: sku}}}
                field: count
                increment: {input: request, path: /count}
              - {entity: Item, field: count, decrement: {input: qty}}
              - {entity: Item, field: count, set: {input: qty}}
              - {entity: Item, field: related, add: {input: sku}}
              - {entity: Item, field: related, remove: {input: sku}}
      low:
        as: manager
        story: List low stock.
        inputs: {shop: Shop}
        returns: fetch
        steps:
          - fetch: {use: inventory, expect: {result: [{s/k~u: item}]}}
          - view: Inspect the list.
      inventory:
        as: manager
        story: See shop stock.
        returns: search
        steps:
          - search: {perform: find, expect: {success: true}}
        actions:
          find: {kind: query, result: 'Item[]'}
model:
  types:
    Shop: {type: string}
    Sku: {type: string}
    Flag: {type: boolean}
    Qty: {type: integer}
    Request: {type: object, properties: {count: {$ref: '#/$defs/Qty'}}}
    Item:
      allOf:
        - {$ref: '#/$defs/Request'}
        - type: object
          properties:
            shop: {$ref: '#/$defs/Shop'}
            s/k~u: {$ref: '#/$defs/Sku'}
            sku: {$ref: '#/$defs/Sku'}
            related: {type: array, items: {$ref: '#/$defs/Sku'}}
  storage:
    resources: [Item]
    keys: {Item: [shop, sku]}
"#,
    )
    .unwrap()
}

fn compile(doc: Value) -> anyhow::Result<Spec> {
    Spec::resolve(doc, Path::new("."))
}

fn invalid(cases: &[(&str, Value, &str)]) {
    for (path, value, expected) in cases {
        let mut doc = example();
        let root = &mut doc["features"]["orders"]["flows"];
        let (parent, key) = path.rsplit_once('/').unwrap();
        root.pointer_mut(parent).unwrap()[key] = value.clone();
        let error = compile(doc)
            .err()
            .unwrap_or_else(|| panic!("accepted {path} = {value}"));
        assert!(format!("{error:#}").contains(expected), "{path}: {error:#}");
    }
}

#[test]
fn inferred_exports_survive_a_portable_round_trip() -> anyhow::Result<()> {
    let spec = compile(example())?;
    assert_eq!(spec.view()["flows"]["low"]["result"], "Item[]");
    assert_eq!(spec.view()["flows"]["order"]["result"], "Flag");
    assert!(
        spec.state()["features"]["orders"]["flows"]["order"]
            .get("result")
            .is_none()
    );
    assert_eq!(compile(spec.state().clone())?.view(), spec.view());
    assert_eq!(
        spec.actions()["restock"]["checks"],
        json!(["isolated", "once"])
    );
    Ok(())
}

#[test]
fn named_outputs_cross_forward_flow_calls_and_keep_their_selected_types() -> anyhow::Result<()> {
    let mut doc = example();
    let flows = &mut doc["features"]["orders"]["flows"];
    let low = &mut flows["low"];
    low.as_object_mut().unwrap().shift_remove("returns");
    low["outputs"] = json!({
        "first": {"step":"fetch", "path":"/0/s~1k~0u"},
        "shop": {"input":"shop"}
    });
    flows["order"]["steps"][0]["list"]["expect"] = json!({"result":{"first":"A", "shop":"NY"}});
    flows["order"]["steps"][1]["submit"]["inputs"]["sku"] = json!({"step":"list","path":"/first"});
    flows["delegate"] = json!({
        "as":"manager", "story":"Get the same result.", "returns":"find",
        "steps":[{"find":{"use":"low"}}]
    });
    let spec = compile(doc.clone())?;
    let result = &spec.view()["flows"]["delegate"]["result"];
    assert_eq!(result["properties"]["first"]["$ref"], "#/$defs/Sku");
    assert_eq!(result["properties"]["shop"]["$ref"], "#/$defs/Shop");
    assert_eq!(result["required"], json!(["first", "shop"]));
    assert_eq!(spec.view(), compile(spec.state().clone())?.view());
    for (path, value, message) in [
        ("/low/returns", json!("fetch"), "/low"),
        ("/low/outputs/first", json!({"step":"view"}), "no result"),
        (
            "/low/outputs/first",
            json!({"step":"fetch","path":"/0/other"}),
            "Unknown field",
        ),
        (
            "/low/steps/0/fetch/when",
            json!("If available."),
            "conditional step",
        ),
        (
            "/low/steps/0/fetch/expect",
            json!({"success":false}),
            "no result",
        ),
        (
            "/order/steps/0/list/expect",
            json!({"result":{"shop":"NY"}}),
            "invalid expected result",
        ),
        (
            "/order/steps/1/submit/inputs/sku/path",
            json!("/shop"),
            "expected Sku",
        ),
    ] {
        let mut bad = doc.clone();
        let (base, key) = path.rsplit_once('/').unwrap();
        bad["features"]["orders"]["flows"]
            .pointer_mut(base)
            .unwrap()[key] = value;
        let err = compile(bad).err().expect("invalid named output");
        assert!(format!("{err:#}").contains(message), "{path}: {err:#}");
    }
    Ok(())
}

#[test]
fn references_have_local_scope_and_known_types() {
    let arg = "/order/steps/1/submit/inputs/sku";
    invalid(&[
        ("/order/inputs/id", json!("Missing"), "domain type"),
        (
            "/order/steps/0/list/inputs",
            json!({"unknown":{"input":"id"}}),
            "argument",
        ),
        (arg, json!({"input":"missing"}), "unknown reference"),
        (arg, json!({"input":"id"}), "expected Sku"),
        (arg, json!({"step":"retry"}), "no earlier call"),
        (arg, json!({"step":"search"}), "no earlier call"),
        (
            arg,
            json!({"step":"list","path":"/01/sku"}),
            "canonical index",
        ),
        (arg, json!({"step":"list","path":"/0/x"}), "Unknown field"),
        (
            arg,
            json!({"step":"list","path":"/0/count"}),
            "expected Sku",
        ),
        ("/order/returns", json!("unknown"), "unknown step"),
        ("/order/returns", json!("retry"), "conditional step"),
        ("/low/returns", json!("view"), "no result"),
        (
            "/order/steps/0/list/when",
            json!("Only when visible."),
            "same guard",
        ),
        (
            "/order/steps/0/list/expect",
            json!({"success":false}),
            "no result",
        ),
        (
            "/order/steps/1/submit/expect",
            json!({"error":"duplicate"}),
            "no result",
        ),
    ]);
}

#[test]
fn literal_arguments_use_the_callee_schema_and_preserve_explicit_null() -> anyhow::Result<()> {
    let qty = "/order/steps/1/submit/inputs/qty";
    invalid(&[
        (qty, json!({"value":null}), "invalid argument for Qty"),
        (qty, json!({"value":"1"}), "invalid argument for Qty"),
        (
            "/order/steps/0/list/inputs/shop",
            json!({"value":1}),
            "invalid argument for Shop",
        ),
        (
            "/order/steps/1/submit/inputs/request",
            json!({"value":{"count":false}}),
            "invalid argument for Request",
        ),
    ]);
    let mut doc = example();
    doc["model"]["types"]["Shop"] = json!({"type":["string","null"]});
    let inputs = &mut doc["features"]["orders"]["flows"]["order"]["steps"][1]["submit"]["inputs"];
    inputs["request"] = json!({"value":{"count":2}});
    inputs["shop"] = json!({"value":null});
    let spec = compile(doc.clone())?;
    let args = &spec.view()["flows"]["order"]["steps"][1]["inputs"];
    assert_eq!(args["shop"], json!({"value":null}));
    assert_eq!(compile(spec.state().clone())?.view(), spec.view());
    for extra in [
        json!({"input":"id"}),
        json!({"path":"/count"}),
        json!({"step":"list"}),
    ] {
        let mut mixed = doc.clone();
        mixed["features"]["orders"]["flows"]["order"]["steps"][1]["submit"]["inputs"]["shop"]
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert!(compile(mixed).is_err());
    }
    Ok(())
}

#[test]
fn outcomes_are_local_and_validate_even_null() -> anyhow::Result<()> {
    let retry = "/order/steps/2/retry/expect";
    invalid(&[
        (retry, json!({"check":"missing"}), "check"),
        (retry, json!({"error":"once"}), "error"),
        (retry, json!({"result":null}), "invalid expected result"),
        (
            "/low/steps/0/fetch/expect",
            json!({"result":[{"count":false}]}),
            "invalid expected result",
        ),
        (
            "/order/steps/0/list/expect",
            json!({"check":"once"}),
            "unknown reference",
        ),
    ]);
    let mut d = example();
    d["model"]["types"]["Flag"] = json!({"type":["boolean","null"]});
    d["features"]["orders"]["flows"]["order"]["steps"][2]["retry"]["expect"] =
        json!({"result":null});
    compile(d)?;
    Ok(())
}

#[test]
fn keys_and_operands_must_match_storage() {
    let target = "/order/actions/restock/changes/0/target";
    invalid(&[
        (target, json!({"input":"sku"}), "Composite target"),
        (
            target,
            json!({"keys":{"sku":{"input":"sku"}}}),
            "Incomplete target",
        ),
        (
            target,
            json!({"keys":{"sku":{"input":"shop"},"shop":{"input":"shop"}}}),
            "Invalid target type",
        ),
        (
            "/order/actions/restock/changes/0/increment",
            json!({"input":"shop"}),
            "Invalid increment",
        ),
        (
            "/order/actions/restock/changes/1/field",
            json!("related"),
            "Invalid decrement",
        ),
        (
            "/order/actions/restock/changes/2/set",
            json!({"input":"sku"}),
            "Invalid set",
        ),
        (
            "/order/actions/restock/changes/3/add",
            json!({"input":"shop"}),
            "Invalid add",
        ),
        (
            "/order/actions/restock/changes/4/field",
            json!("count"),
            "Invalid remove",
        ),
    ]);
}

#[test]
fn shape_rejects_mixed_forms() {
    invalid(&[
        (
            "/order/steps/0/list/expect",
            json!({"success":true,"result":[]}),
            "/features/orders/flows/",
        ),
        (
            "/order/steps/1/submit/inputs/sku",
            json!({"input":"id","step":"list"}),
            "/features/orders/flows/",
        ),
        (
            "/order/steps/1/submit/inputs/sku/path",
            json!("/~2"),
            "/features/orders/flows/",
        ),
        (
            "/low/steps/1/view",
            json!({"intent":"Observe","expect":{"success":true}}),
            "/features/orders/flows/",
        ),
        (
            "/order/actions/restock/changes/0/set",
            json!({"input":"qty"}),
            "/features/orders/flows/",
        ),
    ]);
}

#[test]
fn reference_keywords_in_data_and_property_names_are_literal() -> anyhow::Result<()> {
    let mut doc = example();
    doc["model"]["types"]["SchemaProps"] = json!({
        "type":"object", "properties":{"$ref":{"type":"string"}},
        "examples":[{"$ref":"literal field value"}]
    });
    compile(doc.clone())?;
    doc["model"]["types"]["SchemaProps"]["properties"]["$ref"] =
        json!({"$ref":"https://example.org/schema"});
    let err = compile(doc).err().expect("external schema accepted");
    assert!(format!("{err:#}").contains("must be local"));
    Ok(())
}

#[test]
fn guards_and_unexported_children() -> anyhow::Result<()> {
    let mut doc = example();
    let flows = &mut doc["features"]["orders"]["flows"];
    let order = &mut flows["order"];
    order.as_object_mut().unwrap().shift_remove("returns");
    order["steps"][0]["list"]["when"] = json!("Low stock.");
    order["steps"][1]["submit"]["when"] = json!("Low stock.");
    compile(doc)?;
    let mut doc = example();
    doc["features"]["orders"]["flows"]["low"]
        .as_object_mut()
        .unwrap()
        .shift_remove("returns");
    let error = compile(doc).err().expect("implicit flow export");
    assert!(format!("{error:#}").contains("no result from list"));
    Ok(())
}

#[test]
fn single_key_operand_and_legacy_changes_can_coexist() -> anyhow::Result<()> {
    let mut doc = example();
    doc["model"]["storage"] = json!({"resources":["Item"], "key":"sku"});
    let changes = &mut doc["features"]["orders"]["flows"]["order"]["actions"]["restock"]["changes"];
    changes[0]["target"] = json!({"input":"sku"});
    changes.as_array_mut().unwrap().push(json!({
        "entity":"Item","target":{"input":"sku"},"field":"count","from":1,"to":2
    }));
    compile(doc.clone())?;
    doc["features"]["orders"]["flows"]["order"]["actions"]["restock"]["changes"][0]["target"] =
        json!({"input":"shop"});
    let error = compile(doc).err().expect("wrong simple key");
    assert!(format!("{error:#}").contains("Invalid target type for Item.sku"));
    Ok(())
}

#[test]
fn visual_and_library_results_are_checked_at_their_consumers() -> anyhow::Result<()> {
    for (product, path, replacement, consumer) in [
        (
            "tutorial/matchday",
            "/features/live-scores/flows/open-from-board/steps/1/open/inputs/match/path",
            "/0/score",
            "open-from-board.open.match",
        ),
        (
            "examples/pandas",
            "/features/prepare-orders/flows/parse-dates/actions/parseOrderDates/result",
            "Flag",
            "report-orders.deduplicate.orders",
        ),
        (
            "examples/pandas",
            "/features/prepare-orders/flows/parse-dates/actions/parseOrderDates/inputs/orders",
            "Text",
            "parse-dates.convert.orders",
        ),
    ] {
        let spec = Spec::load(&Path::new(product).join("main.yaml"))?;
        let mut doc = spec.state().clone();
        *doc.pointer_mut(path).unwrap() = json!(replacement);
        let error = compile(doc).err().expect("incompatible type accepted");
        assert!(format!("{error:#}").contains(consumer), "{error:#}");
    }
    Ok(())
}

#[test]
fn reviewed_boundaries_are_part_of_the_typed_calls() -> anyhow::Result<()> {
    let load = |product: &str| Spec::load(&Path::new("examples").join(product).join("main.yaml"));
    let redis = load("redis")?;
    let steps = &redis.view()["flows"]["compare-zero-deadlines"]["steps"];
    for (index, comparison, reply) in [(0, "GT", 0), (2, "LT", 1)] {
        assert_eq!(steps[index]["inputs"]["seconds"], json!({"value":0}));
        assert_eq!(steps[index]["inputs"]["comparison"]["value"], comparison);
        assert_eq!(steps[index]["expect"]["result"], reply);
    }
    assert_eq!(redis.view()["types"]["Seconds"]["minimum"], 1);
    let mut doc = redis.state().clone();
    doc["features"]["manage-keyspace"]["flows"]["compare-zero-deadlines"]["steps"][0]["later"]["inputs"]
        ["comparison"] = json!({"value":"invalid"});
    assert!(compile(doc).is_err());

    let runner = load("github-actions-runner")?;
    let steps = &runner.view()["flows"]["reuse-workspace"]["steps"];
    for (i, mode) in [json!(null), json!("unknown")].iter().enumerate() {
        assert_eq!(steps[i]["perform"], "prepareWorkspace");
        assert_eq!(steps[i]["inputs"]["clean"], json!({"value":mode}));
        assert_eq!(steps[i]["expect"]["check"], "preserve-workspace");
    }
    let compose = load("docker-compose")?;
    let cases = &compose.view()["flows"]["validate-wait-timeout"]["steps"];
    assert_eq!(cases[0]["inputs"]["wait-timeout"]["value"], -1);
    assert_eq!(cases[0]["expect"]["error"], "negative_wait_timeout");
    assert_eq!(cases[1]["inputs"]["wait-timeout"]["value"], 0);
    assert_eq!(cases[1]["expect"]["success"], true);
    let conflicts = &compose.view()["flows"]["prioritize-up-conflicts"]["steps"];
    for (i, timeout, error) in [(0, -1, "negative_wait_timeout"), (1, 0, "attached_wait")] {
        let inputs = &conflicts[i]["inputs"];
        assert_eq!(inputs["wait-timeout"]["value"], timeout);
        assert_eq!(inputs["wait"]["value"], true);
        assert_eq!(inputs["attach"]["value"], json!(["web"]));
        assert_eq!(inputs["force-recreate"]["value"], true);
        assert_eq!(inputs["no-recreate"]["value"], true);
        assert_eq!(conflicts[i]["expect"]["error"], error);
    }
    Ok(())
}

#[test]
fn failed_joins_cannot_export_and_namespace_keys_cannot_swap() -> anyhow::Result<()> {
    let mut doc = Spec::load(Path::new("examples/pandas/main.yaml"))?
        .state()
        .clone();
    let flow = &mut doc["features"]["select-and-align"]["flows"]["reject-duplicate-account"];
    assert_eq!(flow["steps"][0]["join"]["expect"]["error"], "MergeError");
    flow["returns"] = json!("join");
    let err = compile(doc).err().expect("exported a failed join");
    assert!(format!("{err:#}").contains("no result"), "{err:#}");

    let k8s = Spec::load(Path::new("examples/kubernetes/main.yaml"))?;
    assert_eq!(
        k8s.view()["flows"]["wait-for-scale"]["steps"][0]["expect"]["check"],
        "scale-wait"
    );
    let mut doc = k8s.state().clone();
    let action = &mut doc["features"]["roll-out-services"]["flows"]["update-template"]["actions"]["patchTemplate"];
    action["changes"][0]["target"]["keys"] =
        json!({"namespace":{"input":"name"},"name":{"input":"namespace"}});
    let err = compile(doc).err().expect("swapped key fields");
    assert!(
        format!("{err:#}").contains("Invalid target type for Deployment.namespace"),
        "{err:#}"
    );
    Ok(())
}

#[test]
fn reviewed_error_codes_and_inventory_links_resolve() -> anyhow::Result<()> {
    use std::collections::BTreeSet;
    for product in [
        "docker-compose",
        "redis",
        "pandas",
        "kubernetes",
        "github-actions-runner",
    ] {
        let path = Path::new("examples").join(product);
        let spec = Spec::load(&path.join("main.yaml"))?;
        let mut errors = BTreeSet::new();
        for (name, action) in spec.actions().as_object().unwrap() {
            if let Some(codes) = action["errors"].as_object() {
                errors.extend(codes.keys().map(|code| (name.as_str(), code.as_str())));
            }
        }
        for flow in spec.view()["flows"].as_object().unwrap().values() {
            for step in flow["steps"].as_array().unwrap() {
                if let Some(code) = step["expect"]["error"].as_str() {
                    errors.remove(&(step["perform"].as_str().unwrap(), code));
                }
            }
        }
        assert!(
            errors.is_empty(),
            "{product} error cases missing {errors:?}"
        );
        let data = std::fs::read_to_string(path.join("coverage.tsv"))?;
        let mut seen = BTreeSet::new();
        for line in data.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 4, "{line}");
            assert!(seen.insert(fields[0]), "duplicate inventory entry {line}");
            for check in fields[3].split_whitespace().filter(|key| *key != "-") {
                assert!(
                    spec.view()["checks"].get(check).is_some(),
                    "{product} missing {check}"
                );
            }
        }
        assert!(!seen.is_empty());
    }
    Ok(())
}

#[test]
fn direct_links_survive_indexing_and_require_one_kind_per_link() -> anyhow::Result<()> {
    let mut doc = example();
    let links = json!([
        "https://issues.example/stock/37",
        {"url":"https://design.example/stock?mode=review#restock","title":"Restock dialog"},
        {"url":"http://[::1]:8080/stock.png"},
        {"code":"https://example.org/stock.rs#L15-L20"},
        {"test":"https://example.org/check.rs#L99"},
        "local/screenshot.png",
        "README.md",
        {"title":"Stock policy","url":"./docs/stock%20policy.md?view=review#restock"},
        {"code":"../local.go"},
        {"code":"../../src/stock.rs#L15-L20"},
        {"test":"tests/stock.rs#L99"}
    ]);
    let feature = &mut doc["features"]["orders"];
    feature["links"] = links.clone();
    let flow = &mut feature["flows"]["order"];
    flow["links"] = links.clone();
    flow["steps"][1]["submit"]["links"] = links.clone();
    flow["checks"]["once"] = json!({"expect":"One order per request.","links":links});
    flow["actions"]["restock"]["links"] = links.clone();
    flow["actions"]["restock"]["changes"][0]["links"] = links.clone();
    let spec = compile(doc.clone())?;
    assert_eq!(spec.state()["features"]["orders"]["links"], links);
    assert_eq!(spec.view()["features"]["orders"]["links"], links);
    assert_eq!(spec.view()["flows"]["order"]["links"], links);
    assert_eq!(spec.view()["flows"]["order"]["steps"][1]["links"], links);
    assert_eq!(spec.view()["checks"]["once"]["links"], links);
    assert_eq!(spec.actions()["restock"]["links"], links);
    assert_eq!(spec.actions()["restock"]["changes"][0]["links"], links);
    assert_eq!(compile(spec.state().clone())?.view(), spec.view());
    for bad in [
        json!([]),
        json!([""]),
        json!(["/local/screenshot.png"]),
        json!(["//example.org/image.png"]),
        json!(["#fragment"]),
        json!(["?query"]),
        json!([{"url":"docs/invalid path.md"}]),
        json!([{"title":" ","url":"./stock.md"}]),
        json!([{"code":r"..\local.go"}]),
        json!([{"code":"C:/work/local.go"}]),
        json!([{"test":"tests/bad%XX.rs"}]),
        json!([{"test":"ftp://example.org/tests.go"}]),
        json!(["https://#frame"]),
        json!([{"url":"https://:8080/board"}]),
        json!(["https://user@/board"]),
        json!(["https://example.org/invalid path"]),
        json!([{"url":"file:///screenshot.png"}]),
        json!([{"url":"https://example.org/a","title":" "}]),
        json!([{"url":"https://example.org/a","title":"First\nSecond"}]),
        json!([{"url":"https://example.org/a","code":"https://example.org/b"}]),
        json!([{"url":"../guide.md","test":"../stock.rs"}]),
        json!([{"code":"https://example.org/a","test":"https://example.org/b"}]),
        json!([{"path":"https://example.org/c"}]),
    ] {
        doc["features"]["orders"]["links"] = bad.clone();
        assert!(compile(doc.clone()).is_err(), "accepted {bad}");
    }
    Ok(())
}
