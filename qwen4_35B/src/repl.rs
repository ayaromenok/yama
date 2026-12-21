//! The yAMA terminal: an interactive MEL REPL plus a Maya ASCII file loader.
//!
//! MEL statements are accumulated until a `;` terminates the statement, then
//! lexed, parsed and executed against the scene. Meta commands (prefixed
//! with `:`) inspect or reset the scene.

use std::io::{self, BufRead, Write};
use std::path::Path;

use crate::interpreter::execute;
use crate::lexer::lex;
use crate::parser::parse;
use crate::scene::Scene;

/// The yAMA terminal state.
pub struct Terminal {
    pub scene: Scene,
    /// Number of statements that failed to execute.
    pub errors: usize,
}

impl Default for Terminal {
    fn default() -> Self {
        Self::new()
    }
}

impl Terminal {
    pub fn new() -> Self {
        Terminal {
            scene: Scene::new(),
            errors: 0,
        }
    }

    /// Execute one MEL statement string. Returns the result note, or an
    /// error message. Multi-line statements are the caller's concern.
    pub fn eval(&mut self, input: &str) -> Result<String, String> {
        let tokens = lex(input).map_err(|e| e.to_string())?;
        let statements = parse(tokens).map_err(|e| e.to_string())?;
        let mut notes = Vec::new();
        for stmt in &statements {
            match execute(&mut self.scene, stmt) {
                Ok(note) => notes.push(note),
                Err(e) => {
                    self.errors += 1;
                    return Err(e.to_string());
                }
            }
        }
        Ok(notes.join("; "))
    }

    /// Load and execute every statement in a Maya ASCII / MEL file, printing
    /// a per-statement transcript to `out`. Returns the number of errors.
    pub fn load_file<W: Write>(
        &mut self,
        path: &Path,
        out: &mut W,
    ) -> Result<usize, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read '{}': {}", path.display(), e))?;

        let tokens = lex(&content).map_err(|e| format!("{}: {}", path.display(), e))?;
        let statements = parse(tokens).map_err(|e| format!("{}: {}", path.display(), e))?;

        let mut errors = 0usize;
        for stmt in &statements {
            match execute(&mut self.scene, stmt) {
                Ok(note) => {
                    let _ = writeln!(out, "  ok  [line {}] {} -> {}", stmt.line, stmt.command, note);
                }
                Err(e) => {
                    errors += 1;
                    let _ = writeln!(out, "  ERR [line {}] {}", stmt.line, e);
                }
            }
        }
        self.errors += errors;
        Ok(errors)
    }

    /// Run the interactive read-eval-print loop.
    pub fn run(&mut self) -> io::Result<()> {
        let stdin = io::stdin();
        let mut handle = stdin.lock();
        let mut buffer = String::new();

        loop {
            if buffer.is_empty() {
                print!("yAMA> ");
                io::stdout().flush()?;
            } else {
                print!("  ...> ");
                io::stdout().flush()?;
            }

            let mut line = String::new();
            let n = handle.read_line(&mut line)?;
            if n == 0 {
                // EOF
                println!();
                break;
            }

            let trimmed = line.trim();

            // Meta commands only work on a fresh buffer.
            if buffer.is_empty() && trimmed.starts_with(':') {
                match self.meta(trimmed) {
                    MetaAction::Continue => continue,
                    MetaAction::Quit => break,
                }
            }

            buffer.push_str(&line);

            // A statement is complete when the buffer contains a `;` outside
            // of a string. MEL statements may span lines, so keep buffering
            // until then.
            if !statement_complete(&buffer) {
                continue;
            }

            let input = std::mem::take(&mut buffer);
            match self.eval(&input) {
                Ok(note) if note.is_empty() => {}
                Ok(note) => println!("  {}", note),
                Err(e) => println!("  error: {}", e),
            }
        }

        Ok(())
    }

    /// Handle a `:meta` command. Returns whether to keep going.
    fn meta(&mut self, input: &str) -> MetaAction {
        let mut parts = input.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("").trim();

        match cmd {
            ":help" => {
                println!("{}", HELP_TEXT);
            }
            ":nodes" => {
                print!("{}", self.scene);
            }
            ":units" => {
                println!("units: {}", self.scene.units);
            }
            ":requires" => {
                if self.scene.requires.is_empty() {
                    println!("requires: (none)");
                } else {
                    for (p, v) in &self.scene.requires {
                        println!("requires {} \"{}\"", p, v);
                    }
                }
            }
            ":connections" => {
                if self.scene.connections.is_empty() {
                    println!("connections: (none)");
                } else {
                    for (s, d) in &self.scene.connections {
                        println!("connectAttr \"{}\" \"{}\";", s, d);
                    }
                }
            }
            ":clear" => {
                self.scene = Scene::new();
                self.errors = 0;
                println!("scene cleared");
            }
            ":load" => {
                if arg.is_empty() {
                    println!("usage: :load <path>");
                    return MetaAction::Continue;
                }
                let mut stdout = io::stdout();
                match self.load_file(Path::new(arg), &mut stdout) {
                    Ok(errors) => {
                        println!("loaded '{}' ({} error(s))", arg, errors);
                        print!("{}", self.scene);
                    }
                    Err(e) => println!("error: {}", e),
                }
            }
            ":quit" | ":exit" | ":q" => {
                return MetaAction::Quit;
            }
            other => {
                println!("unknown meta command '{}'; try :help", other);
            }
        }
        MetaAction::Continue
    }
}

enum MetaAction {
    Continue,
    Quit,
}

/// True when `buffer` holds a complete statement: it contains a `;` that is
/// not inside a double-quoted string.
fn statement_complete(buffer: &str) -> bool {
    let mut in_string = false;
    let mut escaped = false;
    for c in buffer.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            ';' if !in_string => return true,
            _ => {}
        }
    }
    false
}

const HELP_TEXT: &str = "\
yAMA terminal — MEL commands are evaluated against the scene.

  MEL statements end with ';' and may span lines. Examples:
    createNode transform -n \"locator1\";
    setAttr \".t\" -type \"double3\" 0 5 0;
    rename -uid \"11111111-1111-1111-1111-111111111111\";

Meta commands:
  :help          show this help
  :nodes         list nodes, attributes, parents and uids
  :units         show current units
  :requires      show required products
  :connections   show recorded attribute connections
  :clear         reset the scene
  :load <path>   load a Maya ASCII / MEL file
  :quit          exit the terminal
";

/// Start an interactive terminal (used by `main` when no file is given or
/// after a file load without `--script`).
pub fn interactive(term: &mut Terminal) -> io::Result<()> {
    term.run()
}