//! yAMA — yet another modelling application
//! Command-line driver for the yaMEL parser & interpreter.
//!
//! Usage:
//!   yama                        start the yAMA terminal (repl)
//!   yama <file.ma> [--script]   load a Maya ASCII file, print transcript
//!                                (--script: exit after loading)
//!   yama --script <file.ma>     same as `<file.ma> --script`
//!   yama --help                 show this help
//!   yama --version              show version

use std::path::Path;
use std::process::exit;

use yamel::repl::{interactive, Terminal};

fn usage() -> ! {
    let text = format!(
        "yAMA (yaMEL) v{} — basic MAYA Embedded Language parser/interpreter\n\
         \n\
         Usage:\n\
         \x20 yama                       start the yAMA terminal (repl)\n\
         \x20 yama <file.ma> [--script] load a Maya ASCII/MEL file\n\
         \x20 yama --script <file.ma>    load a file and exit\n\
         \x20 yama --help                show this help\n\
         \x20 yama --version             show version\n\
         \n\
         In the terminal:\n\
         \x20 MEL commands are evaluated against the scene (createNode, setAttr,\n\
         \x20 rename, requires, currentUnit, select, parent, connectAttr, ...).\n\
         \x20 :help lists meta commands such as :load, :nodes, :units, :quit.\n",
        env!("CARGO_PKG_VERSION")
    );
    print!("{}", text);
    exit(0);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut file: Option<String> = None;
    let mut script_mode = false;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].clone();
        if a == "--help" || a == "-h" {
            usage();
        } else if a == "--version" || a == "-V" {
            println!("yama {}", env!("CARGO_PKG_VERSION"));
            exit(0);
        } else if a == "--script" || a == "--no-repl" {
            script_mode = true;
        } else if let Some(rest) = a.strip_prefix("--script=") {
            script_mode = true;
            if !rest.is_empty() {
                if file.is_some() {
                    eprintln!("error: duplicate file given: {}", rest);
                    exit(2);
                }
                file = Some(rest.to_string());
            }
        } else if a.starts_with('-') && a.len() > 1 {
            eprintln!("unknown option: {}\n\nRun `yama --help` for usage.", a);
            exit(2);
        } else {
            if file.is_some() {
                eprintln!("error: duplicate file given: {}\n\nRun `yama --help` for usage.", a);
                exit(2);
            }
            file = Some(a);
        }
        i += 1;
    }

    if let Some(path) = file.clone() {
        // Non-interactive load: print transcript, then drop into the
        // terminal (default) or exit (--script).
        let mut term = Terminal::new();
        let errors = match term.load_file(Path::new(&path), &mut std::io::stdout().lock()) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("error: {}", e);
                exit(1);
            }
        };
        println!();
        println!("== {} ==", path);
        println!("{} error(s) during load", errors);
        println!("{}", term.scene);
        if script_mode {
            exit(if errors > 0 { 1 } else { 0 });
        }
        // Drop into the terminal after loading.
        if let Err(e) = interactive(&mut term) {
            eprintln!("error: terminal ended: {}", e);
            exit(1);
        }
        return;
    }

    // No file: start the interactive terminal.
    let mut term = Terminal::new();
    if let Err(e) = interactive(&mut term) {
        eprintln!("error: terminal ended: {}", e);
        exit(1);
    }
}
