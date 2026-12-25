//! Draft 2020-12 projection for the existing validator and external editors.
use super::{Count, Field, Rules, Shape};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};

pub fn generate(rules: &Rules) -> Result<Value> {
    let mut schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$comment": "Generated from spec.cddl.",
        "title": "Product → feature → flow",
    });
    let mut defs = json!({});
    for (&name, shape) in rules {
        if matches!(shape, Shape::Group(_)) {
            continue;
        }
        let mut value = render(rules, shape).with_context(|| format!("CDDL rule {name}"))?;
        // JSON formats add calendar and URI checks to the CDDL string patterns.
        match name {
            "date" => value["format"] = json!("date"),
            "url" => value["format"] = json!("uri"),
            "relative-link" => value["format"] = json!("uri-reference"),
            _ => {}
        }
        if name == "spec" {
            schema
                .as_object_mut()
                .unwrap()
                .append(value.as_object_mut().unwrap());
        } else {
            defs[name] = value;
        }
    }
    ensure!(schema["type"] == "object", "expected a spec record");
    schema["$defs"] = defs;
    Ok(schema)
}

fn reference(rules: &Rules, name: &str) -> Result<Value> {
    Ok(match name {
        "any" => json!({}),
        "bool" => json!({"type":"boolean"}),
        "null" => json!({"type":"null"}),
        "tstr" => json!({"type":"string"}),
        _ => {
            ensure!(
                name != "spec"
                    && rules
                        .get(name)
                        .is_some_and(|s| !matches!(s, Shape::Group(_))),
                "unknown type {name}"
            );
            json!({"$ref":format!("#/$defs/{name}")})
        }
    })
}

fn render(rules: &Rules, shape: &Shape) -> Result<Value> {
    Ok(match shape {
        Shape::Name(n) => reference(rules, n)?,
        Shape::Literal(l) => json!({"const":l}),
        Shape::Pattern(p) => json!({"type":"string","pattern":format!("^(?:{p})$")}),
        Shape::Positive => json!({"type":"integer","minimum":1}),
        Shape::Range(a, b) => json!({"type":"integer","minimum":a,"maximum":b}),
        Shape::Choice(choices) => {
            let values = choices
                .iter()
                .map(|s| render(rules, s))
                .collect::<Result<Vec<_>>>()?;
            if choices.iter().all(|s| matches!(s, Shape::Literal(_))) {
                json!({"enum":values.iter().map(|v| &v["const"]).collect::<Vec<_>>()})
            } else {
                json!({"anyOf":values})
            }
        }
        Shape::Record(fields) => record(rules, fields)?,
        Shape::Group(_) => bail!("groups must be included in a record"),
        Shape::Map(key, value, count) => {
            let mut result = json!({"type":"object","propertyNames":reference(rules,key)?,
                "additionalProperties":render(rules,value)?});
            cardinality(&mut result, count, 0, "Properties");
            result
        }
        Shape::Array(items) => {
            let mut result = json!({"type":"array"});
            let mut prefix = vec![];
            for (item, count) in items {
                let value = render(rules, item)?;
                if matches!(count, Count::Exact(1)) {
                    prefix.push(value);
                } else {
                    result["items"] = value;
                    cardinality(&mut result, count, prefix.len(), "Items");
                    if prefix.is_empty()
                        && matches!(item, Shape::Name("id" | "platform-id" | "target-ref"))
                    {
                        result["uniqueItems"] = json!(true);
                    }
                }
            }
            if result.get("items").is_none() {
                result["minItems"] = json!(prefix.len());
                result["maxItems"] = json!(prefix.len());
            }
            if !prefix.is_empty() {
                result["prefixItems"] = json!(prefix);
            }
            result
        }
    })
}

fn cardinality(schema: &mut Value, count: &Count, prefix: usize, unit: &str) {
    let min = prefix
        + match count {
            Count::Exact(n) => *n,
            Count::ZeroOrMore => 0,
            Count::OneOrMore => 1,
        };
    if min > 0 {
        schema[format!("min{unit}")] = json!(min);
    }
    if matches!(count, Count::Exact(_)) {
        schema[format!("max{unit}")] = json!(min);
    }
}

// Keep the fields of a group choice in the enclosing record. This preserves
// precise instance paths for invalid values even when two branches share keys.
fn record(rules: &Rules, fields: &[Field]) -> Result<Value> {
    let mut properties = Map::new();
    let mut required = vec![];
    let mut constraints = vec![];
    for field in fields {
        if let Some(key) = field.key {
            ensure!(!properties.contains_key(key), "duplicate field {key}");
            properties.insert(key.into(), render(rules, &field.value)?);
            if !field.optional {
                required.push(key);
            }
            continue;
        }
        let Shape::Name(name) = field.value else {
            bail!("expected a group name")
        };
        let Some(Shape::Group(branches)) = rules.get(name) else {
            bail!("unknown group {name}")
        };
        let mut group = Map::new();
        for f in branches.iter().flatten() {
            let key = f.key.context("nested group reference")?;
            let value = render(rules, &f.value)?;
            ensure!(
                properties.get(key).is_none() && group.get(key).is_none_or(|prior| *prior == value),
                "conflicting definitions of {key} in {name}"
            );
            group.insert(key.into(), value);
        }
        let mut choices = vec![];
        for branch in branches {
            let mandatory = branch
                .iter()
                .filter(|f| !f.optional)
                .filter_map(|f| f.key)
                .collect::<Vec<_>>();
            if branches.len() == 1 {
                required.extend(mandatory);
                continue;
            }
            let mut option = json!({"required":mandatory});
            for key in group.keys() {
                if !branch.iter().any(|f| f.key == Some(key)) {
                    option["properties"][key] = json!(false);
                }
            }
            choices.push(option);
        }
        if !choices.is_empty() {
            constraints.push(json!({"anyOf":choices}));
        }
        properties.append(&mut group);
    }
    let mut record = json!({"type":"object","required":required,"properties":properties,"additionalProperties":false});
    if !constraints.is_empty() {
        record["allOf"] = json!(constraints);
    }
    Ok(record)
}
