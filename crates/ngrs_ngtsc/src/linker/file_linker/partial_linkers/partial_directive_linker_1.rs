//! `PartialDirectiveLinkerVersion1` for `ɵɵngDeclareDirective()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_directive_linker_1.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::util::ForwardRefHandling;
use ngrs_compiler::render3::view::{
    R3ControlCreateMetadata, R3DirectiveDeps, R3DirectiveMetadata, R3HostDirectiveMetadata,
    R3HostMetadata, R3HostSpecialAttributes, R3InputMetadata, R3LifecycleMetadata,
    R3QueryMetadata, R3QueryPredicate, compile_directive_from_metadata, make_binding_parser,
    verify_host_bindings,
};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::{AstObject, AstValue, Range};
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::{
    PLACEHOLDER_VERSION, SemVer, extract_forward_ref, get_default_standalone_value, wrap_reference,
};
use crate::file_system::AbsoluteFsPath;

/// Processes `ɵɵngDeclareDirective()` call expressions.
///
/// Mirrors `PartialDirectiveLinkerVersion1` in `partial_directive_linker_1.ts`.
#[derive(Debug, Clone)]
pub struct PartialDirectiveLinkerVersion1 {
    source_url: AbsoluteFsPath,
    code: String,
    enable_css_var_namespacing: bool,
}

impl PartialDirectiveLinkerVersion1 {
    pub fn new(source_url: AbsoluteFsPath, code: impl Into<String>) -> Self {
        Self {
            source_url,
            code: code.into(),
            enable_css_var_namespacing: false,
        }
    }

    #[must_use]
    pub const fn with_css_var_namespacing(mut self, enable: bool) -> Self {
        self.enable_css_var_namespacing = enable;
        self
    }
}

impl PartialLinker<P<Node>> for PartialDirectiveLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let mut meta = to_r3_directive_meta(meta_obj, &self.code, &self.source_url, version)?;
        meta.enable_css_var_namespacing = self.enable_css_var_namespacing;
        let mut binding_parser = make_binding_parser()
            .with_css_var_namespacing(self.enable_css_var_namespacing);
        let compiled = compile_directive_from_metadata(&meta, constant_pool, &mut binding_parser);
        Ok(compiled.into())
    }
}

/// Derives [`R3DirectiveMetadata`] from a `ɵɵngDeclareDirective` or `ɵɵngDeclareComponent` AST
/// object.
///
/// Mirrors `toR3DirectiveMeta` in `partial_directive_linker_1.ts`.
pub fn to_r3_directive_meta(
    meta_obj: &AstObject<'_, P<Node>>,
    code: &str,
    source_url: &AbsoluteFsPath,
    version: &str,
) -> Result<R3DirectiveMetadata, FatalLinkerError> {
    let parsed_ver = SemVer::parse(version)
        .map_err(|msg| FatalLinkerError::with_node(meta_obj.expression, msg))?;
    let major = parsed_ver.major;

    let type_expr = meta_obj.get_value("type")?;
    let type_name = type_expr.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            type_expr.expression,
            "Unsupported type, its name could not be determined",
        )
    })?;

    let host = to_host_metadata(meta_obj)?;
    // Partial declarations are external linker inputs, so validate them before emitting host code.
    if meta_obj.has("host") {
        let host_meta = meta_obj.get_value("host")?;
        let host_span = create_source_span(host_meta.get_range()?, code, source_url.as_str());
        let errors = verify_host_bindings(&host, &host_span);
        if !errors.is_empty() {
            let joined = errors
                .iter()
                .map(|e| e.msg.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            return Err(FatalLinkerError::with_node(host_meta.expression, joined));
        }
    }

    let type_range = type_expr.get_range().unwrap_or(Range {
        start_pos: 0,
        start_line: 0,
        start_col: 0,
        end_pos: 0,
    });
    let type_source_span = create_source_span(type_range, code, source_url.as_str());

    let inputs = if meta_obj.has("inputs") {
        meta_obj.get_object("inputs")?.to_literal(to_input_mapping)?
    } else {
        IndexMap::new()
    };

    let outputs = if meta_obj.has("outputs") {
        meta_obj
            .get_object("outputs")?
            .to_literal(|val, _| val.get_string())?
    } else {
        IndexMap::new()
    };

    let queries = if meta_obj.has("queries") {
        meta_obj
            .get_array("queries")?
            .into_iter()
            .map(|entry| to_query_metadata(&entry.get_object()?))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };

    let view_queries = if meta_obj.has("viewQueries") {
        meta_obj
            .get_array("viewQueries")?
            .into_iter()
            .map(|entry| to_query_metadata(&entry.get_object()?))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };

    let providers = if meta_obj.has("providers") {
        Some(meta_obj.get_opaque("providers")?)
    } else {
        None
    };

    let selector = if meta_obj.has("selector") {
        Some(meta_obj.get_string("selector")?)
    } else {
        None
    };

    let export_as = if meta_obj.has("exportAs") {
        Some(
            meta_obj
                .get_array("exportAs")?
                .into_iter()
                .map(|entry| entry.get_string())
                .collect::<Result<Vec<_>, _>>()?,
        )
    } else {
        None
    };

    let uses_on_changes = if meta_obj.has("usesOnChanges") {
        meta_obj.get_boolean("usesOnChanges")?
    } else {
        false
    };

    let control_create = if meta_obj.has("controlCreate") {
        Some(to_control_create(&meta_obj.get_object("controlCreate")?)?)
    } else {
        None
    };

    let uses_inheritance = if meta_obj.has("usesInheritance") {
        meta_obj.get_boolean("usesInheritance")?
    } else {
        false
    };

    let is_standalone = if meta_obj.has("isStandalone") {
        meta_obj.get_boolean("isStandalone")?
    } else {
        get_default_standalone_value(version)
    };

    let host_directives = if meta_obj.has("hostDirectives") {
        Some(to_host_directives_metadata(
            &meta_obj.get_value("hostDirectives")?,
        )?)
    } else {
        None
    };

    Ok(R3DirectiveMetadata {
        type_source_span,
        r#type: wrap_reference(type_expr.get_opaque()),
        type_argument_count: 0,
        deps: R3DirectiveDeps::None,
        host,
        inputs,
        outputs,
        queries,
        view_queries,
        providers,
        selector,
        export_as,
        lifecycle: R3LifecycleMetadata { uses_on_changes },
        control_create,
        name: type_name,
        uses_inheritance,
        is_standalone,
        host_directives,
        legacy_optional_chaining: major < 22 && version != PLACEHOLDER_VERSION,
        enable_css_var_namespacing: false,
    })
}

fn to_input_mapping(
    value: AstValue<'_, P<Node>>,
    key: &str,
) -> Result<R3InputMetadata, FatalLinkerError> {
    if value.is_object() {
        let obj = value.get_object()?;
        let transform_value = obj.get_value("transformFunction")?;
        return Ok(R3InputMetadata {
            class_property_name: obj.get_string("classPropertyName")?,
            binding_property_name: obj.get_string("publicName")?,
            is_signal: obj.get_boolean("isSignal")?,
            required: obj.get_boolean("isRequired")?,
            transform_function: if transform_value.is_null() {
                None
            } else {
                Some(transform_value.get_opaque())
            },
        });
    }

    parse_legacy_input_partial_output(key, &value)
}

fn to_control_create(
    control_create: &AstObject<'_, P<Node>>,
) -> Result<R3ControlCreateMetadata, FatalLinkerError> {
    let pass_through = control_create.get_value("passThroughInput")?;
    Ok(R3ControlCreateMetadata {
        pass_through_input: if pass_through.is_null() {
            None
        } else {
            Some(pass_through.get_string()?)
        },
    })
}

fn parse_legacy_input_partial_output(
    key: &str,
    value: &AstValue<'_, P<Node>>,
) -> Result<R3InputMetadata, FatalLinkerError> {
    if value.is_string() {
        return Ok(R3InputMetadata {
            binding_property_name: value.get_string()?,
            class_property_name: key.to_owned(),
            required: false,
            transform_function: None,
            is_signal: false,
        });
    }

    let values = value.get_array()?;
    if values.len() != 2 && values.len() != 3 {
        return Err(FatalLinkerError::with_node(
            value.expression,
            "Unsupported input, expected a string or an array containing two strings and an optional function",
        ));
    }

    Ok(R3InputMetadata {
        binding_property_name: values[0].get_string()?,
        class_property_name: values[1].get_string()?,
        transform_function: if values.len() > 2 {
            Some(values[2].get_opaque())
        } else {
            None
        },
        required: false,
        is_signal: false,
    })
}

fn to_host_metadata(meta_obj: &AstObject<'_, P<Node>>) -> Result<R3HostMetadata, FatalLinkerError> {
    if !meta_obj.has("host") {
        return Ok(R3HostMetadata::default());
    }

    let host = meta_obj.get_object("host")?;
    let mut special_attributes = R3HostSpecialAttributes::default();
    if host.has("styleAttribute") {
        special_attributes.style_attr = Some(host.get_string("styleAttribute")?);
    }
    if host.has("classAttribute") {
        special_attributes.class_attr = Some(host.get_string("classAttribute")?);
    }

    let attributes = if host.has("attributes") {
        host.get_object("attributes")?
            .to_literal(|val, _| Ok(val.get_opaque()))?
    } else {
        IndexMap::new()
    };

    let listeners = if host.has("listeners") {
        host.get_object("listeners")?
            .to_literal(|val, _| val.get_string())?
    } else {
        IndexMap::new()
    };

    let properties = if host.has("properties") {
        host.get_object("properties")?
            .to_literal(|val, _| val.get_string())?
    } else {
        IndexMap::new()
    };

    Ok(R3HostMetadata {
        attributes,
        listeners,
        properties,
        special_attributes,
    })
}

fn to_query_metadata(obj: &AstObject<'_, P<Node>>) -> Result<R3QueryMetadata, FatalLinkerError> {
    let predicate_expr = obj.get_value("predicate")?;
    let predicate = if predicate_expr.is_array() {
        let selectors = predicate_expr
            .get_array()?
            .into_iter()
            .map(|entry| entry.get_string())
            .collect::<Result<Vec<_>, _>>()?;
        R3QueryPredicate::Selectors(selectors)
    } else {
        R3QueryPredicate::Expression(extract_forward_ref(&predicate_expr)?)
    };

    Ok(R3QueryMetadata {
        property_name: obj.get_string("propertyName")?,
        first: if obj.has("first") {
            obj.get_boolean("first")?
        } else {
            false
        },
        predicate,
        descendants: if obj.has("descendants") {
            obj.get_boolean("descendants")?
        } else {
            false
        },
        emit_distinct_changes_only: if obj.has("emitDistinctChangesOnly") {
            obj.get_boolean("emitDistinctChangesOnly")?
        } else {
            true
        },
        read: if obj.has("read") {
            Some(obj.get_opaque("read")?)
        } else {
            None
        },
        r#static: if obj.has("static") {
            obj.get_boolean("static")?
        } else {
            false
        },
        is_signal: if obj.has("isSignal") {
            obj.get_boolean("isSignal")?
        } else {
            false
        },
    })
}

fn to_host_directives_metadata(
    host_directives: &AstValue<'_, P<Node>>,
) -> Result<Vec<R3HostDirectiveMetadata>, FatalLinkerError> {
    host_directives
        .get_array()?
        .into_iter()
        .map(|entry| {
            let host_obj = entry.get_object()?;
            let dir_ref = extract_forward_ref(&host_obj.get_value("directive")?)?;
            let inputs = if host_obj.has("inputs") {
                get_host_directive_binding_mapping(&host_obj.get_array("inputs")?)?
            } else {
                None
            };
            let outputs = if host_obj.has("outputs") {
                get_host_directive_binding_mapping(&host_obj.get_array("outputs")?)?
            } else {
                None
            };
            Ok(R3HostDirectiveMetadata {
                directive: wrap_reference(dir_ref.expression),
                is_forward_reference: dir_ref.forward_ref != ForwardRefHandling::None,
                inputs,
                outputs,
            })
        })
        .collect()
}

fn get_host_directive_binding_mapping(
    array: &[AstValue<'_, P<Node>>],
) -> Result<Option<IndexMap<String, String>>, FatalLinkerError> {
    let mut result: Option<IndexMap<String, String>> = None;
    let mut i = 1usize;
    while i < array.len() {
        let map = result.get_or_insert_with(IndexMap::new);
        map.insert(array[i - 1].get_string()?, array[i].get_string()?);
        i += 2;
    }
    Ok(result)
}

/// Constructs a [`ParseSourceSpan`] from a [`Range`], `code`, and `source_url`.
///
/// Mirrors `createSourceSpan` in `partial_directive_linker_1.ts`.
pub fn create_source_span(range: Range, code: &str, source_url: &str) -> ParseSourceSpan {
    let source_file = Arc::new(ParseSourceFile::new(code, source_url));
    let start_location =
        ParseLocation::new(source_file, range.start_pos, range.start_line, range.start_col);
    let delta = (range.end_pos as isize) - (range.start_pos as isize);
    let end_location = start_location.move_by(delta);
    ParseSourceSpan::new(start_location, end_location)
}
