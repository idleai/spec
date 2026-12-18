//! Optional implementation detail pass shared by both representations.
//! Keep existing declarations and grounded observations. Add declarations the
//! product extractor skips, and recover concrete contract or dataflow facts
//! where the existing observations cannot support a range.
mod python;
use crate::{
    facts::Fact,
    search,
    source::{self, File, Files, Inventory, Unit},
};
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::collections::BTreeMap;
use tree_sitter::Node;

pub fn inventory(files: &Files, detailed: bool) -> Result<Inventory> {
    if !detailed {
        return source::inventory(files);
    }
    files
        .par_iter()
        .map(|(path, f)| Ok((path.clone(), units(path, f)?)))
        .collect()
}

#[derive(Debug)]
struct Region {
    first: usize,
    last: usize,
    name: String,
    group: &'static str,
}
fn extent(n: Node<'_>) -> (usize, usize) {
    let end = n.end_position();
    (
        n.start_position().row + 1,
        end.row + usize::from(end.column > 0),
    )
}
fn short(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches(';');
    if s.is_empty()
        || s.len() > 240
        || s.contains("://")
        || s.contains('\0')
        || s.contains("/*")
        || s.contains("///")
    {
        return None;
    }
    Some(s.split_whitespace().collect::<Vec<_>>().join(" "))
}
fn snippet(n: Node<'_>, f: &File) -> Option<String> {
    short(&f.text[n.byte_range()])
}
fn field(n: Node<'_>, f: &File, key: &str) -> Option<String> {
    snippet(n.child_by_field_name(key)?, f)
}
fn point(node: Node<'_>, file: &File) -> Option<Fact> {
    if node.has_error() {
        return None;
    }
    let line = node.start_position().row + 1;
    let txt = || snippet(node, file);
    let val = |k| field(node, file, k);
    let (category, condition, result) = match node.kind() {
        "variable_assignment" => (
            "write",
            "On this shell assignment path",
            format!("Set {} to {}", val("name")?, val("value")?),
        ),
        "command" => {
            let cmd = txt()?;
            if cmd.starts_with("echo ") || cmd.starts_with("printf ") {
                (
                    "reply",
                    "On this logging path",
                    format!("Print {}", cmd.split_once(' ')?.1),
                )
            } else if let Some(status) = cmd.strip_prefix("exit ") {
                (
                    "exit",
                    "On this shell exit path",
                    format!("Exit with status {status}"),
                )
            } else {
                (
                    "call",
                    "On this shell invocation path",
                    format!("Run {cmd}"),
                )
            }
        }
        "test_command" => (
            "guard",
            "When testing this shell condition",
            format!("Evaluate {}", txt()?),
        ),
        "constructor_initializer" => {
            let base = txt()?;
            (
                "call",
                "When constructing the instance",
                format!(
                    "Delegate initialization to {}",
                    base.trim_start_matches([':', ' '])
                ),
            )
        }
        "dotted_name"
            if node.parent().is_some_and(|n| {
                matches!(n.kind(), "import_from_statement" | "import_statement")
            }) =>
        {
            (
                "dependency",
                "When resolving imports",
                format!("Use the imported name {}", txt()?),
            )
        }
        "using_directive"
        | "import_spec"
        | "import_statement"
        | "import_from_statement"
        | "preproc_include"
        | "import_alias" => {
            let dep = val("path").or_else(txt)?;
            (
                "dependency",
                "When resolving dependencies",
                format!("Include {dep}"),
            )
        }
        "package_clause" => (
            "contract",
            "When identifying the package",
            format!("Declare {}", txt()?),
        ),
        "namespace_declaration" | "file_scoped_namespace_declaration" => (
            "contract",
            "When resolving member names",
            format!("Use the {} namespace", val("name")?),
        ),
        "class_declaration"
        | "struct_declaration"
        | "record_declaration"
        | "interface_declaration"
        | "class_definition" => {
            let name = val("name")?;
            let mut cur = node.walk();
            let base = node
                .named_children(&mut cur)
                .find(|v| matches!(v.kind(), "base_list" | "argument_list"))
                .and_then(|v| snippet(v, file));
            (
                "contract",
                "When resolving the type",
                match base {
                    Some(s) => format!(
                        "Declare {name} with bases {}",
                        s.trim_matches(['(', ')', ' ', ':'])
                    ),
                    None => format!("Declare the type {name}"),
                },
            )
        }
        "parameter"
        | "parameter_declaration"
        | "optional_parameter_declaration"
        | "typed_parameter"
        | "typed_default_parameter"
        | "default_parameter"
        | "method_elem"
        | "method_spec" => (
            "contract",
            "When calling this interface",
            format!("Accept the declared parameter or method {}", txt()?),
        ),
        "field_declaration" | "property_declaration" | "event_field_declaration" => {
            let value = match (val("name"), val("type")) {
                (Some(name), Some(ty)) => format!("Declare {name} as {ty}"),
                _ => format!("Declare the member {}", txt()?),
            };
            ("field", "When constructing this type", value)
        }
        "preproc_def" | "preproc_function_def" => {
            let name = val("name")?;
            let value = val("value")?;
            (
                "constant",
                "When preprocessing this definition",
                format!("Expand {name} to {value}"),
            )
        }
        "type_spec" | "type_alias" | "type_definition" | "delegate_declaration" => (
            "contract",
            "When resolving this type",
            format!("Use the definition {}", txt()?),
        ),
        "enum_member_declaration" | "enumerator" | "const_spec" | "var_spec" => (
            "constant",
            "When resolving this declaration",
            format!("Make {} available", txt()?),
        ),
        "declaration"
            if node
                .parent()
                .is_some_and(|n| n.kind() == "translation_unit") =>
        {
            (
                "contract",
                "When consuming the compiled interface",
                format!("Declare {}", txt()?),
            )
        }
        "function_declaration"
        | "function_definition"
        | "method_declaration"
        | "constructor_declaration" => {
            let first = node.start_byte();
            let end = node
                .child_by_field_name("body")
                .map_or(node.end_byte(), |b| b.start_byte());
            let sig = short(&file.text[first..end])?;
            (
                "signature",
                "When calling this declaration",
                format!("Use the signature {sig}"),
            )
        }
        "attribute" | "decorator" => (
            "contract",
            "When applying the declaration metadata",
            format!("Apply {}", txt()?),
        ),
        "assignment"
        | "short_var_declaration"
        | "assignment_statement"
        | "assignment_expression"
        | "augmented_assignment" => {
            let (left, right) = (val("left")?, val("right")?);
            if left == "_" || left.len() + right.len() > 200 {
                return None;
            }
            let op = val("operator").unwrap_or_else(|| "=".into());
            let result = if op == "=" || op == ":=" {
                format!("Bind {left} to {right}")
            } else {
                format!("Update {left} with {op} {right}")
            };
            ("write", "On this assignment path", result)
        }
        "init_declarator" | "variable_declarator" => {
            let name = val("declarator").or_else(|| val("name"))?;
            let value = val("value").or_else(|| snippet(node.named_child(1)?, file))?;
            (
                "write",
                "On initialization",
                format!("Initialize {name} with {value}"),
            )
        }
        "call" | "call_expression" | "invocation_expression" => {
            let name = val("function")?;
            let args = val("arguments")?;
            if name.len() < 3
                || name.len() + args.len() > 180
                || matches!(
                    name.as_str(),
                    "len"
                        | "cap"
                        | "make"
                        | "new"
                        | "sizeof"
                        | "int"
                        | "str"
                        | "range"
                        | "bool"
                        | "string"
                )
            {
                return None;
            }
            (
                "call",
                "On the path reaching this call",
                format!("Invoke {name}{args}"),
            )
        }
        "keyed_element" | "pair" | "initializer_pair" => {
            let k = val("key").or_else(|| val("designator"))?;
            let v = val("value")?;
            (
                "field",
                "When constructing the value",
                format!("Set {k} to {v}"),
            )
        }
        "return_statement" | "yield_statement" | "raise_statement" | "throw_statement" => {
            let expr = txt()?;
            let (op, value) = expr.split_once(' ')?;
            let op = match op {
                "return" => "Return",
                "yield" => "Yield",
                "raise" | "throw" => "Raise",
                _ => return None,
            };
            ("exit", "On this exit path", format!("{op} {value}"))
        }
        "if_statement" | "elif_clause" | "while_statement" | "for_statement" => {
            let condition = val("condition")?;
            (
                "guard",
                "When deciding whether to enter this branch or loop",
                format!("Evaluate {condition}"),
            )
        }
        _ => return None,
    };
    let condition = if matches!(category, "exit" | "call" | "write") {
        crate::facts::guard(node, file).unwrap_or_else(|| condition.into())
    } else {
        condition.into()
    };
    Some(Fact {
        line,
        condition,
        result,
        category,
    })
}

#[derive(Default)]
struct Scan {
    regions: Vec<Region>,
    points: BTreeMap<usize, Fact>,
}
impl Scan {
    fn walk(&mut self, node: Node<'_>, file: &File, within: bool) {
        let (first, last) = extent(node);
        if last < first
            || matches!(
                node.kind(),
                "comment"
                    | "string_literal"
                    | "raw_string_literal"
                    | "interpreted_string_literal"
                    | "character_literal"
            )
        {
            return;
        }
        let kind = node.kind();
        if kind == "string" {
            self.documentation(node, file, within);
            return;
        }
        if matches!(
            kind,
            "initializer_list" | "initializer_expression" | "array"
        ) {
            let mut cursor = node.walk();
            let mut index = 0usize;
            for entry in node.named_children(&mut cursor) {
                if entry.kind() == "comment" {
                    continue;
                }
                if entry.kind() == "initializer_pair" {
                    break;
                }
                let line = entry.start_position().row + 1;
                if let Some(value) = snippet(entry, file)
                    && matches!(
                        entry.kind(),
                        "number_literal" | "char_literal" | "string_literal" | "identifier"
                    )
                {
                    self.points.entry(line).or_insert_with(|| Fact {
                        line,
                        category: "constant",
                        condition: format!("At offset {index} in the initializer"),
                        result: format!("Use {value}"),
                    });
                }
                index += 1;
            }
        }
        if let Some(fact) = point(node, file) {
            self.points.entry(first).or_insert(fact);
        }
        let mut container = within;
        if !within {
            let group = match kind {
                "command"
                | "variable_assignment"
                | "if_statement"
                | "case_statement"
                | "for_statement"
                | "while_statement"
                | "pipeline" => "statements",
                "lexical_declaration" | "variable_declaration" | "expression_statement"
                    if node.parent().is_some_and(|p| p.kind() == "program") =>
                {
                    "statements"
                }
                "function_declaration"
                | "function_definition"
                | "method_declaration"
                | "constructor_declaration"
                | "property_declaration"
                | "indexer_declaration"
                | "type_declaration"
                | "enum_declaration"
                | "enum_specifier"
                | "struct_specifier"
                | "type_definition" => "declarations",
                "import_declaration"
                | "import_statement"
                | "import_from_statement"
                | "using_directive"
                | "preproc_include"
                | "package_clause" => "dependencies",
                "preproc_def" | "preproc_function_def" => "macros",
                "field_declaration"
                | "event_field_declaration"
                | "const_declaration"
                | "delegate_declaration"
                | "var_declaration"
                | "declaration"
                | "assignment" => "members",
                "decorator" | "attribute_list" => "annotations",
                _ => "",
            };
            if !group.is_empty() {
                let name = field(node, file, "name").unwrap_or_else(|| group.into());
                self.regions.push(Region {
                    first,
                    last,
                    name,
                    group,
                });
                container = true;
            } else if matches!(
                kind,
                "class_declaration"
                    | "class_definition"
                    | "namespace_declaration"
                    | "file_scoped_namespace_declaration"
                    | "struct_declaration"
                    | "interface_declaration"
                    | "record_declaration"
            ) {
                let through = node.child_by_field_name("body").map_or(first, |body| {
                    let line = body.start_position().row + 1;
                    if file.extract(line, line).trim() == "{" {
                        line
                    } else {
                        line.saturating_sub(1).max(first)
                    }
                });
                self.regions.push(Region {
                    first,
                    last: through,
                    name: field(node, file, "name").unwrap_or_else(|| "members".into()),
                    group: "type",
                });
            }
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.walk(child, file, container)
        }
    }
}

pub fn language(path: &str) -> Option<tree_sitter::Language> {
    source::language(path).or_else(|| match path.rsplit('.').next()? {
        "pyi" | "pyx" | "pxd" | "in" => Some(tree_sitter_python::LANGUAGE.into()),
        "cpp" | "hpp" => Some(tree_sitter_c::LANGUAGE.into()),
        "js" | "ts" => Some(tree_sitter_javascript::LANGUAGE.into()),
        "sh" => Some(tree_sitter_bash::LANGUAGE.into()),
        _ if path.ends_with(".sh.template") => Some(tree_sitter_bash::LANGUAGE.into()),
        _ => None,
    })
}
fn units(path: &str, file: &File) -> Result<Vec<Unit>> {
    let mut parts = source::units(path, file)?;
    let ext = path.rsplit('.').next().unwrap_or("");
    let lang = language(path);
    let Some(lang) = lang else { return Ok(parts) };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang)?;
    let tree = parser.parse(&file.text, None).context("empty tree")?;
    let mut scan = Scan::default();
    scan.walk(tree.root_node(), file, false);
    if matches!(ext, "pyx" | "pxd" | "in") {
        scan.cython(file)
    }
    scan.regions
        .sort_by_key(|r| (r.first, std::cmp::Reverse(r.last)));
    let mut groups: Vec<Region> = vec![];
    for r in scan.regions {
        if let Some(g) = groups.last_mut()
            && g.group == r.group
            && g.last + 1 >= r.first
            && r.last < g.first + 20
            && (g.group != "declarations" || r.first == r.last && g.first == g.last)
        {
            g.last = g.last.max(r.last);
            g.name = g.group.into();
        } else {
            groups.push(r)
        }
    }
    // Add only complete, independently identified syntax regions. Do not join
    // gaps across unrelated declarations or through leading license headers.
    let mut added = vec![];
    let mut last = 0;
    for r in groups {
        if r.first <= last || r.last > file.lines() {
            continue;
        }
        let pos = parts.partition_point(|u| u.last < r.first);
        if parts.get(pos).is_some_and(|u| u.first <= r.last) {
            continue;
        }
        last = r.last;
        let mut first = r.first;
        while first <= r.last {
            let hi = r.last.min(first + 89);
            let name = if r.name.is_empty() || r.name.contains('\n') {
                r.group.to_owned()
            } else {
                r.name.clone()
            };
            added.push(Unit {
                declaration: r.first,
                first,
                last: hi,
                symbol: name.clone(),
                facts: vec![],
                name,
                summary: None,
                signature: Default::default(),
            });
            first = hi + 1;
        }
    }
    parts.extend(added);
    parts.sort_by_key(|u| u.first);
    for u in &mut parts {
        let mut seen: std::collections::BTreeSet<_> = u.facts.iter().map(|f| f.line).collect();
        if search::supported(u.first, u.last, seen.iter().copied()) {
            continue;
        }
        let mut extra = vec![];
        for (&line, f) in scan.points.range(u.first..=u.last) {
            if !file.eligible(line - 1) || seen.contains(&line) {
                continue;
            }
            if f.category == "signature"
                && u.last > u.first + 1
                && u.facts.is_empty()
                && (line == u.last || scan.points.range(line + 1..=u.last).next().is_none())
            {
                continue;
            }
            extra.push(f);
        }
        // Add observations with actual values and outputs first. New evidence
        // must still pass the normal location and density tests.
        for _ in 0..7 {
            if extra.is_empty() {
                break;
            }
            let (i, _) = extra
                .iter()
                .enumerate()
                .max_by_key(|(_, f)| {
                    let gap = seen.iter().map(|x| x.abs_diff(f.line)).min().unwrap_or(0);
                    let priority = match f.category {
                        "exit" | "field" | "dependency" | "constant" => 3,
                        "call" | "write" | "contract" => 2,
                        "guard" => 1,
                        _ => 0,
                    };
                    (gap, priority, std::cmp::Reverse(f.line))
                })
                .unwrap();
            let f = extra.remove(i);
            u.facts.push(f.clone());
            seen.insert(f.line);
            if search::supported(u.first, u.last, seen.iter().copied())
                && (seen.len() >= 2 || u.last - u.first < 6)
            {
                break;
            }
        }
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn details_do_not_turn_comments_into_code_or_join_unrelated_functions() -> Result<()> {
        let path = "pkg/handlers.go";
        let mut files=Files::from([(path.into(),File::new(
            "// license\npackage handlers\n\nimport \"io\"\n\n// description\nfunc Read(r io.ReadCloser) error {\n return r.Close()\n}\n\nfunc Count() int { return 1 }\n".into()))]);
        crate::lines::restrict(&mut files)?;
        let entries = units(path, &files[path])?;
        assert!(entries.iter().all(|u| u.first > 1 && u.last <= 11));
        assert!(entries.windows(2).all(|w| w[0].last < w[1].first));
        assert!(
            entries
                .iter()
                .any(|u| u.facts.iter().any(|f| f.category == "dependency"))
        );
        assert!(!entries.iter().any(|u| u.first <= 9 && u.last >= 11));
        Ok(())
    }
    #[test]
    fn extra_languages_have_specific_sites() -> Result<()> {
        for (path, code, expected) in [
            (
                "test.pyx",
                "cdef int upper(int v):\n    return v + 1\n",
                "v + 1",
            ),
            (
                "test.cs",
                "class E: Exception {\n public E(string msg)\n : base(msg)\n { }\n}\n",
                "base(msg)",
            ),
            (
                "run.sh",
                "if [ -z \"$runner\" ]; then\n  exit 2\nfi\n",
                "status 2",
            ),
        ] {
            let parts = units(path, &File::new(code.into()))?;
            assert!(
                parts
                    .iter()
                    .flat_map(|u| &u.facts)
                    .any(|f| f.result.contains(expected)),
                "{path} {parts:?}"
            );
        }
        Ok(())
    }
}
