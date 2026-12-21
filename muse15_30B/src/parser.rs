//! Statement parser: keyword + options/arguments, ended by `;`.
//!
//! Options are `-flag` (boolean, e.g. `-s`, `-na`) or `-opt value`
//! (e.g. `-n "name"`, `-type "double3"`). Whether a flag takes a value
//! is decided by [`VALUE_FLAGS`]; unknown flags greedily take one
//! following value so unknown commands still parse into a sane shape.

use crate::lexer::{Lexed, Token};

#[derive(Debug, Clone, PartialEq)]
pub enum ArgValue {
    Word(String),
    Str(String),
    Num(f64),
}

impl ArgValue {
    /// Text form for word/string values; numbers are not textual.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            ArgValue::Word(w) | ArgValue::Str(w) => Some(w),
            ArgValue::Num(_) => None,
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

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Option { flag: String, value: Option<ArgValue> },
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
            Arg::Positional(v) => Some(v),
            Arg::Option { .. } => None,
        }
    }
}

/// Flags that never take a value (checked first, by bare name).
/// Flags that never take a value (checked first, by bare name).
/// Note: `-s` is deliberately *not* here — it is boolean for
/// `createNode` but takes a sub-value for `setAttr`; the parser only
/// consumes a following value when one is present and is not a flag,
/// so both forms parse correctly.
const BOOLEAN_FLAGS: &[&str] = &["r", "dr", "w", "add", "na", "ne", "an", "ls"];

/// Flags known to take exactly one value. Unknown flags are treated
/// the same way (one following value, if any).
const VALUE_FLAGS: &[&str] = &[
    "n", "p", "type", "k", "uid", "l", "a", "t", "rpr", "ns", "sn", "ln",
    "at", "dv", "min", "max", "dc", "st", "en", "fn", "sv", "o", "c", "b",
    "g", "e", "i", "u", "v", "d", "f", "s",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub keyword: String,
    pub args: Vec<Arg>,
    pub line: usize,
}

impl Statement {
    pub fn positionals(&self) -> Vec<&ArgValue> {
        self.args.iter().filter_map(Arg::positional).collect()
    }
    pub fn first_positional_text(&self) -> Option<String> {
        self.positionals().into_iter().next().and_then(|v| v.as_text().map(str::to_owned))
    }
    pub fn has_flag(&self, flag: &str) -> bool {
        self.args.iter().any(|a| a.flag() == Some(flag))
    }
    /// Value of `-flag`, if present and valued (text form).
    pub fn option_text(&self, flag: &str) -> Option<String> {
        self.args.iter().find_map(|a| match a {
            Arg::Option { flag: f, value: Some(v) } if f == flag => v.as_text().map(str::to_owned),
            _ => None,
        })
    }
    pub fn option_value(&self, flag: &str) -> Option<&ArgValue> {
        self.args.iter().find_map(|a| match a {
            Arg::Option { flag: f, value } if f == flag => value.as_ref(),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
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

fn value_of(tok: &Token) -> Option<ArgValue> {
    match tok {
        Token::Word(w) => Some(ArgValue::Word(w.clone())),
        Token::String(s) => Some(ArgValue::Str(s.clone())),
        Token::Number(n) => Some(ArgValue::Num(*n)),
        Token::Semi => None,
    }
}

fn flag_takes_value(flag: &str) -> bool {
    let name = flag.trim_start_matches('-');
    // Known value flags and unknown flags may take a value; the
    // parse loop only consumes one if it is not itself a flag.
    VALUE_FLAGS.contains(&name) || !BOOLEAN_FLAGS.contains(&name)
}

/// Can `tok` be consumed as an option's value? A following `-flag`
/// word is never a value (this is what keeps `-m -sn` from eating
/// the `-sn` flag).
fn is_option_value(tok: &Token) -> bool {
    match tok {
        Token::String(_) | Token::Number(_) => true,
        Token::Word(w) => !w.starts_with('-'),
        Token::Semi => false,
    }
}

pub fn parse(tokens: &[Lexed]) -> Result<Vec<Statement>, ParseError> {
    let mut stmts = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let start = &tokens[i];
        let keyword = match &start.token {
            Token::Word(w) => w.clone(),
            other => {
                return Err(ParseError {
                    line: start.line,
                    message: format!("expected a command keyword, got {other:?}"),
                })
            }
        };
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
                Token::Word(w) if w.starts_with('-') && w.len() > 1 => {
                    let flag = w.clone();
                    i += 1;
                    let value = if flag_takes_value(&flag) {
                        match tokens.get(i) {
                            Some(t) if is_option_value(&t.token) => {
                                let v = value_of(&t.token).unwrap();
                                i += 1;
                                Some(v)
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };
                    args.push(Arg::Option { flag, value });
                }
                tok => {
                    if let Some(v) = value_of(tok) {
                        args.push(Arg::Positional(v));
                    }
                    i += 1;
                }
            }
        }
        if !terminated {
            return Err(ParseError {
                line: start.line,
                message: format!("unterminated statement '{keyword}' (missing ';')"),
            });
        }
        stmts.push(Statement { keyword, args, line: start.line });
    }
    Ok(stmts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;
    #[test]
    fn locator_statements() {
        let stmts = parse(&lex(
            "requires maya \"2025\";\ncurrentUnit -l centimeter -a degree -t film;\ncreateNode transform -n \"locator1\";\nrename -uid \"abc\";\nsetAttr \".t\" -type \"double3\" 0 5 0;\nsetAttr -k off \".v\";",
        ).unwrap()).unwrap();
        assert_eq!(stmts.len(), 6);
        assert_eq!(stmts[0].first_positional_text().unwrap(), "maya");
        assert_eq!(stmts[1].option_text("-l").unwrap(), "centimeter");
        assert_eq!(stmts[2].option_text("-n").unwrap(), "locator1");
        assert_eq!(stmts[3].option_text("-uid").unwrap(), "abc");
        let pos = stmts[4].positionals();
        assert_eq!(pos[0].as_text().unwrap(), ".t");
        assert_eq!(pos[1].as_f64().unwrap(), 0.0);
        assert_eq!(pos[3].as_f64().unwrap(), 0.0);
        assert_eq!(stmts[5].option_text("-k").unwrap(), "off");
        assert_eq!(stmts[5].positionals().len(), 1);
    }
}
