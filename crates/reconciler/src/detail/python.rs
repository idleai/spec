//! Python interface documentation and the Cython constructs that are outside
//! the Python grammar. Every recovered point has a checked physical address.
use super::{Fact, File, Node, Region, Scan, extent, short};
use regex::Regex;
use std::sync::LazyLock;

impl Scan {
    // Python docstrings are string literals. They remain in the denominator.
    // Record whole short paragraphs with their section or example context.
    pub(super) fn documentation(&mut self, node: Node<'_>, file: &File, within: bool) {
        let raw = &file.text[node.byte_range()];
        if !(raw.starts_with("\"\"\"") || raw.starts_with("\'\'\'"))
            || !node.parent().is_some_and(|p| {
                matches!(
                    p.kind(),
                    "expression_statement"
                        | "assignment"
                        | "argument_list"
                        | "keyword_argument"
                        | "parenthesized_expression"
                        | "concatenated_string"
                )
            })
        {
            return;
        }
        let (first, last) = extent(node);
        if last == first {
            return;
        }
        let mut title = "description".to_owned();
        let lines = raw
            .lines()
            .map(|s| s.trim().trim_matches(['\'', '"']).trim())
            .collect::<Vec<_>>();
        let mut i = 0;
        while i < lines.len() {
            let start = i;
            let line = lines[i];
            i += 1;
            if line.is_empty() || line.starts_with("---") || line.starts_with(".. ") {
                continue;
            }
            if lines.get(i).is_some_and(|s| s.starts_with("---")) {
                title = line.chars().take(65).collect();
                i += 1;
                continue;
            }
            let doctest = line.starts_with(">>> ");
            while i < lines.len()
                && !lines[i].is_empty()
                && !lines[i].starts_with(">>> ")
                && !lines[i].starts_with("---")
                && !lines[i].contains(" : ")
            {
                i += 1;
            }
            let (category, condition, result) = if doctest {
                if i == start + 1
                    || lines[start + 1..i].iter().any(|s| {
                        s.starts_with("...") || s.contains("Traceback") || s.contains("...")
                    })
                {
                    continue;
                }
                let Some(example) = short(&line[4..]) else {
                    continue;
                };
                let Some(output) = short(&lines[start + 1..i].join(" / ")) else {
                    continue;
                };
                (
                    "example",
                    format!("In the documented example, evaluate {example}"),
                    format!("Display {output}"),
                )
            } else {
                let paragraph = lines[start..i].join(" ");
                let sentence = paragraph.split(". ").next().unwrap_or_default();
                let Some(s) = short(sentence) else { continue };
                if s.len() < 15
                    || !s.chars().any(char::is_alphabetic)
                    || s.starts_with("...")
                    || s.starts_with("..")
                    || s.contains("{{")
                    || s.contains("%(")
                    || s.contains(">>>")
                    || !sentence.ends_with(['.', '!', '?'])
                        && !paragraph.contains(". ")
                        && !s.contains(" : ")
                {
                    continue;
                }
                ("contract", format!("Under the documented {title}"), s)
            };
            let line = first + start;
            self.points.entry(line).or_insert(Fact {
                category,
                condition,
                result,
                line,
            });
        }
        if !within {
            self.regions.push(Region {
                first,
                last,
                name: "Documented contract".into(),
                group: "documentation",
            });
        }
    }

    pub(super) fn cython(&mut self, file: &File) {
        static DECL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(?:cdef|cpdef|def|ctypedef)\s+(?:[\w *\[\].,:]+\s+)?([*\w{}]+)\s*\(")
                .unwrap()
        });
        let raw = file.text.split_terminator('\n').collect::<Vec<_>>();
        let indent = |s: &str| s.len() - s.trim_start().len();
        let mut i = 0;
        while i < raw.len() {
            let first = i + 1;
            let row = raw[i];
            let header = row.trim();
            i += 1;
            if !file.eligible(first - 1) || header.is_empty() || header.starts_with('#') {
                continue;
            }
            let func = DECL.captures(header);
            let cimport = header.starts_with("cimport ") || header.contains(" cimport ");
            let cblock = header == "cdef:"
                || header.starts_with("cdef extern ")
                || header.starts_with("ctypedef ") && header.ends_with(':')
                || header.starts_with("cdef struct ")
                || header.starts_with("cdef enum");
            if func.is_none()
                && !cimport
                && !cblock
                && !header.starts_with("cdef ")
                && !header.starts_with("cpdef ")
            {
                continue;
            }
            let mut end = first;
            if header.contains('(') && !header.contains(')') {
                while end < raw.len() && end < first + 64 {
                    end += 1;
                    if raw[end - 1].contains(')') {
                        break;
                    }
                }
            }
            let signature_end = end;
            if cblock || func.is_some() && raw[end - 1].trim().ends_with(':') {
                for (j, s) in raw.iter().enumerate().skip(end) {
                    if s.trim().is_empty() || s.trim_start().starts_with('#') {
                        continue;
                    }
                    if indent(s) <= indent(row) {
                        break;
                    }
                    end = j + 1;
                }
            }
            let group = if cimport {
                "dependencies"
            } else if func.is_some() {
                "declarations"
            } else {
                "members"
            };
            let name = func
                .as_ref()
                .map_or_else(|| group.to_owned(), |cap| cap[1].to_string());
            self.regions.push(Region {
                first,
                last: end,
                name: name.clone(),
                group,
            });
            for line in first..=end {
                if !file.eligible(line - 1) {
                    continue;
                }
                let raw_line = raw[line - 1].trim();
                let Some(item) = short(raw_line.trim_end_matches([',', ':'])) else {
                    continue;
                };
                if item.starts_with('#')
                    || item.starts_with("...")
                    || item.starts_with("{{")
                    || item.starts_with(">>>")
                    || item.len() < 3
                {
                    continue;
                }
                let (category, condition, result) = if cimport {
                    (
                        "dependency",
                        "When importing Cython dependencies",
                        format!("Use the binding {item}"),
                    )
                } else if line == first && func.is_some() {
                    let Some(sig) = short(&raw[first - 1..signature_end].join(" ")) else {
                        continue;
                    };
                    (
                        "signature",
                        "At the Cython call boundary",
                        format!("Use the signature {sig}"),
                    )
                } else if cblock || item.starts_with("cdef ") && !item.starts_with("cdef class ") {
                    (
                        "contract",
                        "When defining the Cython interface",
                        format!("Declare {item}"),
                    )
                } else if let Some(value) = item.strip_prefix("return ") {
                    (
                        "exit",
                        "On this Cython return path",
                        format!("Return {value}"),
                    )
                } else if let Some(value) = item.strip_prefix("raise ") {
                    (
                        "exit",
                        "On this Cython error path",
                        format!("Raise {value}"),
                    )
                } else {
                    continue;
                };
                self.points.entry(line).or_insert(Fact {
                    category,
                    condition: condition.to_owned(),
                    result,
                    line,
                });
            }
            i = end;
        }
    }
}
