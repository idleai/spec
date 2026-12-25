use anyhow::Result;
use serde_json::{Value, json};
use spec::{Spec, Workspace, parse_yaml};
use std::{fs, path::Path};

const PRODUCT: &str = r#"
format: idle-spec/0.1.1/product
product:
  name: Library
  purpose: Find a book.
  roles: {reader: Reads books.}
features:
  reading:
    goal: Confirm the selected title.
    uses: [book-core@read-title]
    flows:
      confirm:
        as: reader
        story: Compare the saved title with the current title.
        steps:
          - saved: {use: shelf@preview}
          - current: {perform: book-core@readTitle, expect: {result: Paper}}
          - use: Keep this prose and the text other@name intact.
apis:
  books:
    operations:
      title:
        use: book-core@read-title
        http: {method: GET, path: /title, responses: {"200": {result: true}}}
      current:
        perform: book-core@readTitle
        http: {method: GET, path: /current, responses: {"200": {result: true}}}
platforms:
  web: {file: web.yaml}
"#;

const WEB: &str = r#"
platform: web
flows:
  show:
    title: Open a book
    visits: [{screen: book}]
    implements:
      book-core@read-title: {read: 1}
      confirm: {current: 1}
screens:
  book:
    title: Book
    regions: []
    controls: []
    checks: []
    bindings: [{action: book-core@readTitle}]
"#;

fn workspace(dir: &Path) -> Result<Workspace> {
    fs::write(dir.join("main.yaml"), PRODUCT)?;
    fs::write(dir.join("web.yaml"), WEB)?;
    fs::write(
        dir.join("books.yaml"),
        r#"
format: idle-spec/0.1.1/module
model:
  types: {Title: {type: string}}
features:
  catalog:
    goal: Read the current title.
    flows:
      read-title:
        as: reader
        story: Look up the title.
        returns: read
        steps: [{read: {perform: readTitle}}]
        actions: {readTitle: {kind: query, result: Title}}
"#,
    )?;
    fs::write(
        dir.join("shelf.yaml"),
        r#"
format: idle-spec/0.1.1/module
features:
  preview:
    goal: Preview a book.
    flows:
      preview:
        as: reader
        story: Open the selected title.
        returns: open
        steps: [{open: {use: book-core@read-title}}]
"#,
    )?;
    Workspace::resolve(
        json!({
            "format":spec::WORKSPACE_FORMAT,
            "modules":{
                "shelf":{"file":"shelf.yaml"},
                "book-core":{"file":"books.yaml"},
                "other":{"file":"books.yaml"}
            },
            "products":{"library":{"file":"main.yaml","modules":["shelf","book-core"]}}
        }),
        dir,
    )
}

#[test]
fn qualified_calls_membership_apis_and_screens_compile_to_plain_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let ws = workspace(dir.path())?;
    let spec = ws.product("library")?;
    assert_eq!(spec.view()["flows"]["preview"]["result"], "Title");
    assert_eq!(
        spec.impact("read-title")?.flows,
        ["confirm", "preview", "read-title"]
    );
    assert_eq!(
        spec.reachable_actions("confirm")?
            .into_iter()
            .collect::<Vec<_>>(),
        ["readTitle"]
    );
    assert_eq!(
        spec.apis()["books"]["operations"]["title"]["calls"][0]["use"],
        "read-title"
    );
    assert_eq!(spec.view()["bindings"][0]["action"], "readTitle");
    let portable = spec.state().to_string();
    assert!(!portable.contains("book-core@") && !portable.contains("shelf@"));
    assert!(portable.contains("other@name"));
    let reloaded = Spec::resolve(spec.state().clone(), dir.path())?;
    assert_eq!(reloaded.view(), spec.view());
    assert_eq!(reloaded.api_surface()?, spec.api_surface()?);
    Ok(())
}

#[test]
fn qualification_checks_membership_owner_and_kind_without_fallback() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let ws = workspace(dir.path())?;
    for (from, to, error) in [
        ("shelf@preview", "missing@preview", "not selected"),
        ("book-core@readTitle", "other@readTitle", "not selected"),
        (
            "shelf@preview",
            "book-core@preview",
            "does not declare flow",
        ),
        (
            "book-core@readTitle",
            "shelf@readTitle",
            "does not declare action",
        ),
        (
            "shelf@preview",
            "book-core@readTitle",
            "does not declare flow",
        ),
        ("shelf@preview", "shelf@confirm", "does not declare flow"),
        ("shelf@preview", "shelf@absent", "does not declare flow"),
    ] {
        fs::write(dir.path().join("main.yaml"), PRODUCT.replacen(from, to, 1))?;
        let err = ws.product("library").err().expect("invalid target");
        let message = format!("{err:#}");
        assert!(message.contains(to) && message.contains(error), "{message}");
    }
    Ok(())
}

#[test]
fn qualifiers_cannot_hide_duplicate_references_or_change_declaration_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let ws = workspace(dir.path())?;
    let check = |product: &Value| -> Result<String> {
        fs::write(dir.path().join("main.yaml"), serde_json::to_vec(product)?)?;
        let err = ws.product("library").err().expect("invalid reference");
        Ok(format!("{err:#}"))
    };
    for name in ["@preview", "shelf@", "shelf@@preview", "shelf@a@preview"] {
        let mut product = parse_yaml(PRODUCT)?;
        product["features"]["reading"]["flows"]["confirm"]["steps"][0]["saved"]["use"] =
            json!(name);
        assert!(check(&product)?.contains("steps"));
    }
    let mut product = parse_yaml(PRODUCT)?;
    let flows = &mut product["features"]["reading"]["flows"];
    flows["shelf@preview"] = flows["confirm"].clone();
    assert!(check(&product)?.contains("flows"));
    let mut product = parse_yaml(PRODUCT)?;
    product["features"]["reading"]["uses"] = json!(["read-title", "book-core@read-title"]);
    assert!(check(&product)?.contains("Duplicate flow in uses"));
    let mut web = parse_yaml(WEB)?;
    web["flows"]["show"]["implements"]["read-title"] = json!({"read":1});
    fs::write(dir.path().join("web.yaml"), serde_json::to_vec(&web)?)?;
    assert!(check(&parse_yaml(PRODUCT)?)?.contains("Duplicate flow in implements"));
    Ok(())
}
