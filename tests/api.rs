use anyhow::Result;
use serde_json::{Value, json};
use spec::{Fields, Spec, parse_yaml};
use std::{fs, path::Path, process::Command};

fn compile(doc: Value) -> Result<Spec> {
    Spec::resolve(doc, Path::new("."))
}

fn catalog() -> Value {
    parse_yaml(
        r#"
format: idle-spec/0.1.1/product
version: "2026.05-preview.3"
product:
  name: Library
  purpose: Find books.
  roles: {reader: Reads books.}
  revision: 7
features:
  catalog:
    goal: Find a title by ID.
    flows:
      title:
        as: reader
        story: Read the title.
        inputs: {id: Id}
        returns: read
        errors: {missing: {check: hidden, type: Problem}}
        checks: {hidden: Return the same error for an unavailable book.}
        api: {ref: books.v1/title.read}
        steps:
          - read: {perform: lookup, inputs: {id: {input: id}}}
        actions:
          lookup:
            extends: readable
            api: {ref: books.v1/title.read}
      view:
        as: reader
        story: Select a title and check an unavailable book.
        steps:
          - match: {use: title, inputs: {id: {value: a}}, expect: {result: Paper}}
          - miss: {use: title, expect: {error: missing, payload: {message: Gone}}}
apis:
  books.v1:
    operations:
      title.read:
        http:
          method: GET
          path: /books/{key}/title
          parameters: {id: {in: path, name: key}}
          responses:
            "200": {result: true}
            "404": {error: missing}
model:
  types:
    Id: {type: string, minLength: 1}
    Title: {type: string}
    Problem: {type: object, required: [message], properties: {message: {type: string}}}
  action_templates:
    readable:
      kind: query
      inputs: {id: {type: Id, required: true}}
      result: Title
      errors: {missing: {check: absent, type: Problem}}
      checks: {absent: Report a missing title.}
      note: Use this signature for each lookup.
"#,
    )
    .unwrap()
}

fn reject(mut doc: Value, path: &str, value: Value, expected: &str) {
    let (base, key) = path.rsplit_once('/').unwrap();
    doc.pointer_mut(base).unwrap()[key] = value;
    let err = compile(doc)
        .err()
        .unwrap_or_else(|| panic!("accepted {path}"));
    assert!(format!("{err:#}").contains(expected), "{path}: {err:#}");
}

#[test]
fn shared_route_resolves_through_an_action_template_and_keeps_both_check_mappings() -> Result<()> {
    let spec = compile(catalog())?;
    assert_eq!(spec.version(), Some("2026.05-preview.3"));
    assert_eq!(spec.view()["version"], spec.state()["version"]);
    assert_eq!(spec.state()["product"]["revision"], 7);
    assert_eq!(
        spec::protected_paths(spec.state()),
        ["/version", "/model/action_templates/readable/note"]
    );
    let op = &spec.apis()["books.v1"]["operations"]["title.read"];
    assert_eq!(op["targets"][0]["errors"]["missing"], "hidden");
    assert_eq!(op["targets"][1]["action"], "lookup");
    assert_eq!(op["targets"][1]["errors"]["missing"], "absent");
    assert_eq!(op["targets"][1]["checks"], json!(["hidden", "absent"]));
    assert_eq!(op["calls"].items().len(), 3);
    assert_eq!(
        op["calls"][0],
        json!({"feature":"catalog","flow":"title","step":"read","perform":"lookup"})
    );
    assert_eq!(
        op["calls"][1],
        json!({"feature":"catalog","flow":"view","step":"match","use":"title"})
    );
    let doc = spec.openapi("books.v1")?;
    assert_eq!(doc["info"]["version"], "2026.05-preview.3");
    assert_eq!(doc["paths"].obj().len(), 1);
    let route = &doc["paths"]["/books/{key}/title"]["get"];
    assert_eq!(route["operationId"], "title.read");
    assert_eq!(route["x-idle-calls"], op["calls"]);
    assert_eq!(route["parameters"][0]["name"], "key");
    assert_eq!(
        route["responses"]["404"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Problem"
    );
    assert_eq!(compile(spec.state().clone())?.apis(), spec.apis());
    Ok(())
}

#[test]
fn inline_and_root_targets_have_the_same_surface_and_portable_source_keeps_placement() -> Result<()>
{
    let original = Spec::load(Path::new("tutorial/matchday/main.yaml"))?;
    let mut source = original.state().clone();
    let flow = &mut source["features"]["reconnect"]["flows"]["sync-match"];
    let inline = flow.as_object_mut().unwrap().shift_remove("api").unwrap();
    source["apis"]["scores"]["operations"]["sync"] =
        json!({"use":"sync-match","http":inline["http"]});
    source["apis"]["scores"]["operations"]["publish"]["perform"] = json!("publishScore");
    let from_root = compile(source.clone())?;
    assert_eq!(from_root.state(), &source);
    assert_eq!(from_root.actions(), original.actions());
    assert_eq!(from_root.view(), original.view());
    let surface = original.api_surface()?;
    assert_eq!(surface["version"], "1.1.0");
    assert_eq!(
        surface["apis"]["scores"]["operations"]["sync"]["calls"]
            .items()
            .len(),
        4
    );
    assert!(surface["$defs"].has("Goals"));
    assert!(!surface["$defs"].has("Match"));

    let temp = tempfile::tempdir()?;
    let out = temp.path().join("project");
    original.project(&out)?;
    let index: Value = serde_json::from_slice(&fs::read(out.join("shared/apis.json"))?)?;
    assert_eq!(index, *original.apis());
    assert_eq!(
        Spec::load(&out.join("state.yaml"))?.state(),
        original.state()
    );
    Ok(())
}

#[test]
fn cli_projects_named_outputs_typed_errors_and_optional_parameters_in_both_dialects() -> Result<()>
{
    let run = |command: &str| -> Result<Value> {
        let result = Command::new(env!("CARGO_BIN_EXE_spec"))
            .args([command, "tutorial/matchday"])
            .output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(serde_json::from_slice(&result.stdout)?)
    };
    let open = run("openapi")?;
    assert_eq!(open["openapi"], "3.1.1");
    assert_eq!(open["info"]["version"], "1.0.0");
    assert_eq!(open["x-idle-spec-version"], "1.1.0");
    let path = "/competitions/{competition}/matches/{match}/score";
    let sync = &open["paths"][path]["get"];
    let output = &sync["responses"]["200"]["content"]["application/json"]["schema"];
    assert_eq!(
        output["properties"]["score"]["$ref"],
        "#/components/schemas/Score"
    );
    assert_eq!(sync["parameters"][2]["required"], false);
    assert_eq!(sync["parameters"][2]["name"], "after");
    let publish = &open["paths"][path]["put"];
    assert_eq!(
        publish["responses"]["409"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/RevisionProblem"
    );
    let swagger = run("swagger")?;
    let publish = &swagger["paths"][path]["put"];
    assert_eq!(publish["parameters"][0]["minLength"], 1);
    assert_eq!(
        publish["responses"]["409"]["schema"]["$ref"],
        "#/definitions/RevisionProblem"
    );
    assert_eq!(
        swagger["definitions"]["Score"]["properties"]["revision"]["$ref"],
        "#/definitions/Revision"
    );
    assert_eq!(
        run("api")?["apis"]["scores"]["operations"]["publish"]["errors"]["revision_conflict"],
        "RevisionProblem"
    );
    Ok(())
}

#[test]
fn body_fields_and_optional_headers_keep_their_presence_rules() -> Result<()> {
    let mut source = catalog();
    let flow = &mut source["features"]["catalog"]["flows"]["view"];
    flow["inputs"] =
        json!({"book": "Id", "title": "Title", "locale": {"type":"Id", "required":false}});
    flow["api"] = json!({"http":{
        "method":"POST", "path":"/preview",
        "parameters":{"book":{"in":"body"},"title":{"in":"body"},"locale":{"in":"header"}},
        "responses":{"204":{"result":false}}
    }});
    let spec = compile(source)?;
    let open = spec.openapi("default")?;
    let preview = &open["paths"]["/preview"]["post"];
    assert_eq!(preview["parameters"][0]["required"], false);
    assert_eq!(
        preview["requestBody"]["content"]["application/json"]["schema"]["required"],
        json!(["book", "title"])
    );
    Ok(())
}

#[test]
fn validation_rejects_disconnected_or_inconsistent_exposures() {
    let op = "/apis/books.v1/operations/title.read";
    let flow = "/features/catalog/flows/title";
    reject(catalog(), "/version", json!(1.2), "/version");
    reject(catalog(), "/version", json!("  "), "/version");
    reject(
        catalog(),
        &format!("{flow}/api"),
        json!({"ref":"other/title.read"}),
        "unknown API",
    );
    reject(
        catalog(),
        &format!("{flow}/inputs/id"),
        json!("Title"),
        "expected Id",
    );
    reject(
        catalog(),
        "/model/action_templates/readable/inputs/id/required",
        json!(false),
        "incompatible inputs",
    );
    reject(
        catalog(),
        &format!("{op}/perform"),
        json!("unknown"),
        "unknown action",
    );
    reject(
        catalog(),
        &format!("{op}/http/path"),
        json!("/books/{key"),
        "Unclosed path",
    );
    reject(
        catalog(),
        &format!("{op}/http/path"),
        json!("/books/{other}"),
        "path parameter",
    );
    reject(
        catalog(),
        &format!("{op}/http/parameters/id"),
        json!({"in":"header","name":"Bad Header"}),
        "Invalid header name",
    );
    reject(
        catalog(),
        &format!("{op}/http/responses"),
        json!({"304":{"result":false},"404":{"error":"missing"}}),
        "2xx success",
    );
    reject(
        catalog(),
        &format!("{op}/http/body"),
        json!("id"),
        "mapped twice",
    );
    reject(
        catalog(),
        &format!("{op}/http/responses/404"),
        json!({"error":"other"}),
        "response error",
    );
    reject(
        catalog(),
        &format!("{op}/http/responses/204"),
        json!({"result":true}),
        "cannot have a body",
    );
    let mut copy = catalog().pointer(op).unwrap().clone();
    reject(
        catalog(),
        "/apis/books.v1/operations/unused",
        copy.clone(),
        "no action or flow",
    );
    copy["perform"] = json!("lookup");
    reject(
        catalog(),
        "/apis/books.v1/operations/duplicate",
        copy.clone(),
        "duplicate route",
    );
    copy["http"]["path"] = json!("/books/{id}/title");
    reject(
        catalog(),
        "/apis/books.v1/operations/other",
        copy,
        "conflicting path template",
    );
}

#[test]
fn presence_and_error_checks_apply_at_each_call_site() {
    let flow = "/features/catalog/flows/title";
    let failure = "/features/catalog/flows/view/steps/1/miss";
    reject(
        catalog(),
        &format!("{flow}/steps"),
        json!([{"read":{"perform":"lookup"}}]),
        "missing required input id",
    );
    reject(
        catalog(),
        &format!("{flow}/inputs/id"),
        json!({"type":"Id","required":true}),
        "missing required input id",
    );
    reject(
        catalog(),
        &format!("{flow}/inputs/id"),
        json!({"type":"Id","required":false}),
        "optional input id needs a guard",
    );
    reject(
        catalog(),
        &format!("{flow}/errors/missing/check"),
        json!("absent"),
        "failure check",
    );
    reject(
        catalog(),
        &format!("{failure}/expect/payload"),
        json!({"message":42}),
        "invalid payload",
    );
    reject(
        catalog(),
        &format!("{flow}/errors/missing"),
        json!("hidden"),
        "has no payload type",
    );
    reject(
        catalog(),
        "/model/action_templates/readable/errors/missing/type",
        json!("Unknown"),
        "Unknown",
    );
    reject(
        catalog(),
        "/model/action_templates/unused",
        json!({"inputs":{"id":{"type":"Unknown","required":false}}}),
        "Unknown",
    );
    let mut doc = catalog();
    doc["features"]["catalog"]["flows"]["title"]
        .as_object_mut()
        .unwrap()
        .shift_remove("errors");
    let err = compile(doc).err().expect("implicitly exposed action error");
    assert!(format!("{err:#}").contains("miss error"));
}

#[test]
fn multiple_groups_and_whole_body_exports_handle_schema_references_and_literal_data() -> Result<()>
{
    let mut source = catalog();
    let flow = &mut source["features"]["catalog"]["flows"]["view"];
    flow["inputs"] = json!({"book":{"type":"Book", "required":false}});
    let http =
        json!({"method":"POST","path":"/book","body":"book","responses":{"204":{"result":false}}});
    flow["api"] = json!([{"http":http}, {"group":"v2", "id":"add", "http":http}]);
    source["model"]["types"]["Book"] = json!({
        "type":"object", "properties":{"$ref":{"type":"string"}, "related":{"$ref":"#/$defs/Book"}},
        "examples":[{"$ref":"literal"}]
    });
    let spec = compile(source)?;
    let doc = spec.openapi("default")?;
    assert_eq!(doc["paths"]["/book"]["post"]["operationId"], "view");
    assert_eq!(
        doc["paths"]["/book"]["post"]["requestBody"]["required"],
        false
    );
    let book = &doc["components"]["schemas"]["Book"];
    assert_eq!(
        book["properties"]["related"]["$ref"],
        "#/components/schemas/Book"
    );
    assert_eq!(book["examples"][0]["$ref"], "literal");
    assert_eq!(
        spec.openapi("v2")?["paths"]["/book"]["post"]["operationId"],
        "add"
    );
    let err = spec.swagger("v2").unwrap_err();
    assert!(format!("{err:#}").contains("Swagger 2.0 cannot represent examples"));
    Ok(())
}
