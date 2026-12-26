//! Check the declared interface only. Never expand arguments or inspect the host.
use super::spellings;
use crate::{
    Fields, Object,
    domain::{Types, schema},
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::HashSet;

struct Inputs<'a> {
    fields: &'a Value,
    bound: HashSet<String>,
}

impl<'a> Inputs<'a> {
    fn bind(&mut self, id: &str) -> Result<&'a Value> {
        let input = self
            .fields
            .get(id)
            .with_context(|| format!("unknown input {id}"))?;
        ensure!(self.bound.insert(id.to_owned()), "input {id} mapped twice");
        Ok(input)
    }

    fn positions(&mut self, types: &Types, args: &[Value]) -> Result<()> {
        let mut optional = false;
        for (i, arg) in args.iter().enumerate() {
            let id = arg.as_str().unwrap_or_else(|| arg["input"].text());
            let input = self.bind(id)?;
            ensure!(
                !optional || input["required"] == false,
                "required argument {id} follows an optional argument"
            );
            optional = input["required"] == false;
            if let Some(mode) = arg["mode"].as_str() {
                ensure!(i + 1 == args.len(), "{mode} argument {id} must be last");
                let ty = schema(&input["type"]);
                let array = types.deref(&ty)?;
                ensure!(
                    array["type"] == "array",
                    "{mode} argument {id} needs an array"
                );
                if mode == "passthrough" {
                    ensure!(
                        types.deref(&array["items"])?["type"] == "string",
                        "passthrough argument {id} needs a string array"
                    );
                }
            }
        }
        Ok(())
    }
}

fn relations(options: &Object) -> Result<()> {
    for (name, option) in options {
        for kind in ["requires", "conflicts"] {
            let mut seen = HashSet::new();
            for reference in option[kind].items() {
                let other = reference.text();
                ensure!(
                    options.contains_key(other),
                    "{name}.{kind}: unknown option {other}"
                );
                ensure!(other != name, "{name}.{kind}: self reference");
                ensure!(
                    seen.insert(other),
                    "{name}.{kind}: duplicate option {other}"
                );
                if kind == "requires" {
                    ensure!(
                        !option["conflicts"].items().contains(reference)
                            && !options[other]["conflicts"]
                                .items()
                                .iter()
                                .any(|s| s == name),
                        "{name} requires and conflicts with {other}"
                    );
                }
            }
        }
    }
    Ok(())
}

fn option(types: &mut Types, inputs: &mut Inputs<'_>, option: &mut Value) -> Result<()> {
    if let Some(input) = option["input"].as_str() {
        option["type"] = inputs.bind(input)?["type"].clone();
    } else {
        types.check_type(option["type"].text())?;
    }
    let ty = &option["type"];
    let source = schema(ty);
    let resolved = types.deref(&source)?;
    if option["flag"] == true {
        ensure!(resolved["type"] == "boolean", "flag needs a boolean type");
    }
    if option["repeat"] == "append" {
        ensure!(
            resolved["type"] == "array",
            "repeat append needs an array type"
        );
    }
    if let Some(value) = option.get("default") {
        types
            .literal(ty, value)
            .with_context(|| format!("invalid default for {}", ty.text()))?;
    }
    Ok(())
}

fn output(types: &Types, options: &Object, stream: &Value, result: bool) -> Result<()> {
    let typed = |format: &Value| matches!(format.text(), "json" | "jsonl");
    if let Some(name) = stream["by"].as_str() {
        let selector = options
            .get(name)
            .with_context(|| format!("unknown format option {name}"))?;
        let source = schema(&selector["type"]);
        let values = types.deref(&source)?["enum"].items();
        ensure!(
            !values.is_empty() && values.iter().all(Value::is_string),
            "format option {name} needs a string enum"
        );
        let formats = &stream["formats"];
        for value in values {
            ensure!(
                formats.has(value.text()),
                "missing format for {name} {value}"
            );
        }
        for key in formats.obj().keys() {
            ensure!(
                values.iter().any(|v| v == key),
                "unknown format for {name} {key}"
            );
        }
    }
    ensure!(
        result || !(typed(stream) || stream["formats"].obj().values().any(typed)),
        "JSON output needs an exported result"
    );
    Ok(())
}

pub(super) fn command(
    types: &mut Types,
    command: &Value,
    options: &mut Object,
    fields: &Value,
) -> Result<()> {
    spellings(options, "option")?;
    relations(options)?;
    let mut inputs = Inputs {
        fields: &fields["inputs"],
        bound: HashSet::new(),
    };
    inputs
        .positions(types, command["args"].items())
        .context("args")?;
    for (name, value) in options.iter_mut() {
        option(types, &mut inputs, value).with_context(|| format!("option {name}"))?;
    }
    for (name, input) in command["env"].obj() {
        inputs
            .bind(input.text())
            .with_context(|| format!("env.{name}"))?;
    }
    if let Some(stdin) = command.get("stdin") {
        inputs.bind(stdin["input"].text()).context("stdin")?;
    }
    for (name, input) in inputs.fields.obj() {
        ensure!(
            input["required"] != true || inputs.bound.contains(name),
            "missing required input {name}"
        );
    }

    // Diagnostics can be structured even on a flow that exports no result.
    output(types, options, &command["stdout"], fields.has("result")).context("stdout")?;
    output(types, options, &command["stderr"], true).context("stderr")?;
    for (name, exit) in command["exits"]["errors"].obj() {
        let payload = fields["errors"]
            .get(name)
            .with_context(|| format!("exits: unknown error {name}"))?;
        if exit["stdout"] == "payload" {
            ensure!(
                !payload.is_null(),
                "exits: error {name} has no payload type"
            );
            let stdout = &command["stdout"];
            ensure!(
                stdout != "none"
                    && (!stdout.has("formats")
                        || stdout["formats"]
                            .obj()
                            .values()
                            .any(|format| format != "none")),
                "exits: error {name} needs stdout"
            );
        }
    }
    Ok(())
}
