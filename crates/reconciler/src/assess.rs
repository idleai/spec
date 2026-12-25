//! Offline behavioral evidence. No code discovery, inference or test execution.
use anyhow::{Result, ensure};
use serde::{Deserialize, Deserializer};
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
    #[serde(default, deserialize_with = "present_rule")]
    rule: Option<Rule>,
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
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    AllRequired { members: Vec<String> },
}

fn present_rule<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Rule>, D::Error> {
    Rule::deserialize(deserializer).map(Some)
}

// Value's default missing-field behavior must not turn missing actual into observed null.
fn required_actual<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Value, D::Error> {
    Value::deserialize(deserializer)
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Observation {
    Scalar {
        id: String,
        #[serde(deserialize_with = "required_actual")]
        actual: Value,
        evidence: String,
    },
    Members {
        id: String,
        members: Vec<Member>,
    },
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Member {
    Observed {
        id: String,
        #[serde(deserialize_with = "required_actual")]
        actual: Value,
        evidence: String,
    },
    Unavailable {
        id: String,
        unavailable: String,
        evidence: String,
    },
}

impl Observation {
    fn id(&self) -> &str {
        match self {
            Self::Scalar { id, .. } | Self::Members { id, .. } => id,
        }
    }

    fn validate(&self, case: &Case) -> Result<()> {
        match (&case.rule, self) {
            (None, Self::Scalar { evidence, .. }) => {
                ensure!(
                    !evidence.trim().is_empty(),
                    "missing evidence for {}",
                    case.id
                );
            }
            (Some(Rule::AllRequired { members }), Self::Members { members: rows, .. }) => {
                let mut remaining: BTreeSet<_> = members.iter().collect();
                for row in rows {
                    let (id, evidence) = match row {
                        Member::Observed { id, evidence, .. } => (id, evidence),
                        Member::Unavailable {
                            id,
                            unavailable,
                            evidence,
                        } => {
                            ensure!(!unavailable.trim().is_empty(), "blank unavailable reason");
                            (id, evidence)
                        }
                    };
                    ensure!(
                        remaining.remove(id),
                        "unknown or duplicate member {} for {}",
                        id,
                        case.id
                    );
                    ensure!(
                        !evidence.trim().is_empty(),
                        "missing evidence for {} member {}",
                        case.id,
                        id
                    );
                }
            }
            _ => anyhow::bail!("wrong observation mode for {}", case.id),
        }
        Ok(())
    }
}

fn validate_inventory(scope: &Inventory) -> Result<BTreeMap<&str, &Case>> {
    let mut cases = BTreeMap::new();
    for case in &scope.cases {
        ensure!(
            !case.id.trim().is_empty()
                && !case.group.trim().is_empty()
                && cases.insert(case.id.as_str(), case).is_none(),
            "blank or duplicate case {}",
            case.id
        );
        if let Some(Rule::AllRequired { members }) = &case.rule {
            ensure!(!members.is_empty(), "empty membership for {}", case.id);
            let mut seen = BTreeSet::new();
            for id in members {
                ensure!(
                    !id.is_empty()
                        && id.trim() == id
                        && !id.chars().any(char::is_control)
                        && seen.insert(id),
                    "invalid or duplicate member {} for {}",
                    id,
                    case.id
                );
            }
        }
    }
    Ok(cases)
}

fn assess_members(
    case: &Case,
    members: &[String],
    observation: Option<&Observation>,
    diagnostics: &mut BTreeMap<(String, String, &'static str), Value>,
) -> (&'static str, Vec<Value>) {
    let supplied: BTreeMap<_, _> = match observation {
        Some(Observation::Members { members, .. }) => members
            .iter()
            .map(|member| {
                let (Member::Observed { id, .. } | Member::Unavailable { id, .. }) = member;
                (id, member)
            })
            .collect(),
        _ => BTreeMap::new(),
    };
    let wanted = case.binding.as_ref().map(|binding| match &binding.target {
        Target::Check { expected, .. } | Target::Result { expected, .. } => expected,
    });
    let mut failed = false;
    let mut gap = false;
    let mut rows = Vec::new();
    for id in members.iter().collect::<BTreeSet<_>>() {
        let mut row = json!({"id":id,"status":"unobserved","evidence":null});
        let missing = match supplied.get(id) {
            Some(Member::Observed {
                actual, evidence, ..
            }) => {
                row["actual"] = actual.clone();
                row["evidence"] = json!(evidence);
                let status = match wanted {
                    Some(value) if actual == value => "passed",
                    Some(_) => "failed",
                    None => "unmapped",
                };
                failed |= status == "failed";
                row["status"] = json!(status);
                None
            }
            Some(Member::Unavailable {
                unavailable,
                evidence,
                ..
            }) => {
                row["unavailable"] = json!(unavailable);
                row["evidence"] = json!(evidence);
                Some(("unavailable_member", json!(unavailable)))
            }
            None => Some(("missing_member", Value::Null)),
        };
        if let Some((code, reason)) = missing {
            gap = true;
            diagnostics.insert(
                (case.id.clone(), id.clone(), code),
                json!({"case":case.id,"member":id,"code":code,"reason":reason}),
            );
        }
        rows.push(row);
    }
    (
        if failed {
            "failed"
        } else if gap {
            "unobserved"
        } else {
            "passed"
        },
        rows,
    )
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
    let cases = validate_inventory(&scope)?;
    let mut results = BTreeMap::new();
    if let Some(batch) = batch {
        ensure!(
            batch.revision == scope.revision && batch.inventory_sha256 == digest,
            "stale evidence"
        );
        for row in batch.results {
            let case = cases
                .get(row.id())
                .ok_or_else(|| anyhow::anyhow!("unknown observation {}", row.id()))?;
            row.validate(case)?;
            ensure!(
                results.insert(row.id().to_owned(), row).is_none(),
                "duplicate observation"
            );
        }
    }
    let flows = &spec.view()["flows"];
    let mut diagnostics = BTreeMap::new();
    let mut groups = BTreeMap::<String, BTreeMap<&str, usize>>::new();
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut rows = vec![];
    for case in &scope.cases {
        let observation = results.remove(&case.id);
        let member_result = case.rule.as_ref().map(|Rule::AllRequired { members }| {
            assess_members(case, members, observation.as_ref(), &mut diagnostics)
        });
        let status = if let Some(binding) = &case.binding {
            ensure!(
                !binding.flow.trim().is_empty(),
                "blank flow for {}",
                case.id
            );
            let flow = &flows[&binding.flow];
            match (expected(binding, flow)?, member_result.as_ref()) {
                (None, _) => "missing",
                (Some((false, _)), _) => "changed",
                (Some((true, _)), Some((status, _))) => *status,
                (Some((true, value)), None) => match &observation {
                    None => "unobserved",
                    Some(Observation::Scalar { actual, .. }) if actual == value => "passed",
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
        let evidence = match &observation {
            Some(Observation::Scalar { evidence, .. }) => Some(evidence),
            _ => None,
        };
        let mut row = json!({"id":case.id,"group":case.group,"status":status,"check":check,"evidence":evidence});
        if let Some((_, members)) = member_result {
            row["members"] = json!(members);
        }
        rows.push(row);
    }

    let total = rows.len();
    let passed = counts.get("passed").copied().unwrap_or_default();
    let matched = passed
        + counts.get("failed").copied().unwrap_or_default()
        + counts.get("unobserved").copied().unwrap_or_default();
    let mut report = json!({"product":scope.product,"revision":scope.revision,"inventory_sha256":digest,
        "total":total,"expectations_matched":matched,"observations_passed":passed,
        "counts":counts,"groups":groups,"cases":rows});
    if scope.cases.iter().any(|case| case.rule.is_some()) {
        report["diagnostics"] = json!(diagnostics.into_values().collect::<Vec<_>>());
    }
    Ok(report)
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
            results: vec![Observation::Scalar {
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
        let Observation::Scalar { id, .. } = &mut unexpected.results[0] else {
            unreachable!()
        };
        *id = "foreign".into();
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
        let Observation::Scalar { id, .. } = &mut observations.results[0] else {
            unreachable!()
        };
        *id = "cancellation".into();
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
