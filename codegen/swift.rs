//! Plain-text Swift-book notation. Each optional applies to one symbol, so
//! optional fields and repeated entries need their own productions.
use super::{Count, Field, Rules, Shape};
use anyhow::{Result, bail, ensure};
use std::collections::BTreeMap;

// CDDL's built-in `any` ranges over JSON values in a product document.
const JSON: &[(&str, &str)] = &[
    (
        "value",
        r#"object | array | string | number | boolean | "null""#,
    ),
    ("array", r#""[" values? "]""#),
    ("values", "value values?"),
    ("boolean", r#""true" | "false""#),
    (
        "number",
        r"/-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?/",
    ),
    ("string", r"/[\s\S]*/"),
];

pub fn generate(rules: &Rules) -> Result<String> {
    let mut out = Printer::default();
    for &name in rules.keys() {
        out.names.insert(name.into(), String::new());
    }
    for &(name, rhs) in JSON {
        ensure!(
            out.names.insert(name.into(), rhs.into()).is_none(),
            "reserved JSON name {name}"
        );
    }
    let mut lines = vec![];
    for (&name, shape) in rules {
        let start = lines.len();
        match shape {
            Shape::Group(branches) => {
                for branch in branches {
                    lines.push((name.into(), out.fields(name, branch)?));
                }
            }
            Shape::Choice(options) if options.iter().any(|v| matches!(v, Shape::Record(_))) => {
                for option in options {
                    lines.push((name.into(), out.render(name, option)?));
                }
            }
            shape => lines.push((name.into(), out.render(name, shape)?)),
        }
        lines.append(&mut out.helpers);
        if lines.len() - start > 1 {
            lines.push((String::new(), String::new()));
        }
    }
    lines.push((String::new(), String::new()));
    lines.extend(
        JSON.iter()
            .map(|&(n, rhs)| (n.to_string(), rhs.to_string())),
    );
    let width = out.names.keys().map(String::len).max().unwrap();
    let mut text = String::new();
    for (name, rhs) in lines {
        if !name.is_empty() {
            text.push_str(&format!("{name:width$} → {rhs}\n"));
        } else if !text.ends_with("\n\n") {
            text.push('\n');
        }
    }
    Ok(text)
}

#[derive(Default)]
struct Printer {
    names: BTreeMap<String, String>,
    helpers: Vec<(String, String)>,
}

impl Printer {
    fn helper(&mut self, name: &str, scope: &str, body: String, repeated: bool) -> Result<String> {
        for candidate in [name.to_owned(), format!("{scope}-{name}")] {
            let rhs = if repeated {
                format!("{body} {candidate}?")
            } else {
                body.clone()
            };
            if let Some(existing) = self.names.get(&candidate) {
                if *existing == rhs {
                    return Ok(candidate);
                }
            } else {
                self.names.insert(candidate.clone(), rhs.clone());
                self.helpers.push((candidate.clone(), rhs));
                return Ok(candidate);
            }
        }
        bail!("ambiguous helper name {scope}-{name}")
    }

    fn sequence(&mut self, name: &str, scope: &str, body: String, count: &Count) -> Result<String> {
        Ok(match count {
            Count::Exact(1) => body,
            Count::OneOrMore | Count::ZeroOrMore => {
                let symbol = self.helper(name, scope, body, true)?;
                if matches!(count, Count::ZeroOrMore) {
                    format!("{symbol}?")
                } else {
                    symbol
                }
            }
            Count::Exact(n) => vec![body; *n].join(" "),
        })
    }

    // Isolate an inline choice so its alternatives can't escape a collection.
    fn item(&mut self, name: &str, item: &Shape) -> Result<String> {
        let value = self.render(name, item)?;
        if matches!(item, Shape::Name(_)) {
            Ok(value)
        } else {
            self.helper(&format!("{name}-item"), name, value, false)
        }
    }

    fn fields(&mut self, scope: &str, fields: &[Field]) -> Result<String> {
        let mut parts = vec![];
        for f in fields {
            let Some(key) = f.key else {
                parts.push(self.render(scope, &f.value)?);
                continue;
            };
            let mut label = key.replace('_', "-");
            let mut value = self.render(&label, &f.value)?;
            if matches!(f.value, Shape::Choice(_)) {
                value = self.helper(&format!("{scope}-{label}"), scope, value, false)?;
            }
            let field = format!(r#""{key}:" {value}"#);
            if !f.optional && !matches!(f.value, Shape::Array(_) | Shape::Map(..)) {
                parts.push(field);
                continue;
            }
            match &f.value {
                Shape::Array(items) if items.is_empty() => label = format!("empty-{label}"),
                Shape::Array(_) => {
                    label = format!("{}-list", label.strip_suffix('s').unwrap_or(&label))
                }
                Shape::Name(n) if *n == label => label = format!("{label}-field"),
                _ => {}
            }
            let mut symbol = self.helper(&label, scope, field, false)?;
            if f.optional {
                symbol.push('?');
            }
            parts.push(symbol);
        }
        Ok(parts.join(" "))
    }

    fn render(&mut self, name: &str, shape: &Shape) -> Result<String> {
        Ok(match shape {
            Shape::Name(n) => match *n {
                "any" => "value",
                "tstr" => "string",
                "bool" => "boolean",
                "null" => r#""null""#,
                n => n,
            }
            .into(),
            Shape::Literal(s) => serde_json::to_string(s)?,
            Shape::Pattern(p) => format!("/{}/", p.replace('/', r"\/")),
            Shape::Positive => "/[1-9][0-9]*/".into(),
            Shape::Range(a, b) => format!("{a}…{b}"),
            Shape::Choice(choices) => choices
                .iter()
                .map(|item| self.render(name, item))
                .collect::<Result<Vec<_>>>()?
                .join(" | "),
            Shape::Record(fields) => format!(r#""{{" {} "}}""#, self.fields(name, fields)?),
            Shape::Group(_) => bail!("nested group {name}"),
            Shape::Map(key, ty, count) => {
                let key = self.render(name, &Shape::Name(key))?;
                let value = self.item(name, ty)?;
                let pair = format!(r#"{key} ":" {value}"#);
                let label = match (key.as_str(), value.as_str()) {
                    ("id", "id") => "id-pairs".into(),
                    ("string", "value") => "members".into(),
                    (_, "plain-text" | "object") => format!("{name}-entries"),
                    _ => format!("{}-entries", value.strip_suffix('s').unwrap_or(&value)),
                };
                let entries = self.sequence(&label, name, pair, count)?;
                format!(r#""{{" {entries} "}}""#)
            }
            Shape::Array(items) => {
                let mut parts = vec![r#""[""#.to_string()];
                for (item, count) in items {
                    let value = self.item(name, item)?;
                    let plural = match item {
                        Shape::Name("id" | "plain-text") => format!("{value}-items"),
                        Shape::Name(_) => format!("{value}s"),
                        _ => format!("{name}-items"),
                    };
                    parts.push(self.sequence(&plural, name, value, count)?);
                }
                parts.push(r#""]""#.to_string());
                parts.join(" ")
            }
        })
    }
}
