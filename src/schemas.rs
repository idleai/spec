//! Project domain types reachable from an HTTP or CLI interface.
use crate::{Fields, Spec, domain};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Format {
    Surface,
    OpenApi,
    Swagger,
}

pub(super) struct Schemas<'a> {
    types: &'a Value,
    format: Format,
    pending: Vec<String>,
}

impl<'a> Schemas<'a> {
    pub fn new(types: &'a Value, format: Format) -> Self {
        Self {
            types,
            format,
            pending: Vec::new(),
        }
    }

    pub fn typed(&mut self, ty: &Value) -> Result<Value> {
        self.project(domain::schema(ty))
    }

    pub fn signature(&mut self, fields: &Value) -> Result<()> {
        for input in fields["inputs"].obj().values() {
            self.typed(&input["type"])?;
        }
        for ty in fields
            .get("result")
            .into_iter()
            .chain(fields["errors"].obj().values())
        {
            if !ty.is_null() {
                self.typed(ty)?;
            }
        }
        Ok(())
    }

    pub fn surface(self, spec: &Spec, key: &str, index: &Value) -> Result<Value> {
        let mut surface = json!({"product":spec.view()["product"]["name"]});
        if let Some(version) = spec.version() {
            surface["version"] = json!(version);
        }
        surface[key] = index.clone();
        surface["$defs"] = self.definitions()?;
        Ok(surface)
    }

    fn project(&mut self, mut schema: Value) -> Result<Value> {
        let prefix = match self.format {
            Format::Surface => "#/$defs/",
            Format::OpenApi => "#/components/schemas/",
            Format::Swagger => "#/definitions/",
        };
        domain::visit_schemas(&mut schema, &mut |node| {
            if self.format == Format::Swagger {
                swagger_schema(node)?;
            }
            for keyword in domain::REFERENCES {
                if let Some(reference) = node.get_mut(keyword) {
                    let path = reference
                        .text()
                        .strip_prefix("#/$defs/")
                        .context("Expected a reference to a named domain type")?;
                    let name = path.split('/').next().unwrap();
                    self.pending.push(name.to_owned());
                    *reference = json!(format!("{prefix}{path}"));
                }
            }
            Ok(())
        })?;
        Ok(schema)
    }

    pub fn definitions(mut self) -> Result<Value> {
        let mut output = json!({});
        while let Some(name) = self.pending.pop() {
            if output.has(&name) {
                continue;
            }
            let source = self
                .types
                .get(&name)
                .with_context(|| format!("Unknown domain type {name}"))?;
            let schema = self
                .project(source.clone())
                .with_context(|| format!("domain type {name}"))?;
            output[&name] = schema;
        }
        Ok(output)
    }

    // Swagger only allows primitive and array facets directly on non-body
    // parameters. Dereference aliases here, leaving body schemas reusable.
    pub fn swagger_parameter(&self, ty: &Value) -> Result<Value> {
        let mut schema = domain::schema(ty);
        let mut item = &mut schema;
        let mut seen = HashSet::new();
        loop {
            while let Some(reference) = item["$ref"].as_str() {
                ensure!(
                    item.obj().len() == 1,
                    "Swagger parameter has constraints next to $ref"
                );
                ensure!(
                    seen.insert(reference.to_owned()),
                    "Cyclic Swagger parameter {reference}"
                );
                let path = reference
                    .strip_prefix("#/$defs")
                    .context("Expected a local parameter type")?;
                *item = self
                    .types
                    .pointer(path)
                    .context("Unknown parameter type")?
                    .clone();
            }
            swagger_schema(item)?;
            for key in ["title", "description"] {
                if let Some(map) = item.as_object_mut() {
                    map.shift_remove(key);
                }
            }
            for key in item.obj().keys() {
                ensure!(
                    parameter_keyword(key),
                    "Swagger parameter cannot express {key}"
                );
            }
            ensure!(
                item["type"] == "array" || !item.has("items"),
                "Only a Swagger array parameter can have items"
            );
            match item["type"].text() {
                "string" | "integer" | "number" | "boolean" => break,
                "array" => item = item.get_mut("items").context("Swagger array needs items")?,
                _ => anyhow::bail!("Swagger requires a primitive or array parameter for {ty}"),
            }
        }
        Ok(schema)
    }
}

fn parameter_keyword(key: &str) -> bool {
    matches!(
        key,
        "type"
            | "format"
            | "items"
            | "default"
            | "maximum"
            | "minimum"
            | "exclusiveMaximum"
            | "exclusiveMinimum"
            | "maxLength"
            | "minLength"
            | "pattern"
            | "maxItems"
            | "minItems"
            | "uniqueItems"
            | "enum"
            | "multipleOf"
    ) || key.starts_with("x-")
}

// Fail at the first unsupported assertion. Silently dropping a constraint
// would publish an interface that accepts a different set of values.
fn swagger_schema(schema: &mut Value) -> Result<()> {
    if *schema == true {
        *schema = json!({});
    }
    ensure!(
        schema.is_object(),
        "Swagger 2.0 cannot represent a false schema"
    );
    if let Some(ty) = schema.get("type") {
        ensure!(
            ty.is_string() && ty != "null",
            "Swagger 2.0 cannot represent type {ty}"
        );
    }
    if let Some(value) = schema.as_object_mut().unwrap().shift_remove("const") {
        ensure!(
            !schema.has("enum") || schema["enum"].items().contains(&value),
            "Conflicting const and enum"
        );
        schema["enum"] = json!([value]);
    }
    // Draft 4 requires a nonempty list. An empty required list adds no constraints.
    if schema.has("required") && schema["required"].items().is_empty() {
        schema.as_object_mut().unwrap().shift_remove("required");
    }
    if let Some(values) = schema.get("enum") {
        let mut distinct = HashSet::new();
        ensure!(
            !values.items().is_empty() && values.items().iter().all(|v| distinct.insert(v)),
            "Swagger 2.0 needs a nonempty enum of distinct values"
        );
    }
    for (exclusive, bound) in [
        ("exclusiveMinimum", "minimum"),
        ("exclusiveMaximum", "maximum"),
    ] {
        if let Some(limit) = schema.get(exclusive) {
            ensure!(
                !schema.has(bound),
                "Swagger 2.0 cannot combine {exclusive} and {bound}"
            );
            schema[bound] = limit.clone();
            schema[exclusive] = json!(true);
        }
    }
    if schema.has("$ref") {
        ensure!(
            schema.obj().len() == 1,
            "Swagger 2.0 cannot combine $ref with other assertions"
        );
    }
    for key in schema.obj().keys() {
        ensure!(
            parameter_keyword(key)
                || matches!(
                    key.as_str(),
                    "$ref"
                        | "title"
                        | "description"
                        | "maxProperties"
                        | "minProperties"
                        | "required"
                        | "allOf"
                        | "properties"
                        | "additionalProperties"
                        | "readOnly"
                        | "example"
                ),
            "Swagger 2.0 cannot represent {key}"
        );
    }
    Ok(())
}
