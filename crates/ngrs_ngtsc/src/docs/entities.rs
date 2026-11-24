//! Serializable documentation entities (`DocEntry` and sub-entries) for Angular API reference
//! generation.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/entities.ts`.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised during Angular API documentation extraction.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DocsError {
    /// Entry marked with `@docsPrivate` without providing a reason comment.
    #[error("Docs extraction: Entry \"{name}\" is marked as \"@docsPrivate\" but without reasoning.")]
    MissingDocsPrivateReason { name: String },

    /// Ambiguous symbol imported from multiple Angular packages.
    #[error("Ambiguous symbol `{symbol}` exported by both {first_module} & {second_module}")]
    AmbiguousImportedSymbol {
        symbol: String,
        first_module: String,
        second_module: String,
    },

    /// Invalid `@object-literal-as-enum` constant declaration.
    #[error("{0}")]
    InvalidObjectLiteralAsEnum(String),

    /// Invalid `@initializerApiFunction` declaration or JSON metadata.
    #[error("{0}")]
    InvalidInitializerApi(String),

    /// Invalid Angular decorator declaration (`makeDecorator` / `makePropDecorator` / `makeParamDecorator`).
    #[error("{0}")]
    InvalidDecorator(String),

    /// Source file could not be found in the program.
    #[error("Source file not found in program: {0}")]
    SourceFileNotFound(String),

    /// JSON serialization error.
    #[error("Failed to serialize documentation entries to JSON: {0}")]
    Serialization(String),
}

/// Result of extracting all public API documentation entries and referenced `@angular/*` symbols
/// from an entry-point `SourceFile`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DocsExtractionResult {
    /// Extracted public API documentation entries.
    pub entries: Vec<DocEntry>,
    /// Map of referenced symbol name to owning `@angular/*` package specifier.
    #[serde(with = "indexmap_string_serde")]
    pub symbols: IndexMap<String, String>,
}

mod indexmap_string_serde {
    use std::collections::BTreeMap;

    use indexmap::IndexMap;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        map: &IndexMap<String, String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let ordered: BTreeMap<&str, &str> =
            map.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        ordered.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<IndexMap<String, String>, D::Error> {
        let ordered = BTreeMap::<String, String>::deserialize(deserializer)?;
        Ok(ordered.into_iter().collect())
    }
}

impl DocsExtractionResult {
    /// Serializes `self.entries` to a compact JSON string.
    pub fn entries_to_json(&self) -> Result<String, DocsError> {
        serde_json::to_string(&self.entries).map_err(|e| DocsError::Serialization(e.to_string()))
    }

    /// Serializes `self.entries` to a pretty-printed JSON string.
    pub fn entries_to_json_pretty(&self) -> Result<String, DocsError> {
        serde_json::to_string_pretty(&self.entries)
            .map_err(|e| DocsError::Serialization(e.to_string()))
    }

    /// Converts this extraction result into an [`EntryCollection`] suitable for writing an API
    /// reference manifest JSON file.
    pub fn into_entry_collection(
        self,
        module_name: impl Into<String>,
        normalized_module_name: impl Into<String>,
        module_label: impl Into<String>,
        repo: impl Into<String>,
    ) -> EntryCollection {
        let symbols = (!self.symbols.is_empty()).then(|| {
            self.symbols
                .into_iter()
                .map(|(sym, pkg)| [sym, pkg])
                .collect()
        });
        EntryCollection {
            module_name: module_name.into(),
            normalized_module_name: normalized_module_name.into(),
            module_label: module_label.into(),
            entries: self.entries,
            repo: repo.into(),
            symbols,
        }
    }
}

/// The JSON data file format for extracted API reference info.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryCollection {
    pub module_name: String,
    /// Shared normalized module name so rendering and manifest use the same common field.
    pub normalized_module_name: String,
    pub module_label: String,
    pub entries: Vec<DocEntry>,
    /// GitHub repository name (e.g. `"angular/angular"`).
    pub repo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbols: Option<Vec<[String; 2]>>,
}

impl EntryCollection {
    /// Serializes this [`EntryCollection`] to a compact JSON string.
    pub fn to_json(&self) -> Result<String, DocsError> {
        serde_json::to_string(self).map_err(|e| DocsError::Serialization(e.to_string()))
    }

    /// Serializes this [`EntryCollection`] to a pretty-printed JSON string.
    pub fn to_json_pretty(&self) -> Result<String, DocsError> {
        serde_json::to_string_pretty(self).map_err(|e| DocsError::Serialization(e.to_string()))
    }
}

/// Type of top-level documentation entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryType {
    Block,
    Class,
    Component,
    Constant,
    Decorator,
    Directive,
    Element,
    Enum,
    Function,
    InitializerApiFunction,
    Interface,
    Namespace,
    NgModule,
    Pipe,
    TypeAlias,
    UndecoratedClass,
}

/// Types of class, interface, enum, or merged-namespace members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberType {
    Property,
    Method,
    Getter,
    Setter,
    EnumItem,
    Interface,
    TypeAlias,
}

/// Target kind of an Angular decorator (`@Component`, `@Input`, `@Inject`, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecoratorType {
    Class,
    Member,
    Parameter,
}

/// Informational tags applicable to class or interface members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberTags {
    Abstract,
    Static,
    Readonly,
    Protected,
    Optional,
    Input,
    Output,
    #[serde(rename = "override")]
    Inherited,
}

/// Documentation entity for a single `JSDoc` tag (`@param`, `@returns`, `@deprecated`, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsDocTagEntry {
    pub name: String,
    pub comment: String,
}

/// Documentation entity for a single generic type parameter (`T extends Foo = Bar`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenericEntry {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constraint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// Source file location metadata attached to top-level [`DocEntry`] items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceEntry {
    pub file_path: String,
    pub start_line: usize,
    pub end_line: usize,
}

/// Base fields shared by all top-level documentation entries (also used directly for `Block` and
/// `Element` entries).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocEntryBase {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    pub name: String,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Top-level Angular API documentation entry, tagged by `"entryType"` in JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "entryType", rename_all = "snake_case")]
pub enum DocEntry {
    Block(DocEntryBase),
    Class(ClassEntry),
    Component(DirectiveEntry),
    Constant(ConstantEntry),
    Decorator(DecoratorEntry),
    Directive(DirectiveEntry),
    Element(DocEntryBase),
    Enum(EnumEntry),
    Function(FunctionEntry),
    InitializerApiFunction(InitializerApiFunctionEntry),
    Interface(InterfaceEntry),
    Namespace(NamespaceEntry),
    NgModule(ClassEntry),
    Pipe(PipeEntry),
    TypeAlias(TypeAliasEntry),
    UndecoratedClass(ClassEntry),
}

impl DocEntry {
    /// Returns the [`EntryType`] discriminant for this entry.
    pub fn entry_type(&self) -> EntryType {
        match self {
            Self::Block(_) => EntryType::Block,
            Self::Class(_) => EntryType::Class,
            Self::Component(_) => EntryType::Component,
            Self::Constant(_) => EntryType::Constant,
            Self::Decorator(_) => EntryType::Decorator,
            Self::Directive(_) => EntryType::Directive,
            Self::Element(_) => EntryType::Element,
            Self::Enum(_) => EntryType::Enum,
            Self::Function(_) => EntryType::Function,
            Self::InitializerApiFunction(_) => EntryType::InitializerApiFunction,
            Self::Interface(_) => EntryType::Interface,
            Self::Namespace(_) => EntryType::Namespace,
            Self::NgModule(_) => EntryType::NgModule,
            Self::Pipe(_) => EntryType::Pipe,
            Self::TypeAlias(_) => EntryType::TypeAlias,
            Self::UndecoratedClass(_) => EntryType::UndecoratedClass,
        }
    }

    /// Returns the exported symbol name of this entry.
    pub fn name(&self) -> &str {
        match self {
            Self::Block(e) | Self::Element(e) => &e.name,
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => &e.name,
            Self::Component(e) | Self::Directive(e) => &e.name,
            Self::Constant(e) => &e.name,
            Self::Decorator(e) => &e.name,
            Self::Enum(e) => &e.name,
            Self::Function(e) => &e.name,
            Self::InitializerApiFunction(e) => &e.name,
            Self::Interface(e) => &e.name,
            Self::Namespace(e) => &e.name,
            Self::Pipe(e) => &e.name,
            Self::TypeAlias(e) => &e.name,
        }
    }

    /// Overrides the exported symbol name (e.g., when re-exported under an alias).
    pub fn set_name(&mut self, name: String) {
        match self {
            Self::Block(e) | Self::Element(e) => e.name = name,
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => e.name = name,
            Self::Component(e) | Self::Directive(e) => e.name = name,
            Self::Constant(e) => e.name = name,
            Self::Decorator(e) => e.name = name,
            Self::Enum(e) => e.name = name,
            Self::Function(e) => e.name = name,
            Self::InitializerApiFunction(e) => e.name = name,
            Self::Interface(e) => e.name = name,
            Self::Namespace(e) => e.name = name,
            Self::Pipe(e) => e.name = name,
            Self::TypeAlias(e) => e.name = name,
        }
    }

    /// Returns the `JSDoc` description text of this entry.
    pub fn description(&self) -> &str {
        match self {
            Self::Block(e) | Self::Element(e) => &e.description,
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => &e.description,
            Self::Component(e) | Self::Directive(e) => &e.description,
            Self::Constant(e) => &e.description,
            Self::Decorator(e) => &e.description,
            Self::Enum(e) => &e.description,
            Self::Function(e) => &e.description,
            Self::InitializerApiFunction(e) => &e.description,
            Self::Interface(e) => &e.description,
            Self::Namespace(e) => &e.description,
            Self::Pipe(e) => &e.description,
            Self::TypeAlias(e) => &e.description,
        }
    }

    /// Returns the raw `JSDoc` comment block (`/** ... */`) of this entry.
    pub fn raw_comment(&self) -> &str {
        match self {
            Self::Block(e) | Self::Element(e) => &e.raw_comment,
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => &e.raw_comment,
            Self::Component(e) | Self::Directive(e) => &e.raw_comment,
            Self::Constant(e) => &e.raw_comment,
            Self::Decorator(e) => &e.raw_comment,
            Self::Enum(e) => &e.raw_comment,
            Self::Function(e) => &e.raw_comment,
            Self::InitializerApiFunction(e) => &e.raw_comment,
            Self::Interface(e) => &e.raw_comment,
            Self::Namespace(e) => &e.raw_comment,
            Self::Pipe(e) => &e.raw_comment,
            Self::TypeAlias(e) => &e.raw_comment,
        }
    }

    /// Returns the extracted `JSDoc` tags of this entry.
    pub fn jsdoc_tags(&self) -> &[JsDocTagEntry] {
        match self {
            Self::Block(e) | Self::Element(e) => &e.jsdoc_tags,
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => &e.jsdoc_tags,
            Self::Component(e) | Self::Directive(e) => &e.jsdoc_tags,
            Self::Constant(e) => &e.jsdoc_tags,
            Self::Decorator(e) => &e.jsdoc_tags,
            Self::Enum(e) => &e.jsdoc_tags,
            Self::Function(e) => &e.jsdoc_tags,
            Self::InitializerApiFunction(e) => &e.jsdoc_tags,
            Self::Interface(e) => &e.jsdoc_tags,
            Self::Namespace(e) => &e.jsdoc_tags,
            Self::Pipe(e) => &e.jsdoc_tags,
            Self::TypeAlias(e) => &e.jsdoc_tags,
        }
    }

    /// Returns optional aliases (such as attribute selector names on directives/components).
    pub fn aliases(&self) -> Option<&[String]> {
        match self {
            Self::Block(e) | Self::Element(e) => e.aliases.as_deref(),
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => e.aliases.as_deref(),
            Self::Component(e) | Self::Directive(e) => e.aliases.as_deref(),
            Self::Constant(e) => e.aliases.as_deref(),
            Self::Decorator(e) => e.aliases.as_deref(),
            Self::Enum(e) => e.aliases.as_deref(),
            Self::Function(e) => e.aliases.as_deref(),
            Self::InitializerApiFunction(e) => e.aliases.as_deref(),
            Self::Interface(e) => e.aliases.as_deref(),
            Self::Namespace(e) => e.aliases.as_deref(),
            Self::Pipe(e) => e.aliases.as_deref(),
            Self::TypeAlias(e) => e.aliases.as_deref(),
        }
    }

    /// Returns source location info if attached.
    pub fn source(&self) -> Option<&SourceEntry> {
        match self {
            Self::Block(e) | Self::Element(e) => e.source.as_ref(),
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => e.source.as_ref(),
            Self::Component(e) | Self::Directive(e) => e.source.as_ref(),
            Self::Constant(e) => e.source.as_ref(),
            Self::Decorator(e) => e.source.as_ref(),
            Self::Enum(e) => e.source.as_ref(),
            Self::Function(e) => e.source.as_ref(),
            Self::InitializerApiFunction(e) => e.source.as_ref(),
            Self::Interface(e) => e.source.as_ref(),
            Self::Namespace(e) => e.source.as_ref(),
            Self::Pipe(e) => e.source.as_ref(),
            Self::TypeAlias(e) => e.source.as_ref(),
        }
    }

    /// Attaches source location metadata to this entry.
    pub fn set_source(&mut self, source: SourceEntry) {
        match self {
            Self::Block(e) | Self::Element(e) => e.source = Some(source),
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => {
                e.source = Some(source);
            }
            Self::Component(e) | Self::Directive(e) => e.source = Some(source),
            Self::Constant(e) => e.source = Some(source),
            Self::Decorator(e) => e.source = Some(source),
            Self::Enum(e) => e.source = Some(source),
            Self::Function(e) => e.source = Some(source),
            Self::InitializerApiFunction(e) => e.source = Some(source),
            Self::Interface(e) => e.source = Some(source),
            Self::Namespace(e) => e.source = Some(source),
            Self::Pipe(e) => e.source = Some(source),
            Self::TypeAlias(e) => e.source = Some(source),
        }
    }

    /// Downcasts to [`ClassEntry`] (for `UndecoratedClass`, `Class`, or `NgModule`).
    pub fn as_class(&self) -> Option<&ClassEntry> {
        match self {
            Self::Class(e) | Self::NgModule(e) | Self::UndecoratedClass(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`DirectiveEntry`] (for `Component` or `Directive`).
    pub fn as_directive(&self) -> Option<&DirectiveEntry> {
        match self {
            Self::Component(e) | Self::Directive(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`PipeEntry`].
    pub fn as_pipe(&self) -> Option<&PipeEntry> {
        match self {
            Self::Pipe(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`FunctionEntry`].
    pub fn as_function(&self) -> Option<&FunctionEntry> {
        match self {
            Self::Function(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`InterfaceEntry`].
    pub fn as_interface(&self) -> Option<&InterfaceEntry> {
        match self {
            Self::Interface(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`EnumEntry`].
    pub fn as_enum(&self) -> Option<&EnumEntry> {
        match self {
            Self::Enum(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`TypeAliasEntry`].
    pub fn as_type_alias(&self) -> Option<&TypeAliasEntry> {
        match self {
            Self::TypeAlias(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`ConstantEntry`].
    pub fn as_constant(&self) -> Option<&ConstantEntry> {
        match self {
            Self::Constant(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`DecoratorEntry`].
    pub fn as_decorator(&self) -> Option<&DecoratorEntry> {
        match self {
            Self::Decorator(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`InitializerApiFunctionEntry`].
    pub fn as_initializer_api_function(&self) -> Option<&InitializerApiFunctionEntry> {
        match self {
            Self::InitializerApiFunction(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`NamespaceEntry`].
    pub fn as_namespace(&self) -> Option<&NamespaceEntry> {
        match self {
            Self::Namespace(e) => Some(e),
            _ => None,
        }
    }
}

/// Returns `true` if `entry` has source file location metadata attached.
#[inline]
pub fn is_doc_entry_with_source_info(entry: &DocEntry) -> bool {
    entry.source().is_some()
}

/// Documentation entity for a constant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstantEntry {
    pub name: String,
    pub r#type: String,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for a TypeScript type alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeAliasEntry {
    pub name: String,
    pub r#type: String,
    pub generics: Vec<GenericEntry>,
    /// Members merged from an accompanying `namespace` declaration with the same exported name.
    pub members: Vec<MemberEntry>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for a TypeScript class or `@NgModule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassEntry {
    pub name: String,
    pub is_abstract: bool,
    pub members: Vec<MemberEntry>,
    pub generics: Vec<GenericEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    pub implements: Vec<String>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for an Angular `@Directive` or `@Component`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectiveEntry {
    pub name: String,
    pub is_abstract: bool,
    pub members: Vec<MemberEntry>,
    pub generics: Vec<GenericEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    pub implements: Vec<String>,
    pub selector: String,
    pub export_as: Vec<String>,
    pub is_standalone: bool,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for an Angular `@Pipe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipeEntry {
    pub name: String,
    pub is_abstract: bool,
    pub members: Vec<MemberEntry>,
    pub generics: Vec<GenericEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    pub implements: Vec<String>,
    pub pipe_name: Option<String>,
    pub is_standalone: bool,
    pub usage: String,
    pub is_pure: bool,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for a TypeScript interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceEntry {
    pub name: String,
    pub members: Vec<MemberEntry>,
    pub generics: Vec<GenericEntry>,
    pub extends: Vec<String>,
    pub implements: Vec<String>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for a TypeScript enum (or `@object-literal-as-enum` constant).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumEntry {
    pub name: String,
    pub members: Vec<EnumMemberEntry>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Call signature metadata for a function-style Angular decorator (`@Inject`, `@ViewChild`, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecoratorSignatureEntry {
    pub parameters: Vec<ParameterEntry>,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
}

/// Documentation entity for an Angular decorator (`makeDecorator`, `makePropDecorator`, `makeParamDecorator`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecoratorEntry {
    pub name: String,
    pub decorator_type: DecoratorType,
    /// Used when the decorator matches 1-to-1 an options interface (e.g., `Component`, `Directive`).
    pub members: Option<Vec<PropertyEntry>>,
    /// Populated when the decorator is function-like (`members` is `None`).
    pub signatures: Vec<DecoratorSignatureEntry>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Sub-entry for a single function/method/constructor parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterEntry {
    pub name: String,
    pub description: String,
    pub r#type: String,
    pub is_optional: bool,
    pub is_rest_param: bool,
}

/// Metadata for a single function call/overload/implementation signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionSignatureMetadata {
    pub name: String,
    pub entry_type: EntryType,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub params: Vec<ParameterEntry>,
    pub return_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_description: Option<String>,
    pub generics: Vec<GenericEntry>,
    pub is_new_type: bool,
}

/// Function definition with overload signatures and an optional implementation signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionDefinitionEntry {
    pub name: String,
    pub signatures: Vec<FunctionSignatureMetadata>,
    pub implementation: Option<FunctionSignatureMetadata>,
}

/// Top-level documentation entity for an exported function (including overloads).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionEntry {
    pub name: String,
    pub signatures: Vec<FunctionSignatureMetadata>,
    pub implementation: FunctionSignatureMetadata,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Optional rendering metadata attached to `@initializerApiFunction` `JSDoc` tags.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializerApiDocsMetadata {
    /// Whether types should be shown in the signature preview of docs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_types_in_signature_preview: Option<bool>,
}

/// Documentation entity describing an Angular initializer API function (`input()`, `output()`, `model()`, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializerApiFunctionEntry {
    pub name: String,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub call_function: FunctionDefinitionEntry,
    pub sub_functions: Vec<FunctionDefinitionEntry>,
    #[serde(rename = "__docsMetadata__", skip_serializing_if = "Option::is_none")]
    pub docs_metadata: Option<InitializerApiDocsMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Documentation entity for a TypeScript `namespace` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamespaceEntry {
    pub name: String,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub members: Vec<DocEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceEntry>,
}

/// Sub-entry for a class or interface member, tagged by `"memberType"` in JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "memberType", rename_all = "snake_case")]
pub enum MemberEntry {
    Property(PropertyEntry),
    Method(MethodEntry),
    Getter(PropertyEntry),
    Setter(PropertyEntry),
    EnumItem(EnumMemberItemEntry),
    Interface(InterfaceMemberEntry),
    TypeAlias(TypeAliasMemberEntry),
}

impl MemberEntry {
    /// Returns the [`MemberType`] discriminant of this member.
    pub fn member_type(&self) -> MemberType {
        match self {
            Self::Property(_) => MemberType::Property,
            Self::Method(_) => MemberType::Method,
            Self::Getter(_) => MemberType::Getter,
            Self::Setter(_) => MemberType::Setter,
            Self::EnumItem(_) => MemberType::EnumItem,
            Self::Interface(_) => MemberType::Interface,
            Self::TypeAlias(_) => MemberType::TypeAlias,
        }
    }

    /// Returns the member's name.
    pub fn name(&self) -> &str {
        match self {
            Self::Property(e) | Self::Getter(e) | Self::Setter(e) => &e.name,
            Self::Method(e) => &e.name,
            Self::EnumItem(e) => &e.name,
            Self::Interface(e) => &e.name,
            Self::TypeAlias(e) => &e.name,
        }
    }

    /// Returns the member's [`MemberTags`].
    pub fn member_tags(&self) -> &[MemberTags] {
        match self {
            Self::Property(e) | Self::Getter(e) | Self::Setter(e) => &e.member_tags,
            Self::Method(e) => &e.member_tags,
            Self::EnumItem(e) => &e.member_tags,
            Self::Interface(e) => &e.member_tags,
            Self::TypeAlias(e) => &e.member_tags,
        }
    }

    /// Returns the member's `JSDoc` description.
    pub fn description(&self) -> &str {
        match self {
            Self::Property(e) | Self::Getter(e) | Self::Setter(e) => &e.description,
            Self::Method(e) => &e.description,
            Self::EnumItem(e) => &e.description,
            Self::Interface(e) => &e.description,
            Self::TypeAlias(e) => &e.description,
        }
    }

    /// Returns the member's `JSDoc` tags.
    pub fn jsdoc_tags(&self) -> &[JsDocTagEntry] {
        match self {
            Self::Property(e) | Self::Getter(e) | Self::Setter(e) => &e.jsdoc_tags,
            Self::Method(e) => &e.jsdoc_tags,
            Self::EnumItem(e) => &e.jsdoc_tags,
            Self::Interface(e) => &e.jsdoc_tags,
            Self::TypeAlias(e) => &e.jsdoc_tags,
        }
    }

    /// Downcasts to [`PropertyEntry`] (for `Property`, `Getter`, or `Setter`).
    pub fn as_property(&self) -> Option<&PropertyEntry> {
        match self {
            Self::Property(e) | Self::Getter(e) | Self::Setter(e) => Some(e),
            _ => None,
        }
    }

    /// Mutable downcast to [`PropertyEntry`] (for `Property`, `Getter`, or `Setter`).
    pub fn as_property_mut(&mut self) -> Option<&mut PropertyEntry> {
        match self {
            Self::Property(e) | Self::Getter(e) | Self::Setter(e) => Some(e),
            _ => None,
        }
    }

    /// Downcasts to [`MethodEntry`].
    pub fn as_method(&self) -> Option<&MethodEntry> {
        match self {
            Self::Method(e) => Some(e),
            _ => None,
        }
    }
}

fn default_enum_item_member_type() -> MemberType {
    MemberType::EnumItem
}

/// Sub-entry for an enum member inside [`EnumEntry::members`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumMemberEntry {
    pub name: String,
    pub r#type: String,
    pub value: String,
    #[serde(default = "default_enum_item_member_type")]
    pub member_type: MemberType,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub description: String,
    pub member_tags: Vec<MemberTags>,
}

/// Tagless enum-item payload used inside [`MemberEntry::EnumItem`] (where `"memberType"` is the enum tag).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumMemberItemEntry {
    pub name: String,
    pub r#type: String,
    pub value: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub description: String,
    pub member_tags: Vec<MemberTags>,
}

/// Sub-entry for a class or interface property, getter, or setter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyEntry {
    pub name: String,
    pub r#type: String,
    pub member_tags: Vec<MemberTags>,
    pub description: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_required_input: Option<bool>,
}

/// Sub-entry for a class or interface method, constructor, call signature, or construct signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodEntry {
    pub name: String,
    pub entry_type: EntryType,
    pub signatures: Vec<FunctionSignatureMetadata>,
    pub implementation: FunctionSignatureMetadata,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub member_tags: Vec<MemberTags>,
}

impl MethodEntry {
    /// Constructs a [`MethodEntry`] from a [`FunctionEntry`] and [`MemberTags`].
    pub fn from_function(func: FunctionEntry, member_tags: Vec<MemberTags>) -> Self {
        Self {
            name: func.name,
            entry_type: EntryType::Function,
            signatures: func.signatures,
            implementation: func.implementation,
            description: func.description,
            raw_comment: func.raw_comment,
            jsdoc_tags: func.jsdoc_tags,
            member_tags,
        }
    }
}

/// Sub-entry for an interface merged from a TypeScript `namespace`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceMemberEntry {
    pub name: String,
    pub entry_type: EntryType,
    pub members: Vec<MemberEntry>,
    pub generics: Vec<GenericEntry>,
    pub extends: Vec<String>,
    pub implements: Vec<String>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub member_tags: Vec<MemberTags>,
}

/// Sub-entry for a type alias merged from a TypeScript `namespace`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeAliasMemberEntry {
    pub name: String,
    pub entry_type: EntryType,
    pub r#type: String,
    pub generics: Vec<GenericEntry>,
    pub members: Vec<MemberEntry>,
    pub description: String,
    pub raw_comment: String,
    pub jsdoc_tags: Vec<JsDocTagEntry>,
    pub member_tags: Vec<MemberTags>,
}
