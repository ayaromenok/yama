//! Execute parsed MEL statements against a [`Scene`].
//!
//! Each command returns a human-readable confirmation string (printed by
//! the yAMA terminal) or an [`ExecError`]. Loading a file never aborts on
//! one bad statement: [`load_source`] collects per-statement errors and
//! keeps going, as Maya does for unsupported constructs.

use crate::lexer::{lex, LexError};
use crate::parser::{parse, ArgValue, Statement};
use crate::scene::{AttrValue, Scene};

#[derive(Debug, Clone, PartialEq)]
pub struct ExecError {
    pub line: usize,
    pub message: String,
}

impl ExecError {
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self { line, message: message.into() }
    }
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}
impl std::error::Error for ExecError {}

pub struct LoadReport {
    pub executed: usize,
    pub skipped: Vec<String>,
    pub errors: Vec<ExecError>,
}

impl LoadReport {
    pub fn is_clean(&self) -> bool {
        self.errors.is_empty()
    }
}

fn err<T>(line: usize, msg: impl Into<String>) -> Result<T, ExecError> {
    Err(ExecError::new(line, msg))
}

/// Check the `//Maya` header required by the ASCII format (warning only).
pub fn check_header(source: &str) -> Option<String> {
    if source.get(..6) == Some("//Maya") {
        None
    } else {
        Some("missing '//Maya' header (first 6 characters must be //Maya)".into())
    }
}

pub fn load_source(scene: &mut Scene, source: &str) -> Result<LoadReport, LexError> {
    let tokens = lex(source)?;
    let stmts = match parse(&tokens) {
        Ok(s) => s,
        Err(e) => {
            return Ok(LoadReport {
                executed: 0,
                skipped: vec![format!("parse error: {e}")],
                errors: vec![ExecError::new(e.line, e.message)],
            });
        }
    };
    let mut report = LoadReport { executed: 0, skipped: Vec::new(), errors: Vec::new() };
    for stmt in &stmts {
        match execute(scene, stmt) {
            Ok(msg) if msg.starts_with("skipped") => report.skipped.push(msg),
            Ok(_) => report.executed += 1,
            Err(e) => report.errors.push(e),
        }
    }
    Ok(report)
}

pub fn execute(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let line = stmt.line;
    match stmt.keyword.as_str() {
        "requires" => exec_requires(scene, stmt),
        "currentUnit" => exec_current_unit(scene, stmt),
        "fileInfo" => exec_file_info(scene, stmt),
        "createNode" => exec_create_node(scene, stmt),
        "rename" => exec_rename(scene, stmt),
        "setAttr" => exec_set_attr(scene, stmt),
        "select" => exec_select(scene, stmt),
        "parent" => exec_parent(scene, stmt),
        "addAttr" => exec_add_attr(scene, stmt),
        "connectAttr" => exec_connect_attr(scene, stmt),
        "disconnectAttr" => exec_disconnect_attr(scene, stmt),
        "file" => exec_file(scene, stmt),
        "relationship" => Ok(format!(
            "relationship: recorded ({} positional argument(s))",
            stmt.positionals().len()
        )),
        other => Ok(format!("skipped '{other}': command not implemented (unsupported)")),
    }
    .map_err(|e: ExecError| if e.line == 0 { ExecError::new(line, e.message) } else { e })
}

fn exec_requires(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let pos = stmt.positionals();
    if pos.len() < 2 {
        return err(stmt.line, "requires <product> <version>");
    }
    let (Some(product), Some(version)) = (pos[0].as_text(), pos[1].as_text()) else {
        return err(stmt.line, "requires: product and version must be words/strings");
    };
    scene.requires.push((product.to_owned(), version.to_owned()));
    Ok(format!("requires {product} {version}"))
}

fn exec_current_unit(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    if let Some(v) = stmt.option_text("-l") { scene.units.linear = Some(v); }
    if let Some(v) = stmt.option_text("-a") { scene.units.angular = Some(v); }
    // Maya uses both `-t` (in the samples) and `-f` (documented).
    if let Some(v) = stmt.option_text("-t").or_else(|| stmt.option_text("-f")) {
        scene.units.time = Some(v);
    }
    if scene.units.linear.is_none() && scene.units.angular.is_none() && scene.units.time.is_none() {
        return err(stmt.line, "currentUnit: no -l/-a/-t/-f option given");
    }
    Ok(format!(
        "currentUnit: linear={:?} angular={:?} time={:?}",
        scene.units.linear, scene.units.angular, scene.units.time
    ))
}

fn exec_file_info(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let pos = stmt.positionals();
    if pos.len() < 2 {
        return err(stmt.line, "fileInfo <key> <value>");
    }
    let (Some(k), Some(v)) = (pos[0].as_text(), pos[1].as_text()) else {
        return err(stmt.line, "fileInfo: key and value must be words/strings");
    };
    scene.file_info.insert(k.to_owned(), v.to_owned());
    Ok(format!("fileInfo {k} = {v}"))
}

fn exec_create_node(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let Some(node_type) = stmt.first_positional_text() else {
        return err(stmt.line, "createNode <type> [-n name] [-p parent] [-s]");
    };
    let parent = stmt.option_text("-p");
    if let Some(p) = &parent {
        if scene.get(p).is_none() {
            return err(stmt.line, format!("createNode: parent '{p}' does not exist"));
        }
    }
    if let Some(name) = stmt.option_text("-n") {
        if stmt.has_flag("-s") {
            if let Some(idx) = scene.find(&name) {
                // `-s`: keep an existing shared node instead of duplicating.
                let existing = &scene.nodes[idx];
                let (t, id) = (existing.node_type.clone(), existing.id);
                scene.select_only(&name);
                return Ok(format!("createNode -s: reused existing {t} node '{name}' (id={id})"));
            }
        }
        if scene.find(&name).is_some() {
            return err(stmt.line, format!("createNode: node '{name}' already exists"));
        }
        let id = scene.next_id();
        scene.nodes.push(crate::scene::Node::new(id, name.clone(), node_type.clone(), parent.clone()));
        scene.select_only(&name);
        return Ok(format!("created {node_type} node '{name}' (id={id})"));
    }
    let name = scene.unique_name(&node_type);
    let id = scene.next_id();
    scene.nodes.push(crate::scene::Node::new(id, name.clone(), node_type.clone(), parent.clone()));
    scene.select_only(&name);
    Ok(format!("created {node_type} node '{name}' (id={id})"))
}

fn exec_rename(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    if scene.selection.is_empty() {
        return err(stmt.line, "rename requires a selected node");
    }
    if let Some(uid) = stmt.option_text("-uid") {
        let names: Vec<String> = scene.selection.clone();
        for name in &names {
            if let Some(idx) = scene.find(name) {
                scene.nodes[idx].uid = Some(uid.clone());
            }
        }
        return Ok(format!("uid {uid} set on {} node(s): {}", names.len(), names.join(", ")));
    }
    let Some(new_name) = stmt.first_positional_text() else {
        return err(stmt.line, "rename [-uid <uuid>] | <newName>");
    };
    let old = scene.selection[0].clone();
    if scene.find(&new_name).is_some() && new_name != old {
        return err(stmt.line, format!("rename: node '{new_name}' already exists"));
    }
    scene.rename_node(&old, &new_name);
    Ok(format!("renamed '{old}' to '{new_name}'"))
}

fn parse_bool(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" | "1" => Some(true),
        "no" | "false" | "off" | "0" => Some(false),
        _ => None,
    }
}

fn resolve_target(scene: &Scene, attr: &str, line: usize) -> Result<(usize, String), ExecError> {
    match attr.split_once('.') {
        Some((node_part, suffix)) if !node_part.is_empty() => {
            let idx = scene
                .find(node_part)
                .ok_or_else(|| ExecError::new(line, format!("setAttr: unknown node '{node_part}'")))?;
            Ok((idx, suffix.to_owned()))
        }
        _ => {
            // `.attr` (or bare attr): apply to the selected node.
            let Some(name) = scene.selection.first().cloned() else {
                return err(line, format!("setAttr '{attr}' with no selected node"));
            };
            let idx = scene.find(&name).ok_or_else(|| ExecError::new(line, format!("selected node '{name}' not found")))?;
            Ok((idx, attr.strip_prefix('.').unwrap_or(attr).to_owned()))
        }
    }
}

fn exec_set_attr(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let Some(attr) = stmt.first_positional_text() else {
        return err(stmt.line, "setAttr [-k on|off] [-type \"type\"] <attr> [values...]");
    };
    let (idx, key) = resolve_target(scene, &attr, stmt.line)?;
    if let Some(k) = stmt.option_text("-k") {
        let Some(keyable) = parse_bool(&k) else {
            return err(stmt.line, format!("setAttr: invalid -k value '{k}'"));
        };
        scene.nodes[idx].keyable.insert(key.clone(), keyable);
    }
    let values: Vec<&ArgValue> = stmt.positionals().into_iter().skip(1).collect();
    let value = if values.is_empty() {
        // e.g. `setAttr -k off ".v";` — no payload, just the -k flag.
        AttrValue::Unset
    } else if values.iter().all(|v| v.is_number()) {
        AttrValue::Numbers(values.iter().filter_map(|v| v.as_f64()).collect())
    } else if values.len() == 1 {
        match values[0] {
            ArgValue::Str(s) => AttrValue::Str(s.clone()),
            ArgValue::Word(w) if parse_bool(w).is_some() => AttrValue::Bool(parse_bool(w).unwrap()),
            _ => AttrValue::Word(values.iter().map(|v| match v {
                ArgValue::Word(w) => w.clone(),
                ArgValue::Str(s) => format!("\"{s}\"") ,
                ArgValue::Num(n) => crate::scene::format_number(*n),
            }).collect::<Vec<_>>().join(" ")),
        }
    } else {
        AttrValue::Word(values.iter().map(|v| match v {
            ArgValue::Word(w) => w.clone(),
            ArgValue::Str(s) => format!("\"{s}\"") ,
            ArgValue::Num(n) => crate::scene::format_number(*n),
        }).collect::<Vec<_>>().join(" "))
    };
    let node_name = scene.nodes[idx].name.clone();
    scene.nodes[idx].attrs.insert(key.clone(), value.clone());
    Ok(format!("{node_name}.{key} = {}", value.display()))
}

fn exec_select(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let names: Vec<String> = stmt.positionals().into_iter().filter_map(|v| v.as_text().map(str::to_owned)).collect();
    if names.is_empty() {
        scene.selection.clear();
        return Ok("selection cleared".into());
    }
    // `-ne` selects by name exclusively (as in the samples, where
    // `select -ne :time1;` is followed by setAttr on that node).
    // Global (`:name`) nodes are pre-existing in Maya, so materialise
    // a placeholder for one that was never created.
    let mut resolved = Vec::new();
    for name in &names {
        if scene.find(name).is_some() {
            resolved.push(name.strip_prefix(':').unwrap_or(name).to_owned());
        } else if name.starts_with(':') {
            let bare = name.trim_start_matches(':').to_owned();
            let id = scene.next_id();
            scene.nodes.push(crate::scene::Node::new(id, bare.clone(), "global".into(), None));
            resolved.push(bare);
        } else {
            return err(stmt.line, format!("select: unknown node '{name}'"));
        }
    }
    scene.selection = resolved.clone();
    Ok(format!("selected: {}", resolved.join(", ")))
}

fn exec_parent(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let names: Vec<String> = stmt.positionals().into_iter().filter_map(|v| v.as_text().map(str::to_owned)).collect();
    if stmt.has_flag("-w") {
        for name in &names {
            let Some(idx) = scene.find(name) else {
                return err(stmt.line, format!("parent -w: unknown node '{name}'"));
            };
            scene.nodes[idx].parent = None;
        }
        return Ok(format!("unparented (world): {}", names.join(", ")));
    }
    if names.len() < 2 {
        return err(stmt.line, "parent <child> [<parent>]");
    }
    let (child, parent) = (&names[0], &names[1]);
    let (Some(ci), Some(pi)) = (scene.find(child), scene.find(parent)) else {
        return err(stmt.line, format!("parent: unknown node '{child}' or '{parent}'"));
    };
    if ci == pi {
        return err(stmt.line, "parent: cannot parent a node to itself");
    }
    if stmt.has_flag("-add") {
        // Instancing: keep the existing parent, record the extra one by
        // storing the new parent (basic model has one parent slot).
    }
    scene.nodes[ci].parent = Some(parent.clone());
    Ok(format!("parented '{child}' under '{parent}'"))
}

fn exec_add_attr(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let Some(short) = stmt.option_text("-sn") else {
        return err(stmt.line, "addAttr -sn <shortName> ... (on selected node)");
    };
    let Some(name) = scene.selection.first().cloned() else {
        return err(stmt.line, "addAttr requires a selected node");
    };
    let Some(idx) = scene.find(&name) else {
        return err(stmt.line, format!("selected node '{name}' not found"));
    };
    scene.nodes[idx].dynamic_attrs.push(short.clone());
    Ok(format!("added dynamic attribute '{short}' to '{name}'"))
}

fn exec_connect_attr(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let pos: Vec<String> = stmt.positionals().into_iter().filter_map(|v| v.as_text().map(str::to_owned)).collect();
    if pos.len() < 2 {
        return err(stmt.line, "connectAttr <source> <destination> [-na]");
    }
    let na = stmt.has_flag("-na");
    scene.connections.push((pos[0].clone(), pos[1].clone(), na));
    Ok(format!("connected {} -> {} {}", pos[0], pos[1], if na { "(-na)" } else { "" }).trim().into())
}

fn exec_disconnect_attr(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let pos: Vec<String> = stmt.positionals().into_iter().filter_map(|v| v.as_text().map(str::to_owned)).collect();
    if pos.len() < 2 {
        return err(stmt.line, "disconnectAttr <source> <destination>");
    }
    let before = scene.connections.len();
    scene.connections.retain(|(s, d, _)| !(s == &pos[0] && d == &pos[1]));
    if scene.connections.len() == before {
        return err(stmt.line, format!("disconnectAttr: no connection {} -> {}", pos[0], pos[1]));
    }
    Ok(format!("disconnected {} -> {}", pos[0], pos[1]))
}

fn exec_file(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let Some(path) = stmt.first_positional_text() else {
        return err(stmt.line, "file [-r] [-dr] [-rpr <prefix>] <path>");
    };
    if stmt.has_flag("-r") {
        let prefix = stmt.option_text("-rpr").or_else(|| stmt.option_text("-ns"));
        scene.file_refs.push((prefix.clone(), path.clone(), stmt.has_flag("-dr")));
        return Ok(format!("file reference: {path} (prefix={prefix:?}, deferred={})", stmt.has_flag("-dr")));
    }
    Ok(format!("file: '{path}' (open/write not implemented; recorded as a request)"))
}
