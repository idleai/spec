//! Typed Markdown has a small grammar. Lower headings and numbered fields to a
//! quoted YAML tree so both spellings share the same key and scalar checks.
use crate::{Fields, parse_yaml};
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w.$-]+$").unwrap());

fn literal(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(literal).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, val)| format!("{}: {}", Value::String(k.clone()), literal(val)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => v.to_string(),
    }
}

fn typed(value: &Value) -> String {
    format!("`{}`", literal(value).replace('`', r"\u0060"))
}

fn inline(value: &Value) -> String {
    if let Some(s) = value.as_str()
        && !s.is_empty()
        && s.trim() == s
        && !s.contains(['`', '\n', '\r'])
    {
        return s.into();
    }
    typed(value)
}

fn nest(value: &Value) -> bool {
    (!value.obj().is_empty() && value.obj().keys().all(|k| KEY.is_match(k)))
        || value.items().iter().any(|v| v.is_array() || v.is_object())
}

fn entries(out: &mut Vec<String>, value: &Value, indent: usize, skip: &[&str]) {
    let pad = " ".repeat(indent);
    for (key, item) in value.obj() {
        if skip.contains(&key.as_str()) {
            continue;
        }
        let label = format!("{pad}- **{key}**");
        if nest(item) {
            out.push(label);
            entries(out, item, indent + 2, &[]);
        } else {
            out.push(format!("{label} {}", inline(item)));
        }
    }
    for (i, item) in value.items().iter().enumerate() {
        let label = format!("{}.", i + 1);
        let width = indent + label.len() + 1;
        if nest(item)
            && let Some((first, child)) = item.obj().iter().next()
        {
            if item.obj().len() == 1 && child.is_object() && nest(child) {
                out.push(format!("{pad}{label} **{first}**"));
                entries(out, child, width + 2, &[]);
                continue;
            }
            if !child.is_object() && !child.is_array() {
                out.push(format!("{pad}{label} **{first}** {}", inline(child)));
                entries(out, item, width, &[first]);
                continue;
            }
        }
        if nest(item) {
            out.push(format!("{pad}{label}"));
            entries(out, item, width, &[]);
        } else {
            out.push(format!("{pad}{label} {}", inline(item)));
        }
    }
}

pub(super) fn render(root: &Value) -> String {
    let mut out = vec![format!(
        "# {}\n\n- **Format** {}",
        root["product"]["name"].text(),
        inline(&root["format"])
    )];
    for (key, v) in root.obj() {
        if key == "format" {
            continue;
        }
        let mut title = key.replace('_', " ");
        title[..1].make_ascii_uppercase();
        out.push(format!("\n## {title} `{key}`\n"));
        if key == "features" {
            for (fid, feature) in v.obj() {
                out.push(format!("\n### {} `{fid}`\n", inline(&feature["goal"])));
                entries(&mut out, feature, 0, &["goal", "flows"]);
                for (id, flow) in feature["flows"].obj() {
                    out.push(format!("\n#### {} `{id}`\n", inline(&flow["story"])));
                    entries(&mut out, flow, 0, &["story"]);
                }
            }
        } else if nest(v) {
            entries(&mut out, v, 0, &[]);
        } else {
            out.push(typed(v));
        }
    }
    out.join("\n").replace("\n\n\n", "\n\n") + "\n"
}

fn literal_body(s: &str) -> Option<&str> {
    s.strip_prefix('`')?.strip_suffix('`')
}

fn quoted(s: &str) -> Result<String> {
    if let Some(inner) = literal_body(s) {
        serde_json::from_str::<Value>(inner).context("Invalid typed JSON literal")?;
        Ok(inner.into())
    } else {
        Ok(serde_json::to_string(s)?)
    }
}

pub(super) fn parse(input: &str) -> Result<Value> {
    static HEADING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(#{2,4}) (.+) `([\w.-]+)`$").unwrap());
    static FIELD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^( *)(?:- \*\*([\w.$-]+)\*\*|(\d+\.))(?: (.+))?$").unwrap());
    static FIRST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\*\*([\w.$-]+)\*\*(?: (.+))?$").unwrap());
    let mut lines = input
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| (i + 1, l));
    let title = lines
        .next()
        .and_then(|(_, l)| l.strip_prefix("# "))
        .context("Expected a product title")?;
    let header = lines
        .next()
        .and_then(|(_, l)| l.strip_prefix("- **Format** "))
        .context("Expected a format declaration")?;
    let mut yaml = format!("format: {}", quoted(header)?);
    let mut section = String::new();
    let mut depth = 0;
    for (number, line) in lines {
        if let Some(c) = HEADING.captures(line) {
            let key = serde_json::to_string(&c[3])?;
            match c[1].len() {
                2 => {
                    section = c[3].to_owned();
                    depth = 0;
                    yaml += &format!("\n{key}:");
                }
                3 if section == "features" => {
                    yaml += &format!("\n  {key}:\n    goal: {}", quoted(&c[2])?);
                    depth = 2;
                }
                4 if depth > 0 => {
                    if depth == 2 {
                        yaml += "\n    flows:";
                    }
                    yaml += &format!("\n      {key}:\n        story: {}", quoted(&c[2])?);
                    depth = 6;
                }
                _ => bail!("Misplaced heading at line {number}"),
            }
            continue;
        }
        ensure!(!section.is_empty(), "Expected a section at line {number}");
        if let Some(inner) = literal_body(line)
            && yaml.ends_with(&format!("\n\"{section}\":"))
        {
            let value = serde_json::from_str(inner).context("Invalid typed JSON literal")?;
            ensure!(
                !nest(&value),
                "Expected nested fields in {section} at line {number}"
            );
            yaml += &format!(" {inner}");
            continue;
        }
        let c = FIELD
            .captures(line)
            .with_context(|| format!("Invalid typed field in {section} at line {number}"))?;
        let indent = 2 + depth + c[1].len();
        yaml += &format!("\n{}", " ".repeat(indent));
        let mut value = c.get(4).map(|m| m.as_str());
        if let Some(key) = c.get(2) {
            yaml += &format!("{}:", serde_json::to_string(key.as_str())?);
        } else {
            yaml.push('-');
            if let Some(first) = value.and_then(|v| FIRST.captures(v)) {
                yaml += &format!(
                    "\n{}{}:",
                    " ".repeat(indent + c[3].len() + 1),
                    serde_json::to_string(&first[1])?
                );
                value = first.get(2).map(|m| m.as_str());
            }
        }
        if let Some(s) = value {
            yaml += &format!(" {}", quoted(s)?);
        }
    }
    let root = parse_yaml(&yaml)?;
    ensure!(
        root["product"]["name"] == title,
        "Markdown title must match the product name"
    );
    Ok(root)
}
