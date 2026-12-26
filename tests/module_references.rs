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

#[test]
fn cli_only_modules_resolve_nested_targets_in_each_selected_product() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let original = workspace(dir)?.product("library")?;
    let terminal = r#"
format: idle-spec/0.1.2/module
cli:
  books:
    options:
      --heading: {type: Title, default: other@keep}
    commands:
      library:
        commands:
          title: {use: book-core@read-title}
          current: {perform: book-core@readTitle}
          preview: {use: preview}
"#;
    let load = |module: &str| {
        fs::write(dir.join("terminal.yaml"), module)?;
        Workspace::resolve(
            json!({
                "format":spec::WORKSPACE_FORMAT,
                "modules":{
                    "book-core":{"file":"books.yaml"},
                    "shelf":{"file":"shelf.yaml"},
                    "other":{"file":"books.yaml"},
                    "terminal":{"file":"terminal.yaml"}
                },
                "products":{
                    "web":{"file":"main.yaml","modules":["shelf","book-core"]},
                    "desktop":{"file":"main.yaml","modules":["terminal","shelf","book-core"]}
                }
            }),
            dir,
        )
    };
    let ws = load(terminal)?;
    assert_eq!(ws.product("web")?.view(), original.view());
    let product = ws.product("desktop")?;
    let cli = &product.state()["cli"]["books"];
    let commands = &cli["commands"]["library"]["commands"];
    assert_eq!(commands["title"]["use"], "read-title");
    assert_eq!(commands["current"]["perform"], "readTitle");
    assert_eq!(cli["options"]["--heading"]["default"], "other@keep");
    assert_eq!(
        product.cli_surface()?,
        Spec::resolve(product.state().clone(), dir)?.cli_surface()?
    );
    for (target, message) in [
        ("other@readTitle", "not selected"),
        ("shelf@readTitle", "does not declare action"),
        ("book-core@read-title", "does not declare action"),
    ] {
        let err = load(&terminal.replace("book-core@readTitle", target))?
            .product("desktop")
            .err()
            .expect("invalid command accepted");
        let text = format!("{err:#}");
        assert!(
            text.contains("books library current") && text.contains(message),
            "{text}"
        );
    }
    let mut duplicate = parse_yaml(PRODUCT)?;
    duplicate["cli"]["books"] = json!({"use":"confirm"});
    fs::write(dir.join("main.yaml"), serde_json::to_vec(&duplicate)?)?;
    let err = ws.product("desktop").err().expect("shadowed executable");
    assert!(format!("{err:#}").contains("Duplicate cli.books"));
    Ok(())
}

#[test]
fn a_module_can_map_its_own_action_and_flow() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    workspace(dir)?;
    let file = dir.join("books.yaml");
    let mut books = parse_yaml(&fs::read_to_string(&file)?)?;
    books["format"] = json!(spec::MODULE_FORMAT);
    books["cli"] = json!({
        "shelf": {"commands":{
            "title":{"use":"read-title"},
            "current":{"perform":"book-core@readTitle"}
        }}
    });
    fs::write(file, serde_json::to_vec(&books)?)?;
    let manifest = json!({
        "format":spec::WORKSPACE_FORMAT,
        "modules":{"book-core":{"file":"books.yaml"},"shelf":{"file":"shelf.yaml"}},
        "products":{"library":{"file":"main.yaml","modules":["shelf","book-core"]}}
    });
    let spec = Workspace::resolve(manifest, dir)?.product("library")?;
    let commands = &spec.cli()["shelf"]["commands"];
    assert_eq!(commands["title"]["target"]["flow"], "read-title");
    assert_eq!(commands["current"]["target"]["action"], "readTitle");
    assert_eq!(commands["current"]["result"], "Title");
    Ok(())
}
