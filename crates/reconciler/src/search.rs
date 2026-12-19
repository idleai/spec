//! Greedy hill climbing over grounded changes to a compiled spec. The scorer
//! can only credit links present in the validated output. Declaration spans
//! and narrower, point-level evidence are reported separately.
use crate::{
    coverage::Coverage,
    facts::Fact,
    learn::Hypotheses,
    model::digest,
    source::{Files, Inventory, Unit},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use spec::{Fields, Spec};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Debug)]
struct Candidate<'a> {
    path: &'a str,
    unit: &'a Unit,
    model: Option<(&'a str, &'a str)>,
    facts: Vec<&'a Fact>,
    span: bool,
}
impl Candidate<'_> {
    fn gain(&self, c: &Coverage, files: &Files) -> usize {
        if self.span {
            return c.gain(files, self.path, self.unit.first, self.unit.last);
        }
        self.facts
            .iter()
            .map(|f| c.gain(files, self.path, f.line, f.line))
            .sum()
    }
    fn apply(&self, c: &mut Coverage, files: &Files) -> Result<()> {
        if self.span {
            c.mark(files, self.path, self.unit.first, self.unit.last)?;
        }
        for f in &self.facts {
            c.mark(files, self.path, f.line, f.line)?;
        }
        Ok(())
    }
}

/// No long unsupported prefix, suffix or interior. Point evidence always
/// stays visible, even for a declaration that fails this stronger test.
pub fn supported(lo: usize, hi: usize, lines: impl Iterator<Item = usize>) -> bool {
    let hits = lines.collect::<BTreeSet<_>>();
    let len = hi + 1 - lo;
    if len > 110 || hits.len() < len.div_ceil(28) {
        return false;
    }
    let mut previous = lo;
    for &line in &hits {
        if !(lo..=hi).contains(&line) || line - previous > 56 {
            return false;
        }
        previous = line;
    }
    hits.first().is_some_and(|&l| l - lo <= 36) && hi - previous <= 36
}

fn proposals<'a>(inventory: &'a Inventory, learned: &'a Hypotheses) -> Vec<Candidate<'a>> {
    let mut result = vec![];
    for (path, units) in inventory {
        for unit in units {
            let hypothesis = learned.get(&(path.clone(), unit.first));
            let mut seen = BTreeSet::new();
            let mut distinct = HashSet::new();
            let mut facts = vec![];
            for f in hypothesis
                .into_iter()
                .flat_map(|h| &h.facts)
                .chain(&unit.facts)
            {
                if !distinct.insert((&f.condition, &f.result)) || !seen.insert(f.line) {
                    continue;
                }
                facts.push(f);
            }
            if facts.is_empty() {
                continue;
            }
            let model = hypothesis.map(|h| (h.role.as_str(), h.story.as_str()));
            // Prefer proposed user outcomes, then distribute remaining evidence
            // across the unit rather than taking the first several statements.
            if facts.len() > 7 {
                let mut keep = Vec::new();
                while keep.len() < 7 {
                    let (index, _) = facts
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, f)| {
                            let gap = keep
                                .iter()
                                .map(|k: &&Fact| k.line.abs_diff(f.line))
                                .min()
                                .unwrap_or(0);
                            (f.category == "inference", gap, std::cmp::Reverse(f.line))
                        })
                        .unwrap();
                    keep.push(facts.remove(index));
                }
                facts = keep;
            }
            facts.sort_by_key(|f| f.line);
            let span = supported(unit.first, unit.last, facts.iter().map(|f| f.line));
            result.push(Candidate {
                path,
                unit,
                model,
                facts,
                span,
            });
        }
    }
    result
}
fn scope(path: &str) -> &str {
    let folder = path.rsplit_once('/').map_or(path, |v| v.0);
    if matches!(folder, "src" | "pkg" | "internal" | "pandas") {
        path.rsplit_once('.').map_or(path, |v| v.0)
    } else {
        folder
    }
}

fn feature_id(path: &str) -> String {
    let module = scope(path);
    let area = module
        .rsplit('/')
        .next()
        .unwrap()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect::<String>();
    format!("source.{area}.{}", &digest(module.as_bytes())[..12])
}

fn flow_id(path: &str, unit: &Unit) -> String {
    let id = &digest(format!("{path}:{}:{}", unit.first, unit.symbol).as_bytes())[..12];
    let token: String = unit
        .name
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .take(50)
        .collect();
    format!("source.{token}.{id}")
}

/// A locked feature cannot accept new children, including newly discovered
/// declarations. A retained flow only reserves its own ID.
pub fn filter_inventory(doc: &Value, inventory: &mut Inventory) {
    if doc["product"]["lock"] == true {
        inventory.clear();
        return;
    }
    if !doc["features"]
        .obj()
        .keys()
        .any(|k| k.starts_with("source."))
    {
        return;
    }
    inventory.retain(|path, units| {
        let Some(feature) = doc["features"].get(feature_id(path)) else {
            return true;
        };
        if feature["lock"] == true {
            return false;
        }
        units.retain(|unit| !feature["flows"].has(&flow_id(path, unit)));
        !units.is_empty()
    });
}

fn render(c: &Candidate<'_>, base: &str) -> (String, String, Value) {
    let feature = feature_id(c.path);
    let name = flow_id(c.path, c.unit);
    let id = name.rsplit('.').next().unwrap();
    let mut flow = if let Some((role, story)) = c.model {
        json!({"as":role,"story":story})
    } else {
        let label = &c.unit.name;
        let story = c.unit.summary.clone().unwrap_or_else(|| {
            let purpose = match c.facts[0].category {
                "dependency" => "Resolve the dependencies of",
                "signature" => "Call the declared interface of",
                "guard" => "Evaluate the branch conditions in",
                "assertion" => "Check the invariants in",
                "field" => "Read the field mappings for",
                "contract" | "example" => "Use the documented interface of",
                "constant" => "Select a declared value from",
                "reply" => "Handle client replies from",
                "write" => "Apply the updates made by",
                "call" => "Coordinate calls from",
                _ => "Handle the return paths of",
            };
            format!(
                "{purpose} {label} ({}).",
                c.path.rsplit('/').next().unwrap()
            )
        });
        json!({"as":"component","story":story})
    };
    let mut params = json!({});
    let mut args = json!({});
    for (key, ty) in &c.unit.signature.params {
        params[key] = json!(ty.id());
        args[key] = json!({"input":key});
    }
    if !params.obj().is_empty() {
        flow["inputs"] = params.clone()
    }
    if let Some(result) = c.unit.signature.query
        && c.span
    {
        let action = format!("query.{id}");
        let mut call = json!({"perform":action});
        if !args.obj().is_empty() {
            call["inputs"] = args;
        }
        flow["actions"][&action] = json!({"kind":"query","inputs":params,"result":result.id()});
        flow["steps"] = json!([{"evaluate":call}]);
        flow["returns"] = json!("evaluate");
    }
    if c.span {
        flow["links"] =
            json!([{"code":format!("{base}{}#L{}-L{}",c.path,c.unit.first,c.unit.last)}]);
    }
    let mut checks = json!({});
    for f in &c.facts {
        let key = format!("{}.{}.{}", f.category, id, f.line);
        let basis = match f.category {
            "inference" => "proposed",
            _ => "observed",
        };
        checks[key] = json!({"when":f.condition,"expect":f.result,"basis":basis,
            "links":[{"code":format!("{base}{}#L{}",c.path,f.line)}]});
    }
    flow["checks"] = checks;
    (feature, name, flow)
}
const COMPONENT: &str = "Component whose source-level return paths, input contracts and updates are described by the linked checks.";

fn insert(doc: &mut Value, c: &Candidate<'_>, base: &str) -> Result<()> {
    let (feature, id, flow) = render(c, base);
    ensure!(
        doc["product"]["lock"] != true && doc["features"][&feature]["lock"] != true,
        "Cannot add a flow under a lock in {feature}"
    );
    for ty in c
        .unit
        .signature
        .params
        .iter()
        .map(|(_, v)| *v)
        .chain(c.unit.signature.query)
    {
        let types = &mut doc["model"]["types"];
        let shape = json!({"type":ty.json_type()});
        if types.has(&ty.id()) {
            ensure!(
                types[ty.id()] == shape,
                "Conflicting scalar type {}",
                ty.id()
            );
        } else {
            types[ty.id()] = shape
        }
    }
    let fs = &mut doc["features"];
    if !fs.has(&feature) {
        fs[&feature] =
            json!({"goal":format!("Define the behavior of {}.",scope(c.path)),"flows":{}});
    }
    let flows = &mut fs[feature]["flows"];
    ensure!(!flows.has(&id), "Duplicate candidate {id}");
    flows[id] = flow;
    Ok(())
}

/// Reuse the regular emitter on expansion so a compact package must preserve
/// the same roles, typed calls, checks, identifiers and evidence.
pub fn restore(
    doc: &mut Value,
    base: &str,
    path: &str,
    unit: &Unit,
    model: Option<(&str, &str)>,
    span: bool,
) -> Result<()> {
    let facts = unit.facts.iter().collect();
    insert(
        doc,
        &Candidate {
            path,
            unit,
            model,
            facts,
            span,
        },
        base,
    )
}

pub struct Outcome {
    pub doc: Value,
    pub coverage: Coverage,
    pub points: Coverage,
    pub report: Value,
}
pub struct Search<'a> {
    pub files: &'a Files,
    pub inventory: &'a Inventory,
    pub base: &'a str,
    pub learned: &'a Hypotheses,
    pub target: u8,
    pub rounds: usize,
}

impl Search<'_> {
    pub fn climb(&self, mut doc: Value) -> Result<Outcome> {
        let total: usize = self.files.values().map(|f| f.measured()).sum();
        let goal = (total * self.target as usize).div_ceil(100);
        let mut coverage = Coverage::from_spec(self.files, self.base, &doc)?;
        let seed = coverage.count;
        let mut points = Coverage::default();
        let mut candidates = if seed >= goal || doc["product"]["lock"] == true {
            Vec::new()
        } else {
            proposals(self.inventory, self.learned)
        };
        let mut trace = vec![];
        let mut generated = 0;
        let mut typed = 0;
        let mut queries = 0;
        let mut by_kind = BTreeMap::new();
        let mut model_scopes = Coverage::default();
        let mut observations = Coverage::default();
        let mut rejected = 0;

        let mut seen = BTreeSet::new();
        let original_features = doc["features"].obj().len();
        if !candidates.is_empty() && !doc["product"]["roles"].has("component") {
            doc["product"]["roles"]["component"] = json!(COMPONENT)
        }
        for round in 1..=self.rounds {
            if coverage.count >= goal || candidates.is_empty() {
                break;
            }
            let before = coverage.count;
            let step = (goal - seed).div_ceil(self.rounds);
            let threshold = goal.min(before + step);
            // Rank neighbors again after each accepted batch. Overlap with
            // previously accepted or reviewed links has no marginal value.
            candidates.sort_by_cached_key(|c| {
                let gain = c.gain(&coverage, self.files);
                let density = c.facts.len() * 100 / (c.unit.last - c.unit.first + 1);
                let novel = !seen.contains(scope(c.path));
                (
                    c.model.is_some(),
                    c.span && c.unit.signature.query.is_some(),
                    novel,
                    gain * (100 + density.min(50)),
                    gain,
                )
            });
            let mut proposal =
                json!({"format":spec::PRODUCT_FORMAT,"product":doc["product"],"features":{}});
            proposal["product"]
                .as_object_mut()
                .unwrap()
                .shift_remove("checks");
            let mut expected = coverage.clone();
            let mut pending = vec![];
            while expected.count < threshold {
                let Some(c) = candidates.pop() else { break };
                if c.gain(&expected, self.files) == 0 {
                    rejected += 1;
                    continue;
                }
                insert(&mut proposal, &c, self.base)?;
                c.apply(&mut expected, self.files)?;
                pending.push(c);
            }
            if pending.is_empty() {
                break;
            }
            // Check the proposed delta in isolation before changing the incumbent.
            // Generated fragments make no references to other generated fragments.
            let compiled = Spec::resolve(proposal, std::path::Path::new("."))?;
            let delta = compiled.state();
            let mut scored = Coverage::from_spec(self.files, self.base, delta)?;
            scored.union(&coverage);
            ensure!(
                scored == expected,
                "Compiled delta did not preserve its cited ranges"
            );
            if scored.count <= before {
                break;
            }
            for c in &pending {
                seen.insert(scope(c.path));
                typed += usize::from(!c.unit.signature.params.is_empty());
                queries += usize::from(c.span && c.unit.signature.query.is_some());
                for f in &c.facts {
                    points.mark(self.files, c.path, f.line, f.line)?;
                    *by_kind.entry(f.category).or_insert(0usize) += 1;
                }
                if c.model.is_some() {
                    c.apply(&mut model_scopes, self.files)?
                }
                if c.facts.iter().any(|x| x.category != "inference") {
                    c.apply(&mut observations, self.files)?
                }

                insert(&mut doc, c, self.base)?;
            }
            generated += pending.len();
            coverage = scored;
            trace.push(json!({"round":round,"before":before,"gain":coverage.count-before,"after":coverage.count,"flows":pending.len()}));
        }
        let report = json!({"implementation_lines":total,"baseline_lines":seed,"target_percent":self.target,"max_rounds":self.rounds,"target_lines":goal,
            "linked_lines":coverage.count,"percent":(coverage.count as f64)*100.0/(total as f64),
            "target_met":coverage.count>=goal,"unlinked_lines":total-coverage.count,
            "witness_lines":points.count,"scopes_with_model_checks":model_scopes.count,"scopes_with_static_checks":observations.count,
            "typed_flows":typed,"queries":queries,"added_features":doc["features"].obj().len()-original_features,"added_flows":generated,"checks_by_extractor":by_kind,"iterations":trace,
            "skipped_no_gain":rejected,"remaining_candidates":candidates.len()});
        Ok(Outcome {
            doc,
            coverage,
            points,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::supported;
    #[test]
    fn climb_credits_only_ranges_missing_from_the_seed() -> anyhow::Result<()> {
        use super::{Files, Hypotheses, Search};
        use crate::source::{File, inventory};
        use serde_json::json;

        let files=Files::from_iter(["a","b","c","d","e"].map(|name|{
            let text=format!("package example\nfunc allowed_{name}(count int) bool {{\n if count > 2 {{\n return true\n }}\n return false\n}}\n");
            (format!("{name}.go"),File::new(text))
        }));
        let base = "https://github.com/owner/project/blob/abc/";
        let doc = json!({
            "format":"idle-spec/0.1/product",
            "product":{"name":"Items","purpose":"Select items.","roles":{"user":"Choose a quantity."}},
            "features":{"existing":{"goal":"Select.","flows":{"choose":{
                "as":"user","story":"Select an allowed quantity.",
                "links":[{"code":format!("{base}a.go#L2-L7")},{"code":format!("{base}b.go#L2-L4")}],
                "checks":{"positive":"The count must be positive."}
            }}}}
        });
        let units = inventory(&files)?;
        let result = Search {
            files: &files,
            inventory: &units,
            base,
            learned: &Hypotheses::default(),
            target: 100,
            rounds: 5,
        }
        .climb(doc)?;
        let r = result.report;
        assert_eq!(r["baseline_lines"], 9);
        assert_eq!(r["linked_lines"], 30);
        assert_eq!(r["added_flows"], 4);
        assert_eq!(r["skipped_no_gain"], 1);
        assert_eq!(r["target_met"], false);
        let mut previous = 9;
        let rounds = r["iterations"].as_array().unwrap();
        assert_eq!(rounds.len(), 4);
        for row in rounds {
            assert_eq!(row["before"], previous);
            let gain = row["gain"].as_u64().unwrap();
            assert!(gain > 0);
            previous += gain;
            assert_eq!(row["after"], previous);
        }
        assert_eq!(previous, 30);
        Ok(())
    }

    #[test]
    fn unsupported_ranges_only_receive_point_credit() {
        assert!(supported(1, 110, [10, 32, 59, 97].into_iter()));
        assert!(!supported(1, 111, [10, 32, 59, 97].into_iter()));
        assert!(!supported(1, 110, [10, 10, 59, 97].into_iter()));
        assert!(!supported(1, 110, [40, 60, 80, 90].into_iter()));
        assert!(!supported(1, 110, [10, 19, 90, 94].into_iter()));
        assert!(!supported(1, 110, [8, 18, 25, 40].into_iter()));
        assert!(!supported(2, 10, [1, 5].into_iter()));
    }
}
