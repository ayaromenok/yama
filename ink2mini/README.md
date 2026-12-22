# ink2mini — yaMEL in Rust

A basic MAYA Embedded Language (MEL) parser and interpreter for yAMA
( *yet another modelling application* ), written in Rust.

It reads Maya ASCII scene files (`.ma`) and runs their commands in a
**Maya-style GUI** — the yaMA viewport — with a software 3D render and a
command/log panel, and in a CLI terminal for headless use.

## Build & run

```sh
cargo build
```

```sh
# start the yaMA GUI with the test scene (default)
cargo run --release

# start the GUI with a specific scene
cargo run --release -- ../data/samples/simple_shpere.ma

# use the CLI terminal instead of the GUI
cargo run --release -- --cli [../data/samples/simple_locator.ma]

# load a file, print the transcript and exit
cargo run --release -- ../data/samples/simple_locator.ma --script
```

The binary is also available as `target/release/yama` (or `target/debug/yama`).

## The yaMA GUI

A dark Maya-inspired layout:

```
┌──────────────────────────────────────────────────────────┐
│ File  View  Help                                   sel: … │  ← menu bar
├──────────────────────────────────────────────────────────┤
│ 🔄 Reload  ▦ Grid  ⌂ Frame All  ⟲ Reset  ✕ Clear  nodes: N│  ← toolbar
├───────────────────────────────────────┬──────────────────┤
│                                       │ COMMAND WINDOW    │
│          3D VIEWPORT                  │ (MEL)             │
│   (software painter's-algorithm       │  yAMA> setAttr …  │
│    sphere render + grid/axes)         │  ✓ locator1.t …   │
│                                       │ ┌────────────────┐│
│                                       │ │ MEL> _         ││  ← input row
│                                       ├──────────────────┤
│                                       │ LOG              │
│                                       │  info/warn/error │
├───────────────────────────────────────┴──────────────────┤
│ scene: simple_shpere.ma │ 3 nodes │ sel: pSphereShape1   │  ← status bar
└──────────────────────────────────────────────────────────┘
```

### 3D navigation (standard Maya mouse controls)

| Gesture | Action |
| --- | --- |
| **Middle mouse drag** | orbit (turntable) |
| **Ctrl+Middle drag** / **Alt+Right drag** | pan |
| **Alt+Left drag** / **mouse wheel** | dolly (zoom) |
| **Left click** | select a mesh |

The viewport renders the scene offline-safe: meshes are built from the
`polySphere`/`makeNurbSphere` nodes via the transform chain of the mesh
shape they drive (`<primitive>.out → <shape>.i`), with a grid and RGB
axes under the origin. Maya-orange is the selection colour.

The command window takes MEL (multi-line statements supported — press
Enter and continue until a `;` terminates the statement) plus `:` meta
commands; the log window below it keeps the structured info/warn/error
history.

### Command-line modes

| Invocation | Behaviour |
| --- | --- |
| `yama` | GUI with the default test scene (`data/samples/simple_shpere.ma`) |
| `yama <file.ma>` | GUI with the given scene |
| `yama --cli [<file.ma>]` | CLI MEL terminal (no GUI) |
| `yama <file.ma> --script` | headless load: transcript + scene print, exit with non-zero status on errors |
| `yama --gui <file.ma>` | same as `yama <file.ma>` |
| `yama --help` / `--version` | help / version |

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

## The CLI terminal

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
:units        show current units
:requires     show required products
:clear        reset the scene
:load <path>  load a Maya ASCII/MEL file
:quit         exit the terminal
```

## Layout

```
src/lexer.rs       tokenizer (comments, strings, numbers, words, ;)
src/parser.rs      statement parser (keyword, options, args)
src/scene.rs       in-memory scene model (nodes, attributes, units, uids)
src/interpreter.rs execute statements against the scene
src/geometry.rs    build world-space meshes from primitives + transforms
src/render.rs      software viewport renderer + Maya-style camera
src/app.rs         the yaMA GUI (eframe/egui): layout, menus, panels
src/repl.rs        yAMA terminal (REPL + file loader, shared with the GUI)
src/main.rs        command-line driver (GUI / --cli / --script)
tests/sample_test.rs     golden test on data/samples/simple_locator.ma
tests/gui_smoke_test.rs  headless tests: mesh build, framing, ray picking
```

## Known limitations

- No animation evaluation; the scene is rendered from its current attribute
  state.
- MEL expressions in files (e.g. backtick command substitution) are not
  evaluated; `scriptNode`-like setAttrs are recorded/skipped per statement.
- Only sphere primitives (`polySphere`, `makeNurbSphere`) are rendered;
  other geometries are skipped gracefully.
- `requires`/`fileInfo`/`connectAttr` record state; `file -r` records a
  reference but does not load the referenced file.
- Node names: `createNode` auto-generates a name if `-n` is missing.
