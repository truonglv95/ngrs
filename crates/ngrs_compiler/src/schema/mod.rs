//! Port of `@angular/compiler/src/schema/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/schema/`

pub mod dom_security;
pub mod element_schema;
pub mod security_context;

pub use dom_security::{
    MATH_ML_NAMESPACE, SECURITY_SCHEMA, SVG_NAMESPACE, SecuritySchema, check_security_context,
    element_name, is_trusted_types_sink, security_context, security_schema,
};
pub use element_schema::{
    _ATTR_TO_PROP, AnimationStyleInput, AnimationStyleValueResult, CUSTOM_ELEMENTS_SCHEMA,
    DomElementSchemaRegistry, ElementSchemaRegistry, NO_ERRORS_SCHEMA, SCHEMA, SchemaMetadata,
    ValidationResult, attr_to_prop,
};
pub use security_context::SecurityContext;
