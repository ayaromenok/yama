# ink2mini — yaMEL in Rust

A basic MAYA Embedded Language (MEL) parser and interpreter for yAMA
( yet another modelling application ), written in Rust.

It reads Maya ASCII scene files (`.ma`) and runs their commands in the
**yAMA terminal**.

## Build & run

```sh
cargo build
```

```sh
# start the yAMA terminal (interactive MEL REPL)
cargo run --release

# load a Maya ASCII file, then drop into the terminal
cargo run --release -- ../data/samples/simple_locator.ma

# load a file and exit (useful for scripts)
cargo run --release -- ../data/samples/simple_locator.ma --script
```

The binary is also available as `target/release/yama` (or `target/debug/yama`).

## What it parses

The lexer/parser handle the documented Maya ASCII / MEL subset
(see `doc/FileFormats.pdf` in the repo root):

- comments (`//` line and `/* */` block), double-quoted strings with
  escape sequences, numbers, bare words, semicolon-terminated statements
- options (`-flag`, `-opt value`) and arguments in any order

## Supported commands

| Command | Behaviour |
| --- | --- |
| `requires <product> <version>` | recorded |
| `currentUnit -l <unit> -a <unit> -t <unit>` | sets linear/angular/time units |
| `fileInfo "<key>" "<value>"` | recorded |
| `createNode <type> [-n name] [-p parent] [-s]` | creates a node (selected afterwards); `-s` keeps an existing shared node |
| `rename -uid "<uuid>"` | sets the selected node's uid |
| `rename <newName>` | renames the selected node |
| `setAttr [-k on\|off] [-s subValue] [-type "<type>"] "<attr>" [<values...>]` | sets attributes on the selected node (`.t`) or an explicit `<node>.<attr>` |
| `select [-ne] <name>...` | selects/deselects nodes |
| `parent [-add] [-w] <child> [<parent>]` | parents a node (or instancing with `-add`, world with `-w`) |
| `addAttr -sn <name> [-ln <name>] [-at <type>] ...` | records a dynamic attribute |
| `connectAttr <src> <dst> [-na]` | records an attribute connection |
| `disconnectAttr <src> <dst>` | removes a recorded connection |
| `file [-r] [-dr] [-rpr <prefix>] <path>` | records a file reference (string observed, not loaded) |
| `relationship ...` | recorded (not evaluated) |

Anything else is printed as "not implemented (skipped)" and does not abort
the load. Unsupported statement types (e.g. `polyFaces` data blocks, script
nodes with embedded expressions) are reported per-statement as errors and
the load continues.

## The yAMA terminal

```
yAMA> createNode transform -n "locator1";
✓ created transform node 'locator1' (id=1, type=transform)
yAMA> setAttr ".t" -type "double3" 0 5 0;
✓ locator1.t = 0 5 0
```

Multi-line statements are supported: the terminal keeps the buffer until
the statement ends with `;`.

Meta commands (prefix `:`):

```
:help         show this help
:nodes        list nodes (types, parents, uids, attributes)
:units       show current units
:requires     show required products
:clear        reset the scene
:load <path>  load a Maya ASCII/MEL file
:quit         exit the terminal
```

## Layout

```
src/lexer.rs      tokenizer (comments, strings, numbers, words, ;)
src/parser.rs     statement parser (keyword, options, args)
src/scene.rs      in-memory scene model (nodes, attributes, units, uids)
src/interpreter.rs  execute statements against the scene
src/repl.rs       yAMA terminal (REPL + file loader)
src/main.rs       command-line driver
tests/sample_test.rs  golden test on data/samples/simple_locator.ma
```

## Known limitations

- Purely a viewer/interpreter: no rendering, no animation evaluation.
- MEL expressions in files (e.g. backtick command substitution) are not
  evaluated; `scriptNode`-like setAttrs are recorded/skipped per statement.
- `requires`/`fileInfo`/`connectAttr` record state; `file -r` records a
  reference but does not load the referenced file.
- Node names: `createNode` auto-generates a name if `-n` is missing.
