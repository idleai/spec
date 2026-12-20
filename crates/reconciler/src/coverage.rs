//! Count unique physical lines from the *emitted* package. Test links, other
//! revisions and unanchored file links cannot inflate implementation coverage.
use crate::source::Files;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use spec::Fields;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coverage {
    pub lines: BTreeMap<String, Vec<bool>>,
    pub count: usize,
}
impl Coverage {
    pub fn gain(&self, files: &Files, path: &str, lo: usize, hi: usize) -> usize {
        let bits = self.lines.get(path);
        let f = &files[path];
        (lo - 1..hi)
            .filter(|&i| f.eligible(i) && !bits.is_some_and(|b| b[i]))
            .count()
    }
    pub fn mark(&mut self, files: &Files, path: &str, lo: usize, hi: usize) -> Result<()> {
        let file = files.get(path).context("unknown source")?;
        let n = file.lines();
        ensure!(
            lo >= 1 && hi >= lo && hi <= n,
            "invalid range {path}:{lo}-{hi}"
        );
        let bits = self
            .lines
            .entry(path.to_owned())
            .or_insert_with(|| vec![false; n]);
        for (idx, hit) in bits[lo - 1..hi].iter_mut().enumerate() {
            if !*hit && file.eligible(lo - 1 + idx) {
                self.count += 1;
                *hit = true;
            }
        }
        Ok(())
    }
    /// Merge two line sets measured on the same checkout and revision.
    pub fn union(&mut self, other: &Self) {
        for (name, v) in &other.lines {
            let bits = self
                .lines
                .entry(name.clone())
                .or_insert_with(|| vec![false; v.len()]);
            for (a, b) in bits.iter_mut().zip(v) {
                if !*a && *b {
                    *a = true;
                    self.count += 1;
                }
            }
        }
    }
    pub fn in_file(&self, path: &str) -> usize {
        self.lines
            .get(path)
            .map_or(0, |v| v.iter().filter(|&&b| b).count())
    }
    // Inclusive, one-based ranges in the same notation as the original
    // coverage inventory. File rows include gaps that have no candidate yet.
    pub fn ranges(&self, path: &str, length: usize, linked: bool) -> String {
        let bits = self.lines.get(path);
        Self::runs(length, |i| bits.is_some_and(|v| v[i]) == linked)
    }
    pub fn runs(length: usize, selected: impl Fn(usize) -> bool) -> String {
        let mut ranges = vec![];
        let mut i = 0;
        while i < length {
            if !selected(i) {
                i += 1;
                continue;
            }
            let start = i + 1;
            while i < length && selected(i) {
                i += 1
            }
            ranges.push(if start == i {
                start.to_string()
            } else {
                format!("{start}-{i}")
            });
        }
        ranges.join(" ")
    }
    fn link(&mut self, files: &Files, base: &str, url: &str) -> Result<()> {
        let Some(address) = url.strip_prefix(base) else {
            return Ok(());
        };
        let Some((path, range)) = address.split_once("#L") else {
            return Ok(());
        };
        if !files.contains_key(path) {
            return Ok(());
        }
        let (a, b) = range.split_once("-L").unwrap_or((range, range));
        self.mark(files, path, a.parse()?, b.parse()?)
    }
    pub fn from_spec(files: &Files, base: &str, doc: &Value) -> Result<Self> {
        let mut c = Self::default();
        for s in doc["model"]["sources"].obj().values() {
            if s["kind"] != "test" {
                c.link(files, base, s["url"].text())?
            }
        }
        // Visit only the grammar's evidence-bearing nodes. Metrics, arbitrary
        // expected values, JSON schemas and notes may themselves contain "links".
        let mut visit = |x: &Value| -> Result<()> {
            for link in x["links"].items() {
                if let Some(url) = link["code"].as_str() {
                    c.link(files, base, url)?
                }
            }
            Ok(())
        };
        let product = &doc["product"];
        visit(product)?;
        for check in product["checks"].obj().values() {
            visit(check)?
        }
        let mut referenced = std::collections::HashSet::new();
        let mut selected = std::collections::HashSet::new();
        let mut pending = vec![];
        for feature in doc["features"].obj().values() {
            visit(feature)?;
            for check in feature["checks"].obj().values() {
                visit(check)?
            }
            for flow in feature["flows"].obj().values() {
                visit(flow)?;
                for check in flow["checks"].obj().values() {
                    visit(check)?
                }
                for step in flow["steps"].items() {
                    for body in step.obj().values() {
                        visit(body)?
                    }
                }
                for action in flow["actions"].obj().values() {
                    pending.extend(action.get("extends"));
                    pending.extend(action["with"].items());
                    selected.extend(action["checks"].items().iter().map(Fields::text));
                    visit(action)?;
                    for change in action["changes"].items() {
                        visit(change)?
                    }
                }
            }
        }
        // Only referenced templates earn coverage. Count a shared rule once,
        // including when a template reaches it through more than one parent.
        while let Some(id) = pending.pop() {
            if referenced.insert(id.text()) {
                let template = &doc["model"]["action_templates"][id.text()];
                pending.extend(template.get("extends"));
                pending.extend(template["with"].items());
            }
        }
        for (name, template) in doc["model"]["action_templates"].obj() {
            for (id, check) in template["checks"].obj() {
                if referenced.contains(name.as_str()) || selected.contains(id.as_str()) {
                    visit(check)?;
                }
            }
        }
        for part in doc["platforms"].obj().values() {
            let platform = &part["document"];
            visit(platform)?;
            for trace in platform["flows"].obj().values() {
                visit(trace)?
            }
            for screen in platform["screens"].obj().values() {
                visit(screen)?;
                for key in ["regions", "controls", "checks", "bindings"] {
                    for child in screen[key].items() {
                        visit(child)?
                    }
                }
            }
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::File;
    use serde_json::json;

    #[test]
    fn only_used_action_templates_contribute_links() {
        let files = Files::from([("a.c".to_owned(), File::new("a\nb\nc".into()))]);
        let base = "https://github.com/x/y/blob/abc/";
        let doc = json!({
            "model":{"action_templates":{
                "read":{"with":["guard"]},
                "guard":{"checks":{"allowed":{"links":[{"code":format!("{base}a.c#L2")}]}}},
                "unused":{"checks":{"orphan":{"links":[{"code":format!("{base}a.c#L1")}]},
                    "chosen":{"links":[{"code":format!("{base}a.c#L3")}]}}}
            }},
            "features":{"f":{"flows":{"a":{"actions":{"read":{"extends":"read","with":["guard"],"checks":["chosen"]}}}}}}
        });
        let c = Coverage::from_spec(&files, base, &doc).unwrap();
        assert_eq!(c.ranges("a.c", 3, true), "2-3");
    }

    #[test]
    fn union_is_pinned_bounded_and_limited_to_real_link_positions() {
        let files = Files::from([("a.c".to_owned(), File::new("a\nb\nc\nd\ne\nf".into()))]);
        let base = "https://github.com/x/y/blob/abc/";
        let url = |r: &str| format!("{base}a.c{r}");
        let doc = json!({
            "product":{"links":[{"code":url("#L2-L3")},{"test":url("#L1-L6")},{"code":url("")},
                url("#L1-L6"),{"url":url("#L1-L6"),"title":"Context"},
                {"code":"https://github.com/x/y/blob/other/a.c#L1-L6"}],
                "checks":{"cost":{"metric":{"links":[{"code":url("#L1-L6")}]}}}},
            "model":{"sources":{"s":{"url":url("#L3-L4")},"t":{"kind":"test","url":url("#L6")}}},
            "features":{"f":{"flows":{"run":{"steps":[{"a":{"links":[{"code":url("#L5")}],"expect":{"result":{"links":[{"code":url("#L1")}]}}}}]}}}}
        });
        let mut c = Coverage::from_spec(&files, base, &doc).unwrap();
        assert_eq!(c.count, 4);
        assert_eq!(c.ranges("a.c", 6, true), "2-5");
        assert_eq!(c.ranges("a.c", 6, false), "1 6");
        assert_eq!(c.ranges("unknown", 3, false), "1-3");
        assert_eq!(c.gain(&files, "a.c", 1, 6), 2);
        for bad in ["#L0", "#L6-L4", "#L2-L7", "#Lz"] {
            assert!(c.link(&files, base, &url(bad)).is_err());
        }
    }
}
