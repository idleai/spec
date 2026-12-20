//! Read a contract without expanding an entire spec. Keep model proposals,
//! source observations and existing reviewed checks clearly separate.
use super::*;
use spec::Fields;
use std::{
    collections::BTreeSet,
    io::{self, Write},
};

fn intersects(part: &layout::Part, lo: usize, hi: usize) -> bool {
    let range = lo..=hi;
    part.through
        .is_some_and(|end| part.start <= hi && end >= lo)
        || part.proposed.iter().any(|n| range.contains(n))
        || part.observed.iter().any(|s| range.contains(&s.line()))
}

// An overlap identifies related evidence. It is not proof of equivalence
// between the behavior of a reviewed flow and an entire declaration.
fn reviewed(
    out: &mut impl Write,
    pkg: &Package,
    path: &str,
    overlap: impl Fn(usize, usize) -> bool,
) -> Result<usize> {
    let mut checks = BTreeSet::new();
    let prefix = format!("{}{path}#L", pkg.book.source);
    let matches = |url: &str| {
        let Some(range) = url.strip_prefix(&prefix) else {
            return false;
        };
        let (a, b) = range.split_once("-L").unwrap_or((range, range));
        matches!((a.parse(), b.parse()), (Ok(lo), Ok(hi)) if overlap(lo, hi))
    };
    let mut heading = false;
    for src in pkg.core["model"]["sources"].obj().values() {
        if matches(src["url"].text()) {
            if !heading {
                writeln!(out, "## Related product checks\n")?;
                heading = true;
            }
            writeln!(out, "- [{}]({})", src["title"].text(), src["url"].text())?;
            checks.extend(src["supports"].items().iter().filter_map(Value::as_str));
        }
    }
    let mut owners = vec![&pkg.core["product"]];
    owners.extend(pkg.core["model"]["action_templates"].obj().values());
    for feature in pkg.core["features"].obj().values() {
        owners.push(feature);
        owners.extend(feature["flows"].obj().values());
    }
    for owner in owners {
        for (id, c) in owner["checks"].obj() {
            let direct = c["links"]
                .items()
                .iter()
                .find_map(|link| link["code"].as_str().filter(|url| matches(url)));
            if direct.is_none() && !checks.contains(id.as_str()) {
                continue;
            }
            checks.insert(id.as_str());
            if !heading {
                heading = true;
                writeln!(out, "## Related product checks\n")?;
            }
            let condition = c["when"]
                .as_str()
                .map_or(String::new(), |s| format!("{s} → "));
            let status = if c["basis"] == "proposed" {
                " (proposed)"
            } else {
                ""
            };
            let source = direct.map_or(String::new(), |url| format!(" [code]({url})"));
            writeln!(
                out,
                "- `{id}`{status} · {condition}{}{source}",
                c.get("expect").unwrap_or(c).text()
            )?;
        }
    }
    if !checks.is_empty() {
        writeln!(out)?;
    }
    Ok(checks.len())
}

pub fn show(pkg: &Package, symbol: Option<&str>, at: Option<&str>, details: bool) -> Result<()> {
    let result = write_explanation(&mut io::stdout().lock(), pkg, symbol, at, details);
    match result {
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|err| err.kind() == io::ErrorKind::BrokenPipe) =>
        {
            Ok(())
        }
        other => other,
    }
}

fn write_explanation(
    out: &mut impl Write,
    pkg: &Package,
    symbol: Option<&str>,
    at: Option<&str>,
    details: bool,
) -> Result<()> {
    let loc = at
        .map(|s| -> Result<_> {
            let (file, line) = s.rsplit_once(':').context("expected path:line")?;
            let line = line.parse::<usize>()?;
            ensure!(line > 0, "line numbers start at one");
            Ok((file, line))
        })
        .transpose()?;
    let mut matches = 0;
    if let Some((file, line)) = loc {
        matches += reviewed(out, pkg, file, |a, b| (a..=b).contains(&line))?;
    }
    for (path, file) in &pkg.index {
        for (&start, decl) in file {
            if let Some(key) = symbol
                && decl.name != key
            {
                continue;
            }
            if let Some((file, line)) = loc
                && (path != file || !decl.parts.iter().any(|p| intersects(p, line, line)))
            {
                continue;
            }
            matches += 1;
            writeln!(
                out,
                "# {}\n\n{} (declaration at line {start})\n",
                decl.name, path
            )?;
            if symbol.is_some() {
                reviewed(out, pkg, path, |a, b| {
                    decl.parts.iter().any(|p| intersects(p, a, b))
                })?;
            }
            let key = layout::key(&decl.name, start);
            let goals = pkg.book.proposed.get(path).and_then(|f| f.get(&key));
            let mut observations = vec![];
            let mut spans = vec![];
            for (i, part) in decl.parts.iter().enumerate() {
                let d = pkg.details.get(part.order).context("missing detail")?;
                let s = layout::Section {
                    path,
                    at: start,
                    decl,
                    part,
                };
                let (unit, _) = s.materialize(&pkg.book, d)?;
                if i == 0 {
                    if goals.is_none()
                        && let Some(s) = unit.summary
                    {
                        writeln!(out, "{s}\n")?;
                    }
                    let params = unit
                        .signature
                        .params
                        .iter()
                        .map(|(k, v)| format!("{k} ({})", v.json_type()))
                        .collect::<Vec<_>>();
                    if !params.is_empty() {
                        writeln!(
                            out,
                            "Recognized scalar inputs include {}.\n",
                            params.join(", ")
                        )?;
                    }
                    if let Some(ty) = unit.signature.query
                        && part.through.is_some()
                    {
                        writeln!(
                            out,
                            "This query returns a value of type {}.\n",
                            ty.json_type()
                        )?;
                    }
                }
                if let Some(end) = part.through {
                    spans.push(format!(
                        "[L{}–L{end}]({}{path}#L{}-L{end})",
                        part.start, pkg.book.source, part.start
                    ));
                }
                observations.extend(unit.facts.into_iter().filter(|f| f.category != "inference"));
            }
            if let Some(goals) = goals {
                for g in goals {
                    writeln!(out, "## {} · {} · proposed\n", g.role, g.story)?;
                    for (line, c) in &g.cases {
                        writeln!(
                            out,
                            "- {} → {} [L{line}]({}{path}#L{line})",
                            c.when, c.expect, pkg.book.source
                        )?;
                    }
                    writeln!(out)?;
                }
            }
            if !spans.is_empty() {
                writeln!(out, "Cited ranges · {}\n", spans.join(" · "))?;
            }
            if !observations.is_empty() {
                if details || goals.is_none() {
                    writeln!(out, "## Source observations\n")?;
                    for f in observations {
                        writeln!(
                            out,
                            "- {} → {} [L{}]({}{path}#L{})",
                            f.condition, f.result, f.line, pkg.book.source, f.line
                        )?;
                    }
                    writeln!(out)?;
                } else {
                    writeln!(
                        out,
                        "Use `--details` to see {} additional source observations.\n",
                        observations.len()
                    )?;
                }
            }
        }
    }
    ensure!(matches > 0, "no cited operation matches this selection");
    Ok(())
}
