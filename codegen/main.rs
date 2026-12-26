//! Compile the JSON-compatible subset used by schema/spec.cddl at build time.
//! Both renderers consume the same rules. Unsupported syntax must fail the build.
mod schema;
mod swift;

use anyhow::{Context, Result, bail, ensure};
use cddl_cat::ast::{self, GrpEntVal, MemberKeyVal, Occur, RuleVal, Type1, Type2};
use indexmap::IndexMap;
use std::{env, fs, path::PathBuf};

type Rules<'a> = IndexMap<&'a str, Shape<'a>>;

enum Shape<'a> {
    Name(&'a str),
    Literal(&'a str),
    Pattern(&'a str),
    Positive,
    Range(u64, u64),
    Choice(Vec<Shape<'a>>),
    Record(Vec<Field<'a>>),
    Group(Vec<Vec<Field<'a>>>),
    Map(&'a str, Box<Shape<'a>>, Count),
    Array(Vec<(Shape<'a>, Count)>),
}

// Only accept repetition that both the schema and the Swift notation can express.
#[derive(Clone, Copy)]
enum Count {
    Exact(usize),
    ZeroOrMore,
    OneOrMore,
}

fn count(entry: &ast::GrpEnt) -> Result<Count> {
    Ok(match entry.occur {
        None => Count::Exact(1),
        Some(Occur::Numbered(n, m)) if n == m => Count::Exact(n),
        Some(Occur::ZeroOrMore) => Count::ZeroOrMore,
        Some(Occur::OneOrMore) => Count::OneOrMore,
        _ => bail!("unsupported repetition {:?}", entry.occur),
    })
}

struct Field<'a> {
    // An unkeyed reference splices a named CDDL group into this record.
    key: Option<&'a str>,
    value: Shape<'a>,
    optional: bool,
}

fn name(node: &Type2) -> Result<&str> {
    match node {
        Type2::Typename(n) if n.generic_args.is_empty() => Ok(&n.name),
        _ => bail!("expected a simple type name, got {node:?}"),
    }
}

fn member(entry: &ast::GrpEnt) -> Result<&ast::Member> {
    match &entry.val {
        GrpEntVal::Member(m) => Ok(m),
        _ => bail!("use a named group for {entry:?}"),
    }
}

fn fields(entries: &[ast::GrpEnt]) -> Result<Vec<Field<'_>>> {
    entries
        .iter()
        .map(|entry| {
            let m = member(entry)?;
            let key = match m.key.as_ref().map(|k| &k.val) {
                Some(MemberKeyVal::Bareword(key)) => Some(key.as_str()),
                None if entry.occur.is_none() => None,
                _ => bail!("expected a field or group reference, got {entry:?}"),
            };
            ensure!(
                matches!(entry.occur, None | Some(Occur::Optional)),
                "repeated record field {key:?}"
            );
            Ok(Field {
                key,
                value: shape(&m.value)?,
                optional: entry.occur.is_some(),
            })
        })
        .collect()
}

fn plain(group: &ast::Group) -> Result<&[ast::GrpEnt]> {
    let [choice] = group.0.as_slice() else {
        bail!("give the group choice a name")
    };
    Ok(&choice.0)
}

fn shape(ty: &ast::Type) -> Result<Shape<'_>> {
    if let [only] = ty.0.as_slice() {
        atom(only)
    } else {
        Ok(Shape::Choice(ty.0.iter().map(atom).collect::<Result<_>>()?))
    }
}

fn atom(ty: &Type1) -> Result<Shape<'_>> {
    use Type2::Value;
    use ast::Value::{Text, Uint};
    Ok(match ty {
        Type1::Simple(t @ Type2::Typename(_)) => Shape::Name(name(t)?),
        Type1::Simple(Value(Text(s))) => Shape::Literal(s),
        Type1::Simple(Type2::Map(g)) => {
            let entries = plain(g)?;
            if let [entry] = entries
                && let m = member(entry)?
                && let Some(MemberKeyVal::Type1(Type1::Simple(key))) =
                    m.key.as_ref().map(|k| &k.val)
            {
                Shape::Map(name(key)?, Box::new(shape(&m.value)?), count(entry)?)
            } else {
                Shape::Record(fields(entries)?)
            }
        }
        Type1::Simple(Type2::Array(g)) => {
            let entries = plain(g)?;
            let mut items = vec![];
            for (i, entry) in entries.iter().enumerate() {
                let m = member(entry)?;
                ensure!(
                    m.key.is_none() && (entry.occur.is_none() || i + 1 == entries.len()),
                    "only the final array item can repeat"
                );
                items.push((shape(&m.value)?, count(entry)?));
            }
            Shape::Array(items)
        }
        Type1::Control(c) => match (name(&c.target)?, c.op.as_str(), &c.arg) {
            ("tstr", "regexp", Value(Text(pattern))) => Shape::Pattern(pattern),
            ("uint", "gt", Value(Uint(0))) => Shape::Positive,
            _ => bail!("unsupported control {c:?}"),
        },
        Type1::Range(ast::TypeRange {
            start: Value(Uint(a)),
            end: Value(Uint(b)),
            inclusive: true,
        }) if a <= b => Shape::Range(*a, *b),
        _ => bail!("unsupported type {ty:?}"),
    })
}

fn rule(r: &ast::Rule) -> Result<Shape<'_>> {
    ensure!(r.generic_parms.is_empty(), "unsupported generic parameters");
    match &r.val {
        RuleVal::AssignType(t) => shape(t),
        RuleVal::AssignGroup(ast::GrpEnt {
            occur: None,
            val: GrpEntVal::Parenthesized(g),
        }) => Ok(Shape::Group(
            g.0.iter().map(|c| fields(&c.0)).collect::<Result<_>>()?,
        )),
        _ => bail!("expected a type or a parenthesized group"),
    }
}

fn main() -> Result<()> {
    println!("cargo:rerun-if-changed=schema/spec.cddl");
    let source = fs::read_to_string("schema/spec.cddl")?;
    let cddl = cddl_cat::parse_cddl(&source).context("Parsing schema/spec.cddl")?;
    // Check control operators and compile their regexes while we still have
    // the source tree so malformed patterns fail during the build.
    cddl_cat::flatten::flatten(&cddl).context("Checking schema/spec.cddl")?;
    let mut rules = Rules::new();
    for r in &cddl.rules {
        let value = rule(r).with_context(|| format!("CDDL rule {}", r.name))?;
        ensure!(
            rules.insert(&r.name, value).is_none(),
            "duplicate CDDL rule {}",
            r.name
        );
    }
    let json = schema::generate(&rules)?;
    // Accept every header in the schema. New package writers use the first one.
    let mut formats = String::new();
    for (kind, record) in [
        ("PRODUCT", &json),
        ("WORKSPACE", &json["$defs"]["workspace"]),
        ("MODULE", &json["$defs"]["module"]),
    ] {
        let headers = record["properties"]["format"]["enum"]
            .as_array()
            .with_context(|| format!("Expected literal formats for {kind}"))?
            .iter()
            .map(|value| value.as_str().context("Expected a string header"))
            .collect::<Result<Vec<_>>>()?;
        formats += &format!(
            "const {kind}_FORMATS: &[&str] = &{headers:?};\npub const {kind}_FORMAT: &str = {kind}_FORMATS[0];\n"
        );
    }
    let grammar = swift::generate(&rules)?;
    let out = PathBuf::from(env::var_os("OUT_DIR").context("missing Cargo output directory")?);
    fs::write(out.join("formats.rs"), formats)?;
    fs::write(
        out.join("spec.schema.json"),
        format!("{}\n", serde_json::to_string_pretty(&json)?),
    )?;
    fs::write(out.join("spec.grammar"), grammar)?;
    Ok(())
}
