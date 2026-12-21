//! yAMA terminal driver.
//!
//! ```text
//! yama                              start the terminal (reads stdin)
//! yama <file.ma>                    load a Maya ASCII file, then terminal
//! yama <file.ma> --script           load a file and exit
//! ```

use std::io::{stdin, stdout, BufReader, IsTerminal};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let script = args.iter().any(|a| a == "--script");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();

    let mut scene = yamel::Scene::new();
    for path in &files {
        match yamel::repl::load_file(&mut scene, path) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
    }
    if script || files.len() > 1 {
        println!("scene: {}", scene.summary());
        return;
    }
    if stdin().is_terminal() {
        println!("yAMA — yaMEL terminal. Type MEL ending with ';', or :help for meta-commands.");
    }
    yamel::repl::run(&mut scene, BufReader::new(stdin()), &mut stdout());
}
