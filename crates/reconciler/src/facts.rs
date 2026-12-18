//! Conservative local rules for a program point. Do not lift a nested return
//! into a guarantee about the whole request, or infer purity from a name.
use crate::source::{File, Unit};
use tree_sitter::Node;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fact {
    pub line: usize,
    pub condition: String,
    pub result: String,
    pub category: &'static str,
}
fn text<'a>(n: Node<'_>, f: &'a File) -> &'a str {
    &f.text[n.byte_range()]
}
fn phrase(s: &str, max: usize) -> Option<String> {
    let s = s.trim().trim_end_matches(';').trim();
    if s.len() > max || s.is_empty() || s.contains("://") || s.contains('\0') || s.contains("\n\n")
    {
        return None;
    }
    Some(s.split_whitespace().collect::<Vec<_>>().join(" "))
}
fn part(n: Node<'_>, field: &str, f: &File) -> Option<String> {
    phrase(text(n.child_by_field_name(field)?, f), 140)
}
pub(crate) fn guard(n: Node<'_>, f: &File) -> Option<String> {
    let mut node = n;
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "if_statement" | "elif_clause" => {
                let cond = phrase(text(parent.child_by_field_name("condition")?, f), 360)?;
                let cond = cond
                    .strip_prefix('(')
                    .and_then(|c| c.strip_suffix(')'))
                    .unwrap_or(&cond);
                let branch = if parent.child_by_field_name("consequence") == Some(node) {
                    format!("the branch where {cond}")
                } else if parent.child_by_field_name("alternative") == Some(node) {
                    format!("the alternative to {cond}")
                } else {
                    return None;
                };
                let init = part(parent, "initializer", f).or_else(|| {
                    if !matches!(cond, "err != nil" | "err == nil" | "!ok" | "ok") {
                        return None;
                    }
                    let prev = parent.prev_named_sibling()?;
                    if !matches!(
                        prev.kind(),
                        "short_var_declaration" | "assignment_statement"
                    ) {
                        return None;
                    }
                    let left = part(prev, "left", f)?;
                    if left
                        .split(',')
                        .any(|v| v.trim() == if cond.contains("err") { "err" } else { "ok" })
                    {
                        part(prev, "right", f)
                    } else {
                        None
                    }
                });
                return Some(match init {
                    Some(i) => format!("After {i}, on {branch}"),
                    None => format!("On {branch}"),
                });
            }
            "expression_case" | "case_statement" => {
                return Some(format!("In the {} case", part(parent, "value", f)?));
            }
            "except_clause" => {
                return Some(format!("While handling {}", part(parent, "value", f)?));
            }
            "catch_clause" => {
                return Some(format!(
                    "While handling {}",
                    phrase(text(parent.named_child(0)?, f), 90)?
                ));
            }
            "function_literal"
            | "function_definition"
            | "func_literal"
            | "lambda_expression"
            | "method_declaration"
            | "function_declaration"
            | "property_declaration" => break,
            _ => {}
        }
        node = parent;
    }
    None
}

fn fact(n: Node<'_>, f: &File, symbol: &str) -> Option<Fact> {
    let line = n.start_position().row + 1;
    let statement = || phrase(text(n, f), 195);
    let mut condition = None;
    let (category, result) = match n.kind() {
        "assert_statement" => {
            let predicate = phrase(text(n.named_child(0)?, f), 145)?;
            ("assertion", format!("Assert that {predicate} holds"))
        }
        "return_statement" | "yield" | "yield_statement" | "throw_statement"
        | "raise_statement" => {
            let s = statement()?;
            let (op, rest) = s.split_once(' ')?;
            let op = match op {
                "return" => "Return",
                "raise" | "throw" => "Raise",
                "yield" => "Yield",
                _ => return None,
            };
            condition = guard(n, f);
            if condition.is_none()
                && matches!(
                    rest,
                    "null"
                        | "nil"
                        | "None"
                        | "0"
                        | "1"
                        | "true"
                        | "false"
                        | "True"
                        | "False"
                        | "err"
                        | "nil, err"
                        | "C_OK"
                        | "C_ERR"
                        | "result"
                        | "ret"
                )
            {
                return None;
            }
            if matches!(rest, "err" | "nil, err")
                && condition.as_deref() == Some("On the branch where err != nil")
            {
                return None;
            }
            let outcome = if rest == "err" {
                "Propagate the error to the caller".into()
            } else if rest == "nil, err" {
                "Return no value and propagate the error".into()
            } else if rest.starts_with("fmt.Errorf(") || rest.starts_with("errors.New(") {
                format!(
                    "Return an error using {}",
                    rest.split_once('(')?.1.strip_suffix(')')?
                )
            } else {
                format!("{op} {rest}")
            };
            ("exit", outcome)
        }
        "field_declaration" | "property_declaration" => {
            let name = part(n, "name", f)?;
            let ty = part(n, "type", f)?;
            let tag = part(n, "tag", f).unwrap_or_default();
            if let Some(t) = tag
                .split("json=\"")
                .nth(1)
                .or_else(|| tag.split("json:\"").nth(1))
            {
                let mut options = t.split('"').next()?.split(',');
                let key = options.next()?;
                if key.is_empty() {
                    return None;
                }
                condition = Some(format!("When encoding {symbol}.{name}"));
                if key == "-" {
                    ("field", "Omit this field from JSON".to_string())
                } else {
                    let omit = if options.any(|v| v == "omitempty") {
                        ". Omit the field when empty"
                    } else {
                        ""
                    };
                    (
                        "field",
                        format!("Map the {ty} field to the JSON key {key}{omit}"),
                    )
                }
            } else {
                if n.kind() != "property_declaration" || !text(n, f).contains("public ") {
                    return None;
                }
                condition = Some(format!("When reading the {name} property"));
                ("field", format!("Expose a value of type {ty}"))
            }
        }
        "const_spec" | "enum_member_declaration" | "enumerator" => {
            let name = part(n, "name", f)?;
            let value = part(n, "value", f)?;
            if value.contains("iota") {
                return None;
            }
            condition = Some(format!("When resolving {name}"));
            ("constant", format!("Use the declared value {value}"))
        }
        "update_expression" | "inc_statement" | "dec_statement" => {
            let s = statement()?;
            let (expr, op) = if let Some(t) = s.strip_suffix("++") {
                (t, "Increment")
            } else {
                (s.strip_suffix("--")?, "Decrement")
            };
            if !expr.contains('.') && !expr.contains("->") && !expr.contains('[') {
                return None;
            }
            ("write", format!("{op} {expr} by one"))
        }
        "assignment_statement" | "assignment_expression" | "assignment" => {
            let lhs = part(n, "left", f)?;
            if !(lhs.contains('.') || lhs.contains("->") || lhs.contains('[')) || lhs.contains(',')
            {
                return None;
            }
            let op = part(n, "operator", f).unwrap_or_else(|| "=".to_owned());
            let rhs = part(n, "right", f)?;
            let update = match op.as_str() {
                "=" => format!("Set {lhs} to {rhs}"),
                "+=" => format!("Add {rhs} to {lhs}"),
                "-=" => format!("Subtract {rhs} from {lhs}"),
                "|=" => format!("Set bits {rhs} on {lhs}"),
                _ => return None,
            };
            ("write", update)
        }
        "call_expression" | "invocation_expression" | "call" => {
            let name = part(n, "function", f)?;
            let method = name.rsplit(['.', '>']).next()?;
            if matches!(method, "serverAssert" | "assert" | "redisAssert") {
                let args = part(n, "arguments", f)?;
                let predicate = args.strip_prefix('(')?.strip_suffix(')')?;
                if predicate.is_empty() || predicate == "0" {
                    return None;
                }
                return Some(Fact {
                    line,
                    condition: guard(n, f)
                        .unwrap_or_else(|| format!("At the assertion in {symbol}")),
                    result: format!("Assert that {predicate} holds"),
                    category: "assertion",
                });
            }
            let reply = method.starts_with("addReply");
            let effect = [
                "Delete",
                "Remove",
                "Publish",
                "Emit",
                "Enqueue",
                "Append",
                "Write",
                "Update",
                "Insert",
                "Create",
                "Send",
                "Flush",
                "Set",
                "Store",
                "Add",
                "Save",
                "Register",
                "Release",
                "Mark",
                "serverPanic",
                "keyModified",
                "dictAdd",
                "dictDelete",
                "listAddNodeTail",
                "listDelNode",
                "raxRemove",
                "rdbReportCorruptRDB",
                "validate",
                "check",
                "setattr",
                "notifyKeyspaceEvent",
                "propagate",
                "signalModifiedKey",
                "delete",
                "panic",
                "raise",
                "warn",
            ];
            if !reply
                && !effect.iter().any(|token| {
                    method.strip_prefix(token).is_some_and(|tail| {
                        tail.is_empty() || tail.starts_with(|c: char| c.is_uppercase() || c == '_')
                    })
                })
            {
                return None;
            }
            let args = part(n, "arguments", f)?;
            if reply {
                if args == "(c)" && method == "addReplyNull" {
                    return Some(Fact {
                        line,
                        condition: guard(n, f)
                            .unwrap_or_else(|| format!("On the null reply path in {symbol}")),
                        result: "Send a null response to the client".into(),
                        category: "reply",
                    });
                }
                let payload = args
                    .strip_prefix('(')?
                    .strip_suffix(')')?
                    .split_once(',')?
                    .1
                    .trim();
                if payload.is_empty() {
                    return None;
                }
                let ty = method.strip_prefix("addReply").unwrap_or_default();
                let what = if ty.starts_with("Error") {
                    "an error reply".to_owned()
                } else if ty.is_empty() {
                    "a reply".to_owned()
                } else {
                    format!("a {ty} reply")
                };
                ("reply", format!("Send {what} with {payload}"))
            } else {
                if args == "()" && name.len() < 8 {
                    return None;
                }
                ("call", format!("Invoke {name}{args}"))
            }
        }
        _ => return None,
    };
    let condition = condition
        .or_else(|| guard(n, f))
        .unwrap_or_else(|| default_guard(category, symbol));
    if condition.trim().is_empty() || result.trim().is_empty() {
        return None;
    }
    Some(Fact {
        line,
        condition,
        result,
        category,
    })
}

pub fn default_guard(category: &str, symbol: &str) -> String {
    match category {
        "exit" => format!("On this exit path through {symbol}"),
        "write" => format!("On the update path in {symbol}"),
        "reply" => format!("When {symbol} sends this response"),
        _ => format!("On this path through {symbol}"),
    }
}

fn walk(n: Node<'_>, file: &File, symbol: &str, facts: &mut Vec<Fact>) {
    if let Some(item) = fact(n, file, symbol) {
        facts.push(item)
    }
    let mut cursor = n.walk();
    for child in n.named_children(&mut cursor) {
        if !matches!(
            child.kind(),
            "string"
                | "string_literal"
                | "comment"
                | "function_definition"
                | "method_declaration"
                | "function_declaration"
        ) {
            walk(child, file, symbol, facts)
        }
    }
}

fn python_contract(n: Node<'_>, f: &File, facts: &mut Vec<Fact>) -> Option<()> {
    if n.kind() != "function_definition" {
        return None;
    }
    let first = n
        .child_by_field_name("body")?
        .named_child(0)?
        .named_child(0)?;
    if first.kind() != "string" {
        return None;
    }
    let lines = text(first, f).lines().collect::<Vec<_>>();
    let mut section = "";
    for (i, raw) in lines.iter().enumerate() {
        let l = raw.trim();
        if lines
            .get(i + 1)
            .is_some_and(|x| x.trim().starts_with("---"))
        {
            section = l;
            continue;
        }
        if l.is_empty() || l.starts_with("---") {
            continue;
        }
        let line = first.start_position().row + 1 + i;
        let next = lines.get(i + 1).map(|s| s.trim()).unwrap_or("");
        // Keep the entire expected output of a short doctest, including
        // row order and column labels. A truncated table is a different claim.
        if let Some(expr) = l.strip_prefix(">>> ") {
            if expr.len() > 130
                || expr.contains(" = ")
                || expr.starts_with(['#', '%'])
                || expr.starts_with("import ")
                || expr.starts_with("from ")
                || ["...", "Traceback", "<", "#"]
                    .iter()
                    .any(|s| next.starts_with(s))
            {
                continue;
            }
            let rows: Vec<_> = lines[i + 1..]
                .iter()
                .map(|r| r.trim())
                .take_while(|r| {
                    !r.is_empty()
                        && !r.starts_with(">>>")
                        && !r.starts_with("\"\"\"")
                        && !r.starts_with("'''")
                })
                .collect();
            if rows.is_empty()
                || rows.len() > 12
                || rows.iter().any(|s| s.contains("...") || s.contains("://"))
            {
                continue;
            }
            let output = rows.join(" / ");
            if output.len() > 360 {
                continue;
            }
            let verb = if rows.len() == 1 {
                "Display"
            } else {
                "Display these lines in order (separated here by /)"
            };
            facts.push(Fact {
                line,
                condition: format!("In the documented example, evaluate {expr}"),
                result: format!("{verb} {output}"),
                category: "example",
            });
        } else if matches!(
            section,
            "Parameters" | "Other Parameters" | "Returns" | "Raises" | "Yields"
        ) && !next.is_empty()
        {
            let indent = raw.len() - raw.trim_start().len();
            if lines[i + 1].len() - lines[i + 1].trim_start().len() <= indent {
                continue;
            }
            let Some(label) = phrase(l, 110) else {
                continue;
            };
            let desc = lines[i + 1..]
                .iter()
                .take_while(|x| !x.trim().is_empty() && x.len() - x.trim_start().len() > indent)
                .map(|s| s.trim())
                .collect::<Vec<_>>()
                .join(" ");
            let Some(desc) = phrase(desc.split(". ").next().unwrap().trim_end_matches('.'), 210)
            else {
                continue;
            };
            if desc.len() < 8 || desc.starts_with(['*', '-']) || desc.contains("://") {
                continue;
            }
            let (condition, result) = match section {
                "Raises" => (desc, format!("Raise {label}")),
                "Returns" | "Yields" => (format!("For the declared {label} output"), desc),
                _ if label.contains(" : ") => (format!("When supplying {label}"), desc),
                _ => continue,
            };
            facts.push(Fact {
                line,
                condition,
                result,
                category: "contract",
            });
        }
    }
    Some(())
}
pub fn collect(node: Node<'_>, file: &File, parts: &mut [Unit]) {
    if parts.is_empty() {
        return;
    }
    let mut facts = Vec::new();
    walk(node, file, &parts[0].name, &mut facts);
    python_contract(node, file, &mut facts);
    for fact in facts {
        if let Some(unit) = parts
            .iter_mut()
            .find(|u| u.first <= fact.line && fact.line <= u.last)
        {
            unit.facts.push(fact)
        }
    }
}
