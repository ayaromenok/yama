//! In-memory scene model built by the interpreter.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Numbers(Vec<f64>),
    Bool(bool),
    Str(String),
    /// Uninterpreted word payload (e.g. a name / enum word).
    Word(String),
    /// Set by a bare `setAttr -k off ".v";` (no value payload).
    Unset,
}

impl AttrValue {
    pub fn display(&self) -> String {
        match self {
            AttrValue::Numbers(ns) => ns.iter().map(|n| format_number(*n)).collect::<Vec<_>>().join(" "),
            AttrValue::Bool(true) => "yes".into(),
            AttrValue::Bool(false) => "no".into(),
            AttrValue::Str(s) => format!("\"{s}\""),
            AttrValue::Word(w) => w.clone(),
            AttrValue::Unset => "(unset)".into(),
        }
    }
}

/// MEL prints integral doubles without a decimal point.
pub fn format_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub name: String,
    pub node_type: String,
    pub parent: Option<String>,
    pub uid: Option<String>,
    /// Attribute name (as written after any `node.` prefix) -> value.
    pub attrs: BTreeMap<String, AttrValue>,
    /// `-k on/off` keyable state per attribute, when given.
    pub keyable: BTreeMap<String, bool>,
    /// `addAttr` short names declared on this node.
    pub dynamic_attrs: Vec<String>,
}

impl Node {
    pub fn new(id: u32, name: String, node_type: String, parent: Option<String>) -> Self {
        Self { id, name, node_type, parent, uid: None, attrs: BTreeMap::new(), keyable: BTreeMap::new(), dynamic_attrs: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Units {
    pub linear: Option<String>,
    pub angular: Option<String>,
    pub time: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// Names, in selection order.
    pub selection: Vec<String>,
    pub units: Units,
    pub requires: Vec<(String, String)>,
    pub file_info: BTreeMap<String, String>,
    /// (source, destination, `-na` flag).
    pub connections: Vec<(String, String, bool)>,
    /// `file -r` references: (prefix/namespace, path, deferred).
    pub file_refs: Vec<(Option<String>, String, bool)>,
    next_id: u32,
}

impl Scene {
    pub fn new() -> Self { Self::default() }

    pub fn find(&self, name: &str) -> Option<usize> {
        // Maya names may be written with a leading ':' (global namespace).
        let bare = name.strip_prefix(':').unwrap_or(name);
        self.nodes.iter().position(|n| n.name == bare)
    }
    pub fn find_by_id(&self, id: u32) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }
    pub fn get(&self, name: &str) -> Option<&Node> {
        self.find(name).map(|i| &self.nodes[i])
    }
    pub fn next_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }
    /// First free `type1`, `type2`, … name for auto-naming.
    pub fn unique_name(&self, base: &str) -> String {
        let mut n = 1u32;
        loop {
            let candidate = format!("{base}{n}");
            if self.find(&candidate).is_none() {
                return candidate;
            }
            n += 1;
        }
    }
    pub fn select_only(&mut self, name: &str) {
        self.selection = vec![name.to_owned()];
    }
    pub fn rename_node(&mut self, old: &str, new: &str) {
        for node in &mut self.nodes {
            if node.name == old {
                node.name = new.to_owned();
            }
            if node.parent.as_deref() == Some(old) {
                node.parent = Some(new.to_owned());
            }
        }
        for s in &mut self.selection {
            if s == old {
                *s = new.to_owned();
            }
        }
        // Connection endpoints are stored as written; leave them as-is.
    }
    pub fn summary(&self) -> String {
        format!(
            "{} node(s), {} connection(s), {} requirement(s), linear={:?} angular={:?} time={:?}",
            self.nodes.len(), self.connections.len(), self.requires.len(),
            self.units.linear, self.units.angular, self.units.time
        )
    }
}
