use anyhow::Result;
use serde_json::{Value, json};
use spec::{Fields, Spec, Workspace, parse_yaml};
use std::{fs, path::Path, process::Command};

fn compile(doc: Value) -> Result<Spec> {
    Spec::resolve(doc, Path::new("."))
}

fn rejected(doc: Value, message: &str) {
    let err = compile(doc).err().expect("invalid CLI accepted");
    assert!(
        format!("{err:#}").contains(message),
        "expected {message:?}, got {err:#}"
    );
}

#[test]
fn a_module_can_expose_existing_behavior_without_changing_the_product() -> Result<()> {
    let base = Spec::load(Path::new("tutorial/matchday/main.yaml"))?;
    assert_eq!(base.cli(), &json!({}));
    assert!(!base.state().has("cli") && !base.view().has("cli"));
    assert_eq!(base.cli_surface()?["$defs"], json!({}));
    let spec = Workspace::load(Path::new("tutorial/workspace.yaml"))?.product("matchday")?;
    assert_eq!(spec.api_surface()?, base.api_surface()?);
    assert_eq!(spec.state()["format"], spec::PRODUCT_FORMAT);
    let surface = spec.cli_surface()?;
    assert_eq!(surface["version"], "1.1.0");
    assert_eq!(&surface["cli"], spec.cli());
    let commands = &spec.cli()["matchday"]["commands"];
    let score = &commands["score"];
    assert_eq!(score["path"], json!(["matchday", "score"]));
    assert_eq!(
        score["inputs"]["match"],
        json!({"type":"MatchId","required":true})
    );
    assert!(!score["inputs"].has("output"));
    assert_eq!(score["options"]["--competition"]["type"], "CompetitionId");
    assert_eq!(score["options"]["--output"]["default"], "human");
    assert_eq!(score["target"]["action"], "readScore");
    assert_eq!(score["target"]["kind"], "query");
    assert_eq!(score["target"]["allow"], json!(["fan"]));
    assert_eq!(score["target"]["errors"]["unknown_match"], "known-match");
    assert_eq!(score["errors"]["unknown_match"], "MissingMatch");
    assert_eq!(
        spec.actions()["readScore"]["cli"],
        json!([["matchday", "score"]])
    );
    assert_eq!(
        spec.view()["flows"]["show-score"]["actions"]["readScore"]["cli"],
        spec.actions()["readScore"]["cli"]
    );
    let sync = &commands["sync"];
    assert_eq!(sync["target"]["as"], "fan");
    assert_eq!(sync["inputs"]["seen"]["required"], false);
    assert_eq!(
        sync["result"]["properties"]["score"]["$ref"],
        "#/$defs/Score"
    );
    assert_eq!(
        spec.view()["flows"]["sync-match"]["cli"],
        json!([["matchday", "sync"]])
    );
    assert_eq!(commands["publish"]["target"]["service"], "scores");
    assert_eq!(commands["publish"]["target"]["kind"], "command");
    assert_eq!(
        commands["publish"]["exits"]["errors"]["revision_conflict"]["stdout"],
        "payload"
    );
    for name in [
        "OutputFormat",
        "RevisionProblem",
        "Goals",
        "MissingMatch",
        "Score",
    ] {
        assert!(surface["$defs"].has(name), "{name}");
    }
    assert!(!surface["$defs"].has("Match"));

    let source = &spec.state()["cli"]["matchday"]["commands"]["score"];
    assert!(!source.has("options") && !source.has("target"));
    assert_eq!(compile(spec.state().clone())?.view(), spec.view());
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("starter");
    spec.project(&out)?;
    let written: Value = serde_json::from_slice(&fs::read(out.join("shared/cli.json"))?)?;
    assert_eq!(&written, spec.cli());
    assert_eq!(Spec::load(&out.join("state.yaml"))?.cli_surface()?, surface);
    base.project(&tmp.path().join("old"))?;
    assert!(!tmp.path().join("old/shared/cli.json").exists());
    Ok(())
}

#[test]
fn export_uses_the_same_workspace_selection_and_output_rules_as_api() -> Result<()> {
    let export = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_spec"))
            .arg("cli")
            .args(args)
            .output()
    };
    let console = export(&["tutorial"])?;
    assert!(console.status.success(), "{:?}", console.stderr);
    let expected: Value = serde_json::from_slice(&console.stdout)?;
    assert_eq!(expected["product"], "Matchday");
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("commands.json");
    let file = export(&[
        "tutorial/workspace.yaml",
        "--product",
        "matchday",
        "-o",
        out.to_str().unwrap(),
    ])?;
    assert!(file.status.success() && file.stdout.is_empty());
    assert_eq!(fs::read(&out)?, console.stdout);
    let empty = export(&["tutorial/matchday"])?;
    let empty: Value = serde_json::from_slice(&empty.stdout)?;
    assert_eq!(empty["cli"], json!({}));
    assert!(!export(&["workspaces/kubernetes"])?.status.success());
    assert!(
        !export(&[
            "tutorial",
            "--product",
            "absent",
            "-o",
            out.to_str().unwrap()
        ])?
        .status
        .success()
    );
    assert_eq!(fs::read(out)?, console.stdout);
    Ok(())
}

fn product(node: Value) -> Value {
    let mut doc = parse_yaml(
        r#"
format: idle-spec/0.1.2/product
product:
  name: Reports
  purpose: Compile reports from recorded events.
  roles: {member: A person viewing their reports.}
features:
  reports:
    goal: Read reports.
    flows:
      browse:
        as: member
        story: View a report in a terminal.
        checks: {empty: Indicate when there are no events.}
        actions:
          read:
            kind: query
            inputs:
              name: Text
              count: {type: Count, required: false}
              tags: {type: 'Text[]', required: false}
              raw: {type: Flag, required: false}
            errors: {missing: empty}
            result: Text
          importEvents:
            kind: command
            inputs: {name: Text, events: 'Text[]'}
            result: Count
          count:
            kind: query
            inputs: {name: Count}
            result: Count
model:
  types:
    Text: {type: string}
    Flag: {type: boolean}
    Count: {type: integer, minimum: 1}
    Toggle: {$ref: '#/$defs/Flag'}
    Output: {enum: [text, lines]}
"#,
    )
    .unwrap();
    doc["cli"]["reports"] = node;
    doc
}

#[test]
fn standalone_and_nested_commands_preserve_aliases_streams_and_input_sources() -> Result<()> {
    let mut doc = product(parse_yaml(
        r#"
aliases: [rp]
options:
  --output: {type: Output, default: lines}
commands:
  data:
    commands:
      import:
        perform: importEvents
        env: {REPORT_NAME: name}
        stdin: {input: events, format: jsonl}
        stdout: json
        exits: {success: 0, usage: 2, failure: 1, interrupted: 130}
      show:
        aliases: [view]
        perform: read
        args: [name, {input: tags, mode: variadic}]
        options:
          --count: {input: count, env: REPORT_COUNT, default: 5, repeat: last}
          --raw: {input: raw, flag: true, aliases: [-r], default: false, conflicts: [--count]}
          --verbose: {type: Toggle, flag: true, requires: [--raw]}
        stdout: {by: --output, formats: {text: text, lines: jsonl}}
        stderr: text
        exits: {errors: {missing: 3}}
  print:
    perform: read
    args: [name, {input: tags, mode: passthrough}]
    stdout: bytes
  filter:
    perform: read
    args: [name]
    options:
      --tag: {input: tags, repeat: append, aliases: [-t], default: [new]}
"#,
    )?);
    doc["cli"]["summary"] = json!({"use":"browse"});
    let spec = compile(doc)?;
    let mapping = spec.cli_surface()?;
    let nested = &mapping["cli"]["reports"]["commands"]["data"]["commands"];
    assert_eq!(nested["import"]["stdin"]["format"], "jsonl");
    assert_eq!(nested["show"]["options"]["--output"]["type"], "Output");
    assert_eq!(nested["show"]["aliases"], json!(["view"]));
    assert_eq!(nested["show"]["target"]["errors"]["missing"], "empty");
    assert!(mapping["$defs"].has("Toggle"));
    assert_eq!(mapping["cli"]["summary"]["path"], json!(["summary"]));
    assert_eq!(
        spec.actions()["read"]["cli"],
        json!([
            ["reports", "data", "show"],
            ["reports", "print"],
            ["reports", "filter"]
        ])
    );
    assert_eq!(spec.view()["flows"]["browse"]["cli"], json!([["summary"]]));
    Ok(())
}

#[test]
fn bad_command_shapes_report_the_nested_field() {
    for (leaf, message) in [
        (json!({}), "exactly one of commands, perform or use"),
        (json!({"use":"browse","perform":"read"}), "exactly one"),
        (
            json!({"commands":{"nested":{"use":"browse"}},"use":"browse"}),
            "exactly one",
        ),
        (json!({"use":"a@@b"}), "/show/use"),
        (json!({"use":"browse","as":"member"}), "as"),
        (
            json!({"use":"browse","exits":{"success":256}}),
            "/show/exits/success",
        ),
        (
            json!({"use":"browse","exits":{"errors":{"oops":{"code":-1,"stdout":"none"}}}}),
            "/show/exits/errors/oops/code",
        ),
        (
            json!({"use":"browse","options":{"flag":{"type":"Text"}}}),
            "/show/options",
        ),
        (
            json!({"use":"browse","options":{"--x":{"input":"a","type":"Text"}}}),
            "/show/options/--x",
        ),
        (
            json!({"use":"browse","options":{"--x":{"input":"a","required":false}}}),
            "/show/options/--x",
        ),
        (
            json!({"use":"browse","stdin":{"input":"name","format":"raw"}}),
            "/show/stdin/format",
        ),
        (
            json!({"use":"browse","args":[{"input":"name","mode":"unknown"}]}),
            "/show/args/0/mode",
        ),
    ] {
        rejected(product(json!({"commands":{"show":leaf}})), message);
    }
    let mut doc = product(json!({"use":"browse"}));
    doc["cli"] = json!({});
    rejected(doc, "/cli");
}

#[test]
fn require_unambiguous_targets_and_compatible_input_bindings() {
    for (leaf, message) in [
        (json!({"perform":"browse"}), "unknown action browse"),
        (json!({"use":"read"}), "unknown flow read"),
        (json!({"perform":"read"}), "missing required input name"),
        (
            json!({"perform":"read","args":["other"]}),
            "unknown input other",
        ),
        (
            json!({"perform":"read","args":["name"],"options":{"-n":{"input":"name"}}}),
            "input name mapped twice",
        ),
        (
            json!({"perform":"read","env":{"NAME":"name"},"stdin":{"input":"name","format":"text"}}),
            "input name mapped twice",
        ),
        (
            json!({"perform":"read","args":["count","name"]}),
            "follows an optional",
        ),
        (
            json!({"perform":"read","args":[{"input":"tags","mode":"variadic"},"name"]}),
            "must be last",
        ),
        (
            json!({"perform":"read","args":[{"input":"name","mode":"variadic"}]}),
            "needs an array",
        ),
        (
            json!({"use":"browse","options":{"--x":{"type":"Unknown"}}}),
            "domain type",
        ),
        (
            json!({"use":"browse","options":{"--x":{"type":"Flag","default":"false"}}}),
            "invalid default",
        ),
        (
            json!({"perform":"read","args":["name"],"options":{"--x":{"input":"count","default":0}}}),
            "invalid default",
        ),
        (
            json!({"use":"browse","options":{"--x":{"type":"Text","repeat":"append"}}}),
            "needs an array",
        ),
        (
            json!({"use":"browse","options":{"--x":{"type":"Text","flag":true}}}),
            "needs a boolean",
        ),
    ] {
        rejected(product(leaf), message);
    }
    let mut doc =
        product(json!({"perform":"read","args":["name",{"input":"tags","mode":"passthrough"}]}));
    doc["features"]["reports"]["flows"]["browse"]["actions"]["read"]["inputs"]["tags"] =
        json!("Count[]");
    rejected(doc, "needs a string array");
}

#[test]
fn reject_ambiguous_names_and_impossible_option_pairs() {
    for (node, message) in [
        (
            json!({"aliases":["reports"],"use":"browse"}),
            "Duplicate command spelling reports",
        ),
        (
            json!({"commands":{"a":{"use":"browse","aliases":["b"]},"b":{"use":"browse"}}}),
            "Duplicate command spelling b",
        ),
        (
            json!({"options":{"--n":{"input":"name"}},"commands":{"one":{"perform":"read"},"two":{"perform":"count"}}}),
            "incompatible input types",
        ),
        (
            json!({"options":{"-q":{"type":"Text"}},"commands":{"a":{"use":"browse","options":{"-q":{"type":"Flag"}}}}}),
            "duplicate inherited option",
        ),
        (
            json!({"options":{"--quiet":{"type":"Flag","aliases":["-q"]}},"commands":{"a":{"use":"browse","options":{"-q":{"type":"Flag"}}}}}),
            "Duplicate option spelling -q",
        ),
        (
            json!({"use":"browse","options":{"--x":{"type":"Text","conflicts":["--x"]}}}),
            "self reference",
        ),
        (
            json!({"use":"browse","options":{"--x":{"type":"Text","requires":["-z"]}}}),
            "unknown option -z",
        ),
        (
            json!({"use":"browse","options":{"-x":{"type":"Text","requires":["-y"]},"-y":{"type":"Text","conflicts":["-x"]}}}),
            "requires and conflicts",
        ),
    ] {
        rejected(product(node), message);
    }
}

#[test]
fn output_formats_and_exit_payloads_follow_the_resolved_target() {
    for (node, message) in [
        (
            json!({"use":"browse","stdout":"json"}),
            "needs an exported result",
        ),
        (
            json!({"use":"browse","stderr":{"by":"--type","formats":{"text":"text"}}}),
            "unknown format option",
        ),
        (
            json!({"use":"browse","options":{"-o":{"type":"Text"}},"stdout":{"by":"-o","formats":{"text":"text"}}}),
            "needs a string enum",
        ),
        (
            json!({"use":"browse","options":{"-o":{"type":"Output"}},"stdout":{"by":"-o","formats":{"text":"text"}}}),
            "missing format",
        ),
        (
            json!({"use":"browse","options":{"-o":{"type":"Output"}},"stdout":{"by":"-o","formats":{"text":"text","lines":"text","extra":"text"}}}),
            "unknown format",
        ),
        (
            json!({"use":"browse","exits":{"errors":{"missing":3}}}),
            "unknown error missing",
        ),
        (
            json!({"perform":"read","args":["name"],"exits":{"errors":{"missing":{"code":3,"stdout":"payload"}}}}),
            "has no payload type",
        ),
    ] {
        rejected(product(node), message);
    }
}

#[test]
fn a_typed_error_cannot_write_to_a_silent_stream() {
    for stdout in [
        json!("none"),
        json!({"by":"-o","formats":{"text":"none","lines":"none"}}),
    ] {
        let mut doc = product(json!({
            "perform":"read","args":["name"],"options":{"-o":{"type":"Output"}},
            "stdout":stdout,"exits":{"errors":{"missing":{"code":3,"stdout":"payload"}}}
        }));
        doc["features"]["reports"]["flows"]["browse"]["actions"]["read"]["errors"]["missing"] =
            json!({"check":"empty","type":"Text"});
        rejected(doc, "error missing needs stdout");
    }
}
