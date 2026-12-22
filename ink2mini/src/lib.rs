//! yaMEL — a basic MAYA Embedded Language (MEL) parser and interpreter.
//!
//! This crate provides the lexer, parser, scene model, interpreter and
//! software renderer used by the `yama` binary, which is both a CLI
//! terminal and a Maya-style GUI (yaMA).

pub mod app;
pub mod geometry;
pub mod interpreter;
pub mod lexer;
pub mod parser;
pub mod render;
pub mod repl;
pub mod scene;

pub use app::{run_gui, YamaApp};
pub use geometry::{build_scene_meshes, scene_bounds, WorldMesh};
pub use interpreter::execute;
pub use lexer::{lex, Token};
pub use parser::{parse, Statement, Value};
pub use repl::Terminal;
pub use render::{Camera, RenderOpts};
pub use scene::{AttrValue, Node, Scene, Units};
