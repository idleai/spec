use anyhow::Result;
use serde_json::{Value, json};
use spec::{Entry, Spec, Workspace, read_yaml};
use std::{fs, path::Path, process::Command};

const K8S: &str = "workspaces/kubernetes/workspace.yaml";

#[test]
fn shared_action_templates_and_typed_calls_survive_independent_exports() -> Result<()> {
    let workspace = Workspace::load(Path::new(K8S))?;
    let cli = workspace.product("kubectl")?;
    let server = workspace.product("apiserver")?;
    assert_ne!(
        cli.view()["checks"]["parse-failure"],
        server.view()["checks"]["parse-failure"]
    );
    assert!(server.view()["flows"].get("filter-pods").is_none());
    assert_eq!(
        cli.impact("parse-label-selector")?.flows,
        ["filter-pods", "parse-label-selector"]
    );
    for product in [cli, server] {
        assert_eq!(product.actions()["parseLabels"]["result"], "LabelSelector");
        assert_eq!(
            product.actions()["parseLabels"]["errors"]["invalid"],
            "invalid-set"
        );
        assert_eq!(
            product.view()["flows"]["parse-label-selector"]["result"],
            "LabelSelector"
        );
        let reloaded = Spec::resolve(product.state().clone(), Path::new("."))?;
        assert_eq!(reloaded.view(), product.view());
    }
    Ok(())
}

#[test]
fn check_directory_does_not_recompile_members_as_isolated_products() -> Result<()> {
    let command = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_spec"))
            .arg("check")
            .args(args)
            .output()
    };
    let all = command(&["workspaces/kubernetes"])?;
    assert!(all.status.success(), "{:?}", all.stderr);
    assert_eq!(String::from_utf8(all.stdout)?.lines().count(), 2);
    let one = command(&[K8S, "--product", "apiserver"])?;
    assert!(one.status.success());
    assert!(String::from_utf8(one.stdout)?.contains("#apiserver"));
    assert!(!command(&[K8S, "--product", "unknown"])?.status.success());
    Ok(())
}

fn write(dir: &Path, file: &str, data: Value) -> Result<()> {
    fs::write(dir.join(file), serde_json::to_vec(&data)?)?;
    Ok(())
}

#[test]
fn module_purpose_is_optional_and_stays_with_the_module() -> Result<()> {
    let dir = tempfile::tempdir()?;
    fs::copy(
        "tests/fixtures/reading-list/main.yaml",
        dir.path().join("main.yaml"),
    )?;
    let load = |module: Value| {
        write(dir.path(), "titles.yaml", module)?;
        Workspace::resolve(
            json!({
                "format":spec::WORKSPACE_FORMAT,
                "modules":{"titles":{"file":"titles.yaml"}},
                "products":{"reader":{"file":"main.yaml","modules":["titles"]}}
            }),
            dir.path(),
        )
    };
    let mut module = json!({
        "format":spec::MODULE_FORMAT, "model":{"types":{"Title":{"type":"string"}}}
    });
    let original = load(module.clone())?;
    assert_eq!(original.module_purpose("titles"), None);

    let purpose = "Keep article titles consistent.\nUse the same text on every device.";
    module["purpose"] = json!(purpose);
    let described = load(module.clone())?;
    assert_eq!(described.module_purpose("titles"), Some(purpose));
    assert_eq!(described.module_purpose("missing"), None);
    assert_eq!(
        described.product("reader")?.state(),
        original.product("reader")?.state()
    );

    for invalid in [json!(""), json!(" \n\t"), json!(42), Value::Null] {
        module["purpose"] = invalid;
        let err = load(module.clone())
            .err()
            .expect("invalid purpose accepted");
        assert!(format!("{err:#}").contains("/purpose"), "{err:#}");
    }
    let metadata = json!({"format":spec::MODULE_FORMAT,"version":"1","purpose":purpose});
    let err = load(metadata).err().expect("empty module accepted");
    assert!(format!("{err:#}").contains("Empty module titles"));
    Ok(())
}

#[test]
fn module_operations_resolve_in_each_product_and_keep_the_products_version() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let module = json!({
        "format":spec::MODULE_FORMAT, "version":"module-5",
        "model":{"action_templates":{
            "read":{"kind":"query","result":"Title"},
            "access":{"inputs":{"id":"Title"}}
        }},
        "apis":{"public":{"operations":{"get":{"perform":"readArticle","http":{
            "method":"GET","path":"/article","responses":{"200":{"result":true}}
        }}}}}
    });
    let manifest = json!({
        "format":spec::WORKSPACE_FORMAT,"version":"manifest-3",
        "modules":{"library":{"file":"library.yaml"}},
        "products":{"reader":{"file":"main.yaml","modules":["library"]}}
    });
    let mut product = read_yaml(Path::new("tests/fixtures/reading-list/main.yaml"))?;
    product["version"] = json!("1.7");
    product["model"]["types"]["Title"] = json!({"type":"string"});
    product["features"]["reading-list"]["flows"]["save-article"]["actions"]["readArticle"] =
        json!({"extends":"read","with":["access"],"api":{"ref":"public/get"}});
    write(dir.path(), "library.yaml", module)?;
    write(dir.path(), "main.yaml", product.clone())?;
    let workspace = Workspace::resolve(manifest, dir.path())?;
    assert_eq!(workspace.version(), Some("manifest-3"));
    let err = workspace
        .product("reader")
        .err()
        .expect("unmapped inherited input");
    assert!(format!("{err:#}").contains("Unmapped input id"));
    product["features"]["reading-list"]["flows"]["save-article"]["actions"]["readArticle"]
        .as_object_mut()
        .unwrap()
        .shift_remove("with");
    write(dir.path(), "main.yaml", product.clone())?;
    let spec = workspace.product("reader")?;
    assert_eq!(spec.openapi("public")?["info"]["version"], "1.7");
    assert_eq!(
        spec.state()["model"]["action_templates"]["access"]["inputs"]["id"],
        "Title"
    );
    assert_eq!(
        Spec::resolve(spec.state().clone(), dir.path())?.view(),
        spec.view()
    );

    product.as_object_mut().unwrap().shift_remove("version");
    product["features"]["reading-list"]["flows"]["save-article"]["actions"]["readArticle"]
        .as_object_mut()
        .unwrap()
        .shift_remove("api");
    product["model"]["action_templates"] = json!({"read":{"kind":"query","result":"Title"}});
    write(dir.path(), "main.yaml", product.clone())?;
    let err = workspace
        .product("reader")
        .err()
        .expect("shadowed action template");
    assert!(format!("{err:#}").contains("Duplicate action_templates.read"));
    product["model"]
        .as_object_mut()
        .unwrap()
        .shift_remove("action_templates");
    write(dir.path(), "main.yaml", product)?;
    let spec = workspace.product("reader")?;
    assert_eq!(spec.actions()["readArticle"]["api"]["ref"], "public/get");
    assert_eq!(spec.openapi("public")?["info"]["version"], "unversioned");
    Ok(())
}

#[test]
fn all_three_document_kinds_accept_only_supported_headers() -> Result<()> {
    assert_eq!(spec::PRODUCT_FORMAT, "idle-spec/0.1.2/product");
    assert_eq!(spec::WORKSPACE_FORMAT, "idle-spec/0.1.2/workspace");
    assert_eq!(spec::MODULE_FORMAT, "idle-spec/0.1.2/module");

    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let product = read_yaml(Path::new("tests/fixtures/reading-list/main.yaml"))?;
    let module = json!({"format":spec::MODULE_FORMAT,"model":{"types":{"Id":{"type":"string"}}}});
    let manifest = json!({
        "format":spec::WORKSPACE_FORMAT,
        "modules":{"shared":{"file":"shared.yaml"}},
        "products":{"reader":{"file":"main.yaml","modules":["shared"]}}
    });
    write(dir, "main.yaml", product.clone())?;
    write(dir, "shared.yaml", module.clone())?;
    let ws = Workspace::resolve(manifest.clone(), dir)?;
    assert_eq!(ws.product("reader")?.state()["format"], product["format"]);

    for prefix in [
        "spec",
        "idle-spec/0.1",
        "idle-spec/0.2",
        "idle-spec/0.1.0",
        "idle-spec/0.1.3",
    ] {
        let mut old = product.clone();
        old["format"] = json!(format!("{prefix}/product"));
        assert!(Spec::resolve(old, dir).is_err());
        let mut old = manifest.clone();
        old["format"] = json!(format!("{prefix}/workspace"));
        assert!(Workspace::resolve(old.clone(), dir).is_err());
        write(dir, "workspace.yaml", old)?;
        let error = Entry::load(&dir.join("workspace.yaml")).err().unwrap();
        assert!(error.to_string().contains(spec::WORKSPACE_FORMAT));
        let mut old = module.clone();
        old["format"] = json!(format!("{prefix}/module"));
        write(dir, "shared.yaml", old)?;
        assert!(Workspace::resolve(manifest.clone(), dir).is_err());
        write(dir, "shared.yaml", module.clone())?;
    }
    Ok(())
}

#[test]
fn only_selected_modules_enter_a_product_and_its_platforms() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let fixture = Path::new("tests/fixtures/desk-booking");
    let app = dir.join("mobile");
    fs::create_dir(&app)?;
    for file in ["main.yaml", "web.yaml", "ios.yaml"] {
        fs::copy(fixture.join(file), app.join(file))?;
    }
    let mut model = read_yaml(&fixture.join("model.yaml"))?;
    let id = model["types"]
        .as_object_mut()
        .unwrap()
        .shift_remove("Id")
        .unwrap();
    write(&app, "model.yaml", model)?;
    write(
        dir,
        "identity.yaml",
        json!({"format":spec::MODULE_FORMAT,"model":{
            "types":{"Id":id,"Owner":{"type":"object","properties":{"id":{"$ref":"#/$defs/Id"}}}},
            "storage":{"resources":["Owner"], "keys":{"Owner":["id"]}}
        }}),
    )?;
    write(
        dir,
        "separate.yaml",
        json!({"format":spec::MODULE_FORMAT,"model":{"types":{"Id":false}}}),
    )?;
    fs::copy(
        "tests/fixtures/reading-list/main.yaml",
        dir.join("reader.yaml"),
    )?;
    let mut root = json!({
        "format":spec::WORKSPACE_FORMAT,
        "modules":{"identity":{"file":"identity.yaml"},"separate":{"file":"separate.yaml"}},
        "products":{
            "mobile":{"file":"mobile/main.yaml","modules":["identity"]},
            "reader":{"file":"reader.yaml","modules":["separate"]}
        }
    });
    let ws = Workspace::resolve(root.clone(), dir)?;
    let mobile = ws.product("mobile")?;
    assert_eq!(
        mobile.view()["storage"]["resources"],
        json!(["Booking", "Owner"])
    );
    assert_eq!(
        mobile.view()["platforms"]["ios"]["document"]["platform"],
        "ios"
    );
    assert_eq!(ws.product("reader")?.view()["types"], json!({"Id":false}));
    root["products"]["mobile"]["modules"] = json!(["identity", "separate"]);
    let error = Workspace::resolve(root, dir)?
        .product("mobile")
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("Duplicate types.Id"));
    Ok(())
}

#[test]
fn module_names_and_membership_are_explicit() -> Result<()> {
    let dir = Path::new(K8S).parent().unwrap();
    let mut manifest = read_yaml(Path::new(K8S))?;
    let ws = |m: &Value| Workspace::resolve(m.clone(), dir);
    manifest["products"]["kubectl"]["modules"] = json!(["labels", "labels"]);
    assert!(ws(&manifest).is_err());
    manifest["products"]["kubectl"]["modules"] = json!(["unknown"]);
    assert!(
        ws(&manifest)
            .err()
            .unwrap()
            .to_string()
            .contains("unknown module")
    );
    manifest["products"]["kubectl"]
        .as_object_mut()
        .unwrap()
        .shift_remove("modules");
    let isolated = ws(&manifest)?;
    assert!(isolated.product("kubectl").is_err());
    isolated.product("apiserver")?;
    manifest["modules"]["labels"]["file"] = json!("apiserver/main.yaml");
    assert!(ws(&manifest).is_err());
    Ok(())
}

#[test]
fn module_links_are_preserved_without_loading_their_targets() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    fs::create_dir(dir.join("modules"))?;
    fs::copy(
        "tests/fixtures/reading-list/main.yaml",
        dir.join("main.yaml"),
    )?;
    let links = json!([
        {"title":"Import guide","url":"../docs/import.md#articles"},
        {"code":"../../src/import.rs#L5-L8"},
        {"test":"../../tests/import.rs#L12"}
    ]);
    write(
        dir,
        "modules/import.yaml",
        json!({
            "format":spec::MODULE_FORMAT,
            "features":{"import":{"goal":"Import saved articles.","links":links}}
        }),
    )?;
    let workspace = Workspace::resolve(
        json!({
            "format":spec::WORKSPACE_FORMAT,
            "modules":{"shared":{"file":"modules/import.yaml"}},
            "products":{"reader":{"file":"main.yaml","modules":["shared"]}}
        }),
        dir,
    )?;
    let product = workspace.product("reader")?;
    assert_eq!(product.state()["features"]["import"]["links"], links);
    let copy = Spec::resolve(product.state().clone(), dir)?;
    assert_eq!(copy.view()["features"]["import"]["links"], links);
    Ok(())
}

#[test]
fn workspace_paths_cannot_escape() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("root");
    fs::create_dir(&dir)?;
    let file = tmp.path().join("part.yaml");
    write(
        tmp.path(),
        "part.yaml",
        json!({"format":spec::MODULE_FORMAT,"model":{}}),
    )?;
    fs::copy(
        "tests/fixtures/reading-list/main.yaml",
        dir.join("product.yaml"),
    )?;
    let reject = |path: &str| {
        let manifest = json!({
            "format":spec::WORKSPACE_FORMAT, "products":{"app":{"file":"product.yaml"}},
            "modules":{"outside":{"file":path}}
        });
        let err = Workspace::resolve(manifest, &dir)
            .err()
            .expect("escaped the workspace");
        assert!(format!("{err:#}").contains("outside package"));
    };
    reject("../part.yaml");
    reject(file.to_str().unwrap());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&file, dir.join("link.yaml"))?;
        reject("link.yaml");
    }
    Ok(())
}
