//! The yAMA terminal: an interactive MEL REPL plus Maya ASCII file loading.
//!
//! MEL input is buffered until a semicolon outside a string or comment. Meta
//! commands use a leading colon and are executed one line at a time.

use crate::interpreter::{check_header, execute, load_source};
use crate::lexer::lex;
use crate::parser::parse;
use crate::scene::Scene;
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

pub const PROMPT: &str = "yAMA> ";
pub const CONTINUATION: &str = "yAMA... ";

pub fn help_text() -> &'static str {
    concat!(
        ":help            show this help\n",
        ":nodes           list nodes (type, parent, uid, attributes)\n",
        ":selection       show the current selection\n",
        ":units           show current units\n",
        ":requires        show required products\n",
        ":fileinfo        show recorded fileInfo entries\n",
        ":connections     list attribute connections\n",
        ":load <path>     load a Maya ASCII / MEL file\n",
        ":clear           reset the scene\n",
        ":quit / :exit    leave the terminal\n",
        "\nMEL: type a statement ending with ';' (it may span lines).\n",
        "     e.g. createNode transform -n \"locator1\";\n",
    )
}

fn format_load_result(path: &str, warning: Option<String>, report: &crate::LoadReport) -> String {
    let mut message = String::new();
    if let Some(warning) = warning {
        message.push_str(&format!("warning: {warning}\n"));
    }
    message.push_str(&format!(
        "loaded '{path}': {} statement(s) executed",
        report.executed
    ));
    for skipped in &report.skipped {
        message.push_str(&format!("\n  skipped: {skipped}"));
    }
    for error in &report.errors {
        message.push_str(&format!("\n  error: {error}"));
    }
    message
}

fn load_file_report(scene: &mut Scene, path: &str) -> Result<(String, usize), String> {
    let source =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read '{path}': {error}"))?;
    let warning = check_header(&source);
    let report =
        load_source(scene, &source).map_err(|error| format!("lex error in '{path}': {error}"))?;
    let errors = report.errors.len();
    Ok((format_load_result(path, warning, &report), errors))
}

/// Load a file and return a human-readable report.
pub fn load_file(scene: &mut Scene, path: &str) -> Result<String, String> {
    load_file_report(scene, path).map(|(message, _)| message)
}

fn list_nodes(scene: &Scene) -> String {
    if scene.nodes.is_empty() {
        return "scene is empty".into();
    }
    scene
        .nodes
        .iter()
        .map(|node| {
            let mut line = format!(
                "[{}] {} ({}) parent={} uid={}",
                node.id,
                node.name,
                node.node_type,
                node.parent.as_deref().unwrap_or("-"),
                node.uid.as_deref().unwrap_or("-")
            );
            if !node.attrs.is_empty() {
                let attrs = node
                    .attrs
                    .iter()
                    .map(|(name, value)| format!("{name}={}", value.display()))
                    .collect::<Vec<_>>();
                line.push_str(&format!("  attrs: {}", attrs.join(", ")));
            }
            if !node.dynamic_attrs.is_empty() {
                line.push_str(&format!("  dynamic: {}", node.dynamic_attrs.join(", ")));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Execute one complete MEL input string (or one colon-prefixed meta-command).
pub fn run_input(scene: &mut Scene, input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if let Some(meta) = trimmed.strip_prefix(':') {
        return run_meta(scene, meta.trim());
    }

    let tokens = lex(input).map_err(|error| error.to_string())?;
    let statements = parse(&tokens).map_err(|error| error.to_string())?;
    let mut output = Vec::new();
    for statement in &statements {
        match execute(scene, statement) {
            Ok(message) => output.push(message),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(output.join("\n"))
}

fn unquote_meta_path(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    if path.len() >= 2 && path.starts_with('"') && path.ends_with('"') {
        return Some(path[1..path.len() - 1].to_owned());
    }
    path.split_whitespace().next().map(str::to_owned)
}

fn run_meta(scene: &mut Scene, meta: &str) -> Result<String, String> {
    let mut parts = meta.split_whitespace();
    let command = parts.next().unwrap_or("");
    match command {
        "help" | "h" => Ok(help_text().to_owned()),
        "nodes" => Ok(list_nodes(scene)),
        "selection" => Ok(format!(
            "selection: {}",
            if scene.selection.is_empty() {
                "-".into()
            } else {
                scene.selection.join(", ")
            }
        )),
        "units" => Ok(format!(
            "linear={:?} angular={:?} time={:?}",
            scene.units.linear, scene.units.angular, scene.units.time
        )),
        "requires" => Ok(if scene.requires.is_empty() {
            "no requirements recorded".into()
        } else {
            scene
                .requires
                .iter()
                .map(|(product, version)| format!("{product} {version}"))
                .collect::<Vec<_>>()
                .join("\n")
        }),
        "fileinfo" => Ok(if scene.file_info.is_empty() {
            "no fileInfo entries".into()
        } else {
            scene
                .file_info
                .iter()
                .map(|(key, value)| format!("{key} = {value}"))
                .collect::<Vec<_>>()
                .join("\n")
        }),
        "connections" => Ok(if scene.connections.is_empty() {
            "no connections".into()
        } else {
            scene
                .connections
                .iter()
                .map(|(source, destination, no_attributes)| {
                    format!(
                        "{source} -> {destination}{}",
                        if *no_attributes { " (-na)" } else { "" }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        }),
        "load" => {
            let rest = meta.get(command.len()..).unwrap_or("");
            let Some(path) = unquote_meta_path(rest) else {
                return Err("usage: :load <path>".into());
            };
            load_file(scene, &path)
        }
        "clear" => {
            *scene = Scene::new();
            Ok("scene cleared".into())
        }
        "quit" | "exit" | "q" => Err("quit".into()),
        other => Err(format!("unknown meta-command ':{other}' (try :help)")),
    }
}

/// A small stateful terminal façade, useful for embedding yAMA in another
/// application. The free functions in this module are also available directly.
#[derive(Debug, Default)]
pub struct Terminal {
    pub scene: Scene,
}

impl Terminal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn eval(&mut self, input: &str) -> Result<String, String> {
        run_input(&mut self.scene, input)
    }

    /// Load a file, write its report to `output`, and return the error count.
    pub fn load_file<P: AsRef<Path>, W: Write>(
        &mut self,
        path: P,
        output: &mut W,
    ) -> Result<usize, String> {
        let path = path.as_ref();
        let path_text = path.to_string_lossy().into_owned();
        let (message, errors) = load_file_report(&mut self.scene, &path_text)?;
        writeln!(output, "{message}").map_err(|error| error.to_string())?;
        Ok(errors)
    }
}

/// Return true when the buffer ends with a complete, semicolon-terminated
/// statement. Semicolons in strings and comments do not count.
fn has_complete_statement(input: &str) -> bool {
    #[derive(Clone, Copy)]
    enum State {
        Normal,
        String,
        LineComment,
        BlockComment,
    }

    let chars: Vec<char> = input.chars().collect();
    let mut state = State::Normal;
    let mut escaped = false;
    let mut last_was_terminator = false;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match state {
            State::Normal => {
                if c == '/' && chars.get(i + 1) == Some(&'/') {
                    state = State::LineComment;
                    i += 2;
                    continue;
                }
                if c == '/' && chars.get(i + 1) == Some(&'*') {
                    state = State::BlockComment;
                    i += 2;
                    continue;
                }
                if c == '"' {
                    state = State::String;
                    escaped = false;
                    last_was_terminator = false;
                    i += 1;
                    continue;
                }
                if c == ';' {
                    last_was_terminator = true;
                } else if !c.is_whitespace() {
                    last_was_terminator = false;
                }
                i += 1;
            }
            State::String => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    state = State::Normal;
                }
                i += 1;
            }
            State::LineComment => {
                if c == '\n' {
                    state = State::Normal;
                }
                i += 1;
            }
            State::BlockComment => {
                if c == '*' && chars.get(i + 1) == Some(&'/') {
                    state = State::Normal;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
    }
    last_was_terminator
}

fn print_result(scene: &mut Scene, input: &str, stdout: &mut impl Write) -> bool {
    match run_input(scene, input) {
        Ok(message) if !message.is_empty() => {
            let _ = writeln!(stdout, "{message}");
        }
        Ok(_) => {}
        Err(message) if message == "quit" => return true,
        Err(message) => {
            let _ = writeln!(stdout, "error: {message}");
        }
    }
    let _ = stdout.flush();
    false
}

/// Run the terminal with explicit interactivity, useful for tests and embedders.
pub fn run_with_interactive(
    scene: &mut Scene,
    stdin: impl BufRead,
    stdout: &mut impl Write,
    interactive: bool,
) {
    let mut buffer = String::new();
    for line in stdin.lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                let _ = writeln!(stdout, "input error: {error}");
                break;
            }
        };

        if buffer.is_empty() && interactive {
            let _ = write!(stdout, "{PROMPT}");
            let _ = stdout.flush();
        }
        if buffer.trim().is_empty() && line.trim().is_empty() {
            continue;
        }
        buffer.push_str(&line);
        buffer.push('\n');

        let is_meta = buffer.trim_start().starts_with(':');
        if is_meta || has_complete_statement(&buffer) {
            let input = std::mem::take(&mut buffer);
            if print_result(scene, &input, stdout) {
                break;
            }
        } else if interactive {
            let _ = write!(stdout, "{CONTINUATION}");
            let _ = stdout.flush();
        }
    }

    // Do not silently discard an incomplete MEL statement at EOF. Comment-only
    // input is fine and produces no tokens.
    if !buffer.trim().is_empty() {
        let comment_only = lex(&buffer)
            .map(|tokens| tokens.is_empty())
            .unwrap_or(false);
        if !comment_only {
            print_result(scene, &buffer, stdout);
        }
    }
}

/// Run the terminal using the process stdin's interactivity.
pub fn run(scene: &mut Scene, stdin: impl BufRead, stdout: &mut impl Write) {
    let interactive = std::io::stdin().is_terminal();
    run_with_interactive(scene, stdin, stdout, interactive);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn semicolon_detection_ignores_strings_and_comments() {
        assert!(has_complete_statement("createNode transform -n \"a;b\";"));
        assert!(!has_complete_statement("createNode transform -n \"a;b\""));
        assert!(has_complete_statement("createNode transform; // ;"));
        assert!(!has_complete_statement(
            "createNode transform; createNode mesh"
        ));
    }

    #[test]
    fn terminal_executes_multiline_input() {
        let mut scene = Scene::new();
        let mut output = Vec::new();
        run_with_interactive(
            &mut scene,
            Cursor::new("createNode transform\n  -n \"locator1\";\n:nodes\n:quit\n"),
            &mut output,
            false,
        );
        assert!(scene.get("locator1").is_some());
        assert!(String::from_utf8(output).unwrap().contains("locator1"));
    }
}
