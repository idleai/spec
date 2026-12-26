use anyhow::Result;
use serde_json::{Value, json};
use spec::{Spec, Workspace, parse_yaml, read_yaml};
use std::{collections::BTreeSet, fs, path::Path, process::Command, sync::LazyLock};

const ENTRY: &str = "tests/fixtures/desk-booking/main.yaml";
fn desk() -> &'static Spec {
    static DESK: LazyLock<Spec> = LazyLock::new(|| Spec::load(Path::new(ENTRY)).unwrap());
    &DESK
}
fn state() -> Value {
    desk().state().clone()
}
fn resolve(doc: Value) -> Result<Spec> {
    Spec::resolve(doc, Path::new("."))
}
fn reject(doc: Value, expected: &str) {
    let err = resolve(doc).err().expect("invalid product accepted");
    assert!(
        format!("{err:#}").contains(expected),
        "expected {expected:?}, got {err:#}"
    );
}
fn invalid_at(base: &str) -> impl Fn(&str, Value, &str) {
    move |path, value, expected| {
        let mut doc = state();
        let pointer = format!("{base}/{path}");
        *doc.pointer_mut(&pointer)
            .unwrap_or_else(|| panic!("missing fixture {pointer}")) = value;
        reject(doc, expected);
    }
}
fn cli(args: &[&str], valid: bool) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_spec"))
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.success(), valid, "{text}");
    text
}

#[test]
fn grammar_outputs_match_the_source() -> Result<()> {
    let generated = Path::new(env!("OUT_DIR"));
    for name in ["spec.grammar", "spec.schema.json"] {
        let path = Path::new("schema").join(name);
        let expected = fs::read_to_string(generated.join(name))?;
        assert!(
            fs::read_to_string(&path).is_ok_and(|actual| actual.replace("\r\n", "\n") == expected),
            "{} is stale. Copy both generated files from {} into schema/",
            path.display(),
            generated.display()
        );
    }
    Ok(())
}

fn yaml_blocks(markdown: &str) -> impl Iterator<Item = String> + '_ {
    markdown.split("```yaml").skip(1).map(|block| {
        let text = block.split_once("\n```").expect("unclosed YAML block").0;
        text.trim_matches(['\r', '\n']).replace("\r\n", "\n")
    })
}

#[test]
fn readme_validation_commands_check_the_examples() {
    let paths: Vec<_> = include_str!("../README.md")
        .lines()
        .filter_map(|line| line.strip_prefix("cargo run --locked -- check "))
        .collect();
    assert!(
        !paths.is_empty(),
        "Expected validation examples in README.md"
    );
    for path in paths {
        cli(&["check", path], true);
    }
}

#[test]
fn guide_yaml_matches_the_compiler_and_product_examples() -> Result<()> {
    // Each excerpt is a mapping from a checked-in product or platform.
    let desk = read_yaml(Path::new(ENTRY))?;
    let main = read_yaml(Path::new("tutorial/matchday/main.yaml"))?;
    let web = read_yaml(Path::new("tutorial/matchday/web.yaml"))?;
    let terminal = read_yaml(Path::new("tutorial/cli.yaml"))?;
    let compose = read_yaml(Path::new("examples/docker-compose/main.yaml"))?;
    let sources = [
        &desk["features"]["reserve"]["flows"]["book-desk"],
        &main["features"]["score-updates"],
        &main["features"]["live-scores"]["flows"]["open-from-board"]["steps"][1],
        &compose["features"]["resolve-project"]["flows"]["validate-wait-timeout"],
        &main["features"]["reconnect"]["flows"]["sync-match"],
        &main,
        &desk,
        &web["flows"]["follow-match"],
        &terminal["cli"]["matchday"]["commands"],
    ];
    for block in yaml_blocks(include_str!("../FORMAT.md")) {
        let excerpt = parse_yaml(&block)?;
        let fields = excerpt.as_object().expect("expected a YAML mapping");
        assert!(
            sources.iter().any(|source| fields
                .iter()
                .all(|(key, value)| source.get(key) == Some(value))),
            "FORMAT.md differs from the product examples: {excerpt}"
        );
    }
    Ok(())
}

#[test]
fn tutorial_builds_the_finished_product_one_edit_at_a_time() -> Result<()> {
    let blocks: Vec<_> = yaml_blocks(include_str!("../tutorial/README.md")).collect();
    let [
        first_feature,
        first_flow,
        types,
        read,
        fixture,
        action_templates,
        board,
        open,
        storage,
        updates @ ..,
        context,
        web,
        platforms,
        api_types,
        publish_action,
        apis,
        publish_flow,
        unknown_report,
        reconnect,
        retry,
        wrong_link,
        feature_links,
        check_links,
    ] = blocks.as_slice()
    else {
        panic!("Update the tutorial checkpoints to match the YAML blocks");
    };
    let draft = format!("{first_feature}\n{first_flow}");

    let dir = tempfile::tempdir()?;
    let entry = dir.path().join("main.yaml");
    let model = dir.path().join("model.yaml");
    let check = |source: &str, features: usize, flows: usize, actions: usize| -> Result<()> {
        fs::write(&entry, source)?;
        let spec = Spec::load(&entry)?;
        assert_eq!(spec.view()["features"].as_object().unwrap().len(), features);
        assert_eq!(spec.view()["flows"].as_object().unwrap().len(), flows);
        assert_eq!(spec.actions().as_object().unwrap().len(), actions);
        Ok(())
    };

    check(first_feature, 1, 0, 0)?;
    check(&draft, 1, 1, 0)?;
    fs::write(&model, types)?;
    check(read, 1, 1, 1)?;

    // Section 4 shares the query signature and adds the list beside the detail flow.
    let shared = format!("{types}\n{fixture}\n\n{action_templates}");
    fs::write(&model, &shared)?;
    let (prefix, _) = read
        .split_once("          readScore:")
        .expect("missing readScore action");
    let mut main = format!("{prefix}{board}");
    check(&main, 1, 2, 2)?;
    main.push_str(&format!("\n\n{open}"));
    check(&main, 1, 3, 2)?;

    let stored = format!("{shared}\n{storage}");
    fs::write(&model, &stored)?;
    for (i, update) in updates.iter().enumerate() {
        main.push_str(&format!("\n\n{update}"));
        check(&main, 2, i + 4, 3)?;
    }

    fs::write(&model, format!("{stored}\n\n{context}"))?;
    fs::write(dir.path().join("web.yaml"), web)?;
    main.push_str(&format!("\n\n{platforms}"));
    check(&main, 2, 8, 3)?;

    // Give the action a PUT, then expose that same operation through its flow.
    fs::write(
        &model,
        format!("{types}\n{fixture}\n{api_types}\n\n{action_templates}\n{storage}\n\n{context}"),
    )?;
    main = main.replace(
        "            errors: {revision_conflict: conflict, stale: late}",
        publish_action,
    );
    main.push_str(&format!("\n\n{apis}"));
    check(&main, 2, 8, 3)?;
    main = main
        .replace(
            "        returns: send",
            &format!("        returns: send\n{publish_flow}"),
        )
        .replace(
            "          newer:",
            &format!("{unknown_report}\n          newer:"),
        );
    check(&main, 2, 8, 3)?;

    for (fragment, count) in [(reconnect, 9), (retry, 10), (wrong_link, 11)] {
        let at = main
            .find("\n\nplatforms:")
            .expect("missing platform registration");
        main.insert_str(at, &format!("\n\n{fragment}"));
        check(&main, 3, count, 4)?;
    }
    main = main.replacen("version: \"1.0.0\"", "version: \"1.1.0\"", 1);
    check(&main, 3, 11, 4)?;

    let before = Spec::load(&entry)?.api_surface()?;
    let membership = "    uses: [show-score]";
    main = main.replace(membership, &format!("{feature_links}\n{membership}"));
    check(&main, 3, 11, 4)?;
    let next_flow = "\n\n      conflicting-score:";
    main = main.replace(next_flow, &format!("\n{check_links}{next_flow}"));
    check(&main, 3, 11, 4)?;

    for name in ["main.yaml", "model.yaml", "web.yaml"] {
        assert_eq!(
            read_yaml(&dir.path().join(name))?,
            read_yaml(&Path::new("tutorial/matchday").join(name))?,
            "Tutorial differs from {name}"
        );
    }
    let spec = Spec::load(&entry)?;
    let surface = spec.api_surface()?;
    assert_eq!(surface, before);
    let publish = &surface["apis"]["scores"]["operations"]["publish"];
    assert_eq!(publish["targets"].as_array().unwrap().len(), 2);
    assert!(publish["calls"].as_array().unwrap().contains(&json!({
        "feature":"reconnect", "flow":"retry-correction", "step":"late", "use":"publish-score"
    })));
    let path = "/competitions/{competition}/matches/{match}/score";
    let open = spec.openapi("scores")?;
    assert_eq!(open["info"]["version"], "1.0.0");
    assert_eq!(open["x-idle-spec-version"], "1.1.0");
    assert_eq!(open["paths"].as_object().unwrap().len(), 1);
    let get = &open["paths"][path]["get"];
    assert_eq!(get["parameters"][2]["name"], "after");
    assert_eq!(get["parameters"][2]["required"], false);
    assert_eq!(
        get["responses"]["200"]["content"]["application/json"]["schema"]["required"],
        json!(["match", "score", "announcement"])
    );
    let swagger = spec.swagger("scores")?;
    let put = &swagger["paths"][path]["put"];
    assert_eq!(
        put["parameters"][2]["schema"]["$ref"],
        "#/definitions/Score"
    );
    assert_eq!(
        put["responses"]["422"]["schema"]["$ref"],
        "#/definitions/RevisionProblem"
    );
    assert_eq!(swagger["paths"][path]["get"]["parameters"][2]["minimum"], 1);
    Ok(())
}

#[test]
fn check_requires_one_file_or_directory() {
    cli(&["check"], false);
    cli(&["check", ENTRY, ENTRY], false);
    assert_eq!(cli(&["check", ENTRY], true).lines().count(), 1);
}

#[test]
fn example_catalog_matches_the_open_source_workspace() -> Result<()> {
    let workspace = Workspace::load(Path::new("examples/open-source.yaml"))?;
    let output = cli(&["check", "examples"], true);
    let catalog = include_str!("../examples/README.md");
    let mut names = BTreeSet::new();
    for (id, path) in workspace.members() {
        assert!(path.ends_with(format!("examples/{id}/main.yaml")));
        let product = workspace.product(id)?;
        let view = product.view();
        let name = view["product"]["name"].as_str().unwrap();
        assert!(names.insert(name.to_owned()));
        let counts = format!(
            "| {} | {} | {} | {} |",
            view["features"].as_object().unwrap().len(),
            view["flows"].as_object().unwrap().len(),
            product.actions().as_object().unwrap().len(),
            view["checks"].as_object().unwrap().len()
        );
        assert!(
            catalog.lines().any(
                |row| row.starts_with(&format!("| [{name}]({id}/main.yaml)"))
                    && row.contains(&counts)
            ),
            "Update the catalog for {name} {counts}"
        );
        assert!(output.contains(&format!("  {name}  ")), "{output}");
    }
    assert_eq!(output.lines().count(), names.len(), "{output}");
    assert_eq!(
        names,
        BTreeSet::from(
            [
                "Docker Compose",
                "GitHub Actions runner",
                "Kubernetes",
                "Redis",
                "pandas",
            ]
            .map(String::from)
        )
    );
    Ok(())
}

#[test]
fn product_journeys_reach_their_actions_and_checks_across_features() -> Result<()> {
    let journeys = [
        (
            "tutorial/matchday",
            "goal-twice",
            "publish-score",
            "publishScore",
            "repeat",
        ),
        (
            "examples/docker-compose",
            "test-release",
            "capture-fast-exit",
            "monitorExit",
            "capture-fast-exit",
        ),
        (
            "examples/redis",
            "handoff-idle-work",
            "receive-entry",
            "readNewEntry",
            "pending",
        ),
        (
            "examples/pandas",
            "report-orders",
            "enrich-records",
            "leftMerge",
            "duplicate",
        ),
        (
            "examples/kubernetes",
            "publish-and-drain",
            "mark-ready",
            "confirmReady",
            "mark-ready",
        ),
        (
            "examples/github-actions-runner",
            "ephemeral-job",
            "finish-job",
            "reportJob",
            "finish-job",
        ),
    ];
    for (package, journey, component, action, check) in journeys {
        let spec = Spec::load(&Path::new(package).join("main.yaml"))?;
        assert!(
            spec.reachable_actions(journey)?.contains(action),
            "{package}"
        );
        assert!(
            spec.impact(component)?.flows.iter().any(|f| f == journey),
            "{package}"
        );
        assert_eq!(spec.actions()[action]["flow"], component, "{package}");
        assert!(
            spec.view()["checks"][check]["actions"]
                .as_array()
                .unwrap()
                .contains(&json!(action)),
            "{package}"
        );
    }
    Ok(())
}

#[test]
fn open_source_examples_link_their_claims_to_the_reviewed_revision() -> Result<()> {
    for package in [
        "docker-compose",
        "redis",
        "pandas",
        "kubernetes",
        "github-actions-runner",
    ] {
        let spec = Spec::load(&Path::new("examples").join(package).join("main.yaml"))?;
        let model = &spec.state()["model"];
        let revision = model["notes"]["revision"].as_str().unwrap();
        assert_eq!(revision.len(), 40, "{package}");
        let pin = format!("/blob/{revision}/");
        let archive: Value = serde_json::from_slice(&fs::read(format!(
            "examples/reconciliation/decisions-v3/{package}.json"
        ))?)?;
        assert_eq!(archive["revision"], revision);
        for (proposal, ids) in archive["reviewed_checks"].as_object().unwrap() {
            let ids = ids.as_array().unwrap();
            assert!(!ids.is_empty(), "{package} missing review for {proposal}");
            for id in ids {
                let check = &spec.view()["checks"][id.as_str().unwrap()];
                assert!(
                    check["actions"].as_array().is_some_and(|a| !a.is_empty()),
                    "{package} {proposal} maps to {id} without an action"
                );
                assert!(
                    check["links"].as_array().is_some_and(|links| links
                        .iter()
                        .any(|link| link["code"].as_str().is_some_and(|url| url.contains(&pin)))),
                    "{package} {proposal} maps to {id} without pinned code"
                );
            }
        }
        let mut supported = BTreeSet::new();
        for source in model["sources"].as_object().unwrap().values() {
            if source["url"].as_str().is_some_and(|url| url.contains(&pin)) {
                for id in source["supports"].as_array().unwrap() {
                    supported.insert(id.as_str().unwrap());
                }
            }
        }
        for (id, check) in spec.view()["checks"].as_object().unwrap() {
            if check["basis"] == "documented" {
                assert!(
                    supported.contains(id.as_str()),
                    "{package} missing evidence for {id}"
                );
            }
        }
        for entry in model["notes"]["history"].as_array().unwrap() {
            let flow = entry["flow"].as_str().unwrap();
            assert!(
                spec.view()["flows"].get(flow).is_some(),
                "{package} missing {flow}"
            );
        }
    }
    Ok(())
}

#[test]
fn smallest_product_and_reuse() -> Result<()> {
    let mut root = read_yaml(Path::new("tests/fixtures/reading-list/main.yaml"))?;
    root["features"]["history"] = json!({"goal":"Read it later.","uses":["save-article"]});
    let spec = resolve(root)?;
    assert_eq!(spec.actions(), &json!({}));
    assert!(spec.state().get("model").is_none());
    assert_eq!(spec.view()["flows"].as_object().unwrap().len(), 1);
    assert_eq!(
        spec.impact("save-article")?.features,
        ["reading-list", "history"]
    );
    Ok(())
}

#[test]
fn graph_reuse_and_reverse_impact() -> Result<()> {
    let product = desk();
    assert_eq!(
        serde_json::to_value(product.impact("read-booking")?)?,
        json!({
            "flow":"read-booking",
            "features":["reserve","release"],
            "flows":["book-desk","read-booking","cancel-booking"],
            "platforms":["web","ios"]
        })
    );
    assert_eq!(product.impact("cancel-booking")?.features, ["release"]);
    assert!(product.impact("absent").is_err());
    assert_eq!(
        product.reachable_actions("book-desk")?,
        BTreeSet::from(["readBooking", "reserveDesk"])
    );
    let release = |platform| product.platform_links(platform)["features"]["release"].take();
    assert_eq!(release("web"), json!(["read-booking"]));
    assert_eq!(release("ios"), json!(["cancel-booking", "read-booking"]));
    Ok(())
}

#[test]
fn nested_flow_closure_and_check_ownership() -> Result<()> {
    let mut root = state();
    root["features"]["preview"] = json!({"goal":"Check a desk","flows":{
        "preview-booking":{"as":"member","story":"Preview.","steps":[{"book":{"use":"book-desk"}}]},
        "isolated":{"as":"member","story":"Inspect.","steps":[{"see":"Look."}]}
    }});
    root["product"]["checks"] = json!({"global":"Every member can preview."});
    let spec = resolve(root)?;
    assert_eq!(
        spec.impact("read-booking")?.flows,
        [
            "book-desk",
            "read-booking",
            "cancel-booking",
            "preview-booking"
        ]
    );
    assert!(spec.state()["features"]["preview"].get("checks").is_none());
    assert_eq!(
        spec.view()["features"]["preview"]["checks"],
        spec.state()["product"]["checks"]
    );
    assert_eq!(
        spec.view()["flows"]["isolated"]["checks"],
        spec.state()["product"]["checks"]
    );
    assert_eq!(
        spec.view()["checks"]["global"]["promise"],
        "Every member can preview."
    );
    Ok(())
}

#[test]
fn actions_inherit_checks_from_their_declaring_feature_and_flow() -> Result<()> {
    let mut root = state();
    root["product"]["checks"] = json!({"session":{"expect":"Members sign in.","basis":"proposed"}});
    root["features"]["release"]["checks"] = json!({"history":"Keep cancellation history."});
    let cancel =
        &mut root["features"]["release"]["flows"]["cancel-booking"]["actions"]["cancelBooking"];
    cancel["errors"]["signed_out"] = json!("session");
    cancel["errors"]["missing_history"] = json!("history");
    let read = &mut root["features"]["reserve"]["flows"]["read-booking"]["actions"]["readBooking"];
    read["checks"] = json!(["private", "session", "released"]);
    let spec = resolve(root.clone())?;
    assert_eq!(spec.state(), &root);
    let checks = &spec.view()["checks"];
    let expected = json!(["session", "history", "released", "owner-only"]);
    assert_eq!(spec.actions()["cancelBooking"]["checks"], expected);
    assert_eq!(
        spec.view()["flows"]["cancel-booking"]["actions"]["cancelBooking"]["checks"],
        expected
    );
    // release uses read-booking, but its checks stay local to the actions it declares.
    assert_eq!(
        spec.actions()["readBooking"]["checks"],
        json!(["session", "private", "released"])
    );
    assert_eq!(checks["history"]["actions"], json!(["cancelBooking"]));
    assert_eq!(
        checks["session"]["actions"],
        json!(["reserveDesk", "readBooking", "cancelBooking"])
    );

    let cancel =
        &mut root["features"]["release"]["flows"]["cancel-booking"]["actions"]["cancelBooking"];
    cancel["checks"] = json!([]);
    cancel["errors"] = json!({"signed_out":"session"});
    let spec = resolve(root)?;
    assert_eq!(
        spec.actions()["cancelBooking"]["checks"],
        json!(["session", "history"])
    );
    Ok(())
}

#[test]
fn recursive_composition_and_duplicates_are_rejected() {
    let mut root = state();
    root["features"]["reserve"]["flows"]["read-booking"]["steps"][0]["open"] =
        json!({"use":"book-desk"});
    reject(root, "Recursive");
    let mut root = state();
    root["features"]["release"]["flows"]["book-desk"] =
        root["features"]["reserve"]["flows"]["book-desk"].clone();
    reject(root, "Duplicate shared flow");
    let mut root = state();
    root["features"]["release"]["flows"]["cancel-booking"]["actions"]["readBooking"] =
        root["features"]["reserve"]["flows"]["read-booking"]["actions"]["readBooking"].clone();
    reject(root, "Duplicate action: readBooking");
    let mut root = state();
    root["product"]["checks"] = json!({"confirmed":"Duplicate."});
    reject(root, "Duplicate check");
}

#[test]
fn shared_actions_check_the_role_at_each_call() -> Result<()> {
    let mut doc = state();
    doc["product"]["roles"]["visitor"] = json!("A guest at the office.");
    // The caller precedes the flow that declares readBooking.
    let book = &mut doc["features"]["reserve"]["flows"]["book-desk"];
    book["as"] = json!("visitor");
    book["steps"][0]["choose"] = json!({"perform":"readBooking"});
    book["steps"][1]["confirm"]["as"] = json!("member");
    reject(
        doc.clone(),
        "role visitor is not allowed to perform readBooking",
    );

    doc["features"]["reserve"]["flows"]["read-booking"]["actions"]["readBooking"]
        .as_object_mut()
        .unwrap()
        .shift_remove("allow");
    resolve(doc.clone())?;
    doc["features"]["reserve"]["flows"]["read-booking"]["actions"]["readBooking"]["allow"] =
        json!(["member", "visitor"]);
    let spec = resolve(doc.clone())?;
    let read = &spec.actions()["readBooking"];
    assert_eq!(read["feature"], "reserve");
    assert_eq!(read["flow"], "read-booking");
    assert_eq!(read["allow"], json!(["member", "visitor"]));

    doc["features"]["reserve"]["flows"]["book-desk"]["as"] = json!("member");
    doc["features"]["reserve"]["flows"]["book-desk"]["steps"][1]["confirm"]["as"] =
        json!("visitor");
    reject(doc, "role visitor is not allowed to perform reserveDesk");
    Ok(())
}

#[test]
fn named_references_and_exclusive_steps() {
    let feature = invalid_at("/features");
    feature("reserve", json!({"goal":"Missing flow"}), "/features");
    feature(
        "release/uses",
        json!(["read-booking", "read-booking"]),
        "/features",
    );
    feature("release/uses", json!(["absent"]), "unknown reference");
    feature("release/uses", json!(["cancel-booking"]), "Duplicate flow");

    let flow = invalid_at("/features/reserve/flows/book-desk");
    flow("as", json!("missing"), "flow role");
    flow("steps", json!([{"a":"one"},{"a":"two"}]), "duplicate");
    flow("steps", json!([{"a":"one","b":"two"}]), "/features");
    flow(
        "steps/0/choose",
        json!({"as":"unknown","intent":"Read"}),
        "step role",
    );
    flow("steps/1/confirm/perform", json!("unknown"), "step action");
    let allow = "actions/reserveDesk/allow";
    flow(
        allow,
        json!(["member", "missing"]),
        "reserveDesk.allow: unknown role missing",
    );
    flow(
        allow,
        json!(["member", "member"]),
        "/actions/reserveDesk/allow",
    );
    flow(allow, json!([]), "/actions/reserveDesk/allow");
    flow("steps/2/verify/use", json!("unknown"), "component flow");
    flow(
        "steps/2/verify",
        json!({"use":"read-booking","perform":"readBooking","intent":"Read"}),
        "/features",
    );
}

#[test]
fn scope_is_enforced_for_composition_and_bindings() {
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["platforms"] = json!(["web"]);
    doc["features"]["reserve"]["flows"]["read-booking"]["platforms"] = json!(["ios"]);
    reject(doc, "no common platform");
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["platforms"] = json!(["ios"]);
    reject(doc, "bound feature scope");
    let mut doc = state();
    doc["features"]["release"]["platforms"] = json!(["android"]);
    reject(doc, "unknown reference");
}

#[test]
fn screen_bindings_can_omit_optional_parameters_and_check_supplied_types() -> Result<()> {
    let mut doc = state();
    doc["model"]["action_templates"]["preferences"] = json!({
        "inputs":{"alternate":{"type":"Id","required":false}}
    });
    doc["features"]["reserve"]["flows"]["book-desk"]["actions"]["reserveDesk"]["with"] =
        json!(["preferences"]);
    resolve(doc.clone())?;
    doc["platforms"]["web"]["document"]["screens"]["map"]["bindings"][0]["inputs"]["alternate"] =
        json!("selectedDay");
    reject(doc, "Invalid context type");
    Ok(())
}

#[test]
fn surface_hierarchy_anchors_and_triggers() {
    let trace = invalid_at("/platforms/ios/document/flows/booking-details");
    trace("implements/cancel-booking/find", json!(2), "invalid visit");
    trace(
        "implements/cancel-booking",
        json!({"missing":1}),
        "step anchor",
    );
    trace("implements/cancel-booking", json!({}), "/platforms");
    trace("visits/1/via/control", json!("missing"), "incoming trigger");
    trace(
        "visits/0",
        json!({"screen":"detail","via":{"kind":"sequence-only"}}),
        "/platforms",
    );
    trace("visits/1", json!({"screen":"canceled"}), "/platforms");

    let screen = invalid_at("/platforms/web/document/screens/map");
    screen("regions/0/parent", json!("selection"), "Region cycle");
    screen("controls/0/region", json!("absent"), "control region");
    screen("controls/0/id", json!("selection"), "Ambiguous");
    screen("checks/0/ref", json!("absent"), "screen check");
    screen("bindings/0/control", json!("absent"), "bound control");
    screen("bindings/0/inputs", json!({}), "screen inputs");
    for bounds in [json!([0, 0, 101, 100]), json!([0, 0, 50])] {
        let mut doc = state();
        doc["platforms"]["ios"]["document"]["screens"]["detail"]["regions"][0]["bounds"] = bounds;
        reject(doc, "/platforms");
    }
}

#[test]
fn model_files_and_inline_models_have_the_same_export() -> Result<()> {
    let entry = Path::new(ENTRY);
    let mut inline = read_yaml(entry)?;
    let dir = entry.parent().unwrap();
    inline["model"] = read_yaml(&dir.join("model.yaml"))?;
    let expected = inline["model"].clone();
    let spec = Spec::resolve(inline, dir)?;
    assert_eq!(spec.state()["model"], expected);
    assert_eq!(spec.state(), desk().state());
    assert_eq!(spec.view(), desk().view());
    assert_eq!(spec.actions(), desk().actions());
    assert_eq!(resolve(spec.state().clone())?.state(), spec.state());
    Ok(())
}

#[test]
fn model_references_are_exclusive_and_cannot_chain() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut doc = state();
    doc["model"] = json!({"file":"model.yaml"});
    fs::write(tmp.path().join("model.yaml"), "file: other.yaml\n")?;
    let error = Spec::resolve(doc.clone(), tmp.path())
        .err()
        .expect("accepted a second file");
    assert!(error.to_string().contains("must define the model directly"));
    fs::write(tmp.path().join("model.yaml"), "types: 123\n")?;
    let error = Spec::resolve(doc.clone(), tmp.path())
        .err()
        .expect("invalid model accepted");
    assert!(error.to_string().contains("/model"));
    doc["model"] = json!({"document":{}});
    reject(doc, "/model");
    let mut old = state();
    let model = old.as_object_mut().unwrap().shift_remove("model").unwrap();
    old["includes"] = json!({"model":{"document":model}});
    reject(old, "includes.model.document");
    Ok(())
}

#[test]
fn grammar_checks_names_and_package_references() {
    let root = invalid_at("");
    root("product/name", json!("a\nb"), "/product/name");
    root("product/roles", json!({}), "/product/roles");
    let mut doc = state();
    doc["model"]["actions"] = json!({});
    reject(doc, "/model");
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["actions"]["reserveDesk"]["flow"] =
        json!("book-desk");
    reject(doc, "/actions/reserveDesk");
    root(
        "model",
        json!({"examples":{"file":"examples.yaml"}}),
        "/model",
    );
    root("model", json!({"file":"model.yaml","types":{}}), "/model");
    let detail = &desk().state()["platforms"]["ios"]["document"]["screens"]["detail"];
    for id in ["A", "abc--def", "valid/bad", "bad\n"] {
        root("platforms", json!({(id):{"file":"web.yaml"}}), "/platforms");
        root(
            "platforms/ios/document/screens",
            json!({(id):detail}),
            "/platforms",
        );
    }
}

#[test]
fn unsupported_sources_and_documented_claims() -> Result<()> {
    let mut doc = state();
    doc["features"]["reserve"]["flows"]["book-desk"]["checks"]["confirmed"] = json!({
        "basis":"documented", "expect":"Desk held.",
        "links":[{"url":"https://example.org/desk","title":"Desk policy"}]
    });
    reject(doc.clone(), "source URL");
    doc["model"]["sources"] = json!({"guide":{"title":"Desk policy","url":"https://example.org/desk","supports":["confirmed"]}});
    resolve(doc.clone())?;
    for (field, value) in [
        ("checked", "2025-02-29"),
        ("url", "https://example.org/invalid path"),
        ("url", "../desk-policy.md"),
    ] {
        let mut bad = doc.clone();
        bad["model"]["sources"]["guide"][field] = json!(value);
        reject(bad, "/model");
    }
    doc["model"]["sources"]["guide"]["basis"] = json!("proposed");
    reject(doc, "source URL");
    Ok(())
}

#[test]
fn types_storage_and_state_transitions() {
    let model = invalid_at("/model");
    let reference = "types/Booking/properties/id/$ref";
    model(
        reference,
        json!("#/$defs/Unknown"),
        "Unknown domain reference",
    );
    model(reference, json!("https://example.org"), "must be local");
    model("storage/keys/Booking", json!(["unknown"]), "Unknown field");
    model("context/bookingId/type", json!("Day"), "context type");
    let read = invalid_at("/features/reserve/flows/read-booking/actions/readBooking");
    read("result", json!("Unknown[]"), "domain type");
    read("errors/unavailable", json!("conflict"), "failure check");
    let action = invalid_at("/features/release/flows/cancel-booking/actions/cancelBooking");
    action("kind", json!("query"), "cannot change");
    action("changes/0/to", json!("missing"), "Booking.status");
    action("changes/0/field", json!("missing"), "Booking.missing");
    action("changes/0/from", json!([]), "origin");
}

#[test]
fn inherited_properties_and_nested_relationships() -> Result<()> {
    let mut root = state();
    let model = &mut root["model"];
    model["types"]["Identity"] = json!({"type":"object","properties":{"id":{"type":"string"}}});
    model["types"]["Booking"]["allOf"] = json!([{"$ref":"#/$defs/Identity"}]);
    model["types"]["Booking"]["properties"]
        .as_object_mut()
        .unwrap()
        .shift_remove("id");
    model["types"]["Booking"]["properties"]["office"] = json!({"$ref":"#/$defs/Identity"});
    model["storage"]["relationships"] =
        json!([{"parent":"Booking","child":"Booking","field":"office.id","key":"id"}]);
    resolve(root.clone())?;
    root["model"]["storage"]["relationships"][0]["field"] = json!("office.unknown");
    reject(root, "Unknown relationship field");
    Ok(())
}

#[test]
fn yaml_is_strict_and_preserves_text() {
    assert_eq!(
        parse_yaml("id: on\ndate: 2026-01-01\nflag: false\nalias: no").unwrap(),
        json!({"id":"on","date":"2026-01-01","flag":false,"alias":"no"})
    );
    for s in [
        "id: a\nid: b",
        "outer: {1: one}",
        "x: .inf",
        "x: .nan",
        "true: false",
        "a: 1\n---\nb: 2",
    ] {
        assert!(parse_yaml(s).is_err(), "{s}");
    }
}

#[test]
fn check_uses_only_yaml_entries() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().to_str().unwrap();
    let notes = tmp.path().join("main.md");
    fs::write(&notes, "# Notes")?;
    assert!(cli(&["check", dir], false).contains("No main.yaml"));
    fs::copy(
        "tests/fixtures/reading-list/main.yaml",
        tmp.path().join("main.yaml"),
    )?;
    assert_eq!(cli(&["check", dir], true).lines().count(), 1);
    assert!(cli(&["check", notes.to_str().unwrap()], false).contains("Expected a .yaml"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn local_files_cannot_escape_via_symlink() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("product");
    fs::create_dir(&root)?;
    fs::write(tmp.path().join("outside.yaml"), "{}")?;
    std::os::unix::fs::symlink(tmp.path().join("outside.yaml"), root.join("model.yaml"))?;
    let mut doc = state();
    doc["model"] = json!({"file":"model.yaml"});
    let err = Spec::resolve(doc, &root).err().expect("accepted symlink");
    assert!(err.to_string().contains("outside package"));
    Ok(())
}

#[test]
fn projection_preserves_portable_state() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let out = temp.path().join("starter");
    desk().project(&out)?;
    assert!(
        desk()
            .project(&out)
            .unwrap_err()
            .to_string()
            .contains("already exists")
    );
    assert!(out.join("platforms/web/map.html").is_file());
    assert!(out.join("platforms/ios/detail.swift").is_file());
    let entry = temp.path().join("state.yaml");
    fs::copy(out.join("state.yaml"), &entry)?;
    assert_eq!(Spec::load(&entry)?.state(), desk().state());

    assert!(!out.join("acceptance").exists());
    Ok(())
}
