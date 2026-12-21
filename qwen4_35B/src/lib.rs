//! yaMEL — a basic MAYA Embedded Language (MEL) parser and interpreter for
//! yAMA (yet another modelling application).
//!
//! The crate is split into:
//! - `lexer`: tokenizer (comments, strings, numbers, words, `;`)
//! - `parser`: statement parser (command keyword, options, arguments)
//! - `scene`: in-memory scene model (nodes, attributes, units, connections)
//! - `interpreter`: executes statements against the scene
//! - `repl`: the yAMA terminal (interactive REPL + file loader)

pub mod interpreter;
pub mod lexer;
pub mod parser;
pub mod repl;
pub mod scene;

pub use interpreter::{execute, ExecError};
pub use lexer::{lex, LexError, Token, TokenWithLine};
pub use parser::{parse, ParseError, Statement, Value};
pub use repl::Terminal;
pub use scene::{AttrValue, Node, Scene, Units};