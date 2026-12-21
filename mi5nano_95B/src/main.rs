//! yAMA terminal driver.
//!
//! ```text
//! yama                              start the terminal (reads stdin)
//! yama <file.ma>                    load a Maya ASCII file, then terminal
//! yama <file.ma> --script           load a file and exit
//! ```

use std::io::{stdin, stdout, BufReader, IsTerminal};

fn usage() {
    println!(
        "usage: yama [FILE.ma ...] [--script]\n\
         \n\
         Load Maya ASCII/MEL files and run commands in the yAMA terminal.\n\
         With --script, load files and exit without starting the terminal."
    );
}

fn main() {
    let mut script = false;
    let mut files = Vec::new();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--script" => script = true,
            "--help" | "-h" => {
                usage();
                return;
            }
            option if option.starts_with("--") => {
                eprintln!("error: unknown option '{option}'");
                std::process::exit(2);
            }
            _ => files.push(argument),
        }
    }

    let mut scene = yamel::Scene::new();
    for path in &files {
        match yamel::repl::load_file(&mut scene, path) {
            Ok(message) => println!("{message}"),
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
    }

    // Multiple input files are naturally a batch operation.
    if script || files.len() > 1 {
        println!("scene: {}", scene.summary());
        return;
    }

    if stdin().is_terminal() {
        println!("yAMA — yaMEL terminal. Type MEL ending with ';', or :help for meta-commands.");
    }
    yamel::repl::run(&mut scene, BufReader::new(stdin()), &mut stdout());
}
