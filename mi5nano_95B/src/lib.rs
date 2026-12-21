//! yaMEL: a small MAYA Embedded Language (MEL) parser and interpreter.
//!
//! The crate implements the Maya ASCII statement subset described in
//! `doc/FileFormats.pdf`: statements end in `;`, may span lines, and contain
//! a command keyword, options, and arguments.  It also provides an in-memory
//! scene and the `yama` interactive terminal used to execute MEL statements.

pub mod interpreter;
pub mod lexer;
pub mod parser;
pub mod repl;
pub mod scene;

pub use interpreter::{check_header, execute, load_source, ExecError, LoadReport};
pub use lexer::{lex, LexError, Lexed, Token, TokenWithLine};
pub use parser::{parse, Arg, ArgValue, ParseError, Statement, Value};
pub use repl::{run, run_input, Terminal, CONTINUATION, PROMPT};
pub use scene::{format_number, AttrValue, Node, Scene, Units};
