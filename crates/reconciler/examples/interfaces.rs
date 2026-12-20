//! Study projection for the five interface inventories built by tools/expand.py.
//! The product grammar stays unchanged. The sidecar must round-trip every
//! typed wrapper, operation check and original protocol field.
#[path = "interfaces/swagger.rs"]
mod swagger;
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::{Value, json};
use spec::{Fields, Spec};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Parser)]
struct Args {
    /// Reconciled main.yaml with expanded interfaces.
    input: PathBuf,
    /// A separate directory for the experimental spec.
    output: PathBuf,
    #[arg(long)]
    project: String,
    /// Retain the complete Kubernetes REST contract and single-source its types.
    #[arg(long)]
    swagger: Option<PathBuf>,
}
fn ident(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_.-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}
fn adapter(slug: &str, section: &str) -> Result<&'static str> {
    Ok(match slug {
        "docker-compose" => "compose-cli",
        "redis" => "redis-command",
        "pandas" => "python",
        "kubernetes" => "swagger-2",
        "github-actions-runner" => match section {
            "file" => "runner-file",
            "command" => "workflow-command",
            "listener" => "runner-cli",
            _ => "csharp",
        },
        _ => bail!("unknown product {slug}"),
    })
}
fn pop(value: &mut Value, k: &str) -> Result<Value> {
    value
        .as_object_mut()
        .and_then(|m| m.shift_remove(k))
        .with_context(|| format!("expected {k}"))
}
fn take_apis(doc: &mut Value) -> Result<(Value, Value)> {
    let catalog = pop(&mut doc["model"]["notes"], "interfaces")?;
    let features = &mut doc["features"];
    let names: Vec<_> = features
        .obj()
        .keys()
        .filter(|k| k.starts_with("interface."))
        .cloned()
        .collect();
    let mut wrappers = json!({});
    for k in names {
        wrappers[&k] = pop(features, &k)?;
    }
    ensure!(
        !catalog.obj().is_empty(),
        "expected expanded operation catalog"
    );
    Ok((catalog, wrappers))
}
const STUDY_FORMAT: &str = "idle-spec/0.1.1/interfaces-study";

fn sidecar(slug: &str, catalog: &Value, features: &Value) -> Result<Value> {
    let mut out = json!({"format":STUDY_FORMAT,"interfaces":{}});
    for (name, spec) in catalog.obj() {
        let section = spec["section"].text();
        let area = &features[format!("interface.{}", ident(section))];
        let op = spec["flow"].text();
        let flow = &area["flows"][op];
        ensure!(
            op == format!("api.{}", ident(name)) && flow["as"] == "caller",
            "bad operation {name}"
        );
        let group = &mut out["interfaces"][section];
        if group.is_null() {
            *group = json!({"format":adapter(slug,section)?,"goal":area["goal"]});
            if area.has("checks") {
                group["checks"] = area["checks"].clone()
            }
            group["operations"] = json!({});
        }
        let mut item = json!({"summary":flow["story"]});
        for (k, v) in flow["actions"][op].obj() {
            item[k] = v.clone()
        }
        let mut metadata = spec.clone();
        pop(&mut metadata, "flow")?;
        pop(&mut metadata, "section")?;
        if metadata.has("reviewedChecks") {
            item["relatedChecks"] = pop(&mut metadata, "reviewedChecks")?
        }
        if flow.has("checks") {
            item["checks"] = flow["checks"].clone()
        }
        if metadata.has("proposedBinding") {
            let b = pop(&mut metadata, "proposedBinding")?;
            let key = b["check"].text();
            ensure!(
                item["checks"][key]["basis"] == "proposed",
                "unresolved case {key}"
            );
            item["bindings"] = json!([b]);
        }
        item["protocol"] = metadata;
        group["operations"][name] = item;
    }
    Ok(out)
}
fn restore(slug: &str, side: &Value) -> Result<(Value, Value)> {
    ensure!(side["format"] == STUDY_FORMAT, "unknown study version");
    let mut wrappers = json!({});
    let mut catalog = json!({});
    for (section, group) in side["interfaces"].obj() {
        ensure!(group["format"] == adapter(slug, section)?, "bad format");
        let key = format!("interface.{}", ident(section));
        let mut feature = json!({"goal":group["goal"],"flows":{}});
        if group.has("checks") {
            feature["checks"] = group["checks"].clone()
        }
        for (name, item) in group["operations"].obj() {
            let id = format!("api.{}", ident(name));
            let mut action = item.clone();
            let mut meta = pop(&mut action, "protocol")?;
            meta["flow"] = json!(id);
            meta["section"] = json!(section);
            if action.has("relatedChecks") {
                meta["reviewedChecks"] = pop(&mut action, "relatedChecks")?
            }
            if action.has("bindings") {
                let bindings = pop(&mut action, "bindings")?;
                ensure!(
                    bindings.items().len() == 1,
                    "expected one proposed binding in this study"
                );
                meta["proposedBinding"] = bindings[0].clone();
            }
            let mut flow =
                json!({"as":"caller","story":pop(&mut action,"summary")?,"returns":"invoke"});
            if action.has("checks") {
                flow["checks"] = pop(&mut action, "checks")?;
            }
            let mut call = json!({"perform":id});
            if action.has("inputs") {
                flow["inputs"] = action["inputs"].clone();
                for k in action["inputs"].obj().keys() {
                    call["inputs"][k] = json!({"input":k})
                }
            }
            flow["steps"] = json!([{"invoke":call}]);
            if action["errors"].has("unauthorized") {
                call["when"] = json!("The request is unauthorized.");
                call["expect"] = json!({"error":"unauthorized"});
                flow["steps"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"denied":call}));
            }
            flow["actions"][&id] = action;
            feature["flows"][&id] = flow;
            catalog[name] = meta;
        }
        wrappers[&key] = feature;
    }
    Ok((catalog, wrappers))
}
fn yaml(v: &Value) -> Result<String> {
    Ok(serde_yaml_ng::to_string(v)?)
}
fn main() -> Result<()> {
    let args = Args::parse();
    fs::create_dir_all(&args.output)?;
    ensure!(
        args.input.canonicalize()?.parent() != Some(args.output.canonicalize()?.as_path()),
        "use a separate directory"
    );
    let original = fs::read(&args.input)?;
    let mut doc: Value = serde_yaml_ng::from_slice(&original)?;
    let (catalog, features) = take_apis(&mut doc)?;
    let mut side = sidecar(&args.project, &catalog, &features)?;
    let normalized_bytes = yaml(&doc)?.len() + yaml(&side)?.len();
    let native = args.swagger.as_ref().map(fs::read_to_string).transpose()?;
    let (mut definitions, mut collisions, mut extra_bytes) = (0, 0, 0);
    if let Some(raw) = native.as_ref() {
        ensure!(
            args.project == "kubernetes",
            "native Swagger requires Kubernetes"
        );
        (definitions, collisions, extra_bytes) = swagger::factor(&mut doc, &mut side, raw)?;
    }
    let core = yaml(&doc)?;
    let interface = yaml(&side)?;
    let mut checked: Value = serde_yaml_ng::from_str(&interface)?;
    let contract_bytes = native.as_ref().map_or(0, String::len);
    if let Some(raw) = native.as_ref() {
        swagger::expand(&mut checked, raw)?;
        spec::atomic_write(&args.output.join("swagger.json"), raw.as_bytes())?;
    } else {
        ensure!(
            !args.output.join("swagger.json").exists(),
            "stale native file in output"
        );
    }
    let (restored_inventory, restored_features) = restore(&args.project, &checked)?;
    ensure!(
        restored_inventory == catalog,
        "protocol metadata changed on round trip"
    );
    ensure!(
        restored_features == features,
        "typed calls or checks changed on round trip"
    );
    let stable: Value = serde_yaml_ng::from_str(&core)?;
    ensure!(stable == doc, "core changed on round trip");
    drop(stable);
    Spec::resolve(doc, Path::new("."))?;
    spec::atomic_write(&args.output.join("main.yaml"), core.as_bytes())?;
    spec::atomic_write(&args.output.join("interfaces.yaml"), interface.as_bytes())?;
    let report = json!({"project":args.project,"operations":catalog.obj().len(),"groups":features.obj().len(),
        "wrapper_bytes":original.len()-core.len(),"interface_bytes":interface.len(),"core_bytes":core.len(),
        "contract_bytes":contract_bytes,"native_types":definitions,"resolved_parameter_collisions":collisions,"qualification_bytes":extra_bytes,"normalized_bytes":normalized_bytes,"expanded_bytes":original.len(),"experimental_bytes":core.len()+interface.len()+contract_bytes,"roundtrip":true});
    spec::atomic_write(
        &args.output.join("comparison.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{report}");
    Ok(())
}
