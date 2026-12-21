//! Parser for MEL statements (one `keyword ... ;` per statement).
//!
//! A statement has a keyword (first word), then any mix of options and
//! arguments. Options are words starting with `-`. Whether an option consumes
//! a value depends on whether it is a known flag; every other option consumes
//! the next token as its value (the next token is a value unless it is another
//! option or the end of the statement).

use crate::lexer::{Lexed, Token};

/// A single argument value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    String(String),
    /// Bare word (yes/no, cm, double3, ...).
    Word(String),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_str()),
            Value::Word(w) => Some(w.as_str()),
            Value::Number(_) => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Word(w) => w.parse::<f64>().ok(),
            _ => None,
        }
    }
}

/// A parsed MEL statement.
#[derive(Debug, Clone)]
pub struct Statement {
    pub keyword: String,
    /// Options as (name, optional value). Value is None for flag-like options.
    pub options: Vec<(String, Option<Value>)>,
    /// Arguments in source order.
    pub args: Vec<Value>,
    /// 1-based line where the statement starts.
    pub line: usize,
}

impl Statement {
    pub fn option(&self, name: &str) -> Option<&Value> {
        self.options
            .iter()
            .find(|(n, _)| n.as_str() == name)
            .and_then(|(_, v)| v.as_ref())
    }

    pub fn has_flag(&self, name: &str) -> bool {
        self.options
            .iter()
            .any(|(n, v)| n == name && v.is_none())
    }

    pub fn option_str(&self, name: &str) -> Option<String> {
        self.option(name).and_then(|v| v.as_str().map(String::from))
    }

    /// Return the first argument matching a set of value kinds, if any.
    pub fn first_arg_str(&self) -> Option<String> {
        self.args.first().and_then(|a| a.as_str().map(String::from))
    }
}

#[derive(Debug)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Options that never take a value. Everything else is treated as a
/// value-taking option.
const KNOWN_FLAGS: &[&str] = &[
    "-ne", "-add", "-w", "-na", "-r", "-dr", "-m", "-all", "-cl", "-q",
    "-unParent", "-inParent", "-ignoreRoot",
];

fn value_of(tok: &Token) -> Value {
    match tok {
        Token::Number(n) => Value::Number(*n),
        Token::String(s) => Value::String(s.clone()),
        Token::Word(w) => Value::Word(w.clone()),
        Token::Semi => unreachable!("semi consumed by parser"),
    }
}

fn is_option_token(tok: &Token) -> bool {
    matches!(tok, Token::Word(w) if w.starts_with('-'))
}

pub fn parse(tokens: Vec<Lexed>) -> Result<Vec<Statement>, ParseError> {
    let mut statements = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        let start = &tokens[i];
        let keyword = match &start.token {
            Token::Word(w) if !w.starts_with('-') => w.clone(),
            _ => {
                return Err(ParseError {
                    message: format!("expected a keyword, got {:?}", start.token),
                    line: start.line,
                })
            }
        };
        let line = start.line;
        i += 1;

        let mut options = Vec::new();
        let mut args = Vec::new();
        loop {
            if i >= tokens.len() {
                return Err(ParseError {
                    message: "unterminated statement (missing ';')".into(),
                    line,
                });
            }
            match &tokens[i].token {
                Token::Semi => {
                    i += 1;
                    break;
                }
                tok if is_option_token(tok) => {
                    let opt = match tok {
                        Token::Word(w) => w.clone(),
                        _ => unreachable!(),
                    };
                    let is_flag = KNOWN_FLAGS.iter().any(|f| *f == opt);
                    let next = tokens.get(i + 1);
                    let accepts_value = !is_flag
                        && next.is_some_and(|t| {
                            !matches!(t.token, Token::Semi) && !is_option_token(&t.token)
                        });
                    if accepts_value {
                        let next_tok = &tokens[i + 1].token;
                        options.push((opt, Some(value_of(next_tok))));
                        i += 2;
                    } else {
                        options.push((opt, None));
                        i += 1;
                    }
                }
                tok => {
                    args.push(value_of(tok));
                    i += 1;
                }
            }
        }

        statements.push(Statement {
            keyword,
            options,
            args,
            line,
        });
    }

    Ok(statements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn parse_one(input: &str) -> Statement {
        let tokens = lex(input).unwrap();
        let stmts = parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1, "expected exactly one statement");
        stmts.into_iter().next().unwrap()
    }

    #[test]
    fn parses_create_node() {
        let s = parse_one("createNode transform -n \"locator1\";");
        assert_eq!(s.keyword, "createNode");
        assert_eq!(s.args, vec![Value::Word("transform".into())]);
        assert_eq!(s.option_str("-n"), Some("locator1".into()));
    }

    #[test]
    fn parses_create_node_with_parent() {
        let s = parse_one("createNode locator -n \"locatorShape1\" -p \"locator1\";");
        assert_eq!(s.option_str("-n"), Some("locatorShape1".into()));
        assert_eq!(s.option_str("-p"), Some("locator1".into()));
        assert_eq!(s.args, vec![Value::Word("locator".into())]);
    }

    #[test]
    fn parses_set_attr_double3() {
        let s = parse_one("setAttr \".t\" -type \"double3\" 0 5 0;");
        assert_eq!(s.keyword, "setAttr");
        assert_eq!(s.args[0], Value::String(".t".into()));
        assert_eq!(s.option_str("-type"), Some("double3".into()));
        assert_eq!(s.args.len(), 4);
        assert_eq!(s.args[1], Value::Number(0.0));
        assert_eq!(s.args[2], Value::Number(5.0));
        assert_eq!(s.args[3], Value::Number(0.0));
    }

    #[test]
    fn parses_set_attr_keyable_flag() {
        let s = parse_one("setAttr -k off \".v\";");
        assert_eq!(s.option_str("-k"), Some("off".into()));
        assert_eq!(s.args, vec![Value::String(".v".into())]);
    }

    #[test]
    fn parses_requires_and_units() {
        let r = parse_one("requires maya \"2025\";");
        assert_eq!(r.args[0], Value::Word("maya".into()));
        assert_eq!(r.args[1], Value::String("2025".into()));
        let u = parse_one("currentUnit -l centimeter -a degree -t film;");
        assert_eq!(u.option_str("-l"), Some("centimeter".into()));
        assert_eq!(u.option_str("-a"), Some("degree".into()));
        assert_eq!(u.option_str("-t"), Some("film".into()));
    }

    #[test]
    fn parses_rename_uid() {
        let s = parse_one("rename -uid \"11111111-1111-1111-1111-111111111111\";");
        assert_eq!(s.option_str("-uid"), Some("11111111-1111-1111-1111-111111111111".into()));
    }
}
