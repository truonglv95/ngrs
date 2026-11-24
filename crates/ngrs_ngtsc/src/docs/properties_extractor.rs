//! Shared member, property, accessor, method, constructor, and signature extraction for TypeScript
//! classes and interfaces.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/properties_extractor.ts`.

use tsrs_ast::{
    INTERNAL_SYMBOL_NAME_CONSTRUCTOR, Kind, ModifierFlags, Node, SymbolTable,
    has_syntactic_modifier, is_call_signature_declaration, is_computed_property_name,
    is_construct_signature_declaration, is_constructor_declaration, is_function_declaration,
    is_method_declaration, is_parameter_property_declaration, is_property_declaration,
};
use tsrs_checker::{Checker, SignatureKind};
use tsrs_core::P;

use super::entities::{GenericEntry, MemberEntry, MemberTags, MethodEntry, PropertyEntry};
use super::filters::{declaration_name_text, is_angular_private_name, node_text};
use super::function_extractor::FunctionExtractor;
use super::generics_extractor::extract_generics;
use super::internal::is_internal;
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags};
use super::type_extractor::extract_resolved_type_string;

/// Extracted members and generic parameters shared by [`super::entities::ClassEntry`] and
/// [`super::entities::InterfaceEntry`].
pub struct ExtractedProperties {
    pub members: Vec<MemberEntry>,
    pub generics: Vec<GenericEntry>,
}

/// Extracts members, call/construct signatures, generics, and heritage `implements` clauses for a
/// class or interface declaration.
pub struct PropertiesExtractor<'a> {
    declaration: P<Node>,
    checker: &'a mut Checker,
}

impl<'a> PropertiesExtractor<'a> {
    /// Creates a new [`PropertiesExtractor`] for `declaration` (`ClassDeclaration` or `InterfaceDeclaration`).
    pub fn new(declaration: P<Node>, checker: &'a mut Checker) -> Self {
        Self {
            declaration,
            checker,
        }
    }

    /// Extracts all signatures, members, and generic parameters, invoking `customize_property` on
    /// each extracted property/getter/setter (used by `DirectiveExtractor` to attach `@Input` /
    /// `@Output` metadata).
    pub fn extract_with<F>(&mut self, mut customize_property: F) -> ExtractedProperties
    where
        F: FnMut(P<Node>, &mut PropertyEntry),
    {
        let mut members = self.extract_signatures();
        members.extend(self.extract_all_class_members(&mut customize_property));
        ExtractedProperties {
            members,
            generics: extract_generics(self.declaration),
        }
    }

    /// Extracts all signatures, members, and generic parameters without property customization.
    pub fn extract(&mut self) -> ExtractedProperties {
        self.extract_with(|_, _| {})
    }

    /// Extracts `implements` heritage clause type strings from `declaration`.
    pub fn extract_interface_conformance(declaration: P<Node>) -> Vec<String> {
        let clauses_opt = match declaration.kind() {
            Kind::ClassDeclaration => declaration.as_class_declaration().heritage_clauses(),
            Kind::ClassExpression => declaration.as_class_expression().heritage_clauses(),
            Kind::InterfaceDeclaration => declaration.as_interface_declaration().heritage_clauses(),
            _ => None,
        };
        let Some(clauses) = clauses_opt else {
            return Vec::new();
        };

        for &clause in clauses.nodes() {
            let hc = clause.as_heritage_clause();
            if hc.token() == Kind::ImplementsKeyword {
                return hc.types().nodes().iter().map(|&t| node_text(t)).collect();
            }
        }
        Vec::new()
    }

    fn extract_signatures(&mut self) -> Vec<MemberEntry> {
        let sig_decls = self.compute_all_signature_declarations();
        sig_decls
            .into_iter()
            .map(|sig_decl| {
                let name = if is_construct_signature_declaration(sig_decl) {
                    "new"
                } else {
                    ""
                };
                let func = FunctionExtractor::new(name, sig_decl, self.checker).extract();
                MemberEntry::Method(MethodEntry::from_function(func, Vec::new()))
            })
            .collect()
    }

    fn extract_all_class_members<F>(&mut self, customize_property: &mut F) -> Vec<MemberEntry>
    where
        F: FnMut(P<Node>, &mut PropertyEntry),
    {
        let member_decls = self.get_member_declarations();
        let mut members = Vec::new();

        for member in member_decls {
            if self.is_member_excluded(member) {
                continue;
            }
            if let Some(entry) = self.extract_class_member(member, customize_property) {
                members.push(entry);
            }
        }

        members
    }

    fn extract_class_member<F>(
        &mut self,
        member: P<Node>,
        customize_property: &mut F,
    ) -> Option<MemberEntry>
    where
        F: FnMut(P<Node>, &mut PropertyEntry),
    {
        if is_method(member) {
            let name = declaration_name_text(member).unwrap_or_default();
            let tags = self.get_member_tags(member);
            let func = FunctionExtractor::new(name, member, self.checker).extract();
            Some(MemberEntry::Method(MethodEntry::from_function(func, tags)))
        } else if is_property(member) && !has_private_computed_property(member) {
            let mut prop = self.extract_class_property(member);
            customize_property(member, &mut prop);
            Some(MemberEntry::Property(prop))
        } else if is_accessor(member) {
            let mut prop = self.extract_class_property(member);
            customize_property(member, &mut prop);
            if member.kind() == Kind::GetAccessor {
                Some(MemberEntry::Getter(prop))
            } else {
                Some(MemberEntry::Setter(prop))
            }
        } else if is_constructor_declaration(member) && !member.parameters().is_empty() {
            let tags = self.get_member_tags(member);
            let func = FunctionExtractor::new("constructor", member, self.checker).extract();
            Some(MemberEntry::Method(MethodEntry::from_function(func, tags)))
        } else {
            None
        }
    }

    fn extract_class_property(&mut self, prop_decl: P<Node>) -> PropertyEntry {
        PropertyEntry {
            name: declaration_name_text(prop_decl).unwrap_or_default(),
            r#type: extract_resolved_type_string(prop_decl, self.checker),
            member_tags: self.get_member_tags(prop_decl),
            description: extract_jsdoc_description(prop_decl),
            jsdoc_tags: extract_jsdoc_tags(prop_decl),
            input_alias: None,
            output_alias: None,
            is_required_input: None,
        }
    }

    fn get_member_tags(&self, member: P<Node>) -> Vec<MemberTags> {
        let mut tags = get_member_tags_from_modifiers(member);
        if has_question_token(member) {
            tags.push(MemberTags::Optional);
        }
        if get_declaring_node(member) != Some(self.declaration) {
            tags.push(MemberTags::Inherited);
        }
        tags
    }

    fn compute_all_signature_declarations(&mut self) -> Vec<P<Node>> {
        let ty = self.checker.get_type_at_location(self.declaration);
        let mut signatures = self
            .checker
            .get_signatures_of_type_exported(ty, SignatureKind::Call)
            .to_vec();
        signatures.extend_from_slice(
            self.checker
                .get_signatures_of_type_exported(ty, SignatureKind::Construct),
        );

        let mut result = Vec::new();
        for sig in signatures {
            if let Some(decl) = sig.declaration()
                && is_documentable_signature(decl)
                && is_documentable_member(decl)
                && !self.is_member_excluded(decl)
            {
                result.push(decl);
            }
        }
        result
    }

    fn get_member_declarations(&mut self) -> Vec<P<Node>> {
        let ty = self.checker.get_type_at_location(self.declaration);
        let instance_members = self.checker.get_properties_of_type_exported(ty).to_vec();
        let constructor_sym = ty
            .symbol()
            .and_then(|s| s.members())
            .and_then(|tbl| SymbolTable::get(&tbl, INTERNAL_SYMBOL_NAME_CONSTRUCTOR));

        let static_members = if let Some(sym) = ty.symbol() {
            let ctor_ty = self.checker.get_type_of_symbol_exported(sym);
            self.checker.get_properties_of_type_exported(ctor_ty).to_vec()
        } else {
            Vec::new()
        };

        let mut all_symbols = Vec::new();
        if let Some(ctor) = constructor_sym {
            all_symbols.push(ctor);
        }
        all_symbols.extend(instance_members);
        all_symbols.extend(static_members);

        let mut result = Vec::new();
        for sym in all_symbols {
            let filtered_decls = filter_method_overloads(sym.declarations());
            for decl in filtered_decls {
                if is_documentable_member(decl) {
                    result.push(decl);
                }
            }
        }
        result
    }

    fn is_member_excluded(&self, member: P<Node>) -> bool {
        if is_constructor_declaration(member) {
            return false;
        }
        if is_call_signature_declaration(member) || is_construct_signature_declaration(member) {
            return is_internal(member);
        }

        let Some(name_text) = declaration_name_text(member) else {
            return true;
        };

        !is_documentable_member(member)
            || has_syntactic_modifier(member, ModifierFlags::Private)
            || member.name().is_some_and(|n| n.kind() == Kind::PrivateIdentifier)
            || name_text == "prototype"
            || is_angular_private_name(&name_text)
            || is_internal(member)
    }
}

fn filter_method_overloads(declarations: &[P<Node>]) -> Vec<P<Node>> {
    declarations
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(idx, decl)| {
            if is_function_declaration(decl)
                || is_method_declaration(decl)
                || is_constructor_declaration(decl)
            {
                let next_decl = declarations.get(idx + 1).copied();
                let is_next_same = next_decl.is_some_and(|next| {
                    (is_method_declaration(next)
                        && declaration_name_text(next) == declaration_name_text(decl))
                        || (is_constructor_declaration(next) && is_constructor_declaration(decl))
                });
                (!is_next_same).then_some(decl)
            } else {
                Some(decl)
            }
        })
        .collect()
}

fn get_member_tags_from_modifiers(member: P<Node>) -> Vec<MemberTags> {
    let mut tags = Vec::new();
    for &mod_node in member.modifier_nodes() {
        match mod_node.kind() {
            Kind::StaticKeyword => tags.push(MemberTags::Static),
            Kind::ReadonlyKeyword => tags.push(MemberTags::Readonly),
            Kind::ProtectedKeyword => tags.push(MemberTags::Protected),
            Kind::AbstractKeyword => tags.push(MemberTags::Abstract),
            _ => {}
        }
    }
    tags
}

fn has_question_token(member: P<Node>) -> bool {
    member.question_token().is_some()
}

fn get_declaring_node(member: P<Node>) -> Option<P<Node>> {
    let parent = member.parent()?;
    if is_parameter_property_declaration(member, parent) {
        parent.parent()
    } else {
        Some(parent)
    }
}

fn is_public_constructor_parameter_property(node: P<Node>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    is_parameter_property_declaration(node, parent)
        && has_syntactic_modifier(node, ModifierFlags::Public)
}

fn is_property(member: P<Node>) -> bool {
    is_property_declaration(member)
        || member.kind() == Kind::PropertySignature
        || is_public_constructor_parameter_property(member)
}

fn is_method(member: P<Node>) -> bool {
    is_method_declaration(member) || member.kind() == Kind::MethodSignature
}

fn is_accessor(member: P<Node>) -> bool {
    matches!(member.kind(), Kind::GetAccessor | Kind::SetAccessor)
}

fn is_documentable_signature(sig: P<Node>) -> bool {
    is_construct_signature_declaration(sig) || is_call_signature_declaration(sig)
}

fn is_documentable_member(member: P<Node>) -> bool {
    is_method(member)
        || is_property(member)
        || is_accessor(member)
        || is_constructor_declaration(member)
        || is_call_signature_declaration(member)
        || is_construct_signature_declaration(member)
}

fn has_private_computed_property(property: P<Node>) -> bool {
    let Some(name_node) = property.name() else {
        return false;
    };
    is_computed_property_name(name_node)
        && name_node
            .expression()
            .is_some_and(|expr| node_text(expr).starts_with('ɵ'))
}
