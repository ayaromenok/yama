//! Execute parsed MEL statements against the scene.
//!
//! Implements the MEL subset documented in `doc/FileFormats.pdf`:
//! `requires`, `currentUnit`, `fileInfo`, `createNode`, `rename`, `setAttr`,
//! `addAttr`, `select`, `parent`, `connectAttr`, `disconnectAttr`, `file`,
//! plus `relationship` (recorded only). Unknown commands are reported as
//! skipped and never abort a load.

use crate::parser::{Statement, Value};
use crate::scene::{AttrValue, Scene};

/// An execution failure on a specific line.
#[derive(Debug)]
pub struct ExecError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ExecError {}

impl ExecError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        ExecError { line, message: message.into() }
    }
}

/// Execute one statement against `scene`. Returns a short human-readable
/// note on success, or an `ExecError` describing the problem.
pub fn execute(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let line = stmt.line;
    match stmt.command.as_str() {
        "requires" => exec_requires(scene, stmt, line),
        "currentUnit" => exec_current_unit(scene, stmt),
        "fileInfo" => exec_file_info(scene, stmt, line),
        "createNode" => exec_create_node(scene, stmt, line),
        "rename" => exec_rename(scene, stmt, line),
        "setAttr" => exec_set_attr(scene, stmt, line),
        "addAttr" => exec_add_attr(scene, stmt, line),
        "select" => exec_select(scene, stmt, line),
        "parent" => exec_parent(scene, stmt, line),
        "connectAttr" => exec_connect_attr(scene, stmt, line),
        "disconnectAttr" => exec_disconnect_attr(scene, stmt, line),
        "file" => exec_file(scene, stmt, line),
        "relationship" => Ok(format!(
            "relationship: recorded ({})",
            stmt.args.iter().map(|a| a.as_text()).collect::<Vec<_>>().join(" ")
        )),
        other => Ok(format!("skipped '{}': command not implemented", other)),
    }
}

// ---------------------------------------------------------------- requires

fn exec_requires(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "requires needs <product> <version>"));
    }
    let product = stmt.args[0].as_text();
    let version = stmt.args[1].as_text();
    scene.add_requirement(product.clone(), version.clone());
    Ok(format!("required {} \"{}\"", product, version))
}

// ----------------------------------------------------------- currentUnit

fn exec_current_unit(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    scene.set_units(
        stmt.option_str("-l"),
        stmt.option_str("-a"),
        stmt.option_str("-t"),
    );
    Ok(format!("units: {}", scene.units))
}

// -------------------------------------------------------------- fileInfo

fn exec_file_info(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "fileInfo needs <key> <value>"));
    }
    let key = stmt.args[0].as_text();
    let value = stmt.args[1].as_text();
    scene.add_file_info(key.clone(), value.clone());
    Ok(format!("fileInfo {} = \"{}\"", key, value))
}

// ------------------------------------------------------------ createNode

fn exec_create_node(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let node_type = stmt
        .args
        .first()
        .and_then(|a| a.as_str().map(String::from))
        .ok_or_else(|| ExecError::new(line, "createNode needs a node type"))?;

    let name = match stmt.option_str("-n") {
        Some(n) => n,
        None => scene.auto_name(&node_type),
    };
    let parent = stmt.option_str("-p");
    let shared = stmt.has_flag("-s");

    // `-s` means "keep the existing shared node" (default cameras etc.).
    if let Some(idx) = scene.find_by_name(&name) {
        if shared {
            let id = scene.nodes[idx].id;
            scene.set_selection(vec![id]);
            return Ok(format!("shared node '{}' kept (id={})", name, id));
        }
        return Err(ExecError::new(line, format!("node '{}' already exists", name)));
    }

    // The file format guarantees "nothing is referenced until it is created".
    if let Some(p) = &parent {
        if scene.find_by_name(p).is_none() {
            return Err(ExecError::new(line, format!("parent node '{}' not found", p)));
        }
    }

    let idx = scene.add_node(name.clone(), node_type.clone());
    if let Some(p) = parent {
        scene.nodes[idx].parent = Some(p);
    }
    let id = scene.nodes[idx].id;
    // Maya selects the just-created node.
    scene.set_selection(vec![id]);
    Ok(format!(
        "created {} node '{}' (id={})",
        node_type, name, id
    ))
}

// ---------------------------------------------------------------- rename

fn exec_rename(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let selected = scene.selected_indices();
    if selected.is_empty() {
        return Err(ExecError::new(line, "rename needs a selected node"));
    }

    if let Some(uid) = stmt.option_str("-uid") {
        for idx in &selected {
            scene.nodes[*idx].uid = Some(uid.clone());
        }
        return Ok(format!("uid {} set on {} node(s)", uid, selected.len()));
    }

    if let Some(new_name) = stmt.args.first().and_then(|a| a.as_str().map(String::from)) {
        let mut old = Vec::new();
        for idx in &selected {
            old.push(scene.nodes[*idx].name.clone());
            scene.nodes[*idx].name = new_name.clone();
        }
        return Ok(format!("renamed {} -> '{}'", old.join(", "), new_name));
    }

    Err(ExecError::new(
        line,
        "rename needs a new name or a -uid argument",
    ))
}

// --------------------------------------------------------------- setAttr

fn parse_bool(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" | "1" => Some(true),
        "no" | "false" | "off" | "0" => Some(false),
        _ => None,
    }
}

fn collect_numbers(args: &[Value]) -> Option<Vec<f64>> {
    args.iter()
        .map(|a| match a {
            Value::Number(n) => Some(*n),
            Value::Word(w) => w.parse().ok(),
            Value::Str(_) => None,
        })
        .collect()
}

fn value_text(v: &Value) -> String {
    v.as_text()
}

/// Build an `AttrValue` from a declared `-type` and the value payload.
fn typed_value(type_name: &str, args: &[Value], line: usize) -> Result<AttrValue, ExecError> {
    match type_name.to_ascii_lowercase().as_str() {
        "bool" | "boolean" => {
            if args.len() != 1 {
                return Err(ExecError::new(line, format!("bool needs 1 value, got {}", args.len())));
            }
            match &args[0] {
                Value::Number(n) => Ok(AttrValue::Bool(*n != 0.0)),
                other => parse_bool(&other.as_text())
                    .map(AttrValue::Bool)
                    .ok_or_else(|| ExecError::new(line, format!("expected a boolean, got '{}'", other.as_text()))),
            }
        }
        "string" => {
            if args.is_empty() {
                return Err(ExecError::new(line, "string needs a value"));
            }
            Ok(AttrValue::Str(args.iter().map(value_text).collect::<Vec<_>>().join(" ")))
        }
        "double3" | "float3" | "point3" | "color3" | "double3a" | "color3f" => {
            let nums = collect_numbers(args)
                .ok_or_else(|| ExecError::new(line, format!("expected 3 numbers for '{}'", type_name)))?;
            if nums.len() != 3 {
                return Err(ExecError::new(line, format!("expected 3 values, got {}", nums.len())));
            }
            Ok(AttrValue::Vec3([nums[0], nums[1], nums[2]]))
        }
        _ => {
            // Unknown / unhandled type: keep numbers as a list, else raw text.
            if let Some(nums) = collect_numbers(args) {
                return Ok(AttrValue::FloatList(nums));
            }
            Ok(AttrValue::Str(args.iter().map(value_text).collect::<Vec<_>>().join(" ")))
        }
    }
}

/// Build an `AttrValue` by inferring the type from the payload.
fn inferred_value(args: &[Value], line: usize) -> Result<AttrValue, ExecError> {
    if args.is_empty() {
        return Err(ExecError::new(line, "setAttr needs a value"));
    }
    if args.len() == 1 {
        if let Value::Number(n) = &args[0] {
            return Ok(AttrValue::Float(*n));
        }
        let text = args[0].as_text();
        if let Some(b) = parse_bool(&text) {
            return Ok(AttrValue::Bool(b));
        }
        return Ok(AttrValue::Str(text));
    }
    if let Some(nums) = collect_numbers(args) {
        if nums.len() == 3 {
            return Ok(AttrValue::Vec3([nums[0], nums[1], nums[2]]));
        }
        return Ok(AttrValue::FloatList(nums));
    }
    // Complex / unrecognised payload (e.g. `polyFaces` topology blocks made
    // of `f`/`mu` sub-tokens). Keep it verbatim rather than failing the load.
    Ok(AttrValue::Str(
        args.iter().map(|a| a.as_text()).collect::<Vec<_>>().join(" "),
    ))
}

fn exec_set_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    // First string/word arg is the attribute identifier; the rest is payload.
    let attr = match stmt.args.first() {
        Some(Value::Str(s)) => s.clone(),
        Some(Value::Word(w)) => w.clone(),
        Some(Value::Number(_)) => {
            return Err(ExecError::new(line, "setAttr: attribute name must not be a number"))
        }
        None => return Err(ExecError::new(line, "setAttr needs an attribute name")),
    };
    if attr.is_empty() {
        return Err(ExecError::new(line, "setAttr needs an attribute name"));
    }

    let type_name = stmt.option_str("-type");
    let subvalue = stmt.option_value("-s").and_then(|v| v.as_f64());
    let keyable = match stmt.option_str("-k") {
        Some(v) => Some(
            parse_bool(&v)
                .ok_or_else(|| ExecError::new(line, format!("setAttr: bad -k value '{}'", v)))?,
        ),
        None => None,
    };

    // Target node: ".attr" -> selected node(s); "node.attr" -> that node.
    let targets: Vec<usize> = if let Some((node_part, _)) = attr.split_once('.') {
        if node_part.is_empty() {
            scene.selected_indices()
        } else if let Some(idx) = scene.find_by_name(node_part) {
            vec![idx]
        } else {
            return Err(ExecError::new(line, format!("node '{}' not found", node_part)));
        }
    } else {
        scene.selected_indices()
    };

    if targets.is_empty() {
        return Err(ExecError::new(
            line,
            "setAttr needs a selected node (or an explicit node.attr)",
        ));
    }

    let payload = &stmt.args[1..];
    let mut notes = Vec::new();

    for idx in targets {
        let node = &mut scene.nodes[idx];
        if let Some(k) = keyable {
            node.set_keyable(attr.clone(), k);
        }

        let attr_name = attr.strip_prefix('.').unwrap_or(&attr);

        if payload.is_empty() {
            // Only keyability / sub-value was given.
            match subvalue {
                Some(sv) => notes.push(format!("{}.{} subvalue {}", node.name, attr_name, sv)),
                None => notes.push(format!("{}.{} (keyable set)", node.name, attr_name)),
            }
            continue;
        }

        let value = match &type_name {
            Some(t) => typed_value(t, payload, line),
            None => inferred_value(payload, line),
        }?;

        node.set_attr(attr.clone(), value.clone());
        notes.push(format!("{}.{} = {}", node.name, attr_name, value));
    }

    Ok(notes.join("; "))
}

// --------------------------------------------------------------- addAttr

fn exec_add_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let selected = scene.selected_indices();
    if selected.is_empty() {
        return Err(ExecError::new(line, "addAttr needs a selected node"));
    }
    let name = stmt
        .option_str("-sn")
        .or_else(|| stmt.option_str("-ln"))
        .ok_or_else(|| ExecError::new(line, "addAttr needs -sn/-ln <name>"))?;
    let attr_type = stmt.option_str("-at").unwrap_or_else(|| "double".into());

    for idx in selected {
        let node = &mut scene.nodes[idx];
        if !node.attributes.iter().any(|(a, _)| *a == name) {
            node.attributes.push((name.clone(), AttrValue::Float(0.0)));
        }
    }
    Ok(format!("added dynamic attribute '{}' ({})", name, attr_type))
}

// --------------------------------------------------------------- select

fn exec_select(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let deselect = stmt.has_flag("-ne");
    let mut names = Vec::new();
    for arg in &stmt.args {
        match arg.as_str() {
            Some(s) => names.push(s.to_string()),
            None => return Err(ExecError::new(line, "select: expected a node name")),
        }
    }
    if names.is_empty() {
        return Err(ExecError::new(line, "select needs a node name"));
    }

    let mut notes = Vec::new();
    for name in &names {
        if name.starts_with(':') {
            // Global nodes (:time1, :defaultLightSet, ...) are not in the scene.
            notes.push(format!("skipped global node '{}'", name));
            continue;
        }
        match scene.find_by_name(name) {
            Some(idx) => {
                let id = scene.nodes[idx].id;
                if deselect {
                    scene.deselect(id);
                    notes.push(format!("deselected '{}'", name));
                } else {
                    scene.select(id);
                    notes.push(format!("selected '{}'", name));
                }
            }
            None => return Err(ExecError::new(line, format!("node '{}' not found", name))),
        }
    }
    Ok(notes.join("; "))
}

// --------------------------------------------------------------- parent

fn exec_parent(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let instancing = stmt.has_flag("-add");
    let world = stmt.has_flag("-w");

    let mut names = Vec::new();
    for arg in &stmt.args {
        match arg.as_str() {
            Some(s) => names.push(s.to_string()),
            None => return Err(ExecError::new(line, "parent: expected a node name")),
        }
    }
    if names.is_empty() {
        return Err(ExecError::new(line, "parent needs a child name"));
    }
    let child = names[0].clone();
    let child_idx = scene
        .find_by_name(&child)
        .ok_or_else(|| ExecError::new(line, format!("node '{}' not found", child)))?;

    if world {
        scene.nodes[child_idx].parent = None;
        return Ok(format!("parented '{}' to world", child));
    }

    if names.len() < 2 {
        return Err(ExecError::new(line, "parent needs both a child and a parent name"));
    }
    let parent_name = names[1].clone();
    if scene.find_by_name(&parent_name).is_none() {
        return Err(ExecError::new(line, format!("parent node '{}' not found", parent_name)));
    }
    scene.nodes[child_idx].parent = Some(parent_name.clone());
    Ok(format!(
        "parented '{}' -> '{}'{}",
        child,
        parent_name,
        if instancing { " (instanced)" } else { "" }
    ))
}

// ------------------------------------------------------------ connectAttr

fn exec_connect_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "connectAttr needs source and destination"));
    }
    let src = value_text(&stmt.args[0]);
    let dst = value_text(&stmt.args[1]);
    scene.add_connection(src.clone(), dst.clone());
    Ok(format!("connected {} -> {}", src, dst))
}

// -------------------------------------------------------- disconnectAttr

fn exec_disconnect_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "disconnectAttr needs source and destination"));
    }
    let src = value_text(&stmt.args[0]);
    let dst = value_text(&stmt.args[1]);
    scene.remove_connection(&src, &dst);
    Ok(format!("disconnected {} -> {}", src, dst))
}

// ------------------------------------------------------------------ file

fn exec_file(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let referenced = stmt.has_flag("-r");
    let defer = stmt.has_flag("-dr");
    let prefix = stmt
        .option_str("-rpr")
        .or_else(|| stmt.option_str("-ns"))
        .unwrap_or_default();
    let path = stmt
        .args
        .last()
        .map(value_text)
        .ok_or_else(|| ExecError::new(line, "file needs a path argument"))?;
    scene.add_file_reference(path.clone(), prefix, referenced);
    Ok(format!(
        "file {}{} ({})",
        if referenced { "reference " } else { "" },
        path,
        if defer { "deferred" } else { "now" }
    ))
}