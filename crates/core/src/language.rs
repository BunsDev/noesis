use crate::{Diagnostic, Result, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};
use unicode_general_category::{GeneralCategory as GC, get_general_category};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Type {
    Int,
    Bool,
}
impl Type {
    fn label(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Bool => "bool",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Copy, Clone, PartialEq)]
#[serde(untagged)]
pub enum Scalar {
    Bool(bool),
    Int(i32),
}
impl Scalar {
    pub fn raw(self) -> i32 {
        match self {
            Self::Bool(b) => i32::from(b),
            Self::Int(i) => i,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Copy, Clone)]
pub enum Op {
    #[serde(rename = "and")]
    And,
    #[serde(rename = "or")]
    Or,
    #[serde(rename = "==")]
    Eq,
    #[serde(rename = "!=")]
    Ne,
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = ">=")]
    Ge,
}
impl Op {
    fn parse(text: &str) -> Option<(Self, u8)> {
        use Op::*;
        Some(match text {
            "or" => (Or, 1),
            "and" => (And, 2),
            "==" => (Eq, 3),
            "!=" => (Ne, 3),
            "<" => (Lt, 4),
            ">" => (Gt, 4),
            "<=" => (Le, 4),
            ">=" => (Ge, 4),
            _ => return None,
        })
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Expr {
    Const {
        value: Scalar,
        r#type: Type,
    },
    Ref {
        name: String,
        index: usize,
        r#type: Type,
    },
    Not {
        arg: Box<Expr>,
        r#type: Type,
    },
    Binary {
        op: Op,
        left: Box<Expr>,
        right: Box<Expr>,
        r#type: Type,
    },
}
impl Expr {
    fn ty(&self) -> Type {
        match self {
            Self::Const { r#type, .. }
            | Self::Ref { r#type, .. }
            | Self::Not { r#type, .. }
            | Self::Binary { r#type, .. } => *r#type,
        }
    }
    // Only the typed parser constructs nodes for evaluation. Evaluate both operands eagerly.
    pub(crate) fn eval(&self, values: &[Scalar]) -> Scalar {
        use Op::*;
        match self {
            Self::Const { value, .. } => *value,
            Self::Ref { index, .. } => values[*index],
            Self::Not { arg, .. } => Scalar::Bool(arg.eval(values) == Scalar::Bool(false)),
            Self::Binary {
                op, left, right, ..
            } => {
                let a = left.eval(values);
                let b = right.eval(values);
                Scalar::Bool(match op {
                    Eq => a == b,
                    Ne => a != b,
                    Lt => a.raw() < b.raw(),
                    Le => a.raw() <= b.raw(),
                    Gt => a.raw() > b.raw(),
                    Ge => a.raw() >= b.raw(),
                    And => a == Scalar::Bool(true) && b == Scalar::Bool(true),
                    Or => a == Scalar::Bool(true) || b == Scalar::Bool(true),
                })
            }
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Input {
    pub name: String,
    pub r#type: Type,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Rule {
    pub rule: String,
    pub depends: Vec<String>,
    pub line: usize,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Predicate {
    pub node: Expr,
    #[serde(flatten)]
    pub rule: Rule,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Belief {
    pub name: String,
    #[serde(flatten)]
    pub predicate: Predicate,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Check {
    pub label: String,
    #[serde(flatten)]
    pub predicate: Predicate,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub label: String,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct View {
    pub title: String,
    pub fields: Vec<Field>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Program {
    pub familiar: String,
    pub intent: String,
    pub inputs: Vec<Input>,
    pub beliefs: Vec<Belief>,
    pub when: Predicate,
    pub checks: Vec<Check>,
    pub view: View,
}

#[derive(Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    line: usize,
    column: usize,
}
impl Token<'_> {
    fn error(self, message: impl std::fmt::Display) -> Diagnostic {
        Diagnostic {
            phase: "source",
            line: Some(self.line),
            column: Some(self.column),
            message: format!("{}:{}  {}", self.line, self.column, message),
        }
    }
    fn require(self, ok: bool, message: impl std::fmt::Display) -> Result<()> {
        if ok { Ok(()) } else { Err(self.error(message)) }
    }
}
fn lex(source: &str) -> Result<Vec<Token<'_>>> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r##"^[ \t]+|^#[^\r\n]*|^"(?:[^"\\\r\n]|\\[^\r\n\u2028\u2029])*"|^[a-zA-Z][a-zA-Z0-9_]*|^[0-9]+|^(?:==|!=|>=|<=|[=(){}:<>])"##).unwrap()
    });
    let mut tokens = vec![];
    let mut end = Token {
        text: "<end>",
        line: 1,
        column: 1,
    };
    for (i, line) in source.split('\n').enumerate() {
        let mut rest = line;
        end.line = i + 1;
        end.column = 1;
        while !rest.is_empty() {
            let m = TOKEN
                .find(rest)
                .ok_or_else(|| end.error("Unexpected character or unterminated string"))?;
            let text = m.as_str();
            if !text.starts_with([' ', '\t', '#']) {
                end.require(tokens.len() < 2048, "Program exceeds 2048 tokens")?;
                tokens.push(Token { text, ..end });
            }
            rest = &rest[m.end()..];
            end.column += text.encode_utf16().count();
        }
    }
    tokens.push(end);
    Ok(tokens)
}
struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    pos: usize,
    symbols: HashMap<String, (usize, Type)>,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> Token<'a> {
        self.tokens[self.pos]
    }
    fn at(&self, s: &str) -> bool {
        self.peek().text == s
    }
    fn take(&mut self) -> Token<'a> {
        let t = self.peek();
        self.pos += 1;
        t
    }
    fn expect(&mut self, want: &str) -> Result<Token<'a>> {
        let t = self.take();
        t.require(t.text == want, format!("Expected {want}, found {}", t.text))?;
        Ok(t)
    }
    fn name(&mut self) -> Result<String> {
        const RESERVED: &str = "familiar intent input int bool true false belief propose assess when sandbox wasm check view show not and or constructor prototype __proto__";
        let t = self.take();
        t.require(
            t.text.len() <= 48
                && t.text.as_bytes()[0].is_ascii_alphabetic()
                && !RESERVED.split_whitespace().any(|s| s == t.text),
            "Expected an available identifier",
        )?;
        Ok(t.text.into())
    }
    fn quoted(&mut self) -> Result<String> {
        let t = self.take();
        serde_json::from_str::<String>(t.text)
            .ok()
            .filter(|s| valid_title(s))
            .ok_or_else(|| t.error("Expected a short, printable quoted string"))
    }
    fn declare(&mut self, id: &str, ty: Type, t: Token) -> Result<()> {
        t.require(
            !self.symbols.contains_key(id),
            format!("Duplicate declaration {id}"),
        )?;
        self.symbols.insert(id.to_owned(), (self.symbols.len(), ty));
        Ok(())
    }
    fn lookup(&self, t: Token) -> Result<(usize, Type)> {
        self.symbols
            .get(t.text)
            .copied()
            .ok_or_else(|| t.error(format!("Unknown or forward reference {}", t.text)))
    }
    fn expr(&mut self, min: u8, depth: u8) -> Result<Expr> {
        let t = self.take();
        t.require(depth <= 32, "Expression nesting exceeds 32")?;
        let mut left = match t.text {
            "(" => {
                let node = self.expr(0, depth + 1)?;
                self.expect(")")?;
                node
            }
            "not" => {
                let arg = self.expr(5, depth + 1)?;
                t.require(arg.ty() == Type::Bool, "not takes a boolean")?;
                Expr::Not {
                    arg: Box::new(arg),
                    r#type: Type::Bool,
                }
            }
            "true" | "false" => Expr::Const {
                value: Scalar::Bool(t.text == "true"),
                r#type: Type::Bool,
            },
            n if n.as_bytes()[0].is_ascii_digit() => Expr::Const {
                value: Scalar::Int(n.parse().map_err(|_| t.error("Integer out of range"))?),
                r#type: Type::Int,
            },
            name => {
                let (index, r#type) = self.lookup(t)?;
                Expr::Ref {
                    name: name.into(),
                    index,
                    r#type,
                }
            }
        };
        while let Some((op, priority)) = Op::parse(self.peek().text) {
            if priority < min {
                break;
            }
            let tok = self.take();
            let right = self.expr(priority + 1, depth + 1)?;
            let ty = match op {
                Op::And | Op::Or => Type::Bool,
                Op::Eq | Op::Ne => left.ty(),
                _ => Type::Int,
            };
            tok.require(
                left.ty() == ty && right.ty() == ty,
                format!("{} expects two {} operands", tok.text, ty.label()),
            )?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                r#type: Type::Bool,
            };
        }
        Ok(left)
    }
    fn predicate(&mut self) -> Result<Predicate> {
        let start = self.pos;
        let node = self.expr(0, 0)?;
        let terms = &self.tokens[start..self.pos];
        let first = terms[0];
        first.require(terms.len() <= 128, "Expression exceeds 128 tokens")?;
        first.require(node.ty() == Type::Bool, "Expected a boolean expression")?;
        let mut depends = Vec::new();
        for t in terms {
            if self.symbols.contains_key(t.text) && !depends.iter().any(|s: &String| s == t.text) {
                depends.push(t.text.to_string());
            }
        }
        Ok(Predicate {
            node,
            rule: Rule {
                rule: terms.iter().map(|t| t.text).collect::<Vec<_>>().join(" "),
                depends,
                line: first.line,
            },
        })
    }
    fn program(mut self) -> Result<Program> {
        self.expect("familiar")?;
        let familiar = self.name()?;
        self.expect("{")?;
        self.expect("intent")?;
        let intent = self.quoted()?;
        let mut inputs = vec![];
        while self.at("input") {
            let t = self.take();
            t.require(inputs.len() < 32, "At most 32 inputs")?;
            let name = self.name()?;
            self.expect(":")?;
            let ty = self.take();
            let r#type = match ty.text {
                "int" => Type::Int,
                "bool" => Type::Bool,
                _ => return Err(ty.error("Expected int or bool")),
            };
            self.declare(&name, r#type, t)?;
            inputs.push(Input { name, r#type });
        }
        self.peek()
            .require(!inputs.is_empty(), "Declare at least one input")?;
        let mut beliefs = vec![];
        while self.at("belief") {
            let t = self.take();
            t.require(beliefs.len() < 32, "At most 32 beliefs")?;
            let name = self.name()?;
            self.expect("=")?;
            let predicate = self.predicate()?;
            self.declare(&name, Type::Bool, t)?;
            beliefs.push(Belief { name, predicate });
        }
        for word in ["propose", "assess", "when"] {
            self.expect(word)?;
        }
        let when = self.predicate()?;
        self.expect("sandbox")?;
        self.expect("wasm")?;
        let mut checks = vec![];
        while self.at("check") {
            let t = self.take();
            let label = self.quoted()?;
            t.require(
                checks.len() < 32 && !checks.iter().any(|c: &Check| c.label == label),
                "Expected up to 32 distinct checks",
            )?;
            self.expect("=")?;
            checks.push(Check {
                label,
                predicate: self.predicate()?,
            });
        }
        self.peek()
            .require(!checks.is_empty(), "Declare at least one check")?;
        self.expect("view")?;
        let title = self.quoted()?;
        self.expect("{")?;
        let mut fields = vec![];
        while self.at("show") {
            let t = self.take();
            let id = self.take();
            self.lookup(id)?;
            let name = id.text.to_string();
            let label = self.quoted()?;
            t.require(
                fields.len() < 12
                    && !fields
                        .iter()
                        .any(|f: &Field| f.name == name || f.label == label),
                "Expected up to 12 distinct view fields",
            )?;
            fields.push(Field { name, label });
        }
        self.peek()
            .require(!fields.is_empty(), "Declare at least one view field")?;
        self.expect("}")?;
        self.expect("}")?;
        self.expect("<end>")?;
        Ok(Program {
            familiar,
            intent,
            inputs,
            beliefs,
            when,
            checks,
            view: View { title, fields },
        })
    }
}

pub fn parse(source: &str) -> Result<Program> {
    if source.len() > 32768 {
        return Err(Diagnostic::new(
            "source",
            "Expected up to 32 KiB of Noesis source",
        ));
    }
    let normalized = source.replace("\r\n", "\n");
    Parser {
        tokens: lex(&normalized)?,
        pos: 0,
        symbols: HashMap::new(),
    }
    .program()
}

pub(crate) fn valid_title(s: &str) -> bool {
    !s.trim().is_empty() && s.encode_utf16().count() <= 120 && !s.chars().any(unprintable)
}

/// Characters that can hide, reorder or break displayed text: controls, format
/// characters such as zero-width and direction marks, and line separators.
pub fn unprintable(c: char) -> bool {
    matches!(
        get_general_category(c),
        GC::Control | GC::Format | GC::LineSeparator | GC::ParagraphSeparator
    )
}

/// Policy predicates have access to facts alone, independent of either program's beliefs.
pub(crate) fn policy_expr(inputs: &[Input], rule: &str) -> Result<Expr> {
    ensure(rule.len() <= 2048, "Policy predicate exceeds 2048 bytes")?;
    // Reports repeat the rule verbatim. A comment must not carry terminal escapes
    // or direction changes that could disguise the verdict beside it.
    ensure(
        !rule
            .chars()
            .any(|c| unprintable(c) && !matches!(c, '\t' | '\n' | '\r')),
        "Policy predicate contains an unprintable character",
    )?;
    let normalized = rule.replace("\r\n", "\n");
    let mut parser = Parser {
        tokens: lex(&normalized)?,
        pos: 0,
        symbols: inputs
            .iter()
            .enumerate()
            .map(|(i, x)| (x.name.clone(), (i, x.r#type)))
            .collect(),
    };
    let predicate = parser.predicate()?;
    parser.expect("<end>")?;
    Ok(predicate.node)
}

pub fn valid_label(s: &str, max: usize, extra: &str) -> bool {
    s.len() <= max
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

pub fn bind(program: &Program, input: &Value) -> Result<(Value, Vec<Scalar>)> {
    let values = bind_values(program, input)?;
    let ordered: Value = program
        .inputs
        .iter()
        .zip(&values)
        .map(|(field, value)| (field.name.clone(), json!(value)))
        .collect();
    let mut evidence = json!({"revision":input["revision"]});
    evidence["facts"] = ordered;
    Ok((evidence, values))
}

pub(crate) fn bind_values(program: &Program, input: &Value) -> Result<Vec<Scalar>> {
    let mut values = Vec::with_capacity(program.inputs.len() + program.beliefs.len());
    bind_into(program, input, &mut values)?;
    Ok(values)
}

// A Series can reuse its own scratch buffer. Failed binding may leave a
// partial prefix here, so callers only publish the values on success.
pub(crate) fn bind_into(program: &Program, input: &Value, values: &mut Vec<Scalar>) -> Result<()> {
    values.clear();
    let mut fields = input
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str(), v));
    let (revision, facts) = match (fields.next(), fields.next(), fields.next()) {
        (Some(("revision", r)), Some(("facts", f)), None)
        | (Some(("facts", f)), Some(("revision", r)), None) => (r, f),
        _ => {
            return Err(Diagnostic::new(
                "validation",
                "Expected only revision and facts",
            ));
        }
    };
    ensure(
        revision
            .as_str()
            .is_some_and(|s| valid_label(s, 80, "._/-")),
        "Invalid revision",
    )?;
    let facts = facts
        .as_object()
        .ok_or_else(|| Diagnostic::new("binding", "Expected a facts object"))?;
    // Normalized reports arrive in declaration order. Preserve lookup by
    // name and the same diagnostic order for all other permutations.
    let mut ordered = facts.iter();
    for Input { name, r#type } in &program.inputs {
        let v = ordered
            .next()
            .filter(|(key, _)| *key == name)
            .map(|(_, v)| v)
            .or_else(|| facts.get(name))
            .ok_or_else(|| Diagnostic::new("binding", format!("Missing input {name}")))?;
        let scalar = match r#type {
            Type::Bool => v.as_bool().map(Scalar::Bool),
            Type::Int => v
                .as_f64()
                .filter(|n| n.fract() == 0.0 && (0.0..=2147483647.0).contains(n))
                .map(|n| Scalar::Int(n as i32)),
        }
        .ok_or_else(|| {
            Diagnostic::new("binding", format!("Expected {} for {name}", r#type.label()))
        })?;
        values.push(scalar);
    }
    ensure(facts.len() == values.len(), "Unexpected input field")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_typed_programs() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../fixtures/legacy.json")).unwrap();
        for (i, plan) in fixture["plans"].as_array().unwrap().iter().enumerate() {
            let p = parse(fixture["records"][i]["source"].as_str().unwrap()).unwrap();
            assert_eq!(json!(p).to_string(), plan["program"].to_string());
            let evidence = &plan["snapshot"]["evidence"];
            assert_eq!(&bind(&p, evidence).unwrap().0, evidence);
        }
    }
}
