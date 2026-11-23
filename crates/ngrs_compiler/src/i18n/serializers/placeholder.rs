//! Port of `@angular/compiler/src/i18n/serializers/placeholder.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/placeholder.ts`

use std::collections::HashMap;
use std::fmt::Write as _;

use indexmap::IndexMap;

fn tag_to_placeholder_name(upper_tag: &str) -> Option<&'static str> {
    match upper_tag {
        "A" => Some("LINK"),
        "B" => Some("BOLD_TEXT"),
        "BR" => Some("LINE_BREAK"),
        "EM" => Some("EMPHASISED_TEXT"),
        "H1" => Some("HEADING_LEVEL1"),
        "H2" => Some("HEADING_LEVEL2"),
        "H3" => Some("HEADING_LEVEL3"),
        "H4" => Some("HEADING_LEVEL4"),
        "H5" => Some("HEADING_LEVEL5"),
        "H6" => Some("HEADING_LEVEL6"),
        "HR" => Some("HORIZONTAL_RULE"),
        "I" => Some("ITALIC_TEXT"),
        "LI" => Some("LIST_ITEM"),
        "LINK" => Some("MEDIA_LINK"),
        "OL" => Some("ORDERED_LIST"),
        "P" => Some("PARAGRAPH"),
        "Q" => Some("QUOTATION"),
        "S" => Some("STRIKETHROUGH_TEXT"),
        "SMALL" => Some("SMALL_TEXT"),
        "SUB" => Some("SUBSTRIPT"),
        "SUP" => Some("SUPERSCRIPT"),
        "TBODY" => Some("TABLE_BODY"),
        "TD" => Some("TABLE_CELL"),
        "TFOOT" => Some("TABLE_FOOTER"),
        "TH" => Some("TABLE_HEADER_CELL"),
        "THEAD" => Some("TABLE_HEADER"),
        "TR" => Some("TABLE_ROW"),
        "TT" => Some("MONOSPACED_TEXT"),
        "U" => Some("UNDERLINED_TEXT"),
        "UL" => Some("UNORDERED_LIST"),
        _ => None,
    }
}

/// Creates unique names for placeholders with different content.
///
/// Returns the same placeholder name when the content is identical.
#[derive(Debug, Clone, Default)]
pub struct PlaceholderRegistry {
    /// Count the occurrence of the base name to generate a unique name.
    place_holder_name_counts: HashMap<String, usize>,
    /// Maps signature to placeholder names.
    signature_to_name: HashMap<String, String>,
}

impl PlaceholderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_start_tag_placeholder_name(
        &mut self,
        tag: &str,
        attrs: &IndexMap<String, String>,
        is_void: bool,
    ) -> String {
        let signature = Self::hash_tag(tag, attrs, is_void);
        if let Some(existing) = self.signature_to_name.get(&signature) {
            return existing.clone();
        }

        let upper_tag = tag.to_uppercase();
        let base_name = tag_to_placeholder_name(&upper_tag)
            .map_or_else(|| format!("TAG_{upper_tag}"), String::from);
        let name = if is_void {
            self.generate_unique_name(&base_name)
        } else {
            self.generate_unique_name(&format!("START_{base_name}"))
        };

        self.signature_to_name.insert(signature, name.clone());
        name
    }

    pub fn get_close_tag_placeholder_name(&mut self, tag: &str) -> String {
        let signature = Self::hash_closing_tag(tag);
        if let Some(existing) = self.signature_to_name.get(&signature) {
            return existing.clone();
        }

        let upper_tag = tag.to_uppercase();
        let base_name = tag_to_placeholder_name(&upper_tag)
            .map_or_else(|| format!("TAG_{upper_tag}"), String::from);
        let name = self.generate_unique_name(&format!("CLOSE_{base_name}"));

        self.signature_to_name.insert(signature, name.clone());
        name
    }

    pub fn get_placeholder_name(&mut self, name: &str, content: &str) -> String {
        let upper_name = name.to_uppercase();
        let signature = format!("PH: {upper_name}={content}");
        if let Some(existing) = self.signature_to_name.get(&signature) {
            return existing.clone();
        }

        let unique_name = self.generate_unique_name(&upper_name);
        self.signature_to_name
            .insert(signature, unique_name.clone());
        unique_name
    }

    pub fn get_unique_placeholder(&mut self, name: &str) -> String {
        self.generate_unique_name(&name.to_uppercase())
    }

    pub fn get_start_block_placeholder_name(
        &mut self,
        name: &str,
        parameters: &[String],
    ) -> String {
        let signature = Self::hash_block(name, parameters);
        if let Some(existing) = self.signature_to_name.get(&signature) {
            return existing.clone();
        }

        let placeholder =
            self.generate_unique_name(&format!("START_BLOCK_{}", Self::to_snake_case(name)));
        self.signature_to_name
            .insert(signature, placeholder.clone());
        placeholder
    }

    pub fn get_close_block_placeholder_name(&mut self, name: &str) -> String {
        let signature = Self::hash_closing_block(name);
        if let Some(existing) = self.signature_to_name.get(&signature) {
            return existing.clone();
        }

        let placeholder =
            self.generate_unique_name(&format!("CLOSE_BLOCK_{}", Self::to_snake_case(name)));
        self.signature_to_name
            .insert(signature, placeholder.clone());
        placeholder
    }

    /// Generate a hash for a tag - does not take attribute order into account.
    fn hash_tag(tag: &str, attrs: &IndexMap<String, String>, is_void: bool) -> String {
        let mut keys: Vec<&String> = attrs.keys().collect();
        keys.sort();
        let mut str_attrs = String::new();
        for name in keys {
            let _ = write!(str_attrs, " {name}={}", attrs[name]);
        }
        if is_void {
            format!("<{tag}{str_attrs}/>")
        } else {
            format!("<{tag}{str_attrs}></{tag}>")
        }
    }

    fn hash_closing_tag(tag: &str) -> String {
        Self::hash_tag(&format!("/{tag}"), &IndexMap::new(), false)
    }

    fn hash_block(name: &str, parameters: &[String]) -> String {
        if parameters.is_empty() {
            format!("@{name} {{}}")
        } else {
            let mut sorted: Vec<&str> = parameters.iter().map(String::as_str).collect();
            sorted.sort_unstable();
            format!("@{name} ({}) {{}}", sorted.join("; "))
        }
    }

    fn hash_closing_block(name: &str) -> String {
        Self::hash_block(&format!("close_{name}"), &[])
    }

    fn to_snake_case(name: &str) -> String {
        name.to_uppercase()
            .chars()
            .map(|c| {
                if c.is_ascii_uppercase() || c.is_ascii_digit() {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    fn generate_unique_name(&mut self, base: &str) -> String {
        if let Some(id) = self.place_holder_name_counts.get_mut(base) {
            let current = *id;
            *id = current + 1;
            format!("{base}_{current}")
        } else {
            self.place_holder_name_counts.insert(base.to_string(), 1);
            base.to_string()
        }
    }
}
