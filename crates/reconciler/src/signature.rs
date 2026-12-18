//! Recover only scalar parameters and provably simple query signatures. Complex
//! values remain unspecified rather than being guessed from spelling.
use crate::source::File;
use serde::{Deserialize, Serialize};
use tree_sitter::Node;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scalar {
    Bool,
    Int,
    Real,
    Text,
}
impl Scalar {
    pub fn json_type(self) -> &'static str {
        match self {
            Self::Bool => "boolean",
            Self::Int => "integer",
            Self::Real => "number",
            Self::Text => "string",
        }
    }
    pub fn id(self) -> String {
        format!("source.{}", self.json_type())
    }
}
fn scalar(ty: &str) -> Option<Scalar> {
    match ty.trim() {
        "bool" | "_Bool" => Some(Scalar::Bool),
        "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8" | "uint16" | "uint32"
        | "uint64" | "short" | "long" | "long long" | "unsigned" | "unsigned int" | "size_t"
        | "int64_t" | "uint64_t" | "int32_t" | "uint32_t" | "byte" | "sbyte" | "ushort"
        | "ulong" => Some(Scalar::Int),
        "double" | "float" | "float32" | "float64" => Some(Scalar::Real),
        "string" | "str" => Some(Scalar::Text),
        _ => None,
    }
}
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    pub params: Vec<(String, Scalar)>,
    pub query: Option<Scalar>,
}
fn safe_expression(n: Node<'_>, file: &File, sig: &Signature) -> bool {
    match n.kind() {
        "identifier" => {
            return sig
                .params
                .iter()
                .any(|(p, _)| p == &file.text[n.byte_range()]);
        }
        "block"
        | "statement_list"
        | "compound_statement"
        | "if_statement"
        | "parenthesized_expression"
        | "return_statement"
        | "expression_list"
        | "binary_expression"
        | "unary_expression"
        | "comparison_operator"
        | "boolean_operator"
        | "else_clause"
        | "elif_clause"
        | "not_operator"
        | "comment"
        | "true"
        | "false"
        | "int_literal"
        | "integer_literal"
        | "integer"
        | "float_literal"
        | "boolean_literal"
        | "number_literal"
        | "string_literal"
        | "interpreted_string_literal"
        | "string_content"
        | "string_literal_content"
        | "interpreted_string_literal_content"
        | "string"
        | "string_start"
        | "string_end"
        | "escape_sequence" => {}
        _ => return false,
    }
    let mut c = n.walk();
    n.named_children(&mut c)
        .all(|item| safe_expression(item, file, sig))
}
pub fn parse(node: Node<'_>, file: &File) -> Signature {
    let mut sig = Signature::default();
    let field = |n: Node<'_>, f: &str| n.child_by_field_name(f).map(|v| &file.text[v.byte_range()]);
    let decl = node.child_by_field_name("declarator").unwrap_or(node);
    let Some(params) = decl.child_by_field_name("parameters") else {
        return sig;
    };
    let mut cursor = params.walk();
    let mut complete = true;
    for param in params.named_children(&mut cursor) {
        if param.kind() == "comment" {
            continue;
        }
        if !matches!(
            param.kind(),
            "parameter" | "parameter_declaration" | "typed_parameter" | "typed_default_parameter"
        ) {
            complete = false;
            continue;
        }
        let Some(ty) = field(param, "type").and_then(scalar) else {
            complete = false;
            continue;
        };
        let mut c = param.walk();
        let mut names = param
            .children_by_field_name("name", &mut c)
            .collect::<Vec<_>>();
        if names.is_empty()
            && let Some(id) = param
                .child_by_field_name("declarator")
                .or_else(|| param.named_child(0))
        {
            names.push(id);
        }
        for name in names {
            let s = &file.text[name.byte_range()];
            if name.kind() != "identifier"
                || s == "_"
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || sig.params.iter().any(|(id, _)| id == s)
            {
                complete = false;
                continue;
            }
            sig.params.push((s.into(), ty));
        }
    }
    // A scalar return alone says nothing about purity. Only classify a body
    // consisting of conditionals and scalar expressions over its parameters.
    if complete
        && let Some(body) = node.child_by_field_name("body")
        && safe_expression(body, file, &sig)
        && file.text[body.byte_range()].contains("return")
    {
        sig.query = ["result", "returns", "return_type", "type"]
            .iter()
            .find_map(|f| field(node, f).and_then(scalar));
    }
    sig
}
