//! Core reflection types and the [`ReflectionHost`] trait.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/reflection/src/host.ts`.

use indexmap::IndexMap;
use tsrs_ast::{Kind, Node, NodeId};
use tsrs_core::P;

use crate::reflection::util::{is_named_class_declaration, is_named_variable_declaration};

/// Type alias identifying a TypeScript AST declaration node.
pub type DeclarationNode = P<Node>;

/// A decorator is identified by either a simple `Identifier` (e.g. `Component`)
/// or a namespaced `PropertyAccessExpression` (e.g. `core.Component`).
pub type DecoratorIdentifier = P<Node>;

/// Returns `true` if `exp` is either a `ts.Identifier` or a `ts.PropertyAccessExpression`
/// whose `expression` and `name` are both `ts.Identifier`s.
pub fn is_decorator_identifier(exp: P<Node>) -> bool {
    tsrs_ast::is_identifier(exp)
        || (tsrs_ast::is_property_access_expression(exp)
            && exp.expression().is_some_and(tsrs_ast::is_identifier)
            && exp.name().is_some_and(tsrs_ast::is_identifier))
}

/// Metadata extracted from an instance of a decorator on a declaration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Decorator {
    /// Name by which the decorator was invoked in the user's code.
    pub name: String,
    /// Identifier or `ns.Identifier` which refers to the decorator in the user's code.
    pub identifier: DecoratorIdentifier,
    /// [`Import`] by which the decorator was brought into the module, or `None` if declared locally.
    pub import: Option<Import>,
    /// AST node reference to the decorator itself (`Kind::Decorator`, or call expression).
    pub node: P<Node>,
    /// Arguments of the invocation of the decorator, or `None` if uninvoked (e.g. `@Optional`).
    pub args: Option<Vec<P<Node>>>,
}

/// Heap-shared string fields of [`ClassDeclaration`] so cloning a [`ClassDeclaration`] across
/// hash maps, scopes, references, and `R3BoundTarget`s is an O(1) `Arc::clone`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ClassDeclarationStrings {
    /// Name of the class.
    pub name: String,
    /// Path/filename of the containing `SourceFile` (empty if detached).
    pub source_file_path: String,
}

/// Validated handle to a class declaration (either a named `ClassDeclaration`
/// or a `VariableDeclaration` initialized to a `ClassExpression`).
#[derive(Clone, Debug)]
pub struct ClassDeclaration {
    /// Underlying AST declaration node (`ClassDeclaration` or `VariableDeclaration`).
    pub node: DeclarationNode,
    /// Stable [`NodeId`] of `node`.
    pub id: NodeId,
    /// The `Identifier` node naming this class.
    pub name_node: P<Node>,
    strings: std::sync::Arc<ClassDeclarationStrings>,
}

impl std::ops::Deref for ClassDeclaration {
    type Target = ClassDeclarationStrings;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.strings
    }
}

impl PartialEq for ClassDeclaration {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
    }
}

impl Eq for ClassDeclaration {}

impl std::hash::Hash for ClassDeclaration {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.node.hash(state);
    }
}

impl ClassDeclaration {
    /// Attempts to validate `node` as a named `ClassDeclaration` or class-valued
    /// `VariableDeclaration` (e.g. `const Foo = class {}` or `let Foo = Foo_1 = class {}`).
    pub fn try_from_node(node: P<Node>) -> Option<Self> {
        let name_node = if is_named_class_declaration(node) {
            node.name()?
        } else if is_named_variable_declaration(node) {
            let init = node.as_variable_declaration().initializer()?;
            let rhs = tsrs_ast::get_right_most_assigned_expression(init);
            if rhs.kind() != Kind::ClassExpression {
                return None;
            }
            node.name()?
        } else {
            return None;
        };

        let id = tsrs_ast::get_node_id(node);
        let name = name_node.text().to_string();
        let source_file_path = tsrs_ast::get_source_file_of_node(node)
            .map_or_default(|sf| sf.file_name().to_string());

        Some(Self {
            node,
            id,
            name_node,
            strings: std::sync::Arc::new(ClassDeclarationStrings {
                name,
                source_file_path,
            }),
        })
    }

    /// Creates a `ClassDeclaration` handle from any named declaration (`ClassDeclaration`,
    /// `FunctionDeclaration`, or `VariableDeclaration`) whose `name` is an `Identifier`.
    pub fn from_named_declaration(node: P<Node>) -> Option<Self> {
        let name_node = node.name().filter(|&n| tsrs_ast::is_identifier(n))?;
        let id = tsrs_ast::get_node_id(node);
        let name = name_node.text().to_string();
        let source_file_path = tsrs_ast::get_source_file_of_node(node)
            .map_or_default(|sf| sf.file_name().to_string());

        Some(Self {
            node,
            id,
            name_node,
            strings: std::sync::Arc::new(ClassDeclarationStrings {
                name,
                source_file_path,
            }),
        })
    }

    /// Returns the declaration AST node.
    #[inline]
    pub fn as_node(&self) -> DeclarationNode {
        self.node
    }

    /// Resolves the underlying `ClassDeclaration` or `ClassExpression` AST node.
    pub fn class_like_node(&self) -> Option<P<Node>> {
        match self.node.kind() {
            Kind::ClassDeclaration | Kind::ClassExpression => Some(self.node),
            Kind::VariableDeclaration => {
                let init = self.node.as_variable_declaration().initializer()?;
                let rhs = tsrs_ast::get_right_most_assigned_expression(init);
                (rhs.kind() == Kind::ClassExpression).then_some(rhs)
            }
            _ => None,
        }
    }
}

impl From<ClassDeclaration> for P<Node> {
    fn from(value: ClassDeclaration) -> Self {
        value.node
    }
}

impl From<&ClassDeclaration> for P<Node> {
    fn from(value: &ClassDeclaration) -> Self {
        value.node
    }
}

/// Possible kinds of class members.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClassMemberKind {
    Constructor,
    Getter,
    Setter,
    Property,
    Method,
}

/// Possible access levels of a class member.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClassMemberAccessLevel {
    PublicWritable,
    PublicReadonly,
    Protected,
    Private,
    EcmaScriptPrivate,
}

/// Metadata describing a member of a class (property, getter, setter, method, or constructor).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ClassMember {
    /// AST node of the class member itself, if applicable.
    pub node: Option<P<Node>>,
    /// Kind of class member.
    pub kind: ClassMemberKind,
    /// Access level describing the member's visibility and mutability modifiers.
    pub access_level: ClassMemberAccessLevel,
    /// Type annotation node of the member, if present.
    pub type_node: Option<P<Node>>,
    /// Name of the class member (`"constructor"` for constructors, `#field` for ES private fields).
    pub name: String,
    /// `Identifier`, `PrivateIdentifier`, or `StringLiteral` naming the member, if present.
    pub name_node: Option<P<Node>>,
    /// Initializer expression for property declarations, or `None` otherwise.
    pub value: Option<P<Node>>,
    /// Declaration node representing the runtime implementation of the member.
    pub implementation: Option<DeclarationNode>,
    /// Whether the member has the `static` modifier.
    pub is_static: bool,
    /// Decorators attached to the member, or `None` if undecorated.
    pub decorators: Option<Vec<Decorator>>,
}

/// Reasons why a constructor parameter's type annotation cannot be referenced as a runtime value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UnavailableValue {
    /// No type annotation was present on the parameter.
    MissingType,
    /// The type has no runtime value declaration (e.g. `interface`, `type` alias, `type` parameter, `const enum`).
    NoValueDeclaration {
        type_node: P<Node>,
        decl: Option<DeclarationNode>,
    },
    /// The type was imported via a type-only import (`import type { Foo }` or `import { type Foo }`).
    TypeOnlyImport {
        type_node: P<Node>,
        node: P<Node>,
    },
    /// The type refers directly to a namespace import (`import * as ns from '...'`).
    NamespaceImport {
        type_node: P<Node>,
        import_clause: P<Node>,
    },
    /// The type reference could not be resolved to any symbol.
    UnknownReference {
        type_node: P<Node>,
    },
    /// The type node syntax is not supported as a value token (e.g. `string`, `Foo | Bar`, array/tuple).
    UnsupportedTypeNode {
        type_node: P<Node>,
    },
    /// The referenced value declaration is not exported from its module.
    ValueNotExported {
        type_node: P<Node>,
        decl: Option<DeclarationNode>,
    },
}

/// A reference to a runtime value synthesized from a type-position annotation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TypeValueReference {
    /// Refers to a type via a local expression valid within the current file (including default imports).
    Local {
        /// Synthesized expression referencing the value.
        expression: P<Node>,
        /// Originating `ImportDeclaration` if referenced via a default import (`import Foo from '...'`).
        default_import_statement: Option<P<Node>>,
        /// `true` in local compilation when runtime value existence could not be verified.
        value_unverified: bool,
    },
    /// Refers to an imported symbol by module specifier and exported symbol name.
    Imported {
        /// Module specifier from which `imported_name` is imported.
        module_name: String,
        /// Top-level exported symbol name in `module_name`.
        imported_name: String,
        /// Optional nested property path beneath `imported_name` (when non-empty).
        nested_path: Option<Vec<String>>,
        /// Resolved runtime value declaration node (may be `None` in local compilation).
        value_declaration: Option<DeclarationNode>,
        /// `true` in local compilation when runtime value existence could not be verified.
        value_unverified: bool,
        /// Author import binding (`ImportSpecifier | NamespaceImport`) to reuse in generated code.
        reusable_import: Option<P<Node>>,
    },
    /// No runtime value reference could be synthesized for the type annotation.
    Unresolved {
        /// Detailed cause why the type cannot be used as a runtime value.
        reason: UnavailableValue,
    },
}

impl TypeValueReference {
    /// Returns `true` if this is [`TypeValueReference::Local`].
    #[inline]
    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local { .. })
    }

    /// Returns `true` if this is [`TypeValueReference::Imported`].
    #[inline]
    pub fn is_imported(&self) -> bool {
        matches!(self, Self::Imported { .. })
    }

    /// Returns `true` if this is [`TypeValueReference::Unresolved`].
    #[inline]
    pub fn is_unresolved(&self) -> bool {
        matches!(self, Self::Unresolved { .. })
    }

    /// Returns the [`UnavailableValue`] reason if unresolved.
    #[inline]
    pub fn unavailable_reason(&self) -> Option<&UnavailableValue> {
        match self {
            Self::Unresolved { reason } => Some(reason),
            Self::Local { .. } | Self::Imported { .. } => None,
        }
    }
}

/// Metadata describing a constructor parameter for Angular dependency injection.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CtorParameter {
    /// Simple parameter name, or `None` for destructuring binding patterns.
    pub name: Option<String>,
    /// `BindingName` AST node (`Identifier`, `ObjectBindingPattern`, or `ArrayBindingPattern`).
    pub name_node: P<Node>,
    /// Runtime value reference derived from the parameter's type annotation.
    pub type_value_reference: TypeValueReference,
    /// Original `TypeNode` in the parameter declaration (before `| null` unwrapping), if any.
    pub type_node: Option<P<Node>>,
    /// Parameter decorators (e.g. `@Inject(...)`, `@Optional()`, `@Self()`, `@SkipSelf()`, `@Host()`, `@Attribute(...)`).
    pub decorators: Option<Vec<Decorator>>,
}

/// Metadata describing a function or method definition, its body statements, and parameters.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FunctionDefinition {
    /// AST node declaring the function (`FunctionDeclaration`, `MethodDeclaration`, `FunctionExpression`, `ArrowFunction`, or `VariableDeclaration`).
    pub node: P<Node>,
    /// Statements of the function body (for concise arrow functions, a single synthesized `ReturnStatement`), or `None` if bodyless.
    pub body: Option<Vec<P<Node>>>,
    /// Parameters of the function.
    pub parameters: Vec<Parameter>,
    /// Generic type parameter declarations, or `None` if non-generic.
    pub type_parameters: Option<Vec<P<Node>>>,
    /// Number of call signatures known for the function.
    pub signature_count: usize,
}

/// A parameter of a reflected function or method.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Parameter {
    /// Parameter name if an `Identifier`, or `None` if destructured.
    pub name: Option<String>,
    /// `ParameterDeclaration` AST node.
    pub node: P<Node>,
    /// Default value initializer expression, if any.
    pub initializer: Option<P<Node>>,
    /// Type annotation node, if any.
    pub type_node: Option<P<Node>>,
}

/// Source module and exported name of an imported symbol.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Import {
    /// Name under which the symbol was exported from `from` (not its local alias).
    pub name: String,
    /// Module specifier from which the symbol was imported (e.g. `"@angular/core"` or `"./foo"`).
    pub from: String,
    /// Enclosing `ImportDeclaration` AST node.
    pub node: P<Node>,
}

/// How an external declaration was brought into scope.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ViaModule {
    /// Imported via a non-relative module specifier (e.g. `"@angular/core"`).
    Module(String),
    /// Referenced across files through an ambient declaration without an import statement.
    Ambient,
}

impl ViaModule {
    /// Returns the module specifier string if this is [`ViaModule::Module`].
    #[inline]
    pub fn as_module_name(&self) -> Option<&str> {
        match self {
            Self::Module(name) => Some(name.as_str()),
            Self::Ambient => None,
        }
    }

    /// Returns `true` if this is [`ViaModule::Ambient`].
    #[inline]
    pub fn is_ambient(&self) -> bool {
        matches!(self, Self::Ambient)
    }
}

/// Special semantic identity associated with a reflected declaration.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum DeclarationIdentity {
    /// A known JS/Angular runtime symbol identity.
    Known(String),
    /// A downleveled TypeScript enum value expression.
    DownleveledEnum { enum_value: P<Node> },
}

/// Resolved declaration of a symbol along with module origin metadata.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Declaration {
    /// AST node of the resolved declaration.
    pub node: DeclarationNode,
    /// Non-relative module specifier or ambient marker through which the declaration was reached, or `None` if local/relative.
    pub via_module: Option<ViaModule>,
    /// Optional special identity (e.g. known global or downleveled enum).
    pub identity: Option<DeclarationIdentity>,
}

impl Declaration {
    /// Returns the module specifier string if `via_module` is [`ViaModule::Module`].
    #[inline]
    pub fn via_module_name(&self) -> Option<&str> {
        self.via_module.as_ref().and_then(ViaModule::as_module_name)
    }

    /// Returns `true` if `via_module` is [`ViaModule::Ambient`].
    #[inline]
    pub fn is_ambient(&self) -> bool {
        self.via_module.as_ref().is_some_and(ViaModule::is_ambient)
    }
}

/// Abstracts static reflection queries over a TypeScript AST and symbol/type checker.
///
/// Port of Angular's `ReflectionHost` interface (`host.ts`).
pub trait ReflectionHost {
    /// Examines a declaration and returns metadata for all decorators present on it,
    /// or `None` if it has no decorators or cannot be decorated.
    fn get_decorators_of_declaration(&self, declaration: DeclarationNode) -> Option<Vec<Decorator>>;

    /// Examines a class declaration and returns metadata for all of its members.
    fn get_members_of_class(&self, clazz: &ClassDeclaration) -> Vec<ClassMember>;

    /// Reflects over the constructor of `clazz` and returns metadata about its parameters.
    ///
    /// Returns `Some(vec![])` if a zero-arg constructor exists, or `None` if the class has no constructor.
    fn get_constructor_parameters(&self, clazz: &ClassDeclaration) -> Option<Vec<CtorParameter>>;

    /// Reflects over a function/method/arrow node and returns its parameters and body statements.
    fn get_definition_of_function(&self, fn_node: P<Node>) -> Option<FunctionDefinition>;

    /// Determines if `id` was imported from another module and returns [`Import`] metadata.
    fn get_import_of_identifier(&self, id: P<Node>) -> Option<Import>;

    /// Traces `id` through imports and re-exports to its original [`Declaration`].
    fn get_declaration_of_identifier(&self, id: P<Node>) -> Option<Declaration>;

    /// Collects all declarations exported from `module` (including re-exports) keyed by export name.
    fn get_exports_of_module(&self, module: P<Node>) -> Option<IndexMap<String, Declaration>>;

    /// Checks whether `node` represents a reflectable class declaration.
    fn is_class(&self, node: P<Node>) -> bool;

    /// Converts `node` into a validated [`ClassDeclaration`] if `self.is_class(node)` holds.
    fn as_class_declaration(&self, node: P<Node>) -> Option<ClassDeclaration> {
        self.is_class(node)
            .then(|| ClassDeclaration::try_from_node(node))
            .flatten()
    }

    /// Determines whether `clazz` has an `extends` base class clause.
    fn has_base_class(&self, clazz: &ClassDeclaration) -> bool;

    /// Returns the expression representing the base class of `clazz`, if any.
    fn get_base_class_expression(&self, clazz: &ClassDeclaration) -> Option<P<Node>>;

    /// Returns the number of generic type parameters declared on `clazz`, if known.
    fn get_generic_arity_of_class(&self, clazz: &ClassDeclaration) -> Option<usize>;

    /// Finds the assigned initializer expression of a `VariableDeclaration`.
    fn get_variable_value(&self, declaration: P<Node>) -> Option<P<Node>>;

    /// Returns `true` if `decl` is statically exported from the module in which it is defined.
    fn is_statically_exported(&self, decl: P<Node>) -> bool;

    /// Returns the identifier naming `clazz` within adjacent/internal expressions
    /// (the inner `ClassExpression` name if present, otherwise `clazz.name_node`).
    fn get_adjacent_name_of_class(&self, clazz: &ClassDeclaration) -> P<Node>;
}
