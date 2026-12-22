//! Offline behavioral evidence. No code discovery, inference or test execution.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use spec::Spec;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    product: String,
    revision: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    group: String,
    // Unmapped requirements must remain in the denominator.
    binding: Option<Binding>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    flow: String,
    when: Option<String>,
    // A check uses its reviewed expectation text and a separately specified
    // observation. A step compares its literal result directly.
    target: Target,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Target {
    Check {
        name: String,
        when: Option<String>,
        expect: String,
        expected: Value,
    },
    Result {
        step: String,
        expected: Value,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observations {
    revision: String,
    inventory_sha256: String,
    results: Vec<Observation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    id: String,
    actual: Value,
    evidence: String,
}

fn expected<'a>(binding: &'a Binding, flow: &Value) -> Result<Option<(bool, &'a Value)>> {
    let (found, matches, wanted) = match &binding.target {
        Target::Check {
            name,
            when,
            expect,
            expected,
        } => {
            ensure!(
                !name.trim().is_empty() && !expect.trim().is_empty(),
                "blank check selector"
            );
            let check = flow["checks"].get(name.as_str());
            let text = check.and_then(|x| x.as_str().or_else(|| x["expect"].as_str()));
            let condition = check.and_then(|x| x["when"].as_str());
            (
                text.is_some(),
                text == Some(expect.as_str()) && condition == when.as_deref(),
                expected,
            )
        }
        Target::Result { step, expected } => {
            ensure!(!step.trim().is_empty(), "blank step selector");
            let value = flow["steps"]
                .as_array()
                .and_then(|steps| steps.iter().find(|s| s["id"] == *step))
                .and_then(|s| s["expect"].get("result"));
            (value.is_some(), value == Some(expected), expected)
        }
    };
    let condition = binding
        .when
        .as_ref()
        .is_none_or(|when| flow["when"] == *when);
    Ok(found.then_some((matches && condition, wanted)))
}

fn assess(spec: &Spec, bytes: &[u8], batch: Option<Observations>) -> Result<Value> {
    let scope: Inventory = serde_yaml_ng::from_slice(bytes)?;
    let digest = crate::model::digest(bytes);
    let doc = spec.state();
    ensure!(doc["product"]["name"] == scope.product, "wrong product");
    ensure!(
        !scope.revision.trim().is_empty() && !scope.cases.is_empty(),
        "empty inventory or revision"
    );
    let mut results = BTreeMap::new();
    if let Some(batch) = batch {
        ensure!(
            batch.revision == scope.revision && batch.inventory_sha256 == digest,
            "stale evidence"
        );
        for row in batch.results {
            ensure!(
                !row.evidence.trim().is_empty(),
                "missing evidence for {}",
                row.id
            );
            ensure!(
                results.insert(row.id.clone(), row).is_none(),
                "duplicate observation"
            );
        }
    }
    let flows = &spec.view()["flows"];
    let mut ids = BTreeSet::new();
    let mut groups = BTreeMap::<String, BTreeMap<&str, usize>>::new();
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut rows = vec![];
    for case in &scope.cases {
        ensure!(
            !case.id.trim().is_empty() && !case.group.trim().is_empty() && ids.insert(&case.id),
            "blank or duplicate case {}",
            case.id
        );
        let observation = results.remove(&case.id);
        let status = if let Some(binding) = &case.binding {
            ensure!(
                !binding.flow.trim().is_empty(),
                "blank flow for {}",
                case.id
            );
            let flow = &flows[&binding.flow];
            match expected(binding, flow)? {
                None => "missing",
                Some((false, _)) => "changed",
                Some((true, value)) => match &observation {
                    None => "unobserved",
                    Some(row) if &row.actual == value => "passed",
                    Some(_) => "failed",
                },
            }
        } else {
            "unmapped"
        };
        *counts.entry(status).or_default() += 1;
        *groups
            .entry(case.group.clone())
            .or_default()
            .entry(status)
            .or_default() += 1;
        let check = case.binding.as_ref().and_then(|b| match &b.target {
            Target::Check { name, .. } => Some(name),
            Target::Result { .. } => None,
        });
        rows.push(
            json!({"id":case.id,"group":case.group,"status":status,"check":check,
                         "evidence":observation.map(|r| r.evidence)}),
        );
    }
    ensure!(
        results.is_empty(),
        "unknown observations: {:?}",
        results.keys()
    );
    let total = rows.len();
    let passed = counts.get("passed").copied().unwrap_or_default();
    let matched = passed
        + counts.get("failed").copied().unwrap_or_default()
        + counts.get("unobserved").copied().unwrap_or_default();
    Ok(
        json!({"product":scope.product,"revision":scope.revision,"inventory_sha256":digest,
        "total":total,"expectations_matched":matched,"observations_passed":passed,
        "counts":counts,"groups":groups,"cases":rows}),
    )
}

pub fn run(
    entry: &Path,
    inventory: Option<&Path>,
    observations: Option<&Path>,
    surfaces: Option<&Path>,
    limit: usize,
) -> Result<()> {
    let (spec, footprint) = crate::size::measure(entry)?;
    let mut report = if let Some(path) = inventory {
        let batch = observations
            .map(|p| -> Result<_> { Ok(serde_json::from_slice(&fs::read(p)?)?) })
            .transpose()?;
        assess(&spec, &fs::read(path)?, batch)?
    } else {
        json!({"product":spec.state()["product"]["name"]})
    };
    crate::surfaces::review(&spec, &mut report, surfaces, limit)?;
    report["compactness"] = json!(footprint);
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(name: &str) -> Spec {
        Spec::load(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(name)
                .join("main.yaml"),
        )
        .unwrap()
    }

    const REDIS: &[u8] = br#"
product: Redis
revision: fixture
cases:
  - id: write
    group: command
    binding:
      flow: replace-value
      target: {kind: result, step: replace, expected: OK}
  - {id: outside, group: read}
  - id: missing
    group: read
    binding: {flow: absent, target: {kind: result, step: get, expected: 3}}
  - id: drift
    group: command
    binding: {flow: replace-value, target: {kind: result, step: replace, expected: ERROR}}
"#;

    fn batch(actual: Value) -> Observations {
        Observations {
            revision: "fixture".into(),
            inventory_sha256: crate::model::digest(REDIS),
            results: vec![Observation {
                id: "write".into(),
                actual,
                evidence: "mock reply".into(),
            }],
        }
    }

    #[test]
    fn independent_scope_and_typed_results() {
        let spec = product("examples/redis");
        let raw = assess(&spec, REDIS, None).unwrap();
        assert_eq!(raw["total"], 4);
        assert_eq!(
            raw["counts"],
            json!({"unmapped":1,"missing":1,"changed":1,"unobserved":1})
        );
        let report = assess(&spec, REDIS, Some(batch(json!("OK")))).unwrap();
        assert_eq!(report["observations_passed"], 1);
        assert_eq!(report["groups"]["read"]["unmapped"], 1);
        let mismatch = assess(&spec, REDIS, Some(batch(json!(true)))).unwrap();
        assert_eq!(mismatch["counts"]["failed"], 1);
    }

    #[test]
    fn rejects_stale_duplicate_and_foreign_evidence() {
        let spec = product("examples/redis");
        let mut stale = batch(json!("OK"));
        stale.revision = "old".into();
        assert!(assess(&spec, REDIS, Some(stale)).is_err());
        let mut unexpected = batch(json!("OK"));
        unexpected.results[0].id = "foreign".into();
        assert!(assess(&spec, REDIS, Some(unexpected)).is_err());
        let mut duplicate = batch(json!("OK"));
        duplicate.results.extend(batch(json!("OK")).results);
        assert!(assess(&spec, REDIS, Some(duplicate)).is_err());
        let edited = [REDIS, b"\n# inventory changed"].concat();
        assert!(assess(&spec, &edited, Some(batch(json!("OK")))).is_err());
        let extra = [REDIS, b"  - {id: write, group: command}\n"].concat();
        assert!(assess(&spec, &extra, None).is_err());
    }

    #[test]
    fn check_conditions_are_part_of_the_expectation() {
        let flow = json!({"checks":{"retry":{"when":"Offline","expect":"Keep draft"}}});
        for (when, matches) in [
            (None, false),
            (Some("Online"), false),
            (Some("Offline"), true),
        ] {
            let binding = Binding {
                flow: "edit".into(),
                when: None,
                target: Target::Check {
                    name: "retry".into(),
                    when: when.map(str::to_string),
                    expect: "Keep draft".into(),
                    expected: json!(true),
                },
            };
            assert_eq!(expected(&binding, &flow).unwrap().unwrap().0, matches);
        }
    }

    #[test]
    fn visual_case_needs_no_source_profile() {
        let spec = product("tests/fixtures/desk-booking");
        let scope = br#"
product: Daydesk
revision: prototype-1
cases:
  - id: cancellation
    group: web
    binding:
      flow: cancel-booking
      when: I have a confirmed booking.
      target:
        kind: check
        name: released
        expect: The original booking remains canceled when a coworker books the same desk and date.
        expected: {status: canceled}
"#;
        let mut observations = batch(json!({"status":"canceled"}));
        observations.results[0].id = "cancellation".into();
        observations.revision = "prototype-1".into();
        observations.inventory_sha256 = crate::model::digest(scope);
        assert_eq!(
            assess(&spec, scope, Some(observations)).unwrap()["observations_passed"],
            1
        );
        let drift = std::str::from_utf8(scope)
            .unwrap()
            .replace("confirmed booking", "pending booking");
        assert_eq!(
            assess(&spec, drift.as_bytes(), None).unwrap()["counts"]["changed"],
            1
        );
    }
}
