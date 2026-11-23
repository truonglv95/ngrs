//! Port of `@angular/compiler/src/i18n/serializers/serializer.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/serializer.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::i18n::i18n_ast::{
    BlockPlaceholder, Container, Icu, IcuPlaceholder, Message, Node, Placeholder, TagPlaceholder,
    Text, Visitor,
};

/// Output returned by [`Serializer::load`].
#[derive(Debug, Clone)]
pub struct SerializerLoadResult {
    pub locale: Option<String>,
    pub i18n_nodes_by_msg_id: IndexMap<String, Vec<Node>>,
}

/// Base trait for i18n translation file serializers (XLIFF 1.2, XLIFF 2.0, XMB, XTB).
pub trait Serializer: Send + Sync {
    /// Serializes `messages` into the target translation format.
    fn write(&self, messages: &[Message], locale: Option<&str>) -> Result<String, String>;

    /// Loads translated i18n AST nodes keyed by message ID from serialized `content`.
    fn load(&self, content: &str, url: &str) -> Result<SerializerLoadResult, String>;

    /// Computes or returns the message ID for `message`.
    fn digest(&self, message: &Message) -> String;

    /// Creates a [`PlaceholderMapper`] if this format constrains placeholder names.
    fn create_name_mapper(&self, _message: &Message) -> Option<Box<dyn PlaceholderMapper>> {
        None
    }
}

/// A `PlaceholderMapper` converts placeholder names from internal to serialized representation and
/// back.
///
/// Used for serialization formats that put constraints on placeholder names (such as XMB/XTB).
pub trait PlaceholderMapper: Send + Sync {
    fn to_public_name(&self, internal_name: &str) -> Option<String>;

    fn to_internal_name(&self, public_name: &str) -> Option<String>;
}

/// A simple mapper that takes a function to transform an internal name to a public name.
pub struct SimplePlaceholderMapper {
    internal_to_public: HashMap<String, String>,
    public_to_next_id: HashMap<String, usize>,
    public_to_internal: HashMap<String, String>,
    map_name: Box<dyn Fn(&str) -> String + Send + Sync>,
}

impl SimplePlaceholderMapper {
    /// Creates a mapping by visiting all placeholders in `message`.
    pub fn new(
        message: &Message,
        map_name: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> Self {
        let mut mapper = Self {
            internal_to_public: HashMap::new(),
            public_to_next_id: HashMap::new(),
            public_to_internal: HashMap::new(),
            map_name: Box::new(map_name),
        };
        for node in &message.nodes {
            node.visit(&mut mapper, ());
        }
        mapper
    }

    fn visit_placeholder_name(&mut self, internal_name: &str) {
        if internal_name.is_empty() || self.internal_to_public.contains_key(internal_name) {
            return;
        }

        let mut public_name = (self.map_name)(internal_name);

        if self.public_to_internal.contains_key(&public_name) {
            let next_id = *self.public_to_next_id.get(&public_name).unwrap_or(&1);
            self.public_to_next_id
                .insert(public_name.clone(), next_id + 1);
            public_name = format!("{public_name}_{next_id}");
        } else {
            self.public_to_next_id.insert(public_name.clone(), 1);
        }

        self.internal_to_public
            .insert(internal_name.to_string(), public_name.clone());
        self.public_to_internal
            .insert(public_name, internal_name.to_string());
    }
}

impl PlaceholderMapper for SimplePlaceholderMapper {
    fn to_public_name(&self, internal_name: &str) -> Option<String> {
        self.internal_to_public.get(internal_name).cloned()
    }

    fn to_internal_name(&self, public_name: &str) -> Option<String> {
        self.public_to_internal.get(public_name).cloned()
    }
}

impl Visitor<()> for SimplePlaceholderMapper {
    type Result = ();

    fn visit_text(&mut self, _text: &Text, _context: ()) {}

    fn visit_container(&mut self, container: &Container, _context: ()) {
        for child in &container.children {
            child.visit(self, ());
        }
    }

    fn visit_icu(&mut self, icu: &Icu, _context: ()) {
        for case_node in icu.cases.values() {
            case_node.visit(self, ());
        }
    }

    fn visit_tag_placeholder(&mut self, ph: &TagPlaceholder, _context: ()) {
        self.visit_placeholder_name(&ph.start_name);
        for child in &ph.children {
            child.visit(self, ());
        }
        self.visit_placeholder_name(&ph.close_name);
    }

    fn visit_placeholder(&mut self, ph: &Placeholder, _context: ()) {
        self.visit_placeholder_name(&ph.name);
    }

    fn visit_icu_placeholder(&mut self, ph: &IcuPlaceholder, _context: ()) {
        self.visit_placeholder_name(&ph.name);
    }

    fn visit_block_placeholder(&mut self, ph: &BlockPlaceholder, _context: ()) {
        self.visit_placeholder_name(&ph.start_name);
        for child in &ph.children {
            child.visit(self, ());
        }
        self.visit_placeholder_name(&ph.close_name);
    }
}
