# mi5nano_95B — yaMEL in Rust

A basic [MAYA Embedded Language](https://download.autodesk.com/us/maya/2025help/) parser and interpreter for **yAMA** (yet another modelling application), written in Rust with no external dependencies.

It reads Maya ASCII (`.ma`) scene files and executes their commands in the `yama` terminal. The statement syntax follows `../doc/FileFormats.pdf`: a command keyword, options (`-flag` / `-opt value`) and arguments, terminated by `;`; statements may span lines and `//` / `/* */` comments are ignored.

## Build and test

```sh
cargo build --release
cargo test
```

## Run

```sh
# Start the yAMA terminal
cargo run --release

# Load a scene, then enter the terminal
cargo run --release -- ../data/samples/simple_locator.ma

# Load a scene and exit (batch/script mode)
cargo run --release -- ../data/samples/simple_locator.ma --script
```

The locator sample produces:

```text
loaded '../data/samples/simple_locator.ma': 8 statement(s) executed
scene: 2 node(s), 0 connection(s), 1 requirement(s), linear=Some("centimeter") angular=Some("degree") time=Some("film")
```

MEL statements can be entered directly, including multi-line statements:

```text
yAMA> createNode transform -n "locator1";
created transform node 'locator1' (id=1)
yAMA> setAttr ".t" -type "double3" 0 5 0;
locator1.t = 0 5 0
yAMA> :nodes
[1] locator1 (transform) parent=- uid=-  attrs: t=0 5 0
```

Terminal meta-commands are prefixed with `:`:

```text
:help           show help
:nodes          list nodes and attributes
:selection      show the current selection
:units          show current units
:requires       show required products
:fileinfo       show file information
:connections    list attribute connections
:load <path>    load another Maya ASCII/MEL file
:clear          reset the scene
:quit / :exit   leave the terminal
```

## Supported commands

| Command | Basic behaviour |
| --- | --- |
| `requires <product> <version>` | records a product requirement |
| `currentUnit -l … -a … -t/-f …` | sets linear, angular, and time units |
| `fileInfo <key> <value>` | records file information |
| `createNode <type> [-n name] [-p parent] [-s]` | creates and selects a node; `-s` reuses a matching shared node |
| `rename -uid <uuid>` / `rename <name>` | sets a UUID or renames the selected node |
| `setAttr [-k on\|off] [-type <type>] <attr> [values]` | sets attributes on the selected node or `<node>.<attr>` |
| `select [-ne] <name>…` | selects nodes; global `:name` nodes get placeholders |
| `parent <child> <parent>` / `parent -w <child>` | establishes or removes a primary parent |
| `addAttr -sn <name> …` | declares a dynamic attribute on the selected node |
| `connectAttr <src> <dst> [-na]` | records an attribute connection |
| `disconnectAttr <src> <dst>` | removes a recorded connection |
| `file [-r] [-dr] [-rpr <prefix>] <path>` | records a file reference (does not recursively load it) |

Unknown commands are reported as `skipped` and do not abort the rest of a file. Invalid individual statements are reported with their source line.

## Layout

```text
src/lexer.rs        tokenizer: comments, strings, numbers, flags, semicolons
src/parser.rs       statement parser with command-aware option handling
src/scene.rs        in-memory nodes, attributes, units, and connections
src/interpreter.rs  statement execution and file-load reports
src/repl.rs         yAMA terminal, meta-commands, and file loader
src/main.rs         command-line driver
tests/simple_locator.rs  integration tests using the repository sample
```

## Limitations

This is intentionally a basic parser/interpreter, not a complete Maya implementation. It does not render, evaluate animation, save scenes, execute arbitrary MEL expressions, or recursively load referenced files. The scene model is in memory only.
