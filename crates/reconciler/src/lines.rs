//! Keep physical Git addresses. Remove comments before deciding which lines
//! contain code, so a trailing comment never hides a statement.
use crate::source::{File, Files};
use anyhow::{Context, Result};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Code,
    Comment,
    Blank,
    Test,
}

fn erase(node: tree_sitter::Node<'_>, bytes: &mut [u8]) {
    if matches!(node.kind(), "comment" | "block_comment" | "line_comment") {
        for c in &mut bytes[node.byte_range()] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        erase(child, bytes);
    }
}

fn classify(path: &str, file: &File) -> Result<Vec<Line>> {
    let mut bytes = file.text.as_bytes().to_vec();
    if let Some(lang) = crate::detail::language(path) {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&lang)?;
        let tree = parser
            .parse(&bytes, None)
            .context("source parser stopped")?;
        erase(tree.root_node(), &mut bytes);
    } else {
        // The remaining small support files are shell, batch and templates.
        for line in bytes.split_mut(|x| *x == b'\n') {
            let text = std::str::from_utf8(line)?.trim_start();
            let comment = if path.ends_with(".cmd") || path.ends_with(".cmd.template") {
                text.starts_with("::") || text.to_ascii_lowercase().starts_with("rem ")
            } else if path.ends_with(".swift") || path.ends_with(".razor") {
                text.starts_with("//") || (text.starts_with("@*") && text.ends_with("*@"))
            } else if path.ends_with(".sql") {
                text.starts_with("--")
            } else {
                text.starts_with('#') || (text.starts_with("{#") && text.contains("#}"))
            };
            if comment {
                line.fill(b' ');
            }
        }
    }
    Ok(file
        .text
        .split_terminator('\n')
        .zip(std::str::from_utf8(&bytes)?.split_terminator('\n'))
        .map(|(raw, stripped)| {
            if !stripped.trim().is_empty() {
                Line::Code
            } else if raw.trim().is_empty() {
                Line::Blank
            } else {
                Line::Comment
            }
        })
        .collect())
}

pub fn restrict(files: &mut Files) -> Result<()> {
    files
        .par_iter_mut()
        .try_for_each(|(path, f)| -> Result<()> {
            let scope = classify(path, f)?;
            anyhow::ensure!(scope.len() == f.lines(), "line count changed for {path}");
            f.scope = Some(scope);
            Ok(())
        })
}

/// Additional exclusions for reviewed test code that lives inside production
/// packages. Keep the original Git line numbers, including inside mixed files.
pub fn exclude_tests(files: &mut Files, project: &str) -> usize {
    let mut removed = 0;
    for (path, file) in files {
        let helper = match project {
            "docker-compose" => matches!(
                path.as_str(),
                "pkg/watch/temp_dir_fixture.go" | "pkg/utils/safebuffer.go"
            ),
            "kubernetes" => matches!(
                path.as_str(),
                "pkg/util/coverage/coverage.go"
                    | "pkg/volume/util/operationexecutor/fakegenerator.go"
                    | "pkg/scheduler/framework/plugins/volumebinding/test_utils.go"
                    | "staging/src/k8s.io/client-go/tools/cache/expiration_cache_fakes.go"
                    | "staging/src/k8s.io/apiserver/pkg/cel/library/test.go"
                    | "staging/src/k8s.io/apiserver/pkg/admission/plugin/policy/generic/policy_test_context.go"
            ),
            _ => false,
        };
        if !helper && project != "redis" {
            continue;
        }
        let mut depth = 0;
        let scope = file
            .scope
            .as_mut()
            .expect("classify before excluding tests");
        for (line, class) in file.text.split_terminator('\n').zip(scope) {
            if *class != Line::Code {
                continue;
            }
            let mut omit = helper || depth > 0;
            if !helper && let Some(rest) = line.trim_start().strip_prefix('#') {
                let mut words = rest.split_whitespace();
                match words.next() {
                    Some("if" | "ifndef" | "ifdef") if depth > 0 => depth += 1,
                    Some("else" | "elif") if depth == 1 => {
                        depth = 0;
                        omit = false;
                    }
                    Some("endif") if depth > 0 => depth -= 1,
                    Some("ifdef")
                        if matches!(
                            words.next(),
                            Some(
                                "REDIS_TEST"
                                    | "COVERAGE_TEST"
                                    | "SIPHASH_TEST"
                                    | "TEST_MAIN"
                                    | "LOCALTIME_TEST_MAIN"
                                    | "SETPROCTITLE_TEST_MAIN"
                            )
                        ) =>
                    {
                        depth = 1;
                        omit = true;
                    }
                    _ => {}
                }
            }
            if omit {
                removed += 1;
                *class = Line::Test;
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::{Line::*, *};
    #[test]
    fn test_only_branches_preserve_production_alternatives() -> Result<()> {
        let c = "#ifdef REDIS_TEST\n#if DEBUG\nint debug;\n#endif\nint fixture;\n#else\nint live;\n#endif\nint other;";
        let mut files = Files::from([("unit.c".to_owned(), File::new(c.into()))]);
        restrict(&mut files)?;
        assert_eq!(exclude_tests(&mut files, "redis"), 5);
        assert_eq!(files["unit.c"].measured(), 4);
        assert!(!files["unit.c"].eligible(4));
        assert!(files["unit.c"].eligible(6));
        let mut links = crate::coverage::Coverage::default();
        links.mark(&files, "unit.c", 1, 9)?;
        assert_eq!(links.ranges("unit.c", 9, true), "6-9");
        Ok(())
    }

    #[test]
    fn preserve_mixed_lines_and_literals() -> Result<()> {
        let go = File::new(
            "// preface\npackage sample // API\n\n/* head\nblock */ var s = \"//\"\n".into(),
        );
        assert_eq!(
            classify("a.go", &go)?,
            [Comment, Code, Blank, Comment, Code]
        );
        let py = File::new("# example\ns = '# ok' # trail\n\"\"\"doc\"\"\"\n \n# end".into());
        assert_eq!(
            classify("a.py", &py)?,
            [Comment, Code, Code, Blank, Comment]
        );
        let c = File::new("/* a */ int b; /*c*/\n/*d\ne*/\n".into());
        assert_eq!(classify("x.c", &c)?, [Code, Comment, Comment]);
        Ok(())
    }
}

#[cfg(test)]
mod scoring {
    use super::*;
    use crate::coverage::Coverage;

    #[test]
    fn disjoint_unions_keep_original_git_coordinates() -> Result<()> {
        let mut files = Files::from([(
            "unit.c".to_owned(),
            File::new("/* header */\nint a;\n\n// comment\nint b; // b\nint c;".into()),
        )]);
        restrict(&mut files)?;
        let mut links = Coverage::default();
        assert_eq!(files["unit.c"].measured(), 3);
        assert_eq!(links.gain(&files, "unit.c", 1, 5), 2);
        links.mark(&files, "unit.c", 1, 5)?;
        assert_eq!(links.ranges("unit.c", 6, true), "2 5");
        assert_eq!(links.gain(&files, "unit.c", 3, 6), 1);
        links.mark(&files, "unit.c", 3, 6)?;
        assert_eq!(links.count, 3);
        Ok(())
    }

    #[test]
    fn executable_content_inside_strings_stays_eligible() -> Result<()> {
        for (path, txt) in [
            ("unit.pyx", "# comment\ncdef int x = 3 # x\n"),
            ("unit.sh", "# comment\necho '# ok'\n"),
            ("unit.js", "// comment\nconst x = '/* foo */';\n"),
            ("unit.cs", "// comment\nclass A { string x = \"//\"; }\n"),
        ] {
            assert_eq!(
                classify(path, &File::new(txt.into()))?,
                [Line::Comment, Line::Code],
                "{path}"
            );
        }
        Ok(())
    }
}
