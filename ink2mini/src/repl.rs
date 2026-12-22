//! The yAMA terminal — a REPL for MEL commands.
//!
//! Statement input supports multi-line statements: lines ending without the
//! terminating `;` are kept in the input buffer until a complete statement is
//! assembled. Meta commands (prefixed with `:`) manage the terminal itself.

use std::io::BufRead;
use std::io::Write as IoWrite;
use std::fmt::Write;
use std::path::Path;

use crate::interpreter::execute;
use crate::lexer::lex;
use crate::parser::{parse, Statement};
use crate::scene::Scene;

/// Holds the scene and the input buffer for the terminal.
pub struct Terminal {
    pub scene: Scene,
    buffer: String,
}

impl Terminal {
    pub fn new() -> Self {
        Terminal {
            scene: Scene::new(),
            buffer: String::new(),
        }
    }

    /// Parse and execute one statement, printing the result.
    /// Returns true on error.
    pub fn execute_one(&mut self, stmt: &Statement, out: &mut String) -> bool {
        match execute(&mut self.scene, stmt) {
            Ok(note) => {
                let _ = writeln!(out, "✓ {}", note);
                false
            }
            Err(e) => {
                let _ = writeln!(out, "✗ line {}: {}", e.line, e.message);
                true
            }
        }
    }

    /// Parse and execute all statements in `text`. Returns the number of errors.
    pub fn run_source(&mut self, text: &str, out: &mut String) -> usize {
        let tokens = match lex(text) {
            Ok(t) => t,
            Err(e) => {
                let _ = writeln!(out, "✗ {}", e);
                return 1;
            }
        };
        let statements = match parse(tokens) {
            Ok(s) => s,
            Err(e) => {
                let _ = writeln!(out, "✗ {}", e);
                return 1;
            }
        };
        let mut errors = 0usize;
        for stmt in &statements {
            if self.execute_one(stmt, out) {
                errors += 1;
            }
        }
        errors
    }

    /// Load a Maya ASCII / MEL file. Returns the number of errored statements.
    pub fn load_file(&mut self, path: &Path, out: &mut String) -> Result<usize, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        Ok(self.run_source(&text, out))
    }

    /// Append a line to the pending buffer. Does not execute anything yet.
    pub fn push_line(&mut self, line: &str) {
        self.buffer.push_str(line);
        self.buffer.push('\n');
    }

    /// Try to assemble a complete statement from the buffer and execute it.
    /// Returns `true` if the buffer was consumed (executed or errored),
    /// `false` if we are still waiting for more input.
    pub fn drain_buffer(&mut self, out: &mut String) -> bool {
        if self.buffer.trim().is_empty() {
            return false;
        }
        if !self.buffer.contains(';') {
            // No terminator yet — wait for more lines.
            return false;
        }
        let tokens = match lex(&self.buffer) {
            Ok(t) => t,
            Err(e) => {
                let _ = writeln!(out, "✗ {}", e);
                self.buffer.clear();
                return true;
            }
        };
        let statements = match parse(tokens) {
            Ok(s) => s,
            Err(e) => {
                let _ = writeln!(out, "✗ {}", e);
                self.buffer.clear();
                return true;
            }
        };
        for s in &statements {
            self.execute_one(s, out);
        }
        self.buffer.clear();
        true
    }

    /// Meta commands, prefixed with `:`. Returns true to quit the terminal.
    pub fn handle_meta(&mut self, line: &str, out: &mut String) -> bool {
        let line = line.trim();
        if !line.starts_with(':') {
            return false;
        }
        let (cmd, rest) = match line.find(char::is_whitespace) {
            Some(i) => (&line[..i], line[i..].trim()),
            None => (line, ""),
        };
        match cmd {
            ":q" | ":quit" | ":exit" => return true,
            ":help" => {
                let _ = writeln!(
                    out,
                    "\nMEL commands supported: requires, currentUnit, createNode, rename,\n\
                     setAttr, fileInfo, select, parent, addAttr, connectAttr, disconnectAttr,\n\
                     file, relationship (partially). Unknown commands are skipped with a note.\n\
                     \nMeta commands:\n\
                     :help         show this help\n\
                     :nodes        list nodes in the scene\n\
                     :units        show current units\n\
                     :requires     show required products\n\
                     :clear        reset the scene\n\
                     :load <path>  load a Maya ASCII/MEL file\n\
                     :quit         exit the terminal"
                );
            }
            ":nodes" => {
                let _ = write!(out, "{}", self.scene);
            }
            ":units" => {
                let _ = writeln!(out, "units: {}", self.scene.units);
            }
            ":requires" => {
                if self.scene.requires.is_empty() {
                    let _ = writeln!(out, "(none)");
                }
                for (p, v) in &self.scene.requires {
                    let _ = writeln!(out, "requires {} \"{}\"", p, v);
                }
            }
            ":clear" => {
                self.scene = Scene::new();
                let _ = writeln!(out, "scene cleared");
            }
            ":load" => {
                if rest.is_empty() {
                    let _ = writeln!(out, "usage: :load <path>");
                } else {
                    match self.load_file(Path::new(rest), out) {
                        Ok(errors) => {
                            let _ = writeln!(out, "loaded {} ({} error(s))", rest, errors);
                        }
                        Err(e) => {
                            let _ = writeln!(out, "✗ {}", e);
                        }
                    }
                }
            }
            other => {
                let _ = writeln!(out, "unknown meta command: {}", other);
            }
        }
        false
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self::new()
    }
}

fn read_line(input: &mut impl BufRead) -> Option<String> {
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line),
    }
}

/// Run the yAMA terminal interactively on stdin/stdout.
pub fn interactive(term: &mut Terminal) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    writeln!(
        out,
        "yAMA terminal (yaMEL)\n\
         Type MEL commands and press Enter. :help lists meta commands.\n\
         Type :quit to leave the terminal.\n"
    )?;

    loop {
        write!(out, "yAMA> ")?;
        out.flush()?;
        let line = match read_line(&mut input) {
            Some(l) => l,
            None => break, // EOF
        };
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with(':') {
            let mut buf = String::new();
            let quit = term.handle_meta(trimmed, &mut buf);
            if !buf.is_empty() {
                print!("{}", buf);
            }
            if quit {
                break;
            }
            continue;
        }
        term.push_line(trimmed);
        // Assemble and execute as soon as a complete statement is available.
        // If the buffer is incomplete, wait for the next line.
        let mut buf = String::new();
        let consumed = term.drain_buffer(&mut buf);
        if !buf.is_empty() {
            print!("{}", buf);
        }
        if !consumed {
            // Still waiting for the statement's terminator.
            write!(out, "... ")?;
            out.flush()?;
        }
    }
    writeln!(out, "bye")?;
    Ok(())
}
