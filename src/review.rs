//! Author-owned version and annotations in a resolved product.
//! Don't interpret names inside payloads, schemas, metrics or model.notes.
use crate::Fields;
use serde_json::Value;

/// JSON pointers to protected values, in declaration order. A lock covers its
/// entire record. On an unlocked record, only the human-owned fields are protected.
pub fn protected_paths(doc: &Value) -> Vec<String> {
    // The product owns the whole package, including its sibling sections.
    if doc["product"]["lock"] == true {
        return vec![String::new()];
    }
    let mut paths = Vec::new();
    if doc.has("version") {
        paths.push("/version".into());
    }
    let mut inspect = |node: &Value, path: &str| {
        if node["lock"] == true {
            paths.push(path.to_owned());
            return true;
        }
        for field in ["note", "lock"] {
            if node.has(field) {
                paths.push(format!("{path}/{field}"));
            }
        }
        false
    };
    inspect(&doc["product"], "/product");
    for (id, template) in doc["model"]["action_templates"].obj() {
        inspect(template, &format!("/model/action_templates/{id}"));
    }
    for (id, feature) in doc["features"].obj() {
        let path = format!("/features/{id}");
        if !inspect(feature, &path) {
            for (name, flow) in feature["flows"].obj() {
                inspect(flow, &format!("{path}/flows/{name}"));
            }
        }
    }
    for (id, part) in doc["platforms"].obj() {
        for (name, screen) in part["document"]["screens"].obj() {
            inspect(screen, &format!("/platforms/{id}/document/screens/{name}"));
        }
    }
    paths
}
