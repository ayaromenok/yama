//! The yAMA terminal: an interactive MEL REPL plus file loading.
//!
//! Statements may span multiple lines: input is buffered until the
//! accumulated text contains a terminating `;`. Meta-commands are
//! prefixed with `:` (they are not MEL).

use crate::interpreter::{check_header, execute, load_source};
use crate::lexer::lex;
use crate::parser::parse;
use crate::scene::Scene;
use std::io::{BufRead, IsTerminal, Write};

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

pub fn load_file(scene: &mut Scene, path: &str) -> Result<String, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("cannot read '{path}': {e}"))?;
    if let Some(warning) = check_header(&source) {
        eprintln!("warning: {warning}");
    }
    let report = load_source(scene, &source).map_err(|e| format!("lex error in '{path}': {e}"))?;
    let mut msg = format!("loaded '{path}': {} statement(s) executed", report.executed);
    for s in &report.skipped {
        msg.push_str(&format!("\n  skipped: {s}"));
    }
    for e in &report.errors {
        msg.push_str(&format!("\n  error: {e}"));
    }
    Ok(msg)
}

fn list_nodes(scene: &Scene) -> String {
    if scene.nodes.is_empty() {
        return "scene is empty".into();
    }
    scene.nodes.iter().map(|n| {
        let mut line = format!(
            "[{}] {} ({}) parent={} uid={}",
            n.id,
            n.name,
            n.node_type,
            n.parent.as_deref().unwrap_or("-"),
            n.uid.as_deref().unwrap_or("-")
        );
        if !n.attrs.is_empty() {
            let attrs: Vec<String> = n.attrs.iter().map(|(k, v)| format!("{k}={}", v.display())).collect();
            line.push_str(&format!("  attrs: {}", attrs.join(", ")));
        }
        if !n.dynamic_attrs.is_empty() {
            line.push_str(&format!("  dynamic: {}", n.dynamic_attrs.join(", ")));
        }
        line
    }).collect::<Vec<_>>().join("\n")
}

/// Handle one complete MEL input (already known to end with `;`).
/// Returns `Err(msg)` on failure so the terminal can print and continue.
pub fn run_input(scene: &mut Scene, input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if let Some(meta) = trimmed.strip_prefix(':') {
        return run_meta(scene, meta.trim());
    }
    let tokens = lex(input).map_err(|e| e.to_string())?;
    let stmts = parse(&tokens).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for stmt in &stmts {
        match execute(scene, stmt) {
            Ok(msg) => out.push(msg),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(out.join("\n"))
}

fn run_meta(scene: &mut Scene, meta: &str) -> Result<String, String> {
    let mut parts = meta.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    match cmd {
        "help" | "h" => Ok(help_text().to_owned()),
        "nodes" => Ok(list_nodes(scene)),
        "selection" => Ok(format!("selection: {}", if scene.selection.is_empty() { "-".into() } else { scene.selection.join(", ") })),
        "units" => Ok(format!(
            "linear={:?} angular={:?} time={:?}",
            scene.units.linear, scene.units.angular, scene.units.time
        )),
        "requires" => Ok(if scene.requires.is_empty() {
            "no requirements recorded".into()
        } else {
            scene.requires.iter().map(|(p, v)| format!("{p} {v}")).collect::<Vec<_>>().join("\n")
        }),
        "fileinfo" => Ok(if scene.file_info.is_empty() {
            "no fileInfo entries".into()
        } else {
            scene.file_info.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n")
        }),
        "connections" => Ok(if scene.connections.is_empty() {
            "no connections".into()
        } else {
            scene.connections.iter().map(|(s, d, na)| format!("{s} -> {d}{}", if *na { " (-na)" } else { "" })).collect::<Vec<_>>().join("\n")
        }),
        "load" => {
            let Some(path) = parts.next() else {
                return Err("usage: :load <path>".into());
            };
            load_file(scene, path)
        }
        "clear" => {
            *scene = Scene::new();
            Ok("scene cleared".into())
        }
        "quit" | "exit" | "q" => Err("quit".into()), // sentinel handled by run()
        other => Err(format!("unknown meta-command ':{other}' (try :help)")),
    }
}

pub fn run(scene: &mut Scene, stdin: impl BufRead, stdout: &mut impl Write) {
    let interactive = stdin_is_terminal();
    let reader = stdin.lines().peekable();
    let mut buffer = String::new();
    for line in reader {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                let _ = writeln!(stdout, "input error: {e}");
                break;
            }
        };
        if buffer.is_empty() {
            let _ = write!(stdout, "{PROMPT}");
            let _ = stdout.flush();
        }
        buffer.push_str(&line);
        buffer.push('\n');
        // Meta-commands and complete statements are acted on immediately.
        if buffer.trim_start().starts_with(':') || buffer.trim_end().ends_with(';') {
            let input = std::mem::take(&mut buffer);
            match run_input(scene, &input) {
                Ok(msg) if !msg.is_empty() => {
                    let _ = writeln!(stdout, "{msg}");
                }
                Ok(_) => {}
                Err(msg) if msg == "quit" => break,
                Err(msg) => {
                    let _ = writeln!(stdout, "error: {msg}");
                }
            }
            let _ = stdout.flush();
        } else if interactive {
            let _ = write!(stdout, "{CONTINUATION}");
            let _ = stdout.flush();
        }
    }
}

fn stdin_is_terminal() -> bool {
    // BufRead has no IsTerminal; the call site passes stdin via a wrapper
    // in main, so fall back to the process's stdin here.
    std::io::stdin().is_terminal()
}
