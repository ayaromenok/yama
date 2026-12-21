//! Parser for MEL statements.
//!
//! A statement is a command keyword followed by options and positional
//! arguments, and must end in `;`.  Option arity is command-aware where MEL
//! uses the same spelling for a flag and a value option (for example,
//! `createNode -s` versus `setAttr -s 4`).

use crate::lexer::{Lexed, Token};

/// A literal argument value.
#[derive(Debug, Clone, PartialEq)]
pub enum ArgValue {
    Word(String),
    Str(String),
    Num(f64),
}

/// Short alias for clients that prefer `Value`.
pub type Value = ArgValue;

impl ArgValue {
    /// Text for word and string literals. Numbers use [`ArgValue::to_text`].
    pub fn as_text(&self) -> Option<&str> {
        match self {
            ArgValue::Word(w) | ArgValue::Str(w) => Some(w),
            ArgValue::Num(_) => None,
        }
    }

    /// Return a printable representation of any literal.
    pub fn to_text(&self) -> String {
        match self {
            ArgValue::Word(w) | ArgValue::Str(w) => w.clone(),
            ArgValue::Num(n) => n.to_string(),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            ArgValue::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(self, ArgValue::Num(_))
    }
}

/// One option or positional argument in a statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Option {
        /// The option as written, including its leading dash.
        flag: String,
        value: Option<ArgValue>,
    },
    Positional(ArgValue),
}

impl Arg {
    pub fn flag(&self) -> Option<&str> {
        match self {
            Arg::Option { flag, .. } => Some(flag),
            Arg::Positional(_) => None,
        }
    }

    pub fn positional(&self) -> Option<&ArgValue> {
        match self {
            Arg::Positional(value) => Some(value),
            Arg::Option { .. } => None,
        }
    }
}

/// A parsed MEL statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub keyword: String,
    pub args: Vec<Arg>,
    /// 1-based line on which the statement starts.
    pub line: usize,
}

fn normalized_flag(name: &str) -> &str {
    name.trim_start_matches('-')
}

impl Statement {
    pub fn positionals(&self) -> Vec<&ArgValue> {
        self.args.iter().filter_map(Arg::positional).collect()
    }

    pub fn first_positional_text(&self) -> Option<String> {
        self.positionals()
            .into_iter()
            .next()
            .and_then(|value| value.as_text().map(str::to_owned))
    }

    /// Whether an option with this name occurs in the statement.
    pub fn has_flag(&self, flag: &str) -> bool {
        let wanted = normalized_flag(flag);
        self.args.iter().any(|arg| {
            arg.flag()
                .is_some_and(|actual| normalized_flag(actual) == wanted)
        })
    }

    /// Whether a valueless option with this name occurs in the statement.
    pub fn is_flag(&self, flag: &str) -> bool {
        let wanted = normalized_flag(flag);
        self.args.iter().any(|arg| match arg {
            Arg::Option { flag, value: None } => normalized_flag(flag) == wanted,
            _ => false,
        })
    }

    pub fn option_value(&self, flag: &str) -> Option<&ArgValue> {
        let wanted = normalized_flag(flag);
        self.args.iter().find_map(|arg| match arg {
            Arg::Option {
                flag,
                value: Some(value),
            } if normalized_flag(flag) == wanted => Some(value),
            _ => None,
        })
    }

    pub fn option_text(&self, flag: &str) -> Option<String> {
        self.option_value(flag)
            .and_then(|value| value.as_text().map(str::to_owned))
    }
}

/// A parse error with the line on which the statement started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

// Flags which never consume a value for commands without a more specific
// entry below. This list is intentionally small; unknown options default to
// taking one value so that generic, unsupported statements remain parseable.
const BOOLEAN_FLAGS: &[&str] = &[
    "r",
    "dr",
    "w",
    "add",
    "na",
    "ne",
    "an",
    "ls",
    "m",
    "all",
    "cl",
    "q",
    "unParent",
    "inParent",
    "ignoreRoot",
];

fn option_takes_value(command: &str, flag: &str) -> bool {
    let name = normalized_flag(flag);
    match command {
        "createNode" => match name {
            "n" | "p" => true,
            "s" => false,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "setAttr" => match name {
            "k" | "type" | "s" => true,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "currentUnit" => match name {
            "l" | "a" | "t" | "f" => true,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "rename" => match name {
            "uid" | "n" => true,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "file" => match name {
            "r" | "dr" => false,
            "rpr" | "ns" => true,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "parent" => match name {
            "w" | "add" => false,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "select" => match name {
            "ne" | "cl" | "hi" | "ls" => false,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        "connectAttr" | "disconnectAttr" => match name {
            "na" | "f" => false,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        // addAttr has many value options (-sn, -ln, -at, -min, -max, ...).
        // -m is the boolean multi-use flag.
        "addAttr" => match name {
            "m" => false,
            _ => !BOOLEAN_FLAGS.contains(&name),
        },
        _ => !BOOLEAN_FLAGS.contains(&name),
    }
}

fn value_of(token: &Token) -> Option<ArgValue> {
    match token {
        Token::Word(word) => Some(ArgValue::Word(word.clone())),
        Token::String(string) => Some(ArgValue::Str(string.clone())),
        Token::Number(number) => Some(ArgValue::Num(*number)),
        Token::Semi => None,
    }
}

fn is_option_value(token: &Token) -> bool {
    match token {
        Token::String(_) | Token::Number(_) => true,
        Token::Word(word) => !word.starts_with('-'),
        Token::Semi => false,
    }
}

/// Parse a token stream into statements.
///
/// Both `Vec<Lexed>` and borrowed slices are accepted through `AsRef`, which
/// keeps the API convenient for lexers and callers holding token vectors.
pub fn parse(tokens: impl AsRef<[Lexed]>) -> Result<Vec<Statement>, ParseError> {
    let tokens = tokens.as_ref();
    let mut statements = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        // Empty statements are harmless and are common after comments.
        if matches!(tokens[i].token, Token::Semi) {
            i += 1;
            continue;
        }

        let start = &tokens[i];
        let keyword = match &start.token {
            Token::Word(word) if !word.starts_with('-') => word.clone(),
            other => {
                return Err(ParseError {
                    line: start.line,
                    message: format!("expected a command keyword, got {other:?}"),
                });
            }
        };
        let statement_line = start.line;
        i += 1;
        let mut args = Vec::new();
        let mut terminated = false;

        while i < tokens.len() {
            match &tokens[i].token {
                Token::Semi => {
                    i += 1;
                    terminated = true;
                    break;
                }
                Token::Word(word) if word.starts_with('-') && word.len() > 1 => {
                    let flag = word.clone();
                    i += 1;
                    let value = if option_takes_value(&keyword, &flag) {
                        match tokens.get(i) {
                            Some(next) if is_option_value(&next.token) => {
                                let value = value_of(&next.token).expect("non-semicolon value");
                                i += 1;
                                Some(value)
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };
                    args.push(Arg::Option { flag, value });
                }
                token => {
                    if let Some(value) = value_of(token) {
                        args.push(Arg::Positional(value));
                    }
                    i += 1;
                }
            }
        }

        if !terminated {
            return Err(ParseError {
                line: statement_line,
                message: format!("unterminated statement '{keyword}' (missing ';')"),
            });
        }
        statements.push(Statement {
            keyword,
            args,
            line: statement_line,
        });
    }

    Ok(statements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    #[test]
    fn parses_the_locator_commands() {
        let source = concat!(
            "requires maya \"2025\";\n",
            "currentUnit -l centimeter -a degree -t film;\n",
            "createNode transform -n \"locator1\";\n",
            "rename -uid \"abc\";\n",
            "setAttr \".t\" -type \"double3\" 0 5 0;\n",
            "setAttr -k off \".v\";",
        );
        let statements = parse(lex(source).unwrap()).unwrap();
        assert_eq!(statements.len(), 6);
        assert_eq!(
            statements[0].first_positional_text().as_deref(),
            Some("maya")
        );
        assert_eq!(
            statements[1].option_text("-l").as_deref(),
            Some("centimeter")
        );
        assert_eq!(statements[2].option_text("n").as_deref(), Some("locator1"));
        assert_eq!(statements[3].option_text("-uid").as_deref(), Some("abc"));
        let values = statements[4].positionals();
        assert_eq!(values[0].as_text(), Some(".t"));
        assert_eq!(values[1].as_f64(), Some(0.0));
        assert_eq!(values[3].as_f64(), Some(0.0));
        assert_eq!(statements[5].option_text("k").as_deref(), Some("off"));
        assert_eq!(statements[5].positionals().len(), 1);
    }

    #[test]
    fn distinguishes_context_sensitive_flags() {
        let statements = parse(lex(
            "createNode transform -s -n \"x\"; setAttr -s 4 \".iog[0].og\"; parent -w -add \"x\";",
        ).unwrap()).unwrap();
        assert!(statements[0].is_flag("-s"));
        assert_eq!(
            statements[1].option_value("-s").unwrap().as_f64(),
            Some(4.0)
        );
        assert!(statements[2].is_flag("-w"));
        assert!(statements[2].is_flag("-add"));
    }

    #[test]
    fn rejects_missing_terminator() {
        let error = parse(lex("createNode transform -n \"x\"").unwrap()).unwrap_err();
        assert!(error.message.contains("missing ';'"));
    }
}
