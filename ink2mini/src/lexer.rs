//! Tokenizer for MEL / Maya ASCII files.
//!
//! MEL statements are made up of a keyword, then options (`-flag`, `-opt value`)
//! and arguments, terminated by `;`. Comments are either `//` line comments or
//! `/* ... */` block comments. Strings are double-quoted with escape sequences.

/// A single lexed token.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// Bare word: keyword, option (`-n`), attribute-ish name, `yes`, `off`, ...
    Word(String),
    /// Numeric literal (parsed as f64; MEL collapses all numerics to doubles).
    Number(f64),
    /// Double-quoted string (escapes already processed).
    String(String),
    /// Statement terminator.
    Semi,
}

/// A token with the 1-based line it starts on.
#[derive(Debug, Clone, PartialEq)]
pub struct Lexed {
    pub token: Token,
    pub line: usize,
}

#[derive(Debug)]
pub struct LexError {
    pub message: String,
    pub line: usize,
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// Anything that is not whitespace, a statement terminator or quote is part
/// of a "word". This keeps the parser lenient enough to tolerate MEL
/// expressions (parentheses, backticks, arithmetic, ...) in files the
/// documented-subset loader doesn't understand; those statements parse
/// generically and are reported per-statement.
fn is_word_char(c: char) -> bool {
    !c.is_whitespace() && c != ';' && c != '"' && c != '/'
}

fn is_number_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')
}

/// Lex `input` into tokens. Never fails on valid input; returns `LexError` for
/// unterminated strings or comments.
pub fn lex(input: &str) -> Result<Vec<Lexed>, LexError> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens: Vec<Lexed> = Vec::new();
    let mut line = 1usize;
    let mut i = 0usize;

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // // line comment
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // /* block comment */
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let start_line = line;
            i += 2;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    i += 2;
                    closed = true;
                    break;
                }
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            if !closed {
                return Err(LexError {
                    message: "unterminated /* comment".into(),
                    line: start_line,
                });
            }
            continue;
        }
        // ;
        if c == ';' {
            tokens.push(Lexed { token: Token::Semi, line });
            i += 1;
            continue;
        }
        // "string"
        if c == '"' {
            let start_line = line;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                if ch == '\n' {
                    line += 1;
                }
                if ch == '\\' && i + 1 < chars.len() {
                    let esc = chars[i + 1];
                    match esc {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
                        '0' => s.push('\0'),
                        other => {
                            s.push('\\');
                            s.push(other);
                        }
                    }
                    i += 2;
                    continue;
                }
                s.push(ch);
                i += 1;
            }
            if !closed {
                return Err(LexError {
                    message: "unterminated string".into(),
                    line: start_line,
                });
            }
            tokens.push(Lexed { token: Token::String(s), line: start_line });
            continue;
        }
        // number?
        let mut is_number_start = c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()));
        if (c == '-' || c == '+')
            && i + 1 < chars.len()
        {
            let n = chars[i + 1];
            is_number_start = n.is_ascii_digit()
                || (n == '.' && chars.get(i + 2).is_some_and(|n2| n2.is_ascii_digit()));
        }
        if is_number_start {
            let start = i;
            while i < chars.len() && is_number_char(chars[i]) {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            match text.parse::<f64>() {
                Ok(n) => {
                    tokens.push(Lexed { token: Token::Number(n), line });
                }
                Err(_) => {
                    return Err(LexError {
                        message: format!("invalid number '{}'", text),
                        line,
                    });
                }
            }
            continue;
        }
        // bare word
        let start = i;
        while i < chars.len() && is_word_char(chars[i]) {
            i += 1;
        }
        if i == start {
            // stray character
            return Err(LexError {
                message: format!("unexpected character '{}'", chars[i]),
                line,
            });
        }
        let w: String = chars[start..i].iter().collect();
        tokens.push(Lexed { token: Token::Word(w), line });
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(tokens: &[Lexed]) -> Vec<&Token> {
        tokens.iter().map(|t| &t.token).collect()
    }

    #[test]
    fn lexes_simple_statement() {
        let tokens = lex("createNode transform -n \"locator1\";").unwrap();
        let toks = words(&tokens);
        assert!(matches!(&toks[0], Token::Word(w) if w == "createNode"));
        assert!(matches!(&toks[1], Token::Word(w) if w == "transform"));
        assert!(matches!(&toks[2], Token::Word(w) if w == "-n"));
        assert!(matches!(&toks[3], Token::String(s) if s == "locator1"));
        assert!(matches!(&toks[4], Token::Semi));
    }

    #[test]
    fn skips_comments() {
        let tokens = lex("// hello\n/* multi\nline */ requires maya \"2025\"; // trailing").unwrap();
        let toks = words(&tokens);
        assert!(matches!(&toks[0], Token::Word(w) if w == "requires"));
        assert!(matches!(&toks[3], Token::Semi));
    }

    #[test]
    fn lexes_numbers() {
        let tokens = lex("0 5 0 -1.5e-015 1.5e+2").unwrap();
        assert_eq!(tokens.len(), 5);
        assert!(matches!(tokens[0].token, Token::Number(n) if n == 0.0));
        assert!(matches!(tokens[1].token, Token::Number(n) if n == 5.0));
        assert!(matches!(tokens[3].token, Token::Number(n) if (n + 1.5e-015).abs() < 1e-20));
        assert!(matches!(tokens[4].token, Token::Number(n) if (n - 150.0).abs() < 1e-12));
    }
}
