//! All line numbers refer to the pinned Git blobs, independent of local edits.
use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use regex::bytes::Regex;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::LazyLock,
};

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub slug: &'static str,
    pub repo: &'static str,
}

pub const PROJECTS: [Profile; 5] = [
    Profile {
        slug: "docker-compose",
        repo: "docker/compose",
    },
    Profile {
        slug: "redis",
        repo: "redis/redis",
    },
    Profile {
        slug: "pandas",
        repo: "pandas-dev/pandas",
    },
    Profile {
        slug: "kubernetes",
        repo: "kubernetes/kubernetes",
    },
    Profile {
        slug: "github-actions-runner",
        repo: "actions/runner",
    },
];

// Same implementation scope as the original physical line measurement. Keep
// unsupported languages in the denominator, regardless of the parser in use.
fn eligible(slug: &str, path: &str, filters: Option<&(regex::Regex, regex::Regex)>) -> bool {
    let lower = path.to_ascii_lowercase();
    let mut components = lower.rsplit('/');
    let name = components.next().unwrap();
    if components.any(|d| {
        matches!(
            d,
            "vendor"
                | "vendored"
                | "third_party"
                | "node_modules"
                | "deps"
                | "example"
                | "examples"
                | "sample"
                | "samples"
                | "sample-apiserver"
                | "sample-cli-plugin"
                | "sample-controller"
                | "test"
                | "tests"
                | "testdata"
                | "testing"
                | "testutil"
                | "testutils"
                | "ktesting"
                | "e2e"
                | "fakes"
                | "fake"
                | "mocks"
                | "mock"
                | "mockserver"
                | "_testing"
                | "testingsuites"
                | "testfixtures"
                | "testcases"
                | "allocatortesting"
                | "output_tests"
                | "fuzzer"
                | "apitesting"
                | "resttest"
                | "testapigroup"
                | "registrytest"
                | "testscheme"
                | "testcerts"
                | "_mock"
                | "openapitest"
                | "testserver"
                | "testrestmapper"
                | "managedfieldstest"
                | "testresource"
                | "tokentest"
                | "testinit"
        )
    }) {
        return false;
    }
    let under = |roots: &[&str]| roots.iter().any(|s| path.starts_with(s));
    let ext = |suffix: &[&str]| suffix.iter().any(|s| name.ends_with(s));
    if ext(&[".designer.cs", "_test.go", "_test.c", "_test.py"])
        || name.starts_with("zz_generated.")
        || matches!(
            name,
            "types.generated.go"
                | "generated.pb.go"
                | "generated.proto"
                | "types_swagger_doc_generated.go"
                | "conftest.py"
                | "test.py"
                | "testhelp.h"
        )
        || path.starts_with("pkg/generated/")
        || path == "src/Misc/layoutbin/hashFiles/index.js"
    {
        return false;
    }
    if let Some((include, exclude)) = filters {
        return include.is_match(path) && !exclude.is_match(path);
    }
    match slug {
        "docker-compose" => {
            under(&["cmd/", "pkg/", "internal/", "relay/"]) && name.ends_with(".go")
        }
        "kubernetes" => {
            under(&["cmd/", "pkg/", "plugin/", "staging/src/k8s.io/"])
                && ext(&[".go", ".s", ".c", ".h"])
                && !["fake_", "testutil_", "mock_"]
                    .iter()
                    .any(|x| name.starts_with(x))
                && !matches!(name, "fake.go" | "mockqueue.go" | "testing.go")
                && !ext(&["_fake.go", "_testing.go"])
        }
        "redis" => {
            under(&["src/", "modules/"])
                && !under(&["src/modules/"])
                && ext(&[".c", ".h", ".cpp", ".hpp", ".tcl", ".lua", ".rb", ".py"])
        }
        "pandas" => {
            under(&["pandas/"])
                && ext(&[
                    ".py", ".pyi", ".pyx", ".pxd", ".pxi", ".pxi.in", ".c", ".h", ".cpp", ".hpp",
                    ".tpl",
                ])
                && !matches!(
                    name,
                    "_test_decorators.py" | "_tester.py" | "testing.pyx" | "testing.pyi"
                )
        }
        "github-actions-runner" => {
            under(&["src/"]) && ext(&[".cs"])
                || under(&[
                    "src/Misc/layoutbin/",
                    "src/Misc/layoutroot/",
                    "src/Misc/expressionFunc/hashFiles/src/",
                ]) && ext(&[
                    ".ts",
                    ".js",
                    ".sh",
                    ".cmd",
                    ".ps1",
                    ".sh.template",
                    ".cmd.template",
                ])
        }
        _ => false,
    }
}

#[derive(Debug)]
pub struct File {
    pub text: String,
    // Starts plus a sentinel so line spans are inclusive.
    offsets: Vec<usize>,
    pub scope: Option<Vec<crate::lines::Line>>,
}
impl File {
    pub fn new(text: String) -> Self {
        let mut offsets = vec![0];
        offsets.extend(text.match_indices('\n').map(|(pos, _)| pos + 1));
        if !text.is_empty() && !text.ends_with('\n') {
            offsets.push(text.len());
        }
        Self {
            text,
            offsets,
            scope: None,
        }
    }
    pub fn eligible(&self, idx: usize) -> bool {
        self.scope
            .as_ref()
            .is_none_or(|scope| scope[idx] == crate::lines::Line::Code)
    }
    pub fn measured(&self) -> usize {
        self.scope.as_ref().map_or(self.lines(), |scope| {
            scope
                .iter()
                .filter(|&&l| l == crate::lines::Line::Code)
                .count()
        })
    }
    pub fn lines(&self) -> usize {
        self.offsets.len() - 1
    }
    pub fn extract(&self, first: usize, last: usize) -> &str {
        &self.text[self.offsets[first - 1]..self.offsets[last]]
    }
}
pub type Files = BTreeMap<String, File>;

pub fn checkout(dir: &Path, rev: &str, slug: &str) -> Result<Files> {
    checkout_filtered(dir, rev, slug, None)
}

pub fn checkout_filtered(
    dir: &Path,
    rev: &str,
    slug: &str,
    filters: Option<&(regex::Regex, regex::Regex)>,
) -> Result<Files> {
    static GENERATED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^[ \t]*(?://|/\*|#)[ \t]*(?:Code generated[^\n]*DO NOT EDIT|<auto-generated\b|Automatically generated by .*do not edit)").unwrap()
    });
    ensure!(
        matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit()),
        "Expected a full Git revision"
    );
    let git = || {
        let mut c = Command::new("git");
        c.arg("-C").arg(dir).arg("--no-replace-objects");
        c
    };
    let list = git().args(["ls-tree", "-rz", rev]).output()?;
    ensure!(
        list.status.success(),
        "Cannot read {rev} in {}",
        dir.display()
    );
    let mut cat = git()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = cat.stdin.take().unwrap();
    let mut out = BufReader::new(cat.stdout.take().unwrap());
    let mut files = Files::new();
    let result = (|| -> Result<()> {
        for item in list.stdout.split(|b| *b == 0).filter(|b| !b.is_empty()) {
            let (info, path) = std::str::from_utf8(item)?
                .split_once('\t')
                .context("bad git tree")?;
            if !info.starts_with("100") || !eligible(slug, path, filters) {
                continue;
            }
            let key = info.split_whitespace().last().unwrap();
            writeln!(input, "{key}")?;
            let mut head = String::new();
            out.read_line(&mut head)?;
            let size: usize = head
                .split_whitespace()
                .nth(2)
                .context("missing git blob")?
                .parse()?;
            let mut bytes = vec![0u8; size + 1];
            out.read_exact(&mut bytes)?;
            ensure!(bytes.pop() == Some(b'\n'), "incomplete Git blob");
            let prefix = &bytes[..bytes.len().min(1800)];
            if bytes[..bytes.len().min(8000)].contains(&0)
                || GENERATED.is_match(prefix)
                || String::from_utf8_lossy(prefix).contains("Generated file, DO NOT EDIT")
            {
                continue;
            }
            files.insert(
                path.to_owned(),
                File::new(String::from_utf8_lossy(&bytes).into_owned()),
            );
        }
        Ok(())
    })();
    drop(input);
    drop(out);
    let status = cat.wait()?;
    result?;
    ensure!(
        status.success() && !files.is_empty(),
        "No implementation files in {slug} at {rev}"
    );
    Ok(files)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// Starting line of the enclosing declaration, invariant across partitions.
    pub declaration: usize,
    pub first: usize,
    pub last: usize,
    pub symbol: String,
    pub facts: Vec<crate::facts::Fact>,
    pub name: String,
    pub summary: Option<String>,
    pub signature: crate::signature::Signature,
}

pub(crate) fn language(path: &str) -> Option<tree_sitter::Language> {
    Some(match path.rsplit('.').next()? {
        "go" => tree_sitter_go::LANGUAGE.into(),
        "py" => tree_sitter_python::LANGUAGE.into(),
        "h" | "c" => tree_sitter_c::LANGUAGE.into(),
        "cs" => tree_sitter_c_sharp::LANGUAGE.into(),
        _ => return None,
    })
}
// A symbol hint for the prompt. Full names below also resolve C declarators.
fn hint(node: tree_sitter::Node<'_>, file: &File) -> String {
    let mut cursor = node;
    for _ in 0..6 {
        if let Some(id) = cursor.child_by_field_name("name") {
            return file.text[id.byte_range()]
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(90)
                .collect();
        }
        if let Some(next) = cursor
            .child_by_field_name("declarator")
            .or_else(|| cursor.named_child(0))
        {
            cursor = next;
        } else {
            break;
        }
    }
    node.kind().replace('_', " ")
}

fn declaration_name(n: tree_sitter::Node<'_>, file: &File, short_name: &str) -> String {
    let mut current = n;
    while let Some(d) = current.child_by_field_name("declarator") {
        current = d;
    }
    if current.kind() == "identifier" {
        return file.text[current.byte_range()].to_string();
    }
    if matches!(n.kind(), "const_declaration" | "type_declaration")
        && let Some(first) = n.named_child(0)
    {
        let mut cursor = n.walk();
        if let Some(id) = n
            .named_children(&mut cursor)
            .find_map(|child| child.child_by_field_name("name"))
        {
            return format!("{} definitions", &file.text[id.byte_range()]);
        }
        return hint(first, file);
    }
    if let Some(receiver) = n.child_by_field_name("receiver") {
        let part = &file.text[receiver.byte_range()];
        if let Some(ty) = part.trim_matches(['(', ')']).split_whitespace().last() {
            return format!("{}.{}", ty.trim_start_matches('*'), short_name);
        }
    }
    let mut parent = n.parent();
    while let Some(p) = parent {
        if matches!(
            p.kind(),
            "class_declaration" | "class_definition" | "struct_declaration"
        ) && let Some(class) = p.child_by_field_name("name")
        {
            return format!("{}.{}", &file.text[class.byte_range()], short_name);
        }
        parent = p.parent();
    }
    short_name.to_owned()
}
fn synopsis(n: tree_sitter::Node<'_>, file: &File) -> Option<String> {
    let start = n.start_position().row + 1;
    if start < 2 {
        return None;
    }
    let mut lines = vec![];
    if n.kind() == "function_definition" && n.child_by_field_name("declarator").is_none() {
        let body = n
            .child_by_field_name("body")?
            .named_child(0)?
            .named_child(0)?;
        if body.kind() != "string" {
            return None;
        }
        lines.extend(
            file.text[body.byte_range()]
                .trim_start_matches(['r', '\'', '"'])
                .trim_start()
                .lines()
                .take_while(|x| !x.trim().is_empty())
                .take(3),
        );
    } else {
        for num in (start.saturating_sub(48).max(1)..start).rev() {
            let l = file.extract(num, num).trim();
            if !l.starts_with("//") && !l.starts_with("/*") && !l.starts_with('*') {
                break;
            }
            let clean = l.trim_matches(['*', '/', ' ']);
            if !clean.is_empty() && !clean.starts_with('<') {
                lines.push(clean)
            }
            if l.starts_with("/*") {
                break;
            }
        }
        lines.reverse();
    }
    let raw = lines.join(" ");
    let s = raw.split(". ").next()?.trim_matches([' ', '.', '"', '\'']);
    if !(18..=165).contains(&s.len())
        || !s.starts_with(char::is_uppercase)
        || s.contains(['<', '>', '{', '}'])
        || s.contains("://")
        || s.starts_with("TODO")
        || s.starts_with("Copyright")
    {
        return None;
    }
    Some(format!("{s}."))
}

// Prefer a complete declaration. Split long declarations at statement or
// paragraph boundaries so a single assertion cannot cite an arbitrary file.
fn partition(file: &File, first: usize, last: usize, symbol: &str, parts: &mut Vec<Unit>) {
    let mut start = first;
    while start <= last {
        let mut end = last.min(start + 109);
        if end < last {
            let floor = start + 55;
            let boundary = (floor..=end).rev().find(|&n| {
                let line = file.extract(n, n).trim();
                line.is_empty() || line == "}" || line.ends_with("};")
            });
            if let Some(b) = boundary {
                end = b;
            }
        }
        let mut lo = start;
        let mut hi = end;
        while lo <= hi && file.extract(lo, lo).trim().is_empty() {
            lo += 1
        }
        while lo <= hi && file.extract(hi, hi).trim().is_empty() {
            hi -= 1
        }
        if lo <= hi && file.extract(lo, hi).len() >= 60 && file.extract(lo, hi).len() <= 24_000 {
            parts.push(Unit {
                declaration: first,
                first: lo,
                last: hi,
                symbol: symbol.to_owned(),
                facts: vec![],
                name: symbol.to_owned(),
                summary: None,
                signature: Default::default(),
            });
        }
        start = end + 1;
    }
}
#[derive(Copy, Clone, PartialEq)]
enum Extraction {
    Sections,
    Trace,
}

fn declarations(n: tree_sitter::Node<'_>, file: &File, parts: &mut Vec<Unit>, mode: Extraction) {
    let mut cursor = n.walk();
    for node in n.named_children(&mut cursor) {
        match node.kind() {
            "function_declaration"
            | "method_declaration"
            | "function_definition"
            | "constructor_declaration"
            | "property_declaration"
            | "enum_declaration"
            | "type_declaration"
            | "const_declaration"
            | "struct_specifier"
            | "enum_specifier"
            | "type_definition"
            | "indexer_declaration" => {
                if node.has_error() {
                    continue;
                }
                let first = node.start_position().row + 1;
                let end = node.end_position();
                let last = end.row + usize::from(end.column > 0);
                if last < first + 2 {
                    continue;
                }
                let at = parts.len();
                partition(file, first, last, &hint(node, file), parts);
                let symbol = declaration_name(node, file, &hint(node, file));
                for part in &mut parts[at..] {
                    part.name = symbol.clone();
                }
                // Synthesis uses the boundaries and names alone. It never
                // constructs per-statement summaries, even in memory.
                if mode == Extraction::Sections {
                    continue;
                }
                let summary = synopsis(node, file);
                let sig = crate::signature::parse(node, file);
                let split = parts.len() != at + 1;
                for u in &mut parts[at..] {
                    u.summary = summary.clone();
                    u.signature = sig.clone();
                    if split {
                        u.signature.query = None
                    }
                }
                crate::facts::collect(node, file, &mut parts[at..]);
            }
            "decorated_definition"
            | "class_definition"
            | "block"
            | "namespace_declaration"
            | "file_scoped_namespace_declaration"
            | "class_declaration"
            | "struct_declaration"
            | "interface_declaration"
            | "record_declaration"
            | "declaration_list"
            | "preproc_if"
            | "preproc_ifdef"
            | "preproc_else"
            | "preproc_elif"
            | "linkage_specification" => {
                declarations(node, file, parts, mode);
            }
            _ => {}
        }
    }
}
fn parse_units(path: &str, file: &File, mode: Extraction) -> Result<Vec<Unit>> {
    let Some(lang) = language(path) else {
        return Ok(vec![]);
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang)?;
    let Some(tree) = parser.parse(&file.text, None) else {
        bail!("cannot parse {path}")
    };
    let mut parts = vec![];
    declarations(tree.root_node(), file, &mut parts, mode);
    Ok(parts)
}
pub fn units(path: &str, file: &File) -> Result<Vec<Unit>> {
    parse_units(path, file, Extraction::Trace)
}

pub type Inventory = BTreeMap<String, Vec<Unit>>;
pub fn sections(files: &Files) -> Result<Inventory> {
    files
        .par_iter()
        .map(|(path, f)| Ok((path.clone(), parse_units(path, f, Extraction::Sections)?)))
        .collect()
}

pub fn inventory(files: &Files) -> Result<Inventory> {
    files
        .par_iter()
        .map(|(path, f)| Ok((path.clone(), units(path, f)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signature::Scalar;

    #[test]
    fn languages_and_guards() {
        let c=File::new("int limit(int value) {\n  if (value > 10) return 10;\n  serverAssert(value >= 0);\n  return value;\n}\n".into());
        let u = units("src/limit.c", &c).unwrap().remove(0);
        assert_eq!(u.name, "limit");
        assert!(
            u.facts
                .iter()
                .any(|f| f.category == "assertion" && f.result.contains("value >= 0"))
        );
        assert!(
            u.facts
                .iter()
                .any(|f| f.condition.contains("value > 10") && f.result == "Return 10")
        );
        assert_eq!(u.signature.query, None);
        let go=File::new("package example\nfunc Eligible(count int) bool {\n if count > 2 {\n return true\n }\n return false\n}\n".into());
        let u = units("pkg/check.go", &go).unwrap().remove(0);
        assert_eq!(u.signature.query, Some(Scalar::Bool));
        assert_eq!(u.signature.params, vec![("count".into(), Scalar::Int)]);
        let cs=File::new("class Job {\n public int Start(int retry) {\n this.Attempts = retry;\n return retry;\n }\n}".into());
        let u = units("job.cs", &cs).unwrap().remove(0);
        assert_eq!(u.name, "Job.Start");
        assert!(u.facts.iter().any(|f| f.category == "write"));
        assert_eq!(u.signature.query, None);
        let py = File::new(
            r#"def render(items):
    """
    Examples
    --------
    >>> render([4, 8])
    A    B
    4    8
    """
    return render_items(items)
"#
            .into(),
        );
        let u = units("example.py", &py).unwrap().remove(0);
        assert!(
            u.facts
                .iter()
                .any(|f| f.category == "example" && f.result.contains("4    8"))
        );
        assert!(units("unsupported.pyx", &py).unwrap().is_empty());
    }
}

#[cfg(test)]
mod profile_tests {
    #[test]
    fn custom_rules_include_unknown_languages_but_keep_shared_exclusions() {
        let rules = (
            regex::Regex::new(r"^lib/.*\.example$").unwrap(),
            regex::Regex::new(r"/fixtures/").unwrap(),
        );
        let accepts = |path| super::eligible("demo", path, Some(&rules));
        assert!(accepts("lib/core.example"));
        assert!(!accepts("other/core.example"));
        assert!(!accepts("lib/fixtures/sample.example"));
        assert!(!accepts("lib/tests/core.example"));
    }
}
