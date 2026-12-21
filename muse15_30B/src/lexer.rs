//! Tokenizer for MEL / Maya ASCII.
//!
//! Handles, per `doc/FileFormats.pdf`: `//` line comments, `/* */`
//! block comments, double-quoted strings with backslash escapes,
//! numbers (including `1.2e-015`), bare words, `-flags` and `;`
//! statement terminators. Statements may span any number of lines.

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// Bare word: keyword, flag (`-n`), name, `yes`, `off`, …
    Word(String),
    Number(f64),
    /// Double-quoted string, escapes already processed.
    String(String),
    Semi,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lexed {
    pub token: Token,
    pub line: usize, // 1-based
}

#[derive(Debug, Clone, PartialEq)]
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

fn starts_number(chars: &[char], i: usize) -> bool {
    match chars.get(i) {
        Some(c) if c.is_ascii_digit() => true,
        Some('.') => chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()),
        // `-5` / `+5` are numbers; `-flag` is not.
        Some('-' | '+') => matches!(chars.get(i + 1), Some(n) if n.is_ascii_digit() || *n == '.'),
        _ => false,
    }
}

pub fn lex(input: &str) -> Result<Vec<Lexed>, LexError> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let err = |line: usize, message: &str| LexError { line, message: message.into() };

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
        // `/* ... */` block comment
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
                return Err(err(start, "unterminated /* comment"));
            }
            continue;
        }
        if c == ';' {
            out.push(Lexed { token: Token::Semi, line });
            i += 1;
            continue;
        }
        if c == '"' {
            let start = line;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                match chars[i] {
                    '"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    '\\' if chars.get(i + 1).is_some() => {
                        i += 1;
                        match chars[i] {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            other => s.push(other), // \" \\ \a …: keep the char itself
                        }
                        i += 1;
                    }
                    '\n' => {
                        line += 1;
                        s.push('\n');
                        i += 1;
                    }
                    other => {
                        s.push(other);
                        i += 1;
                    }
                }
            }
            if !closed {
                return Err(err(start, "unterminated string"));
            }
            out.push(Lexed { token: Token::String(s), line: start });
            continue;
        }
        if starts_number(&chars, i) {
            let start = i;
            if matches!(chars[i], '-' | '+') {
                i += 1;
            }
            let mut seen_dot = false;
            let mut seen_exp = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_ascii_digit() {
                    i += 1;
                } else if ch == '.' && !seen_dot && !seen_exp {
                    seen_dot = true;
                    i += 1;
                } else if (ch == 'e' || ch == 'E') && !seen_exp {
                    seen_exp = true;
                    i += 1;
                    if matches!(chars.get(i), Some('+' | '-')) {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            let text: String = chars[start..i].iter().collect();
            let value: f64 = text
                .parse()
                .map_err(|_| err(line, &format!("invalid number '{text}'")))?;
            out.push(Lexed { token: Token::Number(value), line });
            continue;
        }
        // Bare word: anything up to whitespace, `;`, `"`, or a comment start.
        let start = i;
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_whitespace() || ch == ';' || ch == '"' {
                break;
            }
            if ch == '/' && matches!(chars.get(i + 1), Some('/' | '*')) {
                break;
            }
            i += 1;
        }
        if i == start {
            // Defensive: a lone `/` (not a comment) — consume as a word.
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        out.push(Lexed { token: Token::Word(word), line });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(src: &str) -> Vec<Token> {
        lex(src).unwrap().into_iter().map(|l| l.token).collect()
    }
    #[test]
    fn comments_strings_numbers_and_flags() {
        assert_eq!(
            words("// hi\ncreateNode transform -n \"loc 1\"; // x\n/* multi\nline */ setAttr \".t\" -type \"double3\" 0 5 1.2e-015 -k off;"),
            vec![
                Token::Word("createNode".into()), Token::Word("transform".into()),
                Token::Word("-n".into()), Token::String("loc 1".into()), Token::Semi,
                Token::Word("setAttr".into()), Token::String(".t".into()),
                Token::Word("-type".into()), Token::String("double3".into()),
                Token::Number(0.0), Token::Number(5.0), Token::Number(1.2e-15),
                Token::Word("-k".into()), Token::Word("off".into()), Token::Semi,
            ]
        );
    }
    #[test]
    fn negative_number_is_not_a_flag() {
        assert_eq!(words("setAttr \".r\" -20.5;"), vec![
            Token::Word("setAttr".into()), Token::String(".r".into()),
            Token::Number(-20.5), Token::Semi]);
    }
    #[test]
    fn unterminated_string_is_an_error() {
        assert!(lex("x \"abc").is_err());
    }
}
