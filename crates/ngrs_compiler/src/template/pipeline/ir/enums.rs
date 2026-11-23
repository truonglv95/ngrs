//! Port of `@angular/compiler/src/template/pipeline/ir/src/enums.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/enums.ts`

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

/// Distinguishes different kinds of IR operations (both creation and update operations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpKind {
    /// Special operation type used to represent the beginning and end nodes of a linked list.
    ListEnd,
    /// Operation which wraps an output AST statement.
    Statement,
    /// Operation which declares and initializes a [`SemanticVariable`](super::SemanticVariable).
    Variable,
    /// Operation to begin rendering of an element.
    ElementStart,
    /// Operation to render an element with no children.
    Element,
    /// Operation to render a foreign component.
    ForeignComponent,
    /// Operation which declares an embedded view.
    Template,
    /// Operation to end rendering of an element previously started with `ElementStart`.
    ElementEnd,
    /// Operation to begin an `ng-container`.
    ContainerStart,
    /// Operation for an `ng-container` with no children.
    Container,
    /// Operation to end an `ng-container`.
    ContainerEnd,
    /// Operation disabling binding for subsequent elements descending from a `ngNonBindable` node.
    DisableBindings,
    /// Conditional creation instruction op.
    ConditionalCreate,
    /// Conditional branch creation instruction op.
    ConditionalBranchCreate,
    /// Operation to conditionally render a template.
    Conditional,
    /// Boundary creation instruction op.
    BoundaryCreate,
    /// Boundary error branch creation instruction op.
    BoundaryErrorCreate,
    /// Operation to validate and handle errors in a template.
    Boundary,
    /// Operation to re-enable binding after it was previously disabled.
    EnableBindings,
    /// Operation to render a text node.
    Text,
    /// Operation declaring an event listener for an element.
    Listener,
    /// Operation to interpolate text into a text node.
    InterpolateText,
    /// Intermediate binding op not yet specialized into property, attribute, style, etc.
    Binding,
    /// Operation to bind an expression to a property of an element.
    Property,
    /// Operation to bind an expression to a style property of an element.
    StyleProp,
    /// Operation to bind an expression to a class property of an element.
    ClassProp,
    /// Operation to bind an expression to the styles of an element.
    StyleMap,
    /// Operation to bind an expression to the classes of an element.
    ClassMap,
    /// Operation to advance the runtime's implicit slot context during the update phase.
    Advance,
    /// Operation to instantiate a pipe.
    Pipe,
    /// Operation to associate an attribute with an element.
    Attribute,
    /// Attribute extracted for inclusion in the `consts` array.
    ExtractedAttribute,
    /// Operation configuring a `@defer` block.
    Defer,
    /// Operation controlling when a `@defer` loads via declarative trigger.
    DeferOn,
    /// Operation controlling when a `@defer` loads via custom `when` expression.
    DeferWhen,
    /// i18n message extracted for inclusion in the `consts` array.
    I18nMessage,
    /// Binding to a native DOM property.
    DomProperty,
    /// Namespace change causing subsequent elements to be processed as HTML, SVG, or `MathML`.
    Namespace,
    /// Configure a content projection definition for the view.
    ProjectionDef,
    /// Emit a top-level call to `ɵɵenableIncrementalHydrationRuntime`.
    EnableIncrementalHydrationRuntime,
    /// Create a content projection slot.
    Projection,
    /// Projected `@content` block for a foreign component.
    Content,
    /// Repeater creation instruction op.
    RepeaterCreate,
    /// Repeater update op.
    Repeater,
    /// Operation to bind an expression to the property side of a two-way binding.
    TwoWayProperty,
    /// Operation declaring the event side of a two-way binding.
    TwoWayListener,
    /// Creation-time operation initializing the slot for a `@let` declaration.
    DeclareLet,
    /// Update-time operation storing the current value of a `@let` declaration.
    StoreLet,
    /// Start of an i18n block.
    I18nStart,
    /// Self-closing i18n on a single element.
    I18n,
    /// End of an i18n block.
    I18nEnd,
    /// Expression in an i18n message.
    I18nExpression,
    /// Instruction applying a set of i18n expressions.
    I18nApply,
    /// Instruction creating an ICU expression.
    IcuStart,
    /// Instruction ending an ICU expression.
    IcuEnd,
    /// Instruction representing a placeholder in an ICU expression.
    IcuPlaceholder,
    /// i18n context containing information needed to generate an i18n message.
    I18nContext,
    /// Creation op corresponding to i18n attributes on an element.
    I18nAttributes,
    /// Creation op attaching the template source location to elements.
    SourceLocation,
    /// Operation binding animation callbacks/classes to an element in create block.
    Animation,
    /// Operation binding animation string classes to an element in create block.
    AnimationString,
    /// Operation binding animation classes/values to an element in update block.
    AnimationBinding,
    /// Operation binding animation events to an element.
    AnimationListener,
    /// Operation binding a `control` property of an element.
    Control,
    /// Operation setting up a corresponding `Control` operation.
    ControlCreate,
}

/// Distinguishes different kinds of logical IR expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpressionKind {
    /// Read of a variable in a lexical scope.
    LexicalRead,
    /// Reference to the current view context.
    Context,
    /// Reference to the view context inside a track function.
    TrackContext,
    /// Read of a variable declared in a `VariableOp`.
    ReadVariable,
    /// Runtime operation to navigate to the next view context in the view hierarchy.
    NextContext,
    /// Runtime operation to retrieve the value of a local reference.
    Reference,
    /// Call storing the value of a `@let` declaration.
    StoreLet,
    /// Reference to a `@let` declaration read from the context view.
    ContextLetReference,
    /// Expression evaluating to the runtime state object (`LBoundary`) of an error boundary.
    BoundaryState,
    /// Runtime operation to snapshot the current view context.
    GetCurrentView,
    /// Runtime operation to restore a snapshotted view.
    RestoreView,
    /// Runtime operation to reset the current view context after `RestoreView`.
    ResetView,
    /// Defines and calls a function with change-detected arguments.
    PureFunctionExpr,
    /// Positional parameter to a pure function definition.
    PureFunctionParameterExpr,
    /// Binding to a pipe transformation.
    PipeBinding,
    /// Binding to a pipe transformation with a variable number of arguments.
    PipeBindingVariadic,
    /// Safe property read requiring expansion into a null check.
    SafePropertyRead,
    /// Safe keyed read requiring expansion into a null check.
    SafeKeyedRead,
    /// Wraps an expression for legacy null-safe navigation semantics.
    SafeNavigationMigration,
    /// Intermediate expression expanded from a safe read into an explicit ternary.
    SafeTernaryExpr,
    /// Empty expression stripped before generating final output.
    EmptyExpr,
    /// Assignment to a temporary variable.
    AssignTemporaryExpr,
    /// Reference to a temporary variable.
    ReadTemporaryExpr,
    /// Expression emitting a literal slot index.
    SlotLiteralExpr,
    /// Test expression for a conditional op.
    ConditionalCase,
    /// Expression automatically extracted to the component `consts` array.
    ConstCollected,
    /// Operation setting the value of a two-way binding.
    TwoWayBindingSet,
    /// Renders foreign content (children of a foreign component) and extracts root DOM nodes.
    ForeignContent,
    /// Definition of an arrow function inside an expression.
    ArrowFunction,
    /// Placeholder for an expression invalid in its context.
    InvalidExpr,
}

/// Bitflags controlling `VariableOp` optimization behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VariableFlags(pub u8);

impl VariableFlags {
    #[allow(non_upper_case_globals)]
    pub const None: Self = Self(0b0000);
    /// Always inline this variable, regardless of the number of times it is used.
    #[allow(non_upper_case_globals)]
    pub const AlwaysInline: Self = Self(0b0001);

    pub const NONE: Self = Self(0b0000);
    pub const ALWAYS_INLINE: Self = Self(0b0001);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

impl BitOr for VariableFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for VariableFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for VariableFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for VariableFlags {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// Distinguishes between different kinds of [`SemanticVariable`](super::SemanticVariable)s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SemanticVariableKind {
    /// Represents the context of a particular view.
    Context,
    /// Represents an identifier declared in the lexical scope of a view.
    Identifier,
    /// Represents a saved state used to restore a view in a listener handler function.
    SavedView,
    /// Alias generated by a special embedded view type (e.g. a `@for` block).
    Alias,
    /// Variable holding the runtime state (`LBoundary`) of an error boundary.
    BoundaryState,
}

/// Enumeration of the types of bindings/attributes which can be applied to an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingKind {
    /// Static attributes.
    Attribute,
    /// Class bindings.
    ClassName,
    /// Style bindings.
    StyleProperty,
    /// Dynamic property bindings.
    Property,
    /// Property or attribute bindings on a template.
    Template,
    /// Internationalized attributes.
    I18n,
    /// Legacy animation property bindings.
    LegacyAnimation,
    /// Property side of a two-way binding.
    TwoWayProperty,
    /// Property side of an animation binding.
    Animation,
}

/// Enumeration of possible times i18n params can be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum I18nParamResolutionTime {
    /// Param is resolved at message creation time.
    Creation,
    /// Param is resolved during post-processing (e.g. ICU params).
    Postprocessing,
}

impl I18nParamResolutionTime {
    /// Alias matching TypeScript's `Postproccessing` spelling.
    #[allow(non_upper_case_globals)]
    pub const Postproccessing: Self = Self::Postprocessing;
}

/// The contexts in which an i18n expression can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum I18nExpressionFor {
    /// Expression is used as a value inside an i18n text block.
    I18nText,
    /// Expression is used in an attribute binding.
    I18nAttribute,
}

/// Flags describing an i18n param value and how it serializes into the final map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct I18nParamValueFlags(pub u8);

impl I18nParamValueFlags {
    #[allow(non_upper_case_globals)]
    pub const None: Self = Self(0b0000);
    #[allow(non_upper_case_globals)]
    pub const ElementTag: Self = Self(0b00001);
    #[allow(non_upper_case_globals)]
    pub const TemplateTag: Self = Self(0b00010);
    #[allow(non_upper_case_globals)]
    pub const OpenTag: Self = Self(0b00100);
    #[allow(non_upper_case_globals)]
    pub const CloseTag: Self = Self(0b01000);
    #[allow(non_upper_case_globals)]
    pub const ExpressionIndex: Self = Self(0b10000);

    pub const NONE: Self = Self(0b0000);
    pub const ELEMENT_TAG: Self = Self(0b00001);
    pub const TEMPLATE_TAG: Self = Self(0b00010);
    pub const OPEN_TAG: Self = Self(0b00100);
    pub const CLOSE_TAG: Self = Self(0b01000);
    pub const EXPRESSION_INDEX: Self = Self(0b10000);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

impl BitOr for I18nParamValueFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for I18nParamValueFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for I18nParamValueFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for I18nParamValueFlags {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// Whether the active namespace is HTML, SVG, or `MathML` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Namespace {
    #[default]
    HTML,
    SVG,
    Math,
}

/// Type of a `@defer` trigger in the IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeferTriggerKind {
    Idle,
    Immediate,
    Timer,
    Hover,
    Interaction,
    Viewport,
    Never,
}

/// Kinds of i18n contexts (root i18n blocks, ICUs, or i18n attributes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum I18nContextKind {
    RootI18n,
    Icu,
    Attr,
}

/// Kind of embedded template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TemplateKind {
    NgTemplate,
    Structural,
    Block,
}

/// Kinds of animations (`enter` or `leave`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimationKind {
    Enter,
    Leave,
}

impl AnimationKind {
    pub const ENTER: Self = Self::Enter;
    pub const LEAVE: Self = Self::Leave;

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Leave => "leave",
        }
    }
}

/// Kinds of animation bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimationBindingKind {
    String,
    Value,
}

impl AnimationBindingKind {
    pub const STRING: Self = Self::String;
    pub const VALUE: Self = Self::Value;
}

/// Kinds of modifiers for a `@defer` trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeferOpModifierKind {
    #[default]
    None,
    Prefetch,
    Hydrate,
}

impl DeferOpModifierKind {
    pub const NONE: Self = Self::None;
    pub const PREFETCH: Self = Self::Prefetch;
    pub const HYDRATE: Self = Self::Hydrate;

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Prefetch => "prefetch",
            Self::Hydrate => "hydrate",
        }
    }
}

/// Defer block flags placed into `TDeferDetails` at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TDeferDetailsFlags(pub u8);

impl TDeferDetailsFlags {
    #[allow(non_upper_case_globals)]
    pub const Default: Self = Self(0);
    /// Whether the defer block has hydrate triggers.
    #[allow(non_upper_case_globals)]
    pub const HasHydrateTriggers: Self = Self(1 << 0);

    pub const DEFAULT: Self = Self(0);
    pub const HAS_HYDRATE_TRIGGERS: Self = Self(1 << 0);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

impl BitOr for TDeferDetailsFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for TDeferDetailsFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for TDeferDetailsFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}
