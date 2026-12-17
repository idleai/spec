use serde_json::{Value, json};
use spec::{Spec, parse_yaml};
use std::path::Path;

fn example() -> Value {
    parse_yaml(
        r#"
format: spec/product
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
          - fetch: {use: inventory, expect: {result: []}}
          - view: Inspect the list.
      inventory:
        as: manager
        story: See shop stock.
        returns: search
        steps:
          - search: {perform: find, expect: {success: true}}
        actions:
          find: {kind: query, result: 'Item[]'}
includes:
  model:
    document:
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
    d["includes"]["model"]["document"]["types"]["Flag"] = json!({"type":["boolean","null"]});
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
            "",
        ),
        (
            "/order/steps/1/submit/inputs/sku",
            json!({"input":"id","step":"list"}),
            "",
        ),
        ("/order/steps/1/submit/inputs/sku/path", json!("/~2"), ""),
        (
            "/low/steps/1/view",
            json!({"intent":"Observe","expect":{"success":true}}),
            "",
        ),
        (
            "/order/actions/restock/changes/0/set",
            json!({"input":"qty"}),
            "",
        ),
    ]);
}

#[test]
fn reference_keywords_in_data_and_property_names_are_literal() -> anyhow::Result<()> {
    let mut doc = example();
    doc["includes"]["model"]["document"]["types"]["SchemaProps"] = json!({
        "type":"object", "properties":{"$ref":{"type":"string"}},
        "examples":[{"$ref":"literal field value"}]
    });
    compile(doc.clone())?;
    doc["includes"]["model"]["document"]["types"]["SchemaProps"]["properties"]["$ref"] =
        json!({"$ref":"https://example.org/schema"});
    let err = compile(doc).err().expect("external schema accepted");
    assert!(format!("{err:#}").contains("must be local"));
    Ok(())
}
