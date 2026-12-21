# yaMEL — a basic MEL parser for yAMA (qwen4_35B)

A basic **MAYA Embedded Language (MEL)** parser and interpreter written in
Rust, for **yAMA** (*yet another modelling application*).

It reads Maya ASCII scene files (`.ma`) — the MEL subset documented in
`doc/FileFormats.pdf` — and runs their commands in the **yAMA terminal**.

## Build & run

```sh
cargo build --release
```

```sh
# start the yAMA terminal (interactive MEL REPL)
cargo run --release

# load a Maya ASCII file, print a transcript, then open the terminal
cargo run --release -- ../data/samples/simple_locator.ma

# load a file and exit (no REPL); useful for scripts / CI
cargo run --release -- ../data/samples/simple_locator.ma --script
```

The binary is `target/release/yama` (`target/debug/yama` for debug builds).

```sh
yama --help       # usage
yama --version    # version
```

## What it parses

The lexer/parser implement the documented Maya ASCII / MEL subset:

- comments — `//` line comments and `/* ... */` block comments
- double-quoted strings with `\n`, `\t`, `\r`, `\\`, `\"`, `\0` escapes
- floating-point numbers (including signed and scientific notation)
- bare words (keywords, flags like `-n`, names like `yes`/`off`/`double3`)
- statements terminated by `;`, which may span multiple lines

Options are words beginning with `-`. A known set of flag-only options
(`-ne`, `-add`, `-w`, `-na`, `-r`, `-dr`, ...) never consume a value; every
other option consumes the next token unless that token is another flag or the
end of the statement.

## Supported commands

| Command | Behaviour |
| --- | --- |
| `requires <product> <version>` | recorded |
| `currentUnit -l <u> -a <u> -t <u>` | sets linear / angular / time units |
| `fileInfo "<key>" "<value>"` | recorded |
| `createNode <type> [-n name] [-p parent] [-s]` | creates a node and selects it; `-s` keeps an existing shared node |
| `rename -uid "<uuid>"` | sets the selected node's uid |
| `rename <newName>` | renames the selected node |
| `setAttr [-k on\|off] [-s idx] [-type "<t>"] "<attr>" [<values...>]` | sets an attribute on the selected node (`.t`) or an explicit `node.attr` |
| `addAttr -sn <name> [-ln <name>] [-at <type>] ...` | records a dynamic attribute |
| `select [-ne] <name>...` | selects / deselects nodes |
| `parent [-add] [-w] <child> [<parent>]` | parents a node (`-add` instancing, `-w` to world) |
| `connectAttr <src> <dst> [-na]` | records an attribute connection |
| `disconnectAttr <src> <dst>` | removes a recorded connection |
| `file [-r] [-dr] [-rpr <prefix>] [-ns <ns>] <path>` | records a file reference (string observed, not loaded) |
| `relationship ...` | recorded (not evaluated) |

Anything else is reported as *skipped* and never aborts a load. Complex
payloads that cannot be typed (e.g. `polyFaces` topology blocks) are kept
verbatim rather than failing the statement.

## The yAMA terminal

```
yAMA> createNode transform -n "locator1";
  created transform node 'locator1' (id=1)
yAMA> setAttr ".t" -type "double3" 0 5 0;
  locator1.t = 0 5 0
```

Statements may span lines; the prompt keeps reading until a `;` ends the
statement. Meta commands (prefixed with `:`):

```
:help          show help
:nodes         list nodes, attributes, parents and uids
:units         show current units
:requires      show required products
:connections   show recorded attribute connections
:clear         reset the scene
:load <path>   load a Maya ASCII / MEL file
:quit          exit
```

## Layout

```
src/lexer.rs        tokenizer (comments, strings, numbers, words, ;)
src/parser.rs       statement parser (keyword, options, arguments)
src/scene.rs        in-memory scene model (nodes, attributes, units, uids)
src/interpreter.rs  execute statements against the scene
src/repl.rs         yAMA terminal (REPL + file loader)
src/main.rs         command-line driver
tests/sample_test.rs  golden test on data/samples/simple_locator.ma
```

## Testing

```sh
cargo test
```

The integration test parses and executes `data/samples/simple_locator.ma`
and asserts the resulting scene (two nodes, parent/child, uid, `.t` value,
keyable flag, units and `requires`).

## Known limitations

- A viewer/interpreter only: no rendering, no animation evaluation.
- MEL expressions (backtick command substitution, arithmetic) are not
  evaluated; such statements are reported per-statement and the load
  continues.
- `requires` / `fileInfo` / `connectAttr` record state; `file -r` records a
  reference but does not load the referenced file.
- `createNode` auto-generates a name when `-n` is omitted.