//! yAMA — yet another modelling application
//! Command-line driver for the yaMEL parser & interpreter and the yaMA GUI.
//!
//! Usage:
//!   yama                        start the yaMA GUI (default test scene)
//!   yama <file.ma>              start the yaMA GUI with the given scene
//!   yama --cli [<file.ma>]      start the MEL terminal instead of the GUI
//!   yama <file.ma> --script     load a Maya ASCII/MEL file, print transcript, exit
//!   yama --help                 show this help
//!   yama --version              show version

use std::path::Path;
use std::process::exit;

use yamel::app::run_gui;
use yamel::repl::{interactive, Terminal};

fn usage() -> ! {
    let text = format!(
        "yAMA (yaMEL) v{} — basic MAYA Embedded Language parser/interpreter\n\
         \n\
         Usage:\n\
         \x20 yama                        start the yaMA GUI\n\
         \x20 yama <file.ma>              start the yaMA GUI with the given scene\n\
         \x20 yama --cli [<file.ma>]      start the MEL terminal (CLI) instead of the GUI\n\
         \x20 yama --script <file.ma>     load a file, print transcript and exit\n\
         \x20 yama <file.ma> --script     same\n\
         \x20 yama --help                 show this help\n\
         \x20 yama --version              show version\n\
         \n\
         In the GUI: menus and toolbar on top, 3D view on the left,\n\
         command window + log window on the right, status bar at the bottom.\n\
         In the CLI terminal:\n\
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
    let mut cli_mode = false;
    let mut gui_requested = false;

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
        } else if a == "--cli" || a == "--terminal" {
            cli_mode = true;
        } else if a == "--gui" {
            gui_requested = true;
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

    if cli_mode && !script_mode {
        // Interactive CLI terminal.
        let mut term = Terminal::new();
        if let Some(path) = file.clone() {
            let mut transcript = String::new();
            match term.load_file(Path::new(&path), &mut transcript) {
                Ok(errors) => {
                    print!("{}", transcript);
                    if errors > 0 {
                        eprintln!("warning: {} statement error(s) during load", errors);
                    }
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    exit(1);
                }
            }
        }
        if let Err(e) = interactive(&mut term) {
            eprintln!("error: terminal ended: {}", e);
            exit(1);
        }
        return;
    }

    if script_mode {
        // Headless load: print transcript, print scene, exit.
        let path = match file.clone() {
            Some(p) => p,
            None => {
                eprintln!("error: --script requires a file.ma path\n\nRun `yama --help` for usage.");
                exit(2);
            }
        };
        let mut term = Terminal::new();
        let mut transcript = String::new();
        let errors = match term.load_file(Path::new(&path), &mut transcript) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("error: {}", e);
                exit(1);
            }
        };
        print!("{}", transcript);
        println!();
        println!("== {} ==", path);
        println!("{} error(s) during load", errors);
        println!("{}", term.scene);
        exit(if errors > 0 { 1 } else { 0 });
    }

    // GUI mode (default).
    if gui_requested || !cli_mode {
        let path = file.map(std::path::PathBuf::from);
        if let Err(e) = run_gui(path) {
            eprintln!("error: {}", e);
            eprintln!("hint: run headless with --script <file.ma> or --cli for the terminal");
            exit(2);
        }
        return;
    }

    // Backwards compatibility: --cli without a file already handled above.
    // Should never reach here.
    exit(0);
}
