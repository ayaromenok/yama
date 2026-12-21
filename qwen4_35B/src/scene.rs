//! In-memory scene model: nodes, attributes, selection, units and metadata.
//!
//! The scene is what MEL statements mutate as they are executed. It keeps
//! nodes in creation order, tracks which nodes are selected (Maya selects the
//! node just created by `createNode`), and records scene-wide state such as
//! units, `requires`, `fileInfo`, attribute connections and file references.

use std::fmt;

/// A stored attribute value, typed loosely like MEL's dynamic values.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Bool(bool),
    Float(f64),
    Vec3([f64; 3]),
    FloatList(Vec<f64>),
    Str(String),
}

/// Long values are truncated in `Display` (storage keeps everything) so that
/// complex payloads like `polyFaces` topology blocks don't blow up the output.
const MAX_DISPLAY_CHARS: usize = 80;
const MAX_DISPLAY_NUMS: usize = 24;

impl fmt::Display for AttrValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AttrValue::Bool(b) => write!(f, "{}", if *b { "yes" } else { "no" }),
            AttrValue::Float(n) => write!(f, "{}", n),
            AttrValue::Vec3([x, y, z]) => write!(f, "{} {} {}", x, y, z),
            AttrValue::FloatList(v) => {
                let shown: Vec<String> =
                    v.iter().take(MAX_DISPLAY_NUMS).map(|n| n.to_string()).collect();
                if v.len() > MAX_DISPLAY_NUMS {
                    write!(f, "{} ... ({} values)", shown.join(" "), v.len())
                } else {
                    write!(f, "{}", shown.join(" "))
                }
            }
            AttrValue::Str(s) => {
                let n = s.chars().count();
                if n > MAX_DISPLAY_CHARS {
                    let head: String = s.chars().take(MAX_DISPLAY_CHARS).collect();
                    write!(f, "\"{}...\" ({} chars)", head, n)
                } else {
                    write!(f, "\"{}\"", s)
                }
            }
        }
    }
}

/// A single scene node (transform, shape, mesh, ...).
#[derive(Debug, Clone)]
pub struct Node {
    /// Stable numeric id assigned at creation.
    pub id: u32,
    pub name: String,
    /// Maya node type, e.g. `transform`, `locator`, `mesh`.
    pub node_type: String,
    /// Unique id set by `rename -uid`.
    pub uid: Option<String>,
    /// Parent node name, if parented.
    pub parent: Option<String>,
    /// Attribute name -> value.
    pub attributes: Vec<(String, AttrValue)>,
    /// Attribute name -> keyable flag (`setAttr -k`).
    pub keyable: Vec<(String, bool)>,
}

impl Node {
    pub fn new(id: u32, name: String, node_type: String) -> Self {
        Node {
            id,
            name,
            node_type,
            uid: None,
            parent: None,
            attributes: Vec::new(),
            keyable: Vec::new(),
        }
    }

    pub fn set_attr(&mut self, attr: String, value: AttrValue) {
        match self.attributes.iter_mut().find(|(a, _)| *a == attr) {
            Some(slot) => slot.1 = value,
            None => self.attributes.push((attr, value)),
        }
    }

    pub fn set_keyable(&mut self, attr: String, on: bool) {
        match self.keyable.iter_mut().find(|(a, _)| *a == attr) {
            Some(slot) => slot.1 = on,
            None => self.keyable.push((attr, on)),
        }
    }
}

/// Scene units, set by `currentUnit`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Units {
    pub linear: Option<String>,
    pub angular: Option<String>,
    pub time: Option<String>,
}

impl fmt::Display for Units {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "linear={} angular={} time={}",
            self.linear.as_deref().unwrap_or("?"),
            self.angular.as_deref().unwrap_or("?"),
            self.time.as_deref().unwrap_or("?")
        )
    }
}

/// The whole yAMA scene built up by executing MEL statements.
#[derive(Debug, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// Selected node ids, in selection order.
    pub selection: Vec<u32>,
    pub units: Units,
    /// `requires <product> <version>` entries.
    pub requires: Vec<(String, String)>,
    /// `fileInfo <key> <value>` entries.
    pub file_info: Vec<(String, String)>,
    /// `connectAttr src dst` connections.
    pub connections: Vec<(String, String)>,
    /// `file` references: (path, prefix, is_reference).
    pub file_references: Vec<(String, String, bool)>,
    next_id: u32,
    name_counter: u32,
}

impl Scene {
    pub fn new() -> Self {
        Scene {
            next_id: 1,
            name_counter: 0,
            ..Scene::default()
        }
    }

    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    pub fn find_by_id(&self, id: u32) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    /// Create a node; returns its index.
    pub fn add_node(&mut self, name: String, node_type: String) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let idx = self.nodes.len();
        self.nodes.push(Node::new(id, name, node_type));
        idx
    }

    /// Generate a default node name like Maya does (`transform1`, ...).
    pub fn auto_name(&mut self, node_type: &str) -> String {
        self.name_counter += 1;
        format!("{}{}", node_type, self.name_counter)
    }

    pub fn select(&mut self, id: u32) {
        if !self.selection.contains(&id) {
            self.selection.push(id);
        }
    }

    pub fn deselect(&mut self, id: u32) {
        self.selection.retain(|x| *x != id);
    }

    pub fn set_selection(&mut self, ids: Vec<u32>) {
        self.selection = ids;
    }

    pub fn selected_indices(&self) -> Vec<usize> {
        self.selection
            .iter()
            .filter_map(|id| self.find_by_id(*id))
            .collect()
    }

    pub fn add_requirement(&mut self, product: String, version: String) {
        self.requires.push((product, version));
    }

    pub fn set_units(
        &mut self,
        linear: Option<String>,
        angular: Option<String>,
        time: Option<String>,
    ) {
        if let Some(l) = linear {
            self.units.linear = Some(l);
        }
        if let Some(a) = angular {
            self.units.angular = Some(a);
        }
        if let Some(t) = time {
            self.units.time = Some(t);
        }
    }

    pub fn add_file_info(&mut self, key: String, value: String) {
        match self.file_info.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => self.file_info.push((key, value)),
        }
    }

    pub fn add_connection(&mut self, src: String, dst: String) {
        self.connections.push((src, dst));
    }

    pub fn remove_connection(&mut self, src: &str, dst: &str) {
        self.connections.retain(|(s, d)| !(s == src && d == dst));
    }

    pub fn add_file_reference(&mut self, path: String, prefix: String, referenced: bool) {
        self.file_references.push((path, prefix, referenced));
    }
}

impl fmt::Display for Scene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "nodes:")?;
        if self.nodes.is_empty() {
            writeln!(f, "  (none)")?;
        }
        for n in &self.nodes {
            let uid = n.uid.as_deref().map(|u| format!(" uid={}", u)).unwrap_or_default();
            writeln!(f, "  [{}] {} ({}){}", n.id, n.name, n.node_type, uid)?;
            if let Some(p) = &n.parent {
                writeln!(f, "      parent: {}", p)?;
            }
            for (attr, value) in &n.attributes {
                let name = attr.strip_prefix('.').unwrap_or(attr);
                let mut line = format!("      .{} = {}", name, value);
                if let Some((_, k)) = n.keyable.iter().find(|(a, _)| a == attr) {
                    line.push_str(&format!(" (keyable={})", if *k { "on" } else { "off" }));
                }
                writeln!(f, "{}", line)?;
            }
            for (attr, k) in &n.keyable {
                if !n.attributes.iter().any(|(a, _)| a == attr) {
                    let name = attr.strip_prefix('.').unwrap_or(attr);
                    writeln!(f, "      .{} (keyable={})", name, if *k { "on" } else { "off" })?;
                }
            }
        }
        writeln!(f, "units: {}", self.units)?;
        if self.requires.is_empty() {
            writeln!(f, "requires: (none)")?;
        } else {
            let joined = self
                .requires
                .iter()
                .map(|(p, v)| format!("{} \"{}\"", p, v))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(f, "requires: {}", joined)?;
        }
        Ok(())
    }
}