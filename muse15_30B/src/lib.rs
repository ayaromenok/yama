//! yaMEL: a basic MAYA Embedded Language (MEL) parser for yAMA.
//!
//! Scope (from `doc/FileFormats.pdf`, "Maya ASCII file format"): a
//! statement is a keyword, then options (`-flag` / `-opt value`) and
//! arguments, terminated by `;`. The documented Maya ASCII subset is
//! the eleven commands `file`, `requires`, `createNode`, `setAttr`,
//! `addAttr`, `parent`, `connectAttr`, `disconnectAttr`, `select`,
//! `currentUnit` and `fileInfo` (plus `rename`, used by the samples).
//! Unknown commands are reported and skipped, never fatal.

pub mod interpreter;
pub mod lexer;
pub mod parser;
pub mod repl;
pub mod scene;

pub use interpreter::{check_header, execute, load_source, ExecError, LoadReport};
pub use lexer::{lex, LexError, Lexed, Token};
pub use parser::{parse, Arg, ArgValue, ParseError, Statement};
pub use scene::{AttrValue, Node, Scene, Units};
