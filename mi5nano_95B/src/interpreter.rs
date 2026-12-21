//! Execute parsed MEL statements against an in-memory [`Scene`].
//!
//! Loading is deliberately fault-tolerant at the statement level: an unknown
//! command or an invalid statement is reported, while later statements still
//! run. Lexical errors are returned to the caller because they prevent a
//! reliable token stream from being produced.

use crate::lexer::{lex, LexError};
use crate::parser::{parse, ArgValue, Statement};
use crate::scene::{format_number, AttrValue, Node, Scene};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecError {
    pub line: usize,
    pub message: String,
}

impl ExecError {
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ExecError {}

#[derive(Debug, Clone, Default, PartialEq)]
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

fn err<T>(line: usize, message: impl Into<String>) -> Result<T, ExecError> {
    Err(ExecError::new(line, message))
}

/// Check the Maya ASCII header. The format requires the first six characters
/// to be exactly `//Maya`; this function only returns a warning, not a fatal
/// error, so ordinary MEL input can still be used in the terminal.
pub fn check_header(source: &str) -> Option<String> {
    if source.as_bytes().get(..6) == Some(b"//Maya") {
        None
    } else {
        Some("missing '//Maya' header (first 6 characters must be //Maya)".into())
    }
}

/// Lex, parse, and execute a complete source string.
pub fn load_source(scene: &mut Scene, source: &str) -> Result<LoadReport, LexError> {
    let tokens = lex(source)?;
    let statements = match parse(&tokens) {
        Ok(statements) => statements,
        Err(error) => {
            return Ok(LoadReport {
                executed: 0,
                skipped: Vec::new(),
                errors: vec![ExecError::new(error.line, error.message)],
            });
        }
    };

    let mut report = LoadReport::default();
    for statement in &statements {
        match execute(scene, statement) {
            Ok(message) if message.starts_with("skipped") => {
                report.skipped.push(message);
            }
            Ok(_) => report.executed += 1,
            Err(error) => report.errors.push(error),
        }
    }
    Ok(report)
}

/// Execute one parsed statement.
pub fn execute(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    match statement.keyword.as_str() {
        "requires" => exec_requires(scene, statement),
        "currentUnit" => exec_current_unit(scene, statement),
        "fileInfo" => exec_file_info(scene, statement),
        "createNode" => exec_create_node(scene, statement),
        "rename" => exec_rename(scene, statement),
        "setAttr" => exec_set_attr(scene, statement),
        "select" => exec_select(scene, statement),
        "parent" => exec_parent(scene, statement),
        "addAttr" => exec_add_attr(scene, statement),
        "connectAttr" => exec_connect_attr(scene, statement),
        "disconnectAttr" => exec_disconnect_attr(scene, statement),
        "file" => exec_file(scene, statement),
        other => Ok(format!(
            "skipped '{other}': command not implemented (unsupported)"
        )),
    }
}

fn value_text(value: &ArgValue) -> String {
    value.to_text()
}

fn option_text(statement: &Statement, flag: &str) -> Option<String> {
    statement.option_value(flag).map(value_text)
}

fn positional_texts(statement: &Statement) -> Vec<String> {
    statement
        .positionals()
        .into_iter()
        .map(value_text)
        .collect()
}

fn exec_requires(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let positional = positional_texts(statement);
    if positional.len() != 2 {
        return err(statement.line, "requires <product> <version>");
    }
    let product = positional[0].clone();
    let version = positional[1].clone();
    scene.requires.push((product.clone(), version.clone()));
    Ok(format!("requires {product} {version}"))
}

fn exec_current_unit(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let linear = option_text(statement, "-l");
    let angular = option_text(statement, "-a");
    // Maya ASCII files use both -t and -f for the time unit.
    let time = option_text(statement, "-t").or_else(|| option_text(statement, "-f"));
    if linear.is_none() && angular.is_none() && time.is_none() {
        return err(statement.line, "currentUnit: no -l/-a/-t/-f option given");
    }
    if linear.is_some() {
        scene.units.linear = linear;
    }
    if angular.is_some() {
        scene.units.angular = angular;
    }
    if time.is_some() {
        scene.units.time = time;
    }
    Ok(format!(
        "currentUnit: linear={:?} angular={:?} time={:?}",
        scene.units.linear, scene.units.angular, scene.units.time
    ))
}

fn exec_file_info(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let positional = positional_texts(statement);
    if positional.len() < 2 {
        return err(statement.line, "fileInfo <key> <value>");
    }
    let key = positional[0].clone();
    let value = positional[1..].join(" ");
    scene.file_info.insert(key.clone(), value.clone());
    Ok(format!("fileInfo {key} = {value}"))
}

fn exec_create_node(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let Some(node_type) = statement.first_positional_text() else {
        return err(
            statement.line,
            "createNode <type> [-n name] [-p parent] [-s]",
        );
    };
    if statement.has_flag("-n") && option_text(statement, "-n").is_none() {
        return err(statement.line, "createNode: -n requires a name");
    }
    if statement.has_flag("-p") && option_text(statement, "-p").is_none() {
        return err(statement.line, "createNode: -p requires a parent");
    }

    let parent = option_text(statement, "-p");
    if let Some(parent_name) = &parent {
        if scene.get(parent_name).is_none() {
            return err(
                statement.line,
                format!("createNode: parent '{parent_name}' does not exist"),
            );
        }
    }

    let requested_name = option_text(statement, "-n");
    if let Some(name) = &requested_name {
        if let Some(index) = scene.find(name) {
            let same_parent = scene.nodes[index].parent.as_deref() == parent.as_deref();
            if statement.has_flag("-s") && same_parent {
                scene.select_only(&scene.nodes[index].name.clone());
                return Ok(format!(
                    "createNode -s: reused existing {} node '{}' (id={})",
                    scene.nodes[index].node_type, scene.nodes[index].name, scene.nodes[index].id
                ));
            }
            return err(
                statement.line,
                format!("createNode: node '{name}' already exists"),
            );
        }
    }

    let name = requested_name.unwrap_or_else(|| scene.unique_name(&node_type));
    let id = scene.next_id();
    scene
        .nodes
        .push(Node::new(id, name.clone(), node_type.clone(), parent));
    scene.select_only(&name);
    Ok(format!("created {node_type} node '{name}' (id={id})"))
}

fn exec_rename(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    if scene.selection.is_empty() {
        return err(statement.line, "rename requires a selected node");
    }

    if statement.has_flag("-uid") {
        let Some(uid) = option_text(statement, "-uid") else {
            return err(statement.line, "rename: -uid requires a UUID");
        };
        let names = scene.selection.clone();
        let mut count = 0;
        for name in &names {
            if let Some(index) = scene.find(name) {
                scene.nodes[index].uid = Some(uid.clone());
                count += 1;
            }
        }
        return Ok(format!(
            "uid {uid} set on {count} node(s): {}",
            names.join(", ")
        ));
    }

    let new_name = statement
        .first_positional_text()
        .or_else(|| option_text(statement, "-n"));
    let Some(new_name) = new_name else {
        return err(statement.line, "rename [-uid <uuid>] | <newName>");
    };
    let old = scene.selection[0].clone();
    if scene.find(&new_name).is_some() && new_name != old {
        return err(
            statement.line,
            format!("rename: node '{new_name}' already exists"),
        );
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

fn resolve_target(
    scene: &Scene,
    attribute: &str,
    line: usize,
) -> Result<(usize, String), ExecError> {
    if let Some((node_part, suffix)) = attribute.split_once('.') {
        if !node_part.is_empty() {
            let index = scene.find(node_part).ok_or_else(|| {
                ExecError::new(line, format!("setAttr: unknown node '{node_part}'"))
            })?;
            return Ok((index, suffix.strip_prefix('.').unwrap_or(suffix).to_owned()));
        }
    }

    let Some(selected) = scene.selection.first().cloned() else {
        return err(line, format!("setAttr '{attribute}' with no selected node"));
    };
    let index = scene.find(&selected).ok_or_else(|| {
        ExecError::new(
            line,
            format!("setAttr: selected node '{selected}' not found"),
        )
    })?;
    Ok((
        index,
        attribute.strip_prefix('.').unwrap_or(attribute).to_owned(),
    ))
}

fn payload_text(value: &ArgValue) -> String {
    match value {
        ArgValue::Word(word) => word.clone(),
        ArgValue::Str(string) => format!("\"{string}\""),
        ArgValue::Num(number) => format_number(*number),
    }
}

fn exec_set_attr(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let Some(attribute) = statement.first_positional_text() else {
        return err(
            statement.line,
            "setAttr [-k on|off] [-type \"type\"] <attr> [values...]",
        );
    };
    let (index, key) = resolve_target(scene, &attribute, statement.line)?;

    if statement.has_flag("-k") {
        let Some(keyable) = option_text(statement, "-k") else {
            return err(statement.line, "setAttr: -k requires on or off");
        };
        let Some(keyable) = parse_bool(&keyable) else {
            return err(
                statement.line,
                format!("setAttr: invalid -k value '{keyable}'"),
            );
        };
        scene.nodes[index].keyable.insert(key.clone(), keyable);
    }

    let values: Vec<&ArgValue> = statement.positionals().into_iter().skip(1).collect();
    let value = if values.is_empty() {
        // A flag-only setAttr (for example `setAttr -k off ".v";`) must not
        // erase an already assigned value.
        if !scene.nodes[index].attrs.contains_key(&key) {
            scene.nodes[index]
                .attrs
                .insert(key.clone(), AttrValue::Unset);
        }
        scene.nodes[index].attrs[&key].clone()
    } else if values.iter().all(|value| value.is_number()) {
        AttrValue::Numbers(values.iter().filter_map(|value| value.as_f64()).collect())
    } else if values.len() == 1 {
        match values[0] {
            ArgValue::Str(string) => AttrValue::Str(string.clone()),
            ArgValue::Word(word) if parse_bool(word).is_some() => {
                AttrValue::Bool(parse_bool(word).expect("checked boolean"))
            }
            ArgValue::Word(word) => AttrValue::Word(word.clone()),
            ArgValue::Num(number) => AttrValue::Numbers(vec![*number]),
        }
    } else {
        AttrValue::Word(
            values
                .iter()
                .map(|value| payload_text(value))
                .collect::<Vec<_>>()
                .join(" "),
        )
    };

    let node_name = scene.nodes[index].name.clone();
    scene.nodes[index].attrs.insert(key.clone(), value.clone());
    Ok(format!("{node_name}.{key} = {}", value.display()))
}

fn exec_select(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    if statement.has_flag("-cl") {
        scene.selection.clear();
        return Ok("selection cleared".into());
    }
    let names = positional_texts(statement);
    if names.is_empty() {
        scene.selection.clear();
        return Ok("selection cleared".into());
    }

    let mut resolved = Vec::new();
    for name in names {
        if let Some(index) = scene.find(&name) {
            resolved.push(scene.nodes[index].name.clone());
        } else if name.starts_with(':') {
            // Global nodes such as :time1 exist before a scene is loaded. A
            // placeholder lets subsequent setAttr statements be represented.
            let bare = name.trim_start_matches(':').to_owned();
            let id = scene.next_id();
            scene
                .nodes
                .push(Node::new(id, bare.clone(), "global".into(), None));
            resolved.push(bare);
        } else {
            return err(statement.line, format!("select: unknown node '{name}'"));
        }
    }
    scene.selection = resolved.clone();
    Ok(format!("selected: {}", resolved.join(", ")))
}

fn exec_parent(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let mut names = positional_texts(statement);
    if names.is_empty() {
        names = scene.selection.clone();
    }

    if statement.has_flag("-w") {
        if names.is_empty() {
            return err(statement.line, "parent -w <child>");
        }
        for name in &names {
            let Some(index) = scene.find(name) else {
                return err(statement.line, format!("parent -w: unknown node '{name}'"));
            };
            scene.nodes[index].parent = None;
        }
        return Ok(format!("unparented (world): {}", names.join(", ")));
    }

    if names.len() < 2 {
        return err(statement.line, "parent <child> <parent>");
    }
    let child = &names[0];
    let parent = &names[1];
    let (Some(child_index), Some(parent_index)) = (scene.find(child), scene.find(parent)) else {
        return err(
            statement.line,
            format!("parent: unknown node '{child}' or '{parent}'"),
        );
    };
    if child_index == parent_index {
        return err(statement.line, "parent: cannot parent a node to itself");
    }
    // The basic scene model has one primary parent. `-add` is accepted and
    // the requested relationship is still represented by that parent slot.
    scene.nodes[child_index].parent = Some(scene.nodes[parent_index].name.clone());
    Ok(format!("parented '{child}' under '{parent}'"))
}

fn exec_add_attr(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let short_name = option_text(statement, "-sn").or_else(|| option_text(statement, "-ln"));
    let Some(short_name) = short_name else {
        return err(statement.line, "addAttr -sn <name> ... (on selected node)");
    };
    let Some(name) = scene.selection.first().cloned() else {
        return err(statement.line, "addAttr requires a selected node");
    };
    let Some(index) = scene.find(&name) else {
        return err(
            statement.line,
            format!("addAttr: selected node '{name}' not found"),
        );
    };
    if !scene.nodes[index].dynamic_attrs.contains(&short_name) {
        scene.nodes[index].dynamic_attrs.push(short_name.clone());
    }
    Ok(format!(
        "added dynamic attribute '{short_name}' to '{name}'"
    ))
}

fn exec_connect_attr(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let positional = positional_texts(statement);
    if positional.len() < 2 {
        return err(statement.line, "connectAttr <source> <destination> [-na]");
    }
    let source = positional[0].clone();
    let destination = positional[1].clone();
    let no_attributes = statement.has_flag("-na");
    scene
        .connections
        .push((source.clone(), destination.clone(), no_attributes));
    Ok(format!(
        "connected {} -> {}{}",
        source,
        destination,
        if no_attributes { " (-na)" } else { "" }
    ))
}

fn exec_disconnect_attr(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let positional = positional_texts(statement);
    if positional.len() < 2 {
        return err(statement.line, "disconnectAttr <source> <destination>");
    }
    let source = &positional[0];
    let destination = &positional[1];
    let before = scene.connections.len();
    scene
        .connections
        .retain(|(src, dst, _)| !(src == source && dst == destination));
    if scene.connections.len() == before {
        return err(
            statement.line,
            format!("disconnectAttr: no connection {source} -> {destination}"),
        );
    }
    Ok(format!("disconnected {source} -> {destination}"))
}

fn exec_file(scene: &mut Scene, statement: &Statement) -> Result<String, ExecError> {
    let Some(path) = statement.first_positional_text() else {
        return err(statement.line, "file [-r] [-dr] [-rpr <prefix>] <path>");
    };
    if statement.has_flag("-r") {
        let prefix = option_text(statement, "-rpr").or_else(|| option_text(statement, "-ns"));
        let deferred = statement.has_flag("-dr");
        scene
            .file_refs
            .push((prefix.clone(), path.clone(), deferred));
        return Ok(format!(
            "file reference: {path} (prefix={prefix:?}, deferred={deferred})"
        ));
    }
    Ok(format!(
        "file: '{path}' (open/write not implemented; recorded as a request)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_is_checked_without_rejecting_mel() {
        assert!(check_header("//Maya ASCII 2025 scene").is_none());
        assert!(check_header("createNode transform;").is_some());
    }

    #[test]
    fn one_bad_statement_does_not_stop_loading() {
        let mut scene = Scene::new();
        let report = load_source(
            &mut scene,
            "//Maya ASCII 2025 scene\nunknownCommand 1;\ncreateNode transform -n \"ok\";",
        )
        .unwrap();
        assert!(report.is_clean());
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.executed, 1);
        assert!(scene.get("ok").is_some());
    }
}
