//! The unit of explanation is a source declaration. The unit of evidence is
//! still the individual check or the original, bounded span. Never credit the
//! interval between two cited sections of a long declaration.
use super::*;
use crate::facts::{Fact, default_guard};
use crate::signature::Signature;
use crate::source::{Inventory, Unit};
use spec::Fields;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Casebook {
    pub source: String,
    pub proposed: BTreeMap<String, BTreeMap<String, Vec<Goal>>>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    #[serde(rename = "as")]
    pub role: String,
    pub story: String,
    pub cases: BTreeMap<usize, Clause>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    pub when: String,
    pub expect: String,
}

// Path and declaration start distinguish overloads and same-named methods.
// Order preserves the reconciler's original insertion order, including ties.
pub type Index = BTreeMap<String, BTreeMap<usize, Declaration>>;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub name: String,
    pub parts: Vec<Part>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub order: usize,
    pub start: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub observed: Vec<Site>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposed: Vec<usize>,
}
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum Site {
    Line(usize),
    // One syntax line can contain more than one extractable fact.
    Choice(usize, usize),
}
impl Site {
    pub fn line(&self) -> usize {
        match *self {
            Self::Line(n) | Self::Choice(n, _) => n,
        }
    }
    fn ordinal(&self) -> usize {
        match *self {
            Self::Line(_) => 0,
            Self::Choice(_, rank) => rank,
        }
    }
}

// The optional portable archive is derived solely from pinned code. It
// contains no model cases, URLs, opaque flow IDs or duplicated YAML wrappers.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signature: Option<Signature>,
    pub facts: Vec<Observation>,
}
#[derive(Serialize, Deserialize)]
pub struct Observation(String, Option<String>, String);
impl Observation {
    fn pack(f: &Fact, name: &str) -> Self {
        let guard = (f.condition != default_guard(f.category, name)).then(|| f.condition.clone());
        Self(f.category.into(), guard, f.result.clone())
    }
    fn unpack(&self, name: &str, line: usize) -> Result<Fact> {
        let category = [
            "dependency",
            "signature",
            "guard",
            "assertion",
            "exit",
            "field",
            "constant",
            "write",
            "reply",
            "call",
            "contract",
            "example",
        ]
        .into_iter()
        .find(|&s| s == self.0)
        .context("unknown observation kind")?;
        Ok(Fact {
            line,
            category,
            condition: self
                .1
                .clone()
                .unwrap_or_else(|| default_guard(category, name)),
            result: self.2.clone(),
        })
    }
}
fn point<'a>(check: &'a Value, base: &str) -> Result<(&'a str, usize)> {
    let link = check["links"][0]["code"]
        .as_str()
        .context("missing check link")?;
    let (path, line) = link
        .strip_prefix(base)
        .and_then(|p| p.split_once("#L"))
        .context("check is not pinned to this repository and revision")?;
    Ok((path, line.parse()?))
}
pub fn key(name: &str, start: usize) -> String {
    format!("{name}@{start}")
}

// Expansion appends generated items after the readable core. Record positions
// only for groups where a human annotation interrupted the generated sequence.
pub type Positions = BTreeMap<String, Vec<usize>>;

fn record(positions: &mut Positions, path: String, slots: Vec<usize>) {
    if !slots.iter().copied().eq(0..slots.len()) {
        positions.insert(path, slots);
    }
}

pub fn restore_order(doc: &mut Value, positions: Positions) -> Result<()> {
    for (path, slots) in positions {
        let group = doc
            .pointer_mut(&path)
            .and_then(Value::as_object_mut)
            .context("unknown core group")?;
        let count = group.len();
        let mut generated = std::mem::take(group).into_iter();
        let mut kept = generated
            .by_ref()
            .take(slots.len())
            .collect::<Vec<_>>()
            .into_iter();
        let mut slots = slots.into_iter().peekable();
        for pos in 0..count {
            let item = if slots.next_if_eq(&pos).is_some() {
                kept.next()
            } else {
                generated.next()
            };
            let (id, value) = item.context("invalid core positions")?;
            group.insert(id, value);
        }
        ensure!(slots.next().is_none(), "invalid core positions");
    }
    Ok(())
}

// Move only reproducible flows out of the readable core. For a feature with
// only a header annotation keep one flow so its membership remains valid.
fn extract(doc: &mut Value, positions: &mut Positions) -> Result<Vec<(String, Value)>> {
    let mut generated = Vec::new();
    if doc["product"]["lock"] == true {
        return Ok(generated);
    }
    let annotated = |node: &Value| node.has("note") || node.has("lock");
    let features = doc["features"]
        .as_object_mut()
        .context("missing features")?;
    let mut feature_slots = Vec::new();
    for (i, (name, mut feature)) in std::mem::take(features).into_iter().enumerate() {
        if name.starts_with("source.")
            && feature["lock"] != true
            && !feature.has("uses")
            && !feature.has("links")
        {
            let keep_first = annotated(&feature) && !feature["flows"].obj().values().any(annotated);
            let flows = feature["flows"]
                .as_object_mut()
                .context("missing generated flows")?;
            let mut flow_slots = Vec::new();
            for (j, (id, flow)) in std::mem::take(flows).into_iter().enumerate() {
                if annotated(&flow) || (keep_first && j == 0) {
                    flows.insert(id, flow);
                    flow_slots.push(j);
                } else {
                    generated.push((id, flow));
                }
            }
            if flows.is_empty() {
                continue;
            }
            record(positions, format!("/features/{name}/flows"), flow_slots);
        }
        feature_slots.push(i);
        features.insert(name, feature);
    }
    record(positions, "/features".into(), feature_slots);
    Ok(generated)
}

/// Factor repeated role and goal text within a declaration. Keep explicit
/// conditions, outcomes and their individual line numbers, including failures.
pub fn factor(
    doc: &mut Value,
    inventory: &Inventory,
    base: String,
) -> Result<(Casebook, Index, Positions)> {
    let mut book = Casebook {
        source: base,
        proposed: BTreeMap::new(),
    };
    let mut index = Index::new();
    let mut positions = Positions::new();
    for (order, (id, flow)) in extract(doc, &mut positions)?.into_iter().enumerate() {
        let checks = flow["checks"].obj();
        let (path, line) = point(
            checks.values().next().context("empty generated flow")?,
            &book.source,
        )?;
        let units = inventory
            .get(path)
            .context("file outside implementation scope")?;
        let n = units.partition_point(|u| u.last < line);
        let unit = units
            .get(n)
            .filter(|u| u.first <= line)
            .with_context(|| format!("no declaration for {path}#L{line}"))?;
        let mut part = Part {
            order,
            start: unit.first,
            through: flow.has("links").then_some(unit.last),
            observed: vec![],
            proposed: vec![],
        };
        let mut cases = BTreeMap::new();
        for (check_id, c) in checks {
            let (p, l) = point(c, &book.source)?;
            ensure!(
                p == path && (unit.first..=unit.last).contains(&l),
                "check outside section in {id}"
            );
            if c["basis"] == "proposed" {
                part.proposed.push(l);
                cases.insert(
                    l,
                    Clause {
                        when: c["when"].text().into(),
                        expect: c["expect"].text().into(),
                    },
                );
            } else {
                let rank = unit
                    .facts
                    .iter()
                    .filter(|f| f.line == l)
                    .position(|f| {
                        check_id.split('.').next() == Some(f.category)
                            && c["when"] == f.condition
                            && c["expect"] == f.result
                    })
                    .with_context(|| format!("unable to reproduce {check_id} at {path}:{l}"))?;
                part.observed.push(if rank == 0 {
                    Site::Line(l)
                } else {
                    Site::Choice(l, rank)
                });
            }
        }
        if !cases.is_empty() {
            let goals = book
                .proposed
                .entry(path.into())
                .or_default()
                .entry(key(&unit.name, unit.declaration))
                .or_default();
            if let Some(g) = goals
                .iter_mut()
                .find(|g| flow["as"] == g.role && flow["story"] == g.story)
            {
                for (l, clause) in cases {
                    ensure!(
                        g.cases.insert(l, clause).is_none(),
                        "overlapping proposed cases"
                    );
                }
            } else {
                goals.push(Goal {
                    role: flow["as"].text().into(),
                    story: flow["story"].text().into(),
                    cases,
                });
            }
        }
        let entry = index
            .entry(path.into())
            .or_default()
            .entry(unit.declaration)
            .or_insert_with(|| Declaration {
                name: unit.name.clone(),
                parts: vec![],
            });
        ensure!(entry.name == unit.name, "ambiguous declaration in {path}");
        entry.parts.push(part);
    }
    for d in index.values_mut().flat_map(|f| f.values_mut()) {
        d.parts.sort_by_key(|p| p.start);
    }
    Ok((book, index, positions))
}

pub struct Section<'a> {
    pub path: &'a str,
    pub at: usize,
    pub decl: &'a Declaration,
    pub part: &'a Part,
}
pub fn sections(index: &Index) -> Result<Vec<Section<'_>>> {
    let mut all = Vec::new();
    for (path, declarations) in index {
        for (&at, decl) in declarations {
            for part in &decl.parts {
                all.push(Section {
                    path,
                    at,
                    decl,
                    part,
                });
            }
        }
    }
    all.sort_by_key(|s| s.part.order);
    ensure!(
        all.iter().enumerate().all(|(i, s)| i == s.part.order),
        "invalid section ordering"
    );
    Ok(all)
}
pub fn derive(index: &Index, inventory: &Inventory) -> Result<Vec<Detail>> {
    sections(index)?
        .into_iter()
        .map(|s| {
            let parts = inventory.get(s.path).context("missing indexed file")?;
            let part = s.part;
            let i = parts
                .binary_search_by_key(&part.start, |u| u.first)
                .map_err(|_| anyhow::anyhow!("missing section {}:{}", s.path, part.start))?;
            let u = &parts[i];
            ensure!(
                u.name == s.decl.name
                    && u.declaration == s.at
                    && part.through.is_none_or(|l| l == u.last),
                "declaration mismatch"
            );
            let facts = part
                .observed
                .iter()
                .map(|site| {
                    let f = u
                        .facts
                        .iter()
                        .filter(|f| f.line == site.line())
                        .nth(site.ordinal())
                        .context("missing static observation")?;
                    Ok(Observation::pack(f, &u.name))
                })
                .collect::<Result<_>>()?;
            Ok(Detail {
                hint: (u.symbol != u.name).then(|| u.symbol.clone()),
                summary: if part.proposed.is_empty() {
                    u.summary.clone()
                } else {
                    None
                },
                signature: (u.signature != Signature::default()).then(|| u.signature.clone()),
                facts,
            })
        })
        .collect()
}
impl Section<'_> {
    pub fn materialize<'b>(
        &self,
        book: &'b Casebook,
        detail: &Detail,
    ) -> Result<(Unit, Option<&'b Goal>)> {
        let p = self.part;
        let name = &self.decl.name;
        ensure!(
            detail.facts.len() == p.observed.len(),
            "missing source observations"
        );
        let mut facts = p
            .observed
            .iter()
            .zip(&detail.facts)
            .map(|(site, item)| item.unpack(name, site.line()))
            .collect::<Result<Vec<_>>>()?;
        let mut goal = None;
        if let Some(first) = p.proposed.first() {
            let g = book
                .proposed
                .get(self.path)
                .and_then(|f| f.get(&key(name, self.at)))
                .and_then(|gs| gs.iter().find(|g| g.cases.contains_key(first)))
                .context("missing role or goal")?;
            for &line in &p.proposed {
                let c = g.cases.get(&line).context("missing case")?;
                facts.push(Fact {
                    line,
                    category: "inference",
                    condition: c.when.clone(),
                    result: c.expect.clone(),
                });
            }
            goal = Some(g);
        }
        facts.sort_by_key(|f| f.line);
        let end = facts.last().context("empty section")?.line;
        ensure!(
            p.start > 0
                && facts[0].line >= p.start
                && end <= p.through.unwrap_or(end)
                && facts.windows(2).all(|w| w[0].line < w[1].line),
            "invalid evidence sites"
        );
        if let Some(hi) = p.through {
            ensure!(
                hi - p.start < 110 && search::supported(p.start, hi, facts.iter().map(|f| f.line)),
                "unsupported range"
            );
        }
        Ok((
            Unit {
                first: p.start,
                last: p.through.unwrap_or(end),
                declaration: self.at,
                name: name.clone(),
                symbol: detail.hint.as_ref().unwrap_or(name).clone(),
                signature: detail.signature.clone().unwrap_or_default(),
                summary: detail.summary.clone(),
                facts,
            },
            goal,
        ))
    }
}
pub fn reconstruct(
    mut core: Value,
    book: &Casebook,
    index: &Index,
    details: &[Detail],
) -> Result<Value> {
    let all = sections(index)?;
    ensure!(all.len() == details.len(), "incorrect observation count");
    for (s, d) in all.into_iter().zip(details) {
        let (u, goal) = s.materialize(book, d)?;
        let story = goal.map(|g| (g.role.as_str(), g.story.as_str()));
        search::restore(
            &mut core,
            &book.source,
            s.path,
            &u,
            story,
            s.part.through.is_some(),
        )?;
    }
    Ok(core)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_names_do_not_join_overloads_and_roles() {
        let base = "https://github.com/example/project/blob/abc/";
        let flow = |line: usize, role: &str| {
            json!({"as":role,"story":"Merge two tables.",
            "checks":{"claim":{"basis":"proposed","when":"Keys overlap.","expect":"The rows match.",
                "links":[{"code":format!("{base}table.cs#L{line}")}]}}})
        };
        let unit = |declaration, first| Unit {
            declaration,
            first,
            last: first + 5,
            name: "Table.Merge".into(),
            symbol: "Merge".into(),
            facts: vec![],
            summary: None,
            signature: Default::default(),
        };
        let inv = Inventory::from([(
            "table.cs".into(),
            vec![unit(1, 1), unit(1, 8), unit(1, 16), unit(24, 24)],
        )]);
        let mut doc = json!({"features":{"source.table":{"flows":{
            "first":flow(2,"author"),"last":flow(26,"author"),
            "other":flow(18,"reader"),"second":flow(10,"author")}}}});
        let (book, index, _) = factor(&mut doc, &inv, base.into()).unwrap();
        let ops = &book.proposed["table.cs"];
        assert_eq!(ops.len(), 2);
        assert_eq!(ops["Table.Merge@1"].len(), 2);
        let goals = &ops["Table.Merge@1"];
        assert_eq!(
            goals[0].cases.keys().copied().collect::<Vec<_>>(),
            vec![2, 10]
        );
        assert_eq!(goals[1].role, "reader");
        assert_eq!(ops["Table.Merge@24"][0].cases.len(), 1);
        let order = sections(&index).unwrap();
        assert_eq!(
            order.iter().map(|s| s.part.start).collect::<Vec<_>>(),
            vec![1, 24, 16, 8]
        );
        assert!(order.iter().all(|s| s.part.through.is_none()));
    }
}
