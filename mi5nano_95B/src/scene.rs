//! In-memory scene model used by the MEL interpreter.

use std::collections::BTreeMap;

/// A basic attribute payload.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    /// One or more numeric values (MEL stores numeric attributes as doubles).
    Numbers(Vec<f64>),
    Bool(bool),
    Str(String),
    /// An uninterpreted word or mixed payload.
    Word(String),
    /// A flag-only `setAttr` command which declares no new value.
    Unset,
}

impl AttrValue {
    pub fn display(&self) -> String {
        match self {
            AttrValue::Numbers(values) => values
                .iter()
                .map(|value| format_number(*value))
                .collect::<Vec<_>>()
                .join(" "),
            AttrValue::Bool(true) => "yes".into(),
            AttrValue::Bool(false) => "no".into(),
            AttrValue::Str(value) => format!("\"{value}\""),
            AttrValue::Word(value) => value.clone(),
            AttrValue::Unset => "(unset)".into(),
        }
    }
}

/// MEL prints integral doubles without a trailing decimal point.
pub fn format_number(number: f64) -> String {
    if number.is_finite() && number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else {
        number.to_string()
    }
}

/// A node in the simple scene graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub name: String,
    pub node_type: String,
    pub parent: Option<String>,
    pub uid: Option<String>,
    /// Attribute names are normalized without a leading dot (`t`, not `.t`).
    pub attrs: BTreeMap<String, AttrValue>,
    /// Keyable state for attributes, when specified by `setAttr -k`.
    pub keyable: BTreeMap<String, bool>,
    /// Short names declared by `addAttr`.
    pub dynamic_attrs: Vec<String>,
}

impl Node {
    pub fn new(id: u32, name: String, node_type: String, parent: Option<String>) -> Self {
        Self {
            id,
            name,
            node_type,
            parent,
            uid: None,
            attrs: BTreeMap::new(),
            keyable: BTreeMap::new(),
            dynamic_attrs: Vec::new(),
        }
    }

    /// Look up an attribute with either `.name` or `name` spelling.
    pub fn attribute(&self, name: &str) -> Option<&AttrValue> {
        self.attrs.get(name.strip_prefix('.').unwrap_or(name))
    }

    /// Look up keyable state with either attribute spelling.
    pub fn is_keyable(&self, name: &str) -> Option<bool> {
        self.keyable
            .get(name.strip_prefix('.').unwrap_or(name))
            .copied()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Units {
    pub linear: Option<String>,
    pub angular: Option<String>,
    pub time: Option<String>,
}

/// The small amount of scene state needed by the basic interpreter.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// Names in selection order.
    pub selection: Vec<String>,
    pub units: Units,
    pub requires: Vec<(String, String)>,
    pub file_info: BTreeMap<String, String>,
    /// `(source, destination, -na)` attribute connections.
    pub connections: Vec<(String, String, bool)>,
    /// `file -r` references: `(prefix/namespace, path, deferred)`.
    pub file_refs: Vec<(Option<String>, String, bool)>,
    next_id: u32,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Find a node by name. A leading MEL namespace colon is optional.
    pub fn find(&self, name: &str) -> Option<usize> {
        let bare = name.strip_prefix(':').unwrap_or(name);
        self.nodes.iter().position(|node| node.name == bare)
    }

    /// Alias for [`Scene::find`].
    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.find(name)
    }

    pub fn find_by_id(&self, id: u32) -> Option<usize> {
        self.nodes.iter().position(|node| node.id == id)
    }

    pub fn get(&self, name: &str) -> Option<&Node> {
        self.find(name).map(|index| &self.nodes[index])
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.find(name).map(|index| &mut self.nodes[index])
    }

    pub fn next_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// First free `type1`, `type2`, ... name for automatic node naming.
    pub fn unique_name(&self, base: &str) -> String {
        let mut number = 1u32;
        loop {
            let candidate = format!("{base}{number}");
            if self.find(&candidate).is_none() {
                return candidate;
            }
            number += 1;
        }
    }

    pub fn select_only(&mut self, name: &str) {
        self.selection = vec![name.to_owned()];
    }

    /// Rename a node and update references which store node names.
    pub fn rename_node(&mut self, old: &str, new: &str) {
        let old = old.strip_prefix(':').unwrap_or(old);
        for node in &mut self.nodes {
            if node.name == old {
                node.name = new.to_owned();
            }
            if node.parent.as_deref() == Some(old) {
                node.parent = Some(new.to_owned());
            }
        }
        for selected in &mut self.selection {
            if selected.strip_prefix(':').unwrap_or(selected) == old {
                *selected = new.to_owned();
            }
        }
        // Connection endpoints are source text; retain them as written.
    }

    pub fn summary(&self) -> String {
        format!(
            "{} node(s), {} connection(s), {} requirement(s), linear={:?} angular={:?} time={:?}",
            self.nodes.len(),
            self.connections.len(),
            self.requires.len(),
            self.units.linear,
            self.units.angular,
            self.units.time
        )
    }
}
