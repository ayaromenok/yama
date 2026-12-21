//! Tokenizer for MEL and Maya ASCII source.
//!
//! The lexer understands `//` and `/* ... */` comments, quoted strings with
//! backslash escapes, signed/decimal/exponent numbers, bare words (including
//! options such as `-n`), and the semicolon statement terminator.

/// A single lexical token.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// A bare word: a command, option, name, `yes`, `off`, and so on.
    Word(String),
    /// A numeric literal. MEL treats numeric values as doubles.
    Number(f64),
    /// A double-quoted string, with escapes resolved.
    String(String),
    /// The `;` statement terminator.
    Semi,
}

/// A token and its 1-based source line.
#[derive(Debug, Clone, PartialEq)]
pub struct Lexed {
    pub token: Token,
    pub line: usize,
}

/// Backwards-friendly name for a token with source location.
pub type TokenWithLine = Lexed;

/// A lexical error, such as an unterminated string or comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for LexError {}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

fn number_start(chars: &[char], i: usize) -> bool {
    match chars.get(i) {
        Some(c) if is_digit(*c) => true,
        Some('.') => chars.get(i + 1).is_some_and(|c| is_digit(*c)),
        Some('-' | '+') => match chars.get(i + 1) {
            Some(c) if is_digit(*c) => true,
            Some('.') => chars.get(i + 2).is_some_and(|c| is_digit(*c)),
            _ => false,
        },
        _ => false,
    }
}

/// Scan one numeric literal and return the first character after it.
///
/// The grammar is deliberately small but accepts the forms emitted by Maya:
/// `1`, `-2.5`, `.5`, `1.2e-015`, and `+4E+2`.
fn scan_number(chars: &[char], start: usize) -> Result<(f64, usize), String> {
    let mut i = start;
    if matches!(chars.get(i), Some('-' | '+')) {
        i += 1;
    }

    let mut digits = 0usize;
    while chars.get(i).is_some_and(|c| is_digit(*c)) {
        digits += 1;
        i += 1;
    }
    if chars.get(i) == Some(&'.') {
        i += 1;
        while chars.get(i).is_some_and(|c| is_digit(*c)) {
            digits += 1;
            i += 1;
        }
    }
    if digits == 0 {
        return Err("invalid number".into());
    }

    if matches!(chars.get(i), Some('e' | 'E')) {
        i += 1;
        if matches!(chars.get(i), Some('-' | '+')) {
            i += 1;
        }
        let exponent_start = i;
        while chars.get(i).is_some_and(|c| is_digit(*c)) {
            i += 1;
        }
        if i == exponent_start {
            return Err("invalid number: exponent has no digits".into());
        }
    }

    // Do not silently split malformed literals such as `1.2.3` or `1e` into
    // several unrelated tokens.
    if chars
        .get(i)
        .is_some_and(|c| *c == '.' || c.is_ascii_alphabetic())
    {
        while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], ';' | '"') {
            i += 1;
        }
        let text: String = chars[start..i].iter().collect();
        return Err(format!("invalid number '{text}'"));
    }

    let text: String = chars[start..i].iter().collect();
    let value = text
        .parse::<f64>()
        .map_err(|_| format!("invalid number '{text}'"))?;
    Ok((value, i))
}

/// Lex `input` into tokens.
pub fn lex(input: &str) -> Result<Vec<Lexed>, LexError> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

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

        // C++-style comment.
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // C-style comment.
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
                    line: start_line,
                    message: "unterminated /* comment".into(),
                });
            }
            continue;
        }

        if c == ';' {
            tokens.push(Lexed {
                token: Token::Semi,
                line,
            });
            i += 1;
            continue;
        }

        if c == '"' {
            let start_line = line;
            i += 1;
            let mut value = String::new();
            let mut closed = false;
            while i < chars.len() {
                match chars[i] {
                    '"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    '\\' if i + 1 < chars.len() => {
                        let escaped = chars[i + 1];
                        match escaped {
                            'n' => value.push('\n'),
                            't' => value.push('\t'),
                            'r' => value.push('\r'),
                            '0' => value.push('\0'),
                            '\\' => value.push('\\'),
                            '"' => value.push('"'),
                            // Preserve unknown escapes rather than losing a
                            // backslash from a path or other user string.
                            other => {
                                value.push('\\');
                                value.push(other);
                            }
                        }
                        i += 2;
                    }
                    '\\' => {
                        value.push('\\');
                        i += 1;
                    }
                    '\n' => {
                        line += 1;
                        value.push('\n');
                        i += 1;
                    }
                    other => {
                        value.push(other);
                        i += 1;
                    }
                }
            }
            if !closed {
                return Err(LexError {
                    line: start_line,
                    message: "unterminated string".into(),
                });
            }
            tokens.push(Lexed {
                token: Token::String(value),
                line: start_line,
            });
            continue;
        }

        if number_start(&chars, i) {
            let start_line = line;
            match scan_number(&chars, i) {
                Ok((value, next)) => {
                    tokens.push(Lexed {
                        token: Token::Number(value),
                        line: start_line,
                    });
                    i = next;
                }
                Err(message) => {
                    return Err(LexError {
                        line: start_line,
                        message,
                    });
                }
            }
            continue;
        }

        // A bare word ends at whitespace, a quote, a semicolon, or the start
        // of a comment. Slashes in ordinary words/paths are retained.
        let start = i;
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_whitespace() || matches!(ch, ';' | '"') {
                break;
            }
            if ch == '/' && matches!(chars.get(i + 1), Some('/' | '*')) {
                break;
            }
            i += 1;
        }
        if i == start {
            // A lone slash is not a comment; consume it as a word.
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        tokens.push(Lexed {
            token: Token::Word(word),
            line,
        });
    }

    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(source: &str) -> Vec<Token> {
        lex(source).unwrap().into_iter().map(|t| t.token).collect()
    }

    #[test]
    fn handles_comments_strings_numbers_and_flags() {
        assert_eq!(
            tokens("// header\ncreateNode transform -n \"loc 1\"; /* x\ny */ setAttr \".t\" -type \"double3\" 0 -5 1.2e-015;"),
            vec![
                Token::Word("createNode".into()),
                Token::Word("transform".into()),
                Token::Word("-n".into()),
                Token::String("loc 1".into()),
                Token::Semi,
                Token::Word("setAttr".into()),
                Token::String(".t".into()),
                Token::Word("-type".into()),
                Token::String("double3".into()),
                Token::Number(0.0),
                Token::Number(-5.0),
                Token::Number(1.2e-15),
                Token::Semi,
            ]
        );
    }

    #[test]
    fn signed_numbers_are_not_options() {
        assert_eq!(
            tokens("setAttr \".r\" -20.5 +.5;"),
            vec![
                Token::Word("setAttr".into()),
                Token::String(".r".into()),
                Token::Number(-20.5),
                Token::Number(0.5),
                Token::Semi,
            ]
        );
    }

    #[test]
    fn reports_unterminated_constructs() {
        assert!(lex("x \"abc").is_err());
        assert!(lex("x /* abc").is_err());
        assert!(lex("setAttr \".x\" 1.2.3;").is_err());
    }
}
