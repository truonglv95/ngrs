//! Documentation extractor for functions, methods, constructors, and call/construct signatures
//! (including overloads and type-predicate return types).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/function_extractor.ts`.

use tsrs_ast::{
    Kind, Node, is_call_signature_declaration, is_construct_signature_declaration,
    is_constructor_declaration, is_function_declaration, is_method_declaration,
    is_type_predicate_node,
};
use tsrs_checker::{Checker, Signature, SignatureKind, Type};
use tsrs_core::P;

use super::entities::{
    EntryType, FunctionEntry, FunctionSignatureMetadata, JsDocTagEntry, ParameterEntry,
};
use super::filters::node_text;
use super::generics_extractor::extract_generics;
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};
use super::type_extractor::{extract_resolved_type_string, format_type_no_reduction};

/// Extracts documentation metadata for a function, method, constructor, or signature declaration.
pub struct FunctionExtractor<'a> {
    name: String,
    export_declaration: P<Node>,
    checker: &'a mut Checker,
}

impl<'a> FunctionExtractor<'a> {
    /// Creates a new [`FunctionExtractor`].
    pub fn new(name: impl Into<String>, export_declaration: P<Node>, checker: &'a mut Checker) -> Self {
        Self {
            name: name.into(),
            export_declaration,
            checker,
        }
    }

    /// Extracts the [`FunctionEntry`] (overloads + implementation signature + `JSDoc`).
    pub fn extract(self) -> FunctionEntry {
        let sig = self
            .checker
            .get_signature_from_declaration_exported(self.export_declaration);
        let return_type = if sig == self.checker.get_unknown_signature() {
            "unknown".to_owned()
        } else {
            extract_return_type(sig, self.checker)
        };

        let implementation = find_implementation_of_function(self.export_declaration, self.checker)
            .unwrap_or(self.export_declaration);

        let overloads = if is_constructor_declaration(self.export_declaration) {
            constructor_overloads(self.export_declaration, self.checker)
        } else {
            let ty = self.checker.get_type_at_location(self.export_declaration);
            extract_call_signatures(&self.name, self.checker, ty)
        };

        let impl_jsdoc_tags = extract_jsdoc_tags(implementation);
        let impl_description = extract_jsdoc_description(implementation);
        let impl_raw_comment = extract_raw_jsdoc(implementation);

        let (entry_desc, entry_tags, entry_raw) = extract_function_entry_docs(
            &overloads,
            &impl_description,
            &impl_jsdoc_tags,
            &impl_raw_comment,
        );

        let return_description = impl_jsdoc_tags
            .iter()
            .find(|tag| tag.name == "returns" || tag.name == "return")
            .map(|tag| tag.comment.clone());

        FunctionEntry {
            name: self.name.clone(),
            signatures: overloads,
            implementation: FunctionSignatureMetadata {
                params: extract_all_params(implementation.parameters(), self.checker),
                is_new_type: is_construct_signature_declaration(implementation),
                return_type,
                return_description,
                generics: extract_generics(implementation),
                name: self.name,
                description: impl_description,
                entry_type: EntryType::Function,
                jsdoc_tags: impl_jsdoc_tags,
                raw_comment: impl_raw_comment,
            },
            description: entry_desc,
            jsdoc_tags: entry_tags,
            raw_comment: entry_raw,
            aliases: None,
            source: None,
        }
    }
}

fn extract_function_entry_docs(
    overloads: &[FunctionSignatureMetadata],
    impl_description: &str,
    impl_tags: &[JsDocTagEntry],
    impl_raw_comment: &str,
) -> (String, Vec<JsDocTagEntry>, String) {
    if has_jsdoc_content(impl_description, impl_tags, impl_raw_comment) {
        return (
            impl_description.to_owned(),
            impl_tags.to_vec(),
            impl_raw_comment.to_owned(),
        );
    }

    if let Some(ov) = overloads
        .iter()
        .find(|ov| has_jsdoc_content(&ov.description, &ov.jsdoc_tags, &ov.raw_comment))
    {
        return (
            ov.description.clone(),
            ov.jsdoc_tags.clone(),
            ov.raw_comment.clone(),
        );
    }

    (
        impl_description.to_owned(),
        impl_tags.to_vec(),
        impl_raw_comment.to_owned(),
    )
}

fn has_jsdoc_content(description: &str, tags: &[JsDocTagEntry], raw_comment: &str) -> bool {
    !description.trim().is_empty() || !raw_comment.trim().is_empty() || !tags.is_empty()
}

fn constructor_overloads(
    constructor_declaration: P<Node>,
    checker: &mut Checker,
) -> Vec<FunctionSignatureMetadata> {
    let Some(class_declaration) = constructor_declaration.parent() else {
        return Vec::new();
    };
    let return_type = checker
        .get_type_at_location(class_declaration)
        .symbol()
        .map_or_else(String::new, |s| s.name().to_owned());

    class_declaration
        .members()
        .iter()
        .copied()
        .filter(|&m| is_constructor_declaration(m) && m.body().is_none())
        .map(|n| FunctionSignatureMetadata {
            name: "constructor".to_owned(),
            params: extract_all_params(n.parameters(), checker),
            return_type: return_type.clone(),
            return_description: None,
            description: extract_jsdoc_description(n),
            entry_type: EntryType::Function,
            jsdoc_tags: extract_jsdoc_tags(n),
            raw_comment: extract_raw_jsdoc(n),
            generics: extract_generics(n),
            is_new_type: false,
        })
        .collect()
}

/// Extracts [`ParameterEntry`] metadata for each parameter AST node.
pub fn extract_all_params(params: &[P<Node>], checker: &mut Checker) -> Vec<ParameterEntry> {
    params
        .iter()
        .map(|&param| {
            let pd = param.as_parameter_declaration();
            ParameterEntry {
                name: node_text(pd.name()),
                description: extract_jsdoc_description(param),
                r#type: extract_resolved_type_string(param, checker),
                is_optional: pd.question_token().is_some() || pd.initializer().is_some(),
                is_rest_param: pd.dot_dot_dot_token().is_some(),
            }
        })
        .collect()
}

/// Extracts call signatures from `ty` as [`FunctionSignatureMetadata`] items.
pub fn extract_call_signatures(
    name: &str,
    checker: &mut Checker,
    ty: P<Type>,
) -> Vec<FunctionSignatureMetadata> {
    let signatures = checker
        .get_signatures_of_type_exported(ty, SignatureKind::Call)
        .to_vec();

    let mut out = Vec::new();
    for sig in signatures {
        let Some(decl) = sig.declaration() else {
            continue;
        };
        if !(is_function_declaration(decl)
            || is_call_signature_declaration(decl)
            || is_method_declaration(decl)
            || is_construct_signature_declaration(decl))
        {
            continue;
        }
        let jsdoc_tags = extract_jsdoc_tags(decl);
        let return_description = jsdoc_tags
            .iter()
            .find(|tag| tag.name == "returns" || tag.name == "return")
            .map(|tag| tag.comment.clone());

        out.push(FunctionSignatureMetadata {
            name: name.to_owned(),
            entry_type: EntryType::Function,
            description: extract_jsdoc_description(decl),
            generics: extract_generics(decl),
            is_new_type: false,
            jsdoc_tags,
            params: extract_all_params(decl.parameters(), checker),
            raw_comment: extract_raw_jsdoc(decl),
            return_type: extract_return_type(sig, checker),
            return_description,
        });
    }
    out
}

/// Formats the return type of `signature` (preserving type predicates and unreduced unions).
pub fn extract_return_type(signature: P<Signature>, checker: &mut Checker) -> String {
    if let Some(decl) = signature.declaration()
        && let Some(type_node) = decl.type_node()
        && is_type_predicate_node(type_node)
    {
        return node_text(type_node);
    }

    let return_type = checker.get_return_type_of_signature_exported(signature);
    let raw = checker.type_to_string_ex_exported(
        return_type,
        None,
        super::type_extractor::BASE_DOC_TYPE_FORMAT_FLAGS
            | tsrs_checker::TypeFormatFlags::NoTypeReduction,
        None,
    );

    if (raw == "any" || raw.contains("/*unresolved*/"))
        && let Some(decl) = signature.declaration()
        && let Some(type_node) = decl.type_node()
        && type_node.kind() != Kind::AnyKeyword
    {
        return node_text(type_node);
    }

    format_type_no_reduction(return_type, checker)
}

/// Resolves the implementation declaration for a function overload declaration.
pub fn find_implementation_of_function(node: P<Node>, checker: &mut Checker) -> Option<P<Node>> {
    if node.body().is_some() || node.name().is_none() {
        return Some(node);
    }

    let name_node = node.name()?;
    let symbol = checker
        .get_symbol_at_location_exported(name_node)
        .or_else(|| node.symbol())?;

    symbol
        .declarations()
        .iter()
        .copied()
        .find(|&decl| is_function_declaration(decl) && decl.body().is_some())
}
