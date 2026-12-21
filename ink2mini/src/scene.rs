//! In-memory scene model: nodes, attributes, units, references.

use std::collections::HashMap;
use std::fmt;

/// A stored attribute value.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Bool(bool),
    Float(f64),
    Vec3([f64; 3]),
    FloatList(Vec<f64>),
    String(String),
}

impl fmt::Display for AttrValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AttrValue::Bool(b) => write!(f, "{}", if *b { "yes" } else { "no" }),
            AttrValue::Float(n) => write!(f, "{}", n),
            AttrValue::Vec3([x, y, z]) => write!(f, "{} {} {}", x, y, z),
            AttrValue::String(s) => write!(f, "\"{}\"", s),
            AttrValue::FloatList(v) => {
                let parts: Vec<String> = v.iter().map(|n| n.to_string()).collect();
                write!(f, "{}", parts.join(" "))
            }
        }
    }
}

/// A single node in the scene (transform, shape, ...).
#[derive(Debug, Clone)]
pub struct Node {
    pub id: u32,
    pub name: String,
    pub node_type: String,
    pub uid: Option<String>,
    pub parent: Option<String>,
    /// Set attribute name -> value (declared on the node).
    pub attributes: HashMap<String, AttrValue>,
    /// Set attribute name -> keyability (Maya's attribute keyability toggle).
    pub keyable: HashMap<String, bool>,
}

impl Node {
    pub fn new(id: u32, name: String, node_type: String) -> Self {
        Node {
            id,
            name,
            node_type,
            uid: None,
            parent: None,
            attributes: HashMap::new(),
            keyable: HashMap::new(),
        }
    }
}

/// Documented default values of the units used by a Maya ASCII scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Units {
    pub linear: Option<String>,
    pub angular: Option<String>,
    pub time: Option<String>,
}

impl fmt::Display for Units {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let l = self.linear.as_deref().unwrap_or("?");
        let a = self.angular.as_deref().unwrap_or("?");
        let t = self.time.as_deref().unwrap_or("?");
        write!(f, "linear={} angular={} time={}", l, a, t)
    }
}

/// The whole yAMA scene as built up by executing MEL statements.
#[derive(Debug, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// Selection (node ids in source order of effect).
    pub selection: Vec<u32>,
    pub units: Units,
    pub requires: Vec<(String, String)>,
    pub file_info: Vec<(String, String)>,
    pub connections: Vec<(String, String)>,
    pub file_references: Vec<(String, String, bool)>,
    pub next_id: u32,
    pub counter: u32,
}

impl Scene {
    pub fn new() -> Self {
        Scene {
            next_id: 1,
            counter: 0,
            ..Scene::default()
        }
    }

    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    pub fn find_by_id(&self, id: u32) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    pub fn node_by_attr(&self, attr: &str) -> Option<usize> {
        // "nodeName.attr" -> nodeName
        let (node_part, _attr_part) = attr.split_once('.')?;
        self.find_by_name(node_part)
    }

    /// Create a node with the given name/type; returns its index in `nodes`.
    pub fn add_node(&mut self, name: String, node_type: String) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let idx = self.nodes.len();
        self.nodes.push(Node::new(id, name, node_type));
        idx
    }

    pub fn auto_name(&mut self, node_type: &str) -> String {
        self.counter += 1;
        format!("{}{}", node_type, self.counter)
    }

    pub fn select_id(&mut self, id: u32) {
        if !self.selection.contains(&id) {
            self.selection.push(id);
        }
    }

    pub fn deselect_id(&mut self, id: u32) {
        self.selection.retain(|x| *x != id);
    }

    pub fn set_selection(&mut self, ids: Vec<u32>) {
        self.selection = ids;
    }

    pub fn selected_node_ids(&self) -> Vec<u32> {
        self.selection.clone()
    }

    pub fn selected_nodes(&self) -> Vec<&Node> {
        self.selection
            .iter()
            .filter_map(|id| self.find_by_id(*id))
            .map(|idx| &self.nodes[idx])
            .collect()
    }

    /// Ingest the `requires` statement.
    pub fn add_requirement(&mut self, product: String, version: String) {
        self.requires.push((product, version));
    }

    /// Ingest a `currentUnit` statement.
    pub fn set_units(&mut self, linear: Option<String>, angular: Option<String>, time: Option<String>) {
        if let Some(l) = linear { self.units.linear = Some(l); }
        if let Some(a) = angular { self.units.angular = Some(a); }
        if let Some(t) = time { self.units.time = Some(t); }
    }

    pub fn add_file_info(&mut self, key: String, value: String) {
        // Later values replace earlier ones for the same key (like Maya does).
        if let Some(pos) = self.file_info.iter().position(|(k, _)| k == &key) {
            self.file_info[pos].1 = value;
        } else {
            self.file_info.push((key, value));
        }
    }

    pub fn add_connection(&mut self, src: String, dst: String) {
        self.connections.push((src, dst));
    }

    pub fn remove_connection(&mut self, src: &str, dst: &str) {
        self.connections
            .retain(|(s, d)| !(s == src && d == dst));
    }

    pub fn add_file_reference(&mut self, file: String, prefix: Option<String>, referenced: bool) {
        self.file_references.push((file, prefix.unwrap_or_default(), referenced));
    }
}

impl fmt::Display for Scene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "nodes:")?;
        if self.nodes.is_empty() {
            writeln!(f, "  (none)")?;
        }
        for n in &self.nodes {
            writeln!(f, "  [{}] {} ({}){}", n.id, n.name, n.node_type, n.uid.as_deref().map(|u| format!(" uid={}", u)).unwrap_or_default())?;
            if let Some(parent) = &n.parent {
                writeln!(f, "      parent: {}", parent)?;
            }
            for (attr, value) in &n.attributes {
                let attr = attr.strip_prefix('.').unwrap_or(attr);
                let mut s = format!("      .{} = {}", attr, value);
                if let Some(k) = n.keyable.get(attr) {
                    s.push_str(&format!(" (keyable={})", if *k { "on" } else { "off" }));
                }
                writeln!(f, "{}", s)?;
            }
            for (attr, k) in &n.keyable {
                if !n.attributes.contains_key(attr) {
                    let attr = attr.strip_prefix('.').unwrap_or(attr);
                    writeln!(f, "      .{} (keyable={})", attr, if *k { "on" } else { "off" })?;
                }
            }
        }
        writeln!(f, "units: {}", self.units)?;
        if self.requires.is_empty() {
            writeln!(f, "requires: (none)")?;
        } else {
            let joined = self.requires.iter().map(|(p, v)| format!("{} \"{}\"", p, v)).collect::<Vec<_>>().join(", ");
            writeln!(f, "requires: {}", joined)?;
        }
        Ok(())
    }
}
