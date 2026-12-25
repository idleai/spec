//! Direct native protocol controls; no receipt adapter or outcome vocabulary is involved.
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
};

struct Fixture {
    dir: tempfile::TempDir,
}
impl Fixture {
    fn new(cases: Value) -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        fs::write(
            fixture.dir.path().join("main.yaml"),
            r#"format: idle-spec/0.1.1/product
product: {name: Sample, purpose: Preview an item., roles: {reader: A visitor.}}
features:
  catalog:
    goal: Inspect an item.
    flows:
      preview:
        as: reader
        story: Open the preview.
        steps: [{open: Select the item.}]
        checks: {title: Show the title., stock: Show stock.}
"#,
        )
        .unwrap();
        fixture.inventory(cases);
        fixture
    }
    fn inventory(&self, cases: Value) {
        // JSON is valid YAML and preserves arbitrary typed expectations exactly.
        fs::write(
            self.dir.path().join("scope.yaml"),
            json!({
                "product":"Sample", "revision":"demo", "cases":cases
            })
            .to_string(),
        )
        .unwrap();
    }
    fn run(&self, observations: Option<&Value>, extra: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_spec-reconciler"));
        command.current_dir(self.dir.path()).args([
            "assess",
            "main.yaml",
            "--inventory",
            "scope.yaml",
        ]);
        if let Some(batch) = observations {
            fs::write(self.dir.path().join("observations.json"), batch.to_string()).unwrap();
            command.args(["--observations", "observations.json"]);
        }
        command.args(extra).output().unwrap()
    }
    fn batch(&self, results: Value) -> Value {
        let report = successful(self.run(None, &[]));
        json!({"revision":"demo", "inventory_sha256":report["inventory_sha256"], "results":results})
    }
    fn assess(&self, results: Value) -> Value {
        successful(self.run(Some(&self.batch(results)), &[]))
    }
}
fn successful(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn rejected(output: Output) {
    assert!(
        !output.status.success(),
        "unexpected success: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        output.stdout.is_empty(),
        "a rejected batch must not publish a report"
    );
}
fn case(id: &str, expected: Value) -> Value {
    json!({"id":id,"group":"catalog","rule":{"kind":"all_required","members":["a","b","c"]},
        "binding":{"flow":"preview","target":{"kind":"check","name":"title","expect":"Show the title.","expected":expected}}})
}
fn observed(id: &str, actual: Value) -> Value {
    json!({"id":id,"actual":actual,"evidence":format!("file:///opaque#{id}")})
}
fn unavailable(id: &str) -> Value {
    json!({"id":id,"unavailable":"producer unavailable","evidence":format!("file:///opaque#{id}")})
}
fn results(members: Value) -> Value {
    json!([{"id":"one","members":members}])
}
fn gap(case: &str, member: &str, unavailable: bool) -> Value {
    json!({"case":case,"member":member,"code":if unavailable {"unavailable_member"} else {"missing_member"},
        "reason":if unavailable {json!("producer unavailable")} else {Value::Null}})
}

#[test]
fn reduction_retains_each_member_and_every_gap() {
    let fixture = Fixture::new(json!([case("one", json!(true))]));
    let controls = [
        (
            json!([
                observed("a", json!(true)),
                observed("b", json!(true)),
                observed("c", json!(true))
            ]),
            "passed",
            json!([]),
        ),
        (
            json!([
                observed("a", json!(false)),
                observed("b", json!(true)),
                observed("c", json!(true))
            ]),
            "failed",
            json!([]),
        ),
        (
            json!([]),
            "unobserved",
            json!([
                gap("one", "a", false),
                gap("one", "b", false),
                gap("one", "c", false)
            ]),
        ),
        (
            json!([observed("a", json!(true)), unavailable("b")]),
            "unobserved",
            json!([gap("one", "b", true), gap("one", "c", false)]),
        ),
        (
            json!([observed("a", json!(false)), unavailable("b")]),
            "failed",
            json!([gap("one", "b", true), gap("one", "c", false)]),
        ),
    ];
    for (members, status, diagnostics) in controls {
        let data = fixture.assess(results(members.clone()));
        assert_eq!(data["cases"][0]["status"], status);
        assert_eq!(data["diagnostics"], diagnostics);
        assert_eq!(data["total"], 1);
        assert_eq!(data["counts"][status], 1);
        assert_eq!(data["groups"]["catalog"][status], 1);
        assert_eq!(data["expectations_matched"], 1);
        assert_eq!(data["observations_passed"], u64::from(status == "passed"));
        assert_eq!(data["cases"][0]["evidence"], Value::Null);
        let detail = data["cases"][0]["members"].as_array().unwrap();
        assert_eq!(detail.len(), 3);
        for (index, id) in ["a", "b", "c"].iter().enumerate() {
            let row = &detail[index];
            assert_eq!(row["id"], *id);
            let input = members.as_array().unwrap().iter().find(|m| m["id"] == *id);
            match input {
                Some(m) if m.get("actual").is_some() => {
                    assert_eq!(row["actual"], m["actual"]);
                    assert_eq!(
                        row["status"],
                        if m["actual"] == true {
                            "passed"
                        } else {
                            "failed"
                        }
                    );
                    assert_eq!(row["evidence"], m["evidence"]);
                    assert!(row.get("unavailable").is_none());
                }
                Some(m) => {
                    assert_eq!(row["status"], "unobserved");
                    assert_eq!(row["unavailable"], m["unavailable"]);
                    assert_eq!(row["evidence"], m["evidence"]);
                    assert!(row.get("actual").is_none());
                }
                None => {
                    assert_eq!(row, &json!({"id":id,"status":"unobserved","evidence":null}));
                }
            }
        }
    }
    let absent = successful(fixture.run(None, &[]));
    let empty = fixture.assess(results(json!([])));
    assert_eq!(absent["cases"], empty["cases"]);
    assert_eq!(absent["diagnostics"], empty["diagnostics"]);
}

#[test]
fn equality_is_typed_and_explicit_null_is_observed() {
    for expected in [
        Value::Null,
        json!(false),
        json!(7),
        json!("7"),
        json!([1,null,{"nested":true}]),
        json!({"actual":null,"members":[1,2]}),
    ] {
        let mut declaration = case("one", expected.clone());
        declaration["rule"]["members"] = json!(["a"]);
        let fixture = Fixture::new(json!([declaration]));
        let data = fixture.assess(results(json!([observed("a", expected.clone())])));
        assert_eq!(data["cases"][0]["status"], "passed");
        assert_eq!(
            data["cases"][0]["members"][0].get("actual"),
            Some(&expected)
        );
        let mismatch = if expected.is_string() {
            json!(7)
        } else {
            json!("different")
        };
        assert_eq!(
            fixture.assess(results(json!([observed("a", mismatch)])))["cases"][0]["status"],
            "failed"
        );
        rejected(fixture.run(
            Some(&fixture.batch(results(json!([{"id":"a","evidence":"opaque"}])))),
            &[],
        ));
    }
}

#[test]
fn permutations_are_canonical_and_review_limit_does_not_hide_gaps() {
    let mut second = case("two", json!(true));
    second["rule"]["members"] = json!(["c", "b", "a"]);
    let fixture = Fixture::new(json!([second, case("one", json!(true))]));
    let first = json!([{"id":"two","members":[unavailable("c"),observed("a",json!(false))]},
        {"id":"one","members":[unavailable("b"),observed("a",json!(true))]}]);
    let reversed = json!([{"id":"one","members":[observed("a",json!(true)),unavailable("b")]},
        {"id":"two","members":[observed("a",json!(false)),unavailable("c")]}]);
    let a = fixture.assess(first);
    let batch = fixture.batch(reversed);
    let b = successful(fixture.run(Some(&batch), &["--review-limit", "0"]));
    assert_eq!(a["cases"], b["cases"]);
    assert_eq!(a["cases"][0]["id"], "two");
    assert_eq!(
        a["diagnostics"],
        json!([
            gap("one", "b", true),
            gap("one", "c", false),
            gap("two", "b", false),
            gap("two", "c", true)
        ])
    );
    assert_eq!(a["diagnostics"], b["diagnostics"]);
    assert!(b["review"].as_array().unwrap().is_empty());
}

#[test]
fn declarations_precede_reduction_but_members_still_explain_evidence() {
    let mut changed = case("changed", json!(true));
    changed["binding"]["target"]["expect"] = json!("Old text.");
    let mut missing = case("missing", json!(true));
    missing["binding"]["flow"] = json!("absent");
    let mut unmapped = case("unmapped", json!(true));
    unmapped.as_object_mut().unwrap().remove("binding");
    let fixture = Fixture::new(json!([
        changed,
        missing,
        unmapped,
        case("gap", json!(true)),
        case("failure", json!(true))
    ]));
    let data = fixture.assess(json!([
        {"id":"changed","members":[observed("a",json!(false))]},
        {"id":"missing","members":[observed("a",json!(false))]},
        {"id":"unmapped","members":[observed("a",json!(true))]},
        {"id":"failure","members":[observed("a",json!(false))]}
    ]));
    for (i, status) in ["changed", "missing", "unmapped", "unobserved", "failed"]
        .iter()
        .enumerate()
    {
        assert_eq!(data["cases"][i]["status"], *status);
        assert_eq!(data["counts"][*status], 1);
    }
    assert_eq!(data["cases"][0]["members"][0]["status"], "failed");
    assert_eq!(data["cases"][1]["members"][0]["status"], "failed");
    assert_eq!(data["cases"][2]["members"][0]["status"], "unmapped");
    assert_eq!(data["cases"][2]["members"][1]["status"], "unobserved");
    assert_eq!(data["diagnostics"].as_array().unwrap().len(), 11);
    assert_eq!(data["total"], 5);
    assert_eq!(data["expectations_matched"], 2);
    assert_eq!(data["observations_passed"], 0);
    assert_eq!(
        data["review"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["case"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["failure", "changed", "missing", "unmapped", "gap"]
    );
    fs::write(
        fixture.dir.path().join("surfaces.tsv"),
        "surface\tgroup\targuments\treviewed_checks\npreview\tcatalog\t-\ttitle stock\n",
    )
    .unwrap();
    let surfaces = successful(fixture.run(None, &["--surfaces", "surfaces.tsv"]));
    assert!(
        surfaces["surfaces"]["rows"][0]["cases"]
            .get("missing")
            .is_none()
    );
    assert!(
        surfaces["surfaces"]["rows"][0]["cases"]
            .get("changed")
            .is_some()
    );
    assert_eq!(
        surfaces["surfaces"]["rows"][0]["checks_without_case"],
        json!(["stock"])
    );
}

#[test]
fn invalid_rules_are_rejected_even_without_a_binding() {
    for rule in [
        Value::Null,
        json!({"kind":"other","members":["a"]}),
        json!({"kind":"all_required","members":[]}),
        json!({"kind":"all_required","members":["a","a"]}),
        json!({"kind":"all_required","members":[""]}),
        json!({"kind":"all_required","members":[" padded"]}),
        json!({"kind":"all_required","members":["padded "]}),
        json!({"kind":"all_required","members":["a\nb"]}),
        json!({"kind":"all_required","members":[1]}),
        json!({"kind":"all_required","members":["a"],"extra":true}),
        json!({"kind":"all_required"}),
    ] {
        for binding in [true, false] {
            let mut declaration = case("one", json!(true));
            declaration["rule"] = rule.clone();
            if !binding {
                declaration.as_object_mut().unwrap().remove("binding");
            }
            rejected(Fixture::new(json!([declaration])).run(None, &[]));
        }
    }
}

#[test]
fn malformed_batches_never_publish_partial_success_even_after_failure() {
    let bad_members = [
        json!({"id":"foreign","actual":true,"evidence":"opaque"}),
        observed("a", json!(true)),
        json!({"id":"b","actual":null,"unavailable":"reason","evidence":"opaque"}),
        json!({"id":"b","evidence":"opaque"}),
        json!({"id":"b","actual":true}),
        json!({"id":"b","actual":true,"evidence":"  "}),
        json!({"id":"b","unavailable":"","evidence":"opaque"}),
        json!({"id":"b","actual":true,"evidence":"opaque","status":"passed"}),
        json!({"id":"b","unavailable":"reason","evidence":" "}),
    ];
    for state in ["matched", "changed", "missing", "unmapped"] {
        let mut declaration = case("one", json!(true));
        match state {
            "changed" => declaration["binding"]["target"]["expect"] = json!("Old text."),
            "missing" => declaration["binding"]["flow"] = json!("absent"),
            "unmapped" => {
                declaration.as_object_mut().unwrap().remove("binding");
            }
            _ => {}
        }
        let fixture = Fixture::new(json!([declaration]));
        for bad in &bad_members {
            let batch = fixture.batch(results(json!([observed("a", json!(false)), bad])));
            rejected(fixture.run(Some(&batch), &[]));
        }
        for rows in [
            json!([{"id":"one","actual":true,"evidence":"{\"checks\":[true,true,true]}"}]),
            json!([{"id":"one","members":[],"actual":true,"evidence":"opaque"}]),
            json!([{"id":"one","members":[],"status":"passed"}]),
            json!([{"id":"one","members":[]},{"id":"one","members":[]}]),
            json!([{"id":"one","members":[]},{"id":"foreign","members":[]}]),
            json!([{"id":"one","members":null}]),
        ] {
            rejected(fixture.run(Some(&fixture.batch(rows)), &[]));
        }
    }
}

#[test]
fn legacy_structured_values_and_output_shape_remain_unchanged() {
    let value = json!({"members":[{"actual":null}],"unavailable":"ordinary data"});
    let mut declaration = case("one", value.clone());
    declaration.as_object_mut().unwrap().remove("rule");
    let fixture = Fixture::new(json!([declaration]));
    let rows = json!([{"id":"one","actual":value,"evidence":"legacy opaque"}]);
    let data = fixture.assess(rows);
    assert_eq!(
        data["cases"][0],
        json!({"id":"one","group":"catalog","status":"passed","check":"title","evidence":"legacy opaque"})
    );
    assert!(data.get("diagnostics").is_none());
    rejected(fixture.run(Some(&fixture.batch(results(json!([])))), &[]));
    rejected(fixture.run(
        Some(&fixture.batch(json!([{"id":"one","actual":value,"evidence":"legacy","extra":1}]))),
        &[],
    ));
}

#[test]
fn stale_revision_and_same_count_member_replacement_reject_old_evidence() {
    let fixture = Fixture::new(json!([case("one", json!(true))]));
    let mut batch = fixture.batch(results(json!([])));
    batch["revision"] = json!("old");
    rejected(fixture.run(Some(&batch), &[]));
    batch["revision"] = json!("demo");
    batch["inventory_sha256"] = json!("wrong");
    rejected(fixture.run(Some(&batch), &[]));
    let old_batch = fixture.batch(results(json!([])));
    let mut replacement = case("one", json!(true));
    replacement["rule"]["members"] = json!(["a", "b", "replacement"]);
    fixture.inventory(json!([replacement]));
    rejected(fixture.run(Some(&old_batch), &[]));
}

#[test]
fn member_ids_are_case_scoped_case_sensitive_and_not_normalized() {
    let mut declaration = case("one", json!(true));
    declaration["rule"]["members"] = json!(["A", "a", "é", "e\u{301}"]);
    let mut second = declaration.clone();
    second["id"] = json!("two");
    let fixture = Fixture::new(json!([declaration, second]));
    let data = fixture.assess(json!([
        {"id":"one","members":[observed("A",json!(true)),observed("a",json!(true)),observed("é",json!(true)),observed("e\u{301}",json!(true))]},
        {"id":"two","members":[observed("A",json!(true)),observed("a",json!(true)),observed("é",json!(true)),observed("e\u{301}",json!(true))]}
    ]));
    assert_eq!(data["observations_passed"], 2);
    assert_eq!(data["diagnostics"], json!([]));
    assert_eq!(
        data["cases"][0]["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["A", "a", "e\u{301}", "é"]
    );
}

#[test]
fn failed_cases_rotate_groups_before_revisiting_a_group() {
    let mut declarations = Vec::new();
    let mut observations = Vec::new();
    for (id, group) in [("first", "a"), ("second", "a"), ("third", "b")] {
        let mut declaration = case(id, json!(true));
        declaration["group"] = json!(group);
        declarations.push(declaration);
        observations.push(json!({"id":id,"members":[observed("a",json!(false))]}));
    }
    let fixture = Fixture::new(json!(declarations));
    let batch = fixture.batch(json!(observations));
    let data = successful(fixture.run(Some(&batch), &["--review-limit", "2"]));
    assert_eq!(
        data["review"],
        json!([
            {"task":"investigate-failure","group":"a","case":"first"},
            {"task":"investigate-failure","group":"b","case":"third"}
        ])
    );
    assert_eq!(data["diagnostics"].as_array().unwrap().len(), 6);
    assert_eq!(data["counts"]["failed"], 3);
    assert_eq!(data["groups"]["a"]["failed"], 2);
    assert_eq!(data["groups"]["b"]["failed"], 1);
}
