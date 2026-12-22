//! Execute parsed MEL statements against the scene.
//!
//! Supported commands (per the Maya ASCII / MEL documentation in `doc/*.pdf`):
//!   requires, currentUnit, fileInfo, createNode, rename, setAttr, select,
//!   parent, addAttr, connectAttr, disconnectAttr, file, relationship.
//!
//! Anything else is reported as "not implemented (skipped)" and is not fatal.

use crate::parser::{Statement, Value};
use crate::scene::{AttrValue, Scene};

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

/// Execute one statement. On success returns a short human-readable note;
/// on failure returns an `ExecError` with the offending line.
pub fn execute(scene: &mut Scene, stmt: &Statement) -> Result<String, ExecError> {
    let line = stmt.line;
    match stmt.keyword.as_str() {
        "requires" => exec_requires(scene, stmt, line),
        "currentUnit" => exec_current_unit(scene, stmt, line),
        "fileInfo" => exec_file_info(scene, stmt, line),
        "createNode" => exec_create_node(scene, stmt, line),
        "rename" => exec_rename(scene, stmt, line),
        "setAttr" => exec_set_attr(scene, stmt, line),
        "select" => exec_select(scene, stmt, line),
        "parent" => exec_parent(scene, stmt, line),
        "addAttr" => exec_add_attr(scene, stmt, line),
        "connectAttr" => exec_connect_attr(scene, stmt, line),
        "disconnectAttr" => exec_disconnect_attr(scene, stmt, line),
        "file" => exec_file(scene, stmt, line),
        "relationship" => Ok(format!(
            "relationship: recorded ({})",
            stmt.args
                .iter()
                .filter_map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        )),
        other => Ok(format!("skipped '{}': command not implemented (unsupported)", other)),
    }
}

// ---------------------------------------------------------------- requires

fn exec_requires(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "requires requires a product name and a version"));
    }
    let product = stmt.args[0]
        .as_str()
        .map(String::from)
        .ok_or_else(|| ExecError::new(line, "requires: product must be a word or string"))?;
    let version = stmt.args[1]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| stmt.args[1].as_f64().map(|n| n.to_string()).unwrap_or_default());
    scene.add_requirement(product.clone(), version.clone());
    Ok(format!("required {} \"{}\"", product, version))
}

// ----------------------------------------------------------- currentUnit

fn exec_current_unit(scene: &mut Scene, stmt: &Statement, _line: usize) -> Result<String, ExecError> {
    let linear = stmt.option_str("-l");
    let angular = stmt.option_str("-a");
    let time = stmt.option_str("-t");
    scene.set_units(linear.clone(), angular.clone(), time.clone());
    let note = format!(
        "units: linear={} angular={} time={}",
        scene.units.linear.as_deref().unwrap_or("?"),
        scene.units.angular.as_deref().unwrap_or("?"),
        scene.units.time.as_deref().unwrap_or("?")
    );
    Ok(note)
}

// ------------------------------------------------------------- fileInfo

fn exec_file_info(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "fileInfo requires a key and a value"));
    }
    let key = stmt.args[0]
        .as_str()
        .map(String::from)
        .ok_or_else(|| ExecError::new(line, "fileInfo: key must be a word or string"))?;
    let value = stmt.args[1]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| stmt.args[1].as_f64().map(|n| n.to_string()).unwrap_or_default());
    scene.add_file_info(key.clone(), value);
    Ok(format!("fileInfo {}", key))
}

// ------------------------------------------------------------ createNode

fn exec_create_node(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let node_type = stmt
        .args
        .first()
        .and_then(|a| a.as_str().map(String::from))
        .ok_or_else(|| ExecError::new(line, "createNode requires a node type"))?;

    let name = match stmt.option_str("-n") {
        Some(n) => n,
        None => scene.auto_name(&node_type),
    };
    let parent = stmt.option_str("-p");
    let shared = stmt.has_flag("-s");

    // If a node with this name already exists, Maya honours -s by keeping it.
    if let Some(existing_idx) = scene.find_by_name(&name) {
        if shared {
            let id = scene.nodes[existing_idx].id;
            scene.select_id(id);
            return Ok(format!("shared node '{}' kept (id={})", name, id));
        }
        return Err(ExecError::new(
            line,
            format!("node '{}' already exists", name),
        ));
    }

    // Parent must be a node that has already been created (the file format
    // guarantees "nothing is referenced until it is created").
    if let Some(pname) = &parent {
        if scene.find_by_name(pname).is_none() {
            return Err(ExecError::new(
                line,
                format!("parent node '{}' not found", pname),
            ));
        }
    }

    let idx = scene.add_node(name.clone(), node_type.clone());
    if let Some(pname) = &parent {
        scene.nodes[idx].parent = Some(pname.clone());
    }
    let id = scene.nodes[idx].id;
    // Maya selects just the created node after createNode.
    scene.set_selection(vec![id]);
    Ok(format!(
        "created {} node '{}' (id={}, type={})",
        node_type, name, id, node_type
    ))
}

// --------------------------------------------------------------- rename

fn exec_rename(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let selected: Vec<u32> = scene.selected_node_ids();
    if selected.is_empty() {
        return Err(ExecError::new(
            line,
            "rename requires a selected node",
        ));
    }

    if let Some(uid) = stmt.option_str("-uid") {
        for id in &selected {
            let idx = scene.find_by_id(*id).unwrap();
            scene.nodes[idx].uid = Some(uid.clone());
        }
        return Ok(format!("uid {} set on {} node(s)", uid, selected.len()));
    }

    if let Some(new_name) = stmt.first_arg_str() {
        let mut old_names = Vec::new();
        for id in &selected {
            let idx = scene.find_by_id(*id).unwrap();
            old_names.push(scene.nodes[idx].name.clone());
            scene.nodes[idx].name = new_name.clone();
        }
        return Ok(format!(
            "renamed {} -> '{}'",
            old_names.join(", "),
            new_name
        ));
    }

    Err(ExecError::new(
        line,
        "rename requires either a new name or a -uid argument",
    ))
}

// --------------------------------------------------------------- setAttr

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" | "1" => Some(true),
        "no" | "false" | "off" | "0" => Some(false),
        _ => None,
    }
}

fn collect_numbers(args: &[Value]) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    for a in args {
        match a {
            Value::Number(n) => out.push(*n),
            Value::Word(w) => out.push(w.parse().ok()?),
            Value::String(_) => return None,
        }
    }
    Some(out)
}

fn parse_typed_value(type_name: &str, args: &[Value]) -> Result<AttrValue, ExecError> {
    let t = type_name.to_ascii_lowercase();
    match t.as_str() {
        "bool" | "boolean" => {
            if args.len() != 1 {
                return Err(ExecError::new(0, format!("expected 1 bool value, got {}", args.len())));
            }
            parse_bool_arg(&args[0])
        }
        "string" => {
            if args.is_empty() {
                return Err(ExecError::new(0, "expected a string value".to_string()));
            }
            Ok(AttrValue::String(
                args.iter().map(value_str).collect::<Vec<_>>().join(" "),
            ))
        }
        "double3" | "float3" | "point3" | "color3" | "double3a" | "color3f" => {
            let nums = collect_numbers(args).ok_or_else(|| {
                ExecError::new(0, format!("expected 3 numbers for '{}'", type_name))
            })?;
            if nums.len() != 3 {
                return Err(ExecError::new(
                    0,
                    format!("expected 3 values for '{}', got {}", type_name, nums.len()),
                ));
            }
            Ok(AttrValue::Vec3([nums[0], nums[1], nums[2]]))
        }
        _ => {
            // Any other type: record the payload. Known numeric vectors are
            // kept as FloatList; everything else is kept as raw text.
            if let Some(nums) = collect_numbers(args) {
                return Ok(AttrValue::FloatList(nums));
            }
            Ok(AttrValue::String(
                args.iter().map(value_debug).collect::<Vec<_>>().join(" "),
            ))
        }
    }
}

fn parse_bool_arg(arg: &Value) -> Result<AttrValue, ExecError> {
    match arg {
        Value::Number(n) => Ok(AttrValue::Bool(*n != 0.0)),
        Value::String(s) | Value::Word(s) => parse_bool(s)
            .map(AttrValue::Bool)
            .ok_or_else(|| ExecError::new(0, format!("expected a boolean, got '{}'", s))),
    }
}

fn parse_inferred_value(args: &[Value]) -> Result<AttrValue, ExecError> {
    if args.is_empty() {
        return Err(ExecError::new(0, "expected a value".to_string()));
    }
    if args.len() == 1 {
        let arg = &args[0];
        if let Value::Number(n) = arg {
            return Ok(AttrValue::Float(*n));
        }
        let s = value_str(arg);
        if let Some(b) = parse_bool(&s) {
            return Ok(AttrValue::Bool(b));
        }
        // String-like: store raw.
        return Ok(AttrValue::String(s));
    }
    if let Some(nums) = collect_numbers(args) {
        // Three numbers: a vector3 is unambiguous.
        if nums.len() == 3 {
            return Ok(AttrValue::Vec3([nums[0], nums[1], nums[2]]));
        }
        return Ok(AttrValue::FloatList(nums));
    }
    Err(ExecError::new(
        0,
        format!("cannot infer value from {} argument(s)", args.len()),
    ))
}

fn value_debug(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("\"{}\"", s),
        Value::Word(w) => w.clone(),
    }
}

fn exec_set_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    // The attribute identifier is the first string/word arg. Everything else
    // is the value payload. `-type` and `-k` are options, not args.
    let attr = match stmt.args.first() {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Word(w)) => w.clone(),
        Some(Value::Number(_)) => {
            return Err(ExecError::new(line, "setAttr: attribute name must not be a number"))
        }
        None => return Err(ExecError::new(line, "setAttr requires an attribute name")),
    };

    if attr.is_empty() {
        return Err(ExecError::new(line, "setAttr requires an attribute name"));
    }

    let type_name = stmt.option_str("-type");
    let subvalue = stmt.option("-s").and_then(|v| v.as_f64());
    let keyable = match stmt.option_str("-k") {
        Some(v) => Some(
            parse_bool(&v)
                .ok_or_else(|| ExecError::new(line, format!("setAttr: invalid -k value '{}'", v)))?,
        ),
        None => None,
    };

    // Locate the target node(s).
    let target_indices: Vec<usize> = if let Some((node_part, _)) = attr.split_once('.') {
        if let Some(idx) = scene.find_by_name(node_part) {
            vec![idx]
        } else if node_part.is_empty() {
            // dot-relative attribute: ".t" -> selected node
            selected_indices(scene)
        } else {
            return Err(ExecError::new(
                line,
                format!("node '{}' not found", node_part),
            ));
        }
    } else {
        selected_indices(scene)
    };

    if target_indices.is_empty() {
        return Err(ExecError::new(
            line,
            "setAttr requires a selected node (or an explicit node.attr)",
        ));
    }

    // Normalize the stored key: the attribute name of the target node is the
    // suffix after the dot ("pSphere1.t" and ".t" both -> ".t").
    let attr_key = match attr.split_once('.') {
        Some((_, sub)) => format!(".{}", sub),
        None => attr.clone(),
    };

    let payload = &stmt.args[1..];
    let mut notes = Vec::new();

    for idx in target_indices {
        let node = &mut scene.nodes[idx];
        if let Some(k) = keyable {
            node.keyable.insert(attr_key.clone(), k);
        }

        if payload.is_empty() {
            // No value provided: only keyability/subvalue was set.
            match subvalue {
                Some(sv) => notes.push(format!("{}.{} subvalue {}", node.name, attr_key, sv)),
                None => notes.push(path_note(node, &attr_key, None)),
            }
            continue;
        }

        // Parse the value.
        let value = if let Some(t) = &type_name {
            parse_typed_value(t, payload)
        } else {
            parse_inferred_value(payload)
        };
        let value = value.map_err(|e| ExecError::new(line, e.message))?;

        node.attributes.insert(attr_key.clone(), value.clone());
        notes.push(path_note(node, &attr_key, Some(&value)));
    }

    Ok(notes.join("; "))
}

fn selected_indices(scene: &Scene) -> Vec<usize> {
    scene
        .selected_node_ids()
        .iter()
        .filter_map(|id| scene.find_by_id(*id))
        .collect()
}

fn path_note(node: &crate::scene::Node, attr: &str, value: Option<&AttrValue>) -> String {
    let attr = attr.strip_prefix('.').unwrap_or(attr);
    match value {
        Some(v) => format!("{}.{} = {}", node.name, attr, v),
        None => format!("{}.{} (keyable set)", node.name, attr),
    }
}

fn value_str(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Word(w) => w.clone(),
    }
}

// --------------------------------------------------------------- select

fn exec_select(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let deselect = stmt.has_flag("-ne");
    let mut names = Vec::new();
    for arg in &stmt.args {
        match arg {
            Value::Word(w) => names.push(w.clone()),
            Value::String(s) => names.push(s.clone()),
            Value::Number(_) => {
                return Err(ExecError::new(line, "select: expected a node name"))
            }
        }
    }
    if names.is_empty() {
        return Err(ExecError::new(line, "select requires a node name"));
    }
    let mut notes = Vec::new();
    for name in &names {
        if name.starts_with(':') {
            // Global nodes (e.g. :defaultShadingGroup) are not in the scene.
            notes.push(format!("skipped global node '{}'", name));
            continue;
        }
        match scene.find_by_name(name) {
            Some(idx) => {
                let id = scene.nodes[idx].id;
                if deselect {
                    scene.deselect_id(id);
                    notes.push(format!("deselected '{}'", name));
                } else {
                    scene.select_id(id);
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
        match arg {
            Value::Word(w) => names.push(w.clone()),
            Value::String(s) => names.push(s.clone()),
            Value::Number(_) => return Err(ExecError::new(line, "parent: expected a node name")),
        }
    }
    if names.is_empty() {
        return Err(ExecError::new(line, "parent requires a child name"));
    }
    let child = names[0].clone();
    let child_idx = scene
        .find_by_name(&child)
        .ok_or_else(|| ExecError::new(line, format!("node '{}' not found", child)))?;
    let child_id = scene.nodes[child_idx].id;

    let _ = child_id; // used implicitly through child_idx

    if world {
        scene.nodes[child_idx].parent = None;
        return Ok(format!(
            "parented '{}' to world ({})",
            child,
            if instancing { "instanced" } else { "parented" }
        ));
    }

    if names.len() < 2 {
        return Err(ExecError::new(
            line,
            "parent requires both a child and a parent name",
        ));
    }
    let parent_name = names[1].clone();
    let parent_idx = scene
        .find_by_name(&parent_name)
        .ok_or_else(|| ExecError::new(line, format!("parent node '{}' not found", parent_name)))?;
    let _ = parent_idx;
    scene.nodes[child_idx].parent = Some(parent_name.clone());
    Ok(format!(
        "parented '{}' -> '{}'{}",
        child,
        parent_name,
        if instancing { " (instanced)" } else { "" }
    ))
}

// -------------------------------------------------------------- addAttr

fn exec_add_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let selected: Vec<u32> = scene.selected_node_ids();
    if selected.is_empty() {
        return Err(ExecError::new(line, "addAttr requires a selected node"));
    }
    let name = stmt
        .option_str("-sn")
        .or_else(|| stmt.option_str("-ln"))
        .ok_or_else(|| ExecError::new(line, "addAttr requires -sn/-ln <name>"))?;
    let attr_type = stmt.option_str("-at").unwrap_or_else(|| "double".into());

    for id in selected {
        let idx = scene.find_by_id(id).unwrap();
        scene.nodes[idx].attributes.entry(name.clone()).or_insert(AttrValue::Float(0.0));
        // Record the type for the report; keep it simple.
        let _ = attr_type;
    }
    Ok(format!("added dynamic attribute '{}' ({})", name, attr_type))
}

// ---------------------------------------------------------- connectAttr

fn exec_connect_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "connectAttr requires source and destination"));
    }
    let src = value_str(&stmt.args[0]);
    let dst = value_str(&stmt.args[1]);
    scene.add_connection(src.clone(), dst.clone());
    Ok(format!("connected {} -> {}", src, dst))
}

// ------------------------------------------------------ disconnectAttr

fn exec_disconnect_attr(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    if stmt.args.len() < 2 {
        return Err(ExecError::new(line, "disconnectAttr requires source and destination"));
    }
    let src = value_str(&stmt.args[0]);
    let dst = value_str(&stmt.args[1]);
    scene.remove_connection(&src, &dst);
    Ok(format!("disconnected {} -> {}", src, dst))
}

// ----------------------------------------------------------------- file

fn exec_file(scene: &mut Scene, stmt: &Statement, line: usize) -> Result<String, ExecError> {
    let referenced = stmt.has_flag("-r");
    let defer = stmt.has_flag("-dr");
    let prefix = stmt.option_str("-rpr").or_else(|| stmt.option_str("-ns"));
    let path = stmt
        .args
        .last()
        .map(value_str)
        .ok_or_else(|| ExecError::new(line, "file requires a path argument"))?;
    scene.add_file_reference(path.clone(), prefix.clone(), referenced);
    Ok(format!(
        "file reference {}{:?} ({})",
        if referenced { "referenced" } else { "loaded-as-normal" },
        path,
        if defer { "deferred" } else { "now" }
    ))
}
