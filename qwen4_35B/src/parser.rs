//! Parser for MEL statements.
//!
//! Each statement is `keyword [options|arguments] ;`. Options are words
//! starting with `-`; an option either stands alone (a flag) or consumes the
//! next token as its value. Everything that is not an option becomes an
//! argument. Whether an option consumes a value is decided by a small table
//! of known flag-only options plus the rule "a flag takes the next token as
//! its value unless that token is another flag or the statement end".

use crate::lexer::{Token, TokenWithLine};

/// A single value in a MEL statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Str(String),
    /// Bare word (`yes`, `off`, `cm`, `double3`, ...).
    Word(String),
}

impl Value {
    /// String view of the value (numbers are formatted).
    pub fn as_text(&self) -> String {
        match self {
            Value::Number(n) => n.to_string(),
            Value::Str(s) => s.clone(),
            Value::Word(w) => w.clone(),
        }
    }

    /// Borrow as `&str` when the value is string-like.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s.as_str()),
            Value::Word(w) => Some(w.as_str()),
            Value::Number(_) => None,
        }
    }

    /// Parse as f64 (words that look numeric are accepted).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Word(w) => w.parse::<f64>().ok(),
            Value::Str(_) => None,
        }
    }
}

/// One parsed MEL statement.
#[derive(Debug, Clone)]
pub struct Statement {
    /// First word of the statement (the MEL command).
    pub command: String,
    /// Options in source order: `(flag, Some(value))` or `(flag, None)`.
    pub options: Vec<(String, Option<Value>)>,
    /// Non-option tokens in source order.
    pub args: Vec<Value>,
    /// 1-based line where the statement starts.
    pub line: usize,
}

impl Statement {
    /// Value of an option, if it has one.
    pub fn option_value(&self, flag: &str) -> Option<&Value> {
        self.options
            .iter()
            .find(|(f, _)| f == flag)
            .and_then(|(_, v)| v.as_ref())
    }

    /// Value of an option as string.
    pub fn option_str(&self, flag: &str) -> Option<String> {
        self.option_value(flag).map(|v| v.as_text())
    }

    /// Whether a flag-only option is present.
    pub fn has_flag(&self, flag: &str) -> bool {
        self.options.iter().any(|(f, v)| f == flag && v.is_none())
    }
}

/// A parse failure.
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

/// Options that never consume a value (boolean flags), per the Maya ASCII
/// documentation. Anything else consumes the following token when it is not
/// another flag and not the end of the statement.
///
/// Note: `-s` and `-p` are deliberately *not* listed here. `-p` takes a parent
/// name in `createNode`, and `-s` takes a sub-value index in `setAttr`; the
/// "next token is another flag" rule already handles the flag-only cases
/// (`createNode ... -s -n ...`, `select -ne ...`).
const FLAG_ONLY: &[&str] = &[
    "-ne", "-add", "-w", "-na", "-r", "-dr", "-m", "-all", "-cl", "-q",
    "-unParent", "-inParent", "-ignoreRoot",
];

fn to_value(tok: &Token) -> Value {
    match tok {
        Token::Number(n) => Value::Number(*n),
        Token::Str(s) => Value::Str(s.clone()),
        Token::Word(w) => Value::Word(w.clone()),
        Token::Semi => unreachable!("Semi terminates statements, never a value"),
    }
}

fn is_flag(tok: &Token) -> bool {
    matches!(tok, Token::Word(w) if w.starts_with('-'))
}

/// Parse a token stream into statements. Each statement must end with `;`.
pub fn parse(tokens: Vec<TokenWithLine>) -> Result<Vec<Statement>, ParseError> {
    let mut statements = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        // keyword
        let (command, line) = match &tokens[i] {
            TokenWithLine { token: Token::Word(w), line } if !w.starts_with('-') => {
                (w.clone(), *line)
            }
            other => {
                return Err(ParseError {
                    message: format!("expected command keyword, got {:?}", other.token),
                    line: other.line,
                })
            }
        };
        i += 1;

        let mut options: Vec<(String, Option<Value>)> = Vec::new();
        let mut args: Vec<Value> = Vec::new();

        loop {
            if i >= tokens.len() {
                return Err(ParseError {
                    message: "unterminated statement (missing ';')".into(),
                    line,
                });
            }
            let tw = &tokens[i];
            match &tw.token {
                Token::Semi => {
                    i += 1;
                    break;
                }
                t if is_flag(t) => {
                    let flag = match t {
                        Token::Word(w) => w.clone(),
                        _ => unreachable!(),
                    };
                    let takes_value = !FLAG_ONLY.contains(&flag.as_str())
                        && tokens
                            .get(i + 1)
                            .is_some_and(|n| !matches!(n.token, Token::Semi) && !is_flag(&n.token));
                    if takes_value {
                        options.push((flag, Some(to_value(&tokens[i + 1].token))));
                        i += 2;
                    } else {
                        options.push((flag, None));
                        i += 1;
                    }
                }
                t => {
                    args.push(to_value(t));
                    i += 1;
                }
            }
        }

        statements.push(Statement { command, options, args, line });
    }

    Ok(statements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn one(input: &str) -> Statement {
        let stmts = parse(lex(input).unwrap()).unwrap();
        assert_eq!(stmts.len(), 1);
        stmts.into_iter().next().unwrap()
    }

    #[test]
    fn create_node() {
        let s = one("createNode transform -n \"locator1\";");
        assert_eq!(s.command, "createNode");
        assert_eq!(s.args, vec![Value::Word("transform".into())]);
        assert_eq!(s.option_str("-n").as_deref(), Some("locator1"));
    }

    #[test]
    fn create_node_parent_and_flag() {
        let s = one("createNode locator -n \"locatorShape1\" -p \"locator1\" -s;");
        assert_eq!(s.option_str("-p").as_deref(), Some("locator1"));
        assert!(s.has_flag("-s"));
    }

    #[test]
    fn set_attr_typed() {
        let s = one("setAttr \".t\" -type \"double3\" 0 5 0;");
        assert_eq!(s.args[0], Value::Str(".t".into()));
        assert_eq!(s.option_str("-type").as_deref(), Some("double3"));
        assert_eq!(s.args.len(), 4);
        assert_eq!(s.args[1], Value::Number(0.0));
        assert_eq!(s.args[2], Value::Number(5.0));
    }

    #[test]
    fn set_attr_keyable() {
        let s = one("setAttr -k off \".v\";");
        assert_eq!(s.option_str("-k").as_deref(), Some("off"));
        assert_eq!(s.args, vec![Value::Str(".v".into())]);
    }

    #[test]
    fn requires_and_current_unit() {
        let r = one("requires maya \"2025\";");
        assert_eq!(r.command, "requires");
        assert_eq!(r.args[0], Value::Word("maya".into()));
        let u = one("currentUnit -l centimeter -a degree -t film;");
        assert_eq!(u.option_str("-l").as_deref(), Some("centimeter"));
        assert_eq!(u.option_str("-a").as_deref(), Some("degree"));
        assert_eq!(u.option_str("-t").as_deref(), Some("film"));
    }

    #[test]
    fn rename_uid() {
        let s = one("rename -uid \"11111111-1111-1111-1111-111111111111\";");
        assert_eq!(
            s.option_str("-uid").as_deref(),
            Some("11111111-1111-1111-1111-111111111111")
        );
    }

    #[test]
    fn multiple_statements() {
        let stmts = parse(
            lex("requires maya \"2025\"; currentUnit -l cm; createNode transform;")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(stmts.len(), 3);
    }

    #[test]
    fn unterminated_errors() {
        assert!(parse(lex("createNode transform").unwrap()).is_err());
    }
}