//! Tokenizer for MEL / Maya ASCII files.
//!
//! A MEL statement is: `keyword [options] [arguments] ;`.
//! Comments are `//` to end-of-line or `/* ... */` blocks. Strings are
//! double-quoted with C-style escapes. Numbers are floating point.
//! Everything else (flags like `-n`, bare names like `yes`, `transform`)
//! is a "word".

/// One token produced by the lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// Bare word: keyword, flag (`-n`), node type, `yes`/`off`, ...
    Word(String),
    /// Numeric literal (MEL collapses all numerics to double).
    Number(f64),
    /// Double-quoted string with escapes resolved.
    Str(String),
    /// Statement terminator `;`.
    Semi,
}

/// A token together with the 1-based source line it begins on.
#[derive(Debug, Clone, PartialEq)]
pub struct TokenWithLine {
    pub token: Token,
    pub line: usize,
}

/// A lexing failure (unterminated string or comment).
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

impl std::error::Error for LexError {}

fn is_word_char(c: char) -> bool {
    // Delimiters: whitespace, `;`, quotes. `/` is handled by comment logic
    // first, so it can also end a word (e.g. a path like `a/b` would be
    // split, but MEL paths in files are quoted anyway).
    !c.is_whitespace() && c != ';' && c != '"' && c != '/'
}

fn is_digit(c: &char) -> bool {
    c.is_ascii_digit()
}

/// True when the char at `chars[i]` can start a numeric literal.
fn number_start(chars: &[char], i: usize) -> bool {
    let c = chars[i];
    if is_digit(&c) {
        return true;
    }
    if c == '.' {
        return chars.get(i + 1).is_some_and(is_digit);
    }
    // Signed number: -1.5, +2e3
    if c == '-' || c == '+' {
        let n = chars.get(i + 1).copied().unwrap_or(' ');
        return is_digit(&n) || (n == '.' && chars.get(i + 2).is_some_and(is_digit));
    }
    false
}

fn is_number_char(c: char) -> bool {
    is_digit(&c) || matches!(c, '.' | 'e' | 'E' | '+' | '-')
}

/// Lex `input` into tokens. Only fails on unterminated strings/comments or
/// a stray character that cannot begin any token.
pub fn lex(input: &str) -> Result<Vec<TokenWithLine>, LexError> {
    let chars: Vec<char> = input.chars().collect();
    let mut out: Vec<TokenWithLine> = Vec::new();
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

        // `//` line comment
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // `/* */` block comment
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let start = line;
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
                return Err(LexError { message: "unterminated /* comment".into(), line: start });
            }
            continue;
        }

        // `;`
        if c == ';' {
            out.push(TokenWithLine { token: Token::Semi, line });
            i += 1;
            continue;
        }

        // "string"
        if c == '"' {
            let start = line;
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
                    let e = chars[i + 1];
                    match e {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        '0' => s.push('\0'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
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
                return Err(LexError { message: "unterminated string".into(), line: start });
            }
            out.push(TokenWithLine { token: Token::Str(s), line: start });
            continue;
        }

        // number?
        if number_start(&chars, i) {
            let start = i;
            while i < chars.len() && is_number_char(chars[i]) {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            match text.parse::<f64>() {
                Ok(n) => out.push(TokenWithLine { token: Token::Number(n), line }),
                Err(_) => {
                    return Err(LexError { message: format!("invalid number '{}'", text), line });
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
            return Err(LexError {
                message: format!("unexpected character '{}'", chars[i]),
                line,
            });
        }
        let w: String = chars[start..i].iter().collect();
        out.push(TokenWithLine { token: Token::Word(w), line });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_create_node() {
        let t = lex("createNode transform -n \"locator1\";").unwrap();
        assert_eq!(t.len(), 5);
        assert_eq!(t[0].token, Token::Word("createNode".into()));
        assert_eq!(t[1].token, Token::Word("transform".into()));
        assert_eq!(t[2].token, Token::Word("-n".into()));
        assert_eq!(t[3].token, Token::Str("locator1".into()));
        assert_eq!(t[4].token, Token::Semi);
    }

    #[test]
    fn skips_line_and_block_comments() {
        let src = "// header\n/* block\n   comment */ requires maya \"2025\"; // tail";
        let t = lex(src).unwrap();
        assert_eq!(t[0].token, Token::Word("requires".into()));
        assert_eq!(t[3].token, Token::Semi);
    }

    #[test]
    fn lexes_numbers_and_negatives() {
        let t = lex("0 5 0 -20.738 1.2e-015 +3.0").unwrap();
        assert_eq!(t.len(), 6);
        assert!(matches!(t[0].token, Token::Number(n) if n == 0.0));
        assert!(matches!(t[3].token, Token::Number(n) if (n + 20.738).abs() < 1e-9));
        assert!(matches!(t[4].token, Token::Number(n) if (n - 1.2e-015).abs() < 1e-20));
        assert!(matches!(t[5].token, Token::Number(n) if (n - 3.0).abs() < 1e-12));
    }

    #[test]
    fn string_escapes() {
        let t = lex("\"a\\nb\\\"c\"").unwrap();
        assert_eq!(t[0].token, Token::Str("a\nb\"c".into()));
    }

    #[test]
    fn unterminated_string_errors() {
        assert!(lex("\"oops").is_err());
        assert!(lex("/* nope").is_err());
    }
}