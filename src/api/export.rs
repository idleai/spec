use super::schemas::{Format, Schemas};
use crate::{Fields, Spec};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

impl Spec {
    /// All API signatures, trace links and the schemas they reference.
    pub fn api_surface(&self) -> Result<Value> {
        let mut types = Schemas::new(&self.view["types"], Format::Surface);
        for api in self.apis().obj().values() {
            for op in api["operations"].obj().values() {
                for input in op["inputs"].obj().values() {
                    types.typed(&input["type"])?;
                }
                for ty in op
                    .get("result")
                    .into_iter()
                    .chain(op["errors"].obj().values())
                {
                    if !ty.is_null() {
                        types.typed(ty)?;
                    }
                }
            }
        }
        let mut surface = json!({"product": self.view["product"]["name"]});
        if let Some(version) = self.version() {
            surface["version"] = json!(version);
        }
        surface["apis"] = self.apis().clone();
        surface["$defs"] = types.definitions()?;
        Ok(surface)
    }

    /// Generate one OpenAPI 3.1 description.
    pub fn openapi(&self, group: &str) -> Result<Value> {
        self.description(group, Format::OpenApi)
    }

    /// Generate one Swagger 2.0 description, checking its narrower schema vocabulary.
    pub fn swagger(&self, group: &str) -> Result<Value> {
        self.description(group, Format::Swagger)
    }

    fn description(&self, group: &str, format: Format) -> Result<Value> {
        let api = self
            .apis()
            .get(group)
            .with_context(|| format!("Unknown API {group}"))?;
        let swagger = format == Format::Swagger;
        let mut doc = if swagger {
            json!({"swagger":"2.0", "consumes":["application/json"], "produces":["application/json"]})
        } else {
            json!({"openapi":"3.1.1"})
        };
        doc["info"] = json!({
            "title":api["title"], "version":api["version"].as_str().unwrap_or("unversioned")
        });
        if let Some(version) = self.version() {
            doc["x-idle-spec-version"] = json!(version);
        }
        let mut types = Schemas::new(&self.view["types"], format);
        for (id, op) in api["operations"].obj() {
            let path = op["http"]["path"].text();
            let method = op["http"]["method"].text().to_ascii_lowercase();
            ensure!(
                !swagger || method != "trace",
                "Swagger 2.0 cannot represent TRACE at {path}"
            );
            doc["paths"][path][&method] = operation(id, op, &mut types, swagger)
                .with_context(|| format!("API {group}/{id}"))?;
        }
        if swagger {
            doc["definitions"] = types.definitions()?;
        } else {
            doc["components"]["schemas"] = types.definitions()?;
        }
        Ok(doc)
    }
}

fn operation(id: &str, op: &Value, types: &mut Schemas<'_>, swagger: bool) -> Result<Value> {
    let mut tags = Vec::new();
    for target in op["targets"].items() {
        let feature = target["feature"].text();
        if !tags.contains(&feature) {
            tags.push(feature);
        }
    }
    let mut out = json!({
        "operationId":id, "tags":tags,
        "x-idle-targets":op["targets"], "x-idle-calls":op["calls"]
    });
    request(op, types, swagger, &mut out)?;
    for (status, mapping) in op["http"]["responses"].obj() {
        let mut response = json!({"description":"Success"});
        let ty = if let Some(code) = mapping["error"].as_str() {
            response["description"] = json!(code);
            response["x-idle-error"] = json!(code);
            op["errors"].get(code).filter(|ty| !ty.is_null())
        } else if mapping["result"] == true {
            op.get("result")
        } else {
            None
        };
        if let Some(ty) = ty {
            let schema = types.typed(ty)?;
            if swagger {
                response["schema"] = schema;
            } else {
                response["content"]["application/json"]["schema"] = schema;
            }
        }
        out["responses"][status] = response;
    }
    Ok(out)
}

fn request(op: &Value, types: &mut Schemas<'_>, swagger: bool, out: &mut Value) -> Result<()> {
    let http = &op["http"];
    let mut parameters = Vec::new();
    let mut fields = json!({});
    let mut required = Vec::new();
    for (key, mapping) in http["parameters"].obj() {
        let name = mapping["name"].as_str().unwrap_or(key);
        let location = mapping["in"].text();
        let input = &op["inputs"][key];
        if location == "body" {
            fields[name] = types.typed(&input["type"])?;
            if input["required"] == true {
                required.push(name);
            }
            continue;
        }
        let mut parameter = json!({"name":name,"in":location,"required":input["required"]});
        if swagger {
            ensure!(
                location != "cookie",
                "Swagger 2.0 cannot represent cookie parameter {name}"
            );
            let mut schema = types
                .swagger_parameter(&input["type"])
                .with_context(|| format!("parameter {name}"))?;
            parameter
                .as_object_mut()
                .unwrap()
                .append(schema.as_object_mut().unwrap());
        } else {
            parameter["schema"] = types.typed(&input["type"])?;
        }
        parameters.push(parameter);
    }
    let body = if let Some(key) = http["body"].as_str() {
        let input = &op["inputs"][key];
        Some((types.typed(&input["type"])?, input["required"] == true))
    } else if !fields.obj().is_empty() {
        let mut schema =
            json!({"type":"object", "properties":fields, "additionalProperties":false});
        if !required.is_empty() {
            schema["required"] = json!(required);
        }
        Some((schema, !required.is_empty()))
    } else {
        None
    };
    if let Some((schema, required)) = body {
        if swagger {
            parameters.push(json!({"name":"body","in":"body","required":required,"schema":schema}));
        } else {
            out["requestBody"] = json!({
                "required":required, "content":{"application/json":{"schema":schema}}
            });
        }
    }
    if !parameters.is_empty() {
        out["parameters"] = Value::Array(parameters);
    }
    Ok(())
}
