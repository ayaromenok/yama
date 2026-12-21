# muse15_30B — yaMEL in Rust

A basic MAYA Embedded Language (MEL) parser and interpreter for yAMA
(yet another modelling application), written in Rust (std only, no deps).

It reads Maya ASCII (`.ma`) scene files and runs their commands in the
**yAMA terminal**. Syntax follows `doc/FileFormats.pdf` ("Maya ASCII
file format"): a statement is a keyword, options (`-flag` / `-opt value`)
and arguments, terminated by `;` and possibly spanning lines; `//` and
`/* */` comments are ignored; the first six characters must be `//Maya`.

## Build & run

```sh
cargo build --release
cargo test

# start the yAMA terminal
cargo run --release

# load a scene, then drop into the terminal
cargo run --release -- ../data/samples/simple_locator.ma

# load a scene and exit (script mode)
cargo run --release -- ../data/samples/simple_locator.ma --script
```

## Example

```
$ cargo run --release -- ../data/samples/simple_locator.ma --script
loaded '../data/samples/simple_locator.ma': 8 statement(s) executed
scene: 2 node(s), 0 connection(s), 1 requirement(s), linear=Some("centimeter") angular=Some("degree") time=Some("film")

$ printf 'createNode transform -n "locator1";\nsetAttr ".t" -type "double3" 0 5 0;\n:nodes\n:quit\n' | cargo run --release
created transform node 'locator1' (id=1)
locator1.t = 0 5 0
[1] locator1 (transform) parent=- uid=-  attrs: t=0 5 0
```

## Supported commands

| Command | Behaviour |
| --- | --- |
| `requires <product> <version>` | recorded |
| `currentUnit -l … -a … -t/-f …` | sets linear/angular/time units |
| `fileInfo <key> <value>` | recorded |
| `createNode <type> [-n name] [-p parent] [-s]` | creates (and selects) a node; `-s` reuses an existing shared node |
| `rename -uid <uuid>` / `rename <name>` | sets uid / renames the selected node |
| `setAttr [-k on\|off] [-type <type>] <attr> [values]` | sets attributes on `.attr` of the selected node, or `<node>.<attr>` |
| `select [-ne] <name>…` | select (exclusively); bare `select;` clears; `:` global nodes are materialised as placeholders |
| `parent <child> <parent>` / `parent -w <child>` | parenting / unparenting |
| `addAttr -sn <name> …` | declares a dynamic attribute on the selected node |
| `connectAttr <src> <dst> [-na]` | records a connection |
| `disconnectAttr <src> <dst>` | removes a recorded connection |
| `file [-r] [-dr] [-rpr <prefix>] <path>` | records a file reference (not loaded) |
| `relationship …` | recorded, not evaluated |

Any other command is reported as `skipped` and does not abort the load.
One bad statement never stops the rest of a file from running.

## The yAMA terminal

Multi-line statements are buffered until a `;`. Meta-commands use `:`:

```
:help   :nodes   :selection   :units   :requires   :fileinfo
:connections   :load <path>   :clear   :quit
```

## Layout

```
src/lexer.rs        tokenizer (comments, strings, numbers, flags, ;)
src/parser.rs       statement parser (keyword, options, arguments)
src/scene.rs        in-memory scene model (nodes, attrs, units, uids)
src/interpreter.rs  execute statements against the scene
src/repl.rs         yAMA terminal (REPL + file loader)
src/main.rs         command-line driver
tests/simple_locator.rs  golden test on data/samples/simple_locator.ma
```

## Limitations

- In-memory model only: no rendering, animation evaluation, or saving.
- Unknown MEL (e.g. backtick expressions, script-node bodies, geometry
  data blocks) is skipped per statement rather than interpreted.
- `file -r` records references but does not load the referenced file.
