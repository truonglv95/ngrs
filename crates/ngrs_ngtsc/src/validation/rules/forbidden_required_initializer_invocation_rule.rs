//! Validation rule flagging synchronous invocations of required signal initializers
//! (`this.myRequiredInput()`) inside property initializers or constructors
//! (`ForbiddenRequiredInitializerInvocationRule`).
//!
//! Port of
//! `@angular/compiler-cli/src/ngtsc/validation/src/rules/forbidden_required_initializer_invocation_rule.ts`.

use tsrs_ast::{
    Kind, Node, SourceFile, is_arrow_function, is_call_expression, is_class_declaration,
    is_constructor_declaration, is_function_expression, is_property_access_expression,
    is_property_declaration,
};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, NgDiagnostic, make_diagnostic};
use crate::imports::ImportedSymbolsTracker;
use crate::reflection::ReflectionHost;
use crate::util::typescript::{get_source_file, node_start_and_width};

use super::api::{RuleNodeFilter, SourceFileValidationRule};
use super::initializer_api::{REQUIRED_INITIALIZER_FNS, try_parse_initializer_api};

struct RequiredPropEntry {
    prop_name: String,
    initializer_fn: String,
}

/// Flags forbidden invocations of `.required` initializers (`input.required`, `model.required`,
/// `viewChild.required`, `contentChild.required`, etc.) inside sibling property initializers and
/// constructors.
///
/// Mirrors `ForbiddenRequiredInitializersInvocationRule` in
/// `@angular/compiler-cli/src/ngtsc/validation/src/rules/forbidden_required_initializer_invocation_rule.ts`.
pub struct ForbiddenRequiredInitializerInvocationRule<'a, R: ?Sized = dyn ReflectionHost> {
    reflector: &'a R,
    imported_symbols_tracker: &'a ImportedSymbolsTracker,
}

/// Alias matching TypeScript's plural class name `ForbiddenRequiredInitializersInvocationRule`.
pub type ForbiddenRequiredInitializersInvocationRule<'a> =
    ForbiddenRequiredInitializerInvocationRule<'a>;

/// Thread-safe alias of [`ForbiddenRequiredInitializerInvocationRule`] backed by
/// `dyn ReflectionHost + Sync + 'a`.
pub type SyncForbiddenRequiredInitializerInvocationRule<'a> =
    ForbiddenRequiredInitializerInvocationRule<'a, dyn ReflectionHost + Sync + 'a>;

pub trait AsDynReflectionHost {
    fn as_dyn_host(&self) -> &dyn ReflectionHost;
}

impl AsDynReflectionHost for dyn ReflectionHost + '_ {
    #[inline]
    fn as_dyn_host(&self) -> &dyn ReflectionHost {
        self
    }
}

impl AsDynReflectionHost for dyn ReflectionHost + Sync + '_ {
    #[inline]
    fn as_dyn_host(&self) -> &dyn ReflectionHost {
        self
    }
}

impl<'a, R: ReflectionHost + ?Sized + AsDynReflectionHost>
    ForbiddenRequiredInitializerInvocationRule<'a, R>
{
    /// Creates a new [`ForbiddenRequiredInitializerInvocationRule`].
    pub fn new(
        reflector: &'a R,
        imported_symbols_tracker: &'a ImportedSymbolsTracker,
    ) -> Self {
        Self {
            reflector,
            imported_symbols_tracker,
        }
    }

    fn parse_required_prop(&self, member: P<Node>) -> Option<RequiredPropEntry> {
        if !is_property_declaration(member) {
            return None;
        }
        let init = member.initializer()?;
        let identified = try_parse_initializer_api(
            REQUIRED_INITIALIZER_FNS,
            init,
            self.reflector.as_dyn_host(),
            self.imported_symbols_tracker,
        )?;
        if !identified.is_required {
            return None;
        }

        let prop_name = node_source_text(member.name()?)?;
        let callee = identified.call.as_call_expression().expression();
        let initializer_fn = if is_property_access_expression(callee) {
            node_source_text(callee.as_property_access_expression().expression())
                .unwrap_or_else(|| identified.api.function_name.to_owned())
        } else {
            identified.api.function_name.to_owned()
        };

        Some(RequiredPropEntry {
            prop_name,
            initializer_fn,
        })
    }
}

impl<R: ReflectionHost + ?Sized + AsDynReflectionHost> SourceFileValidationRule
    for ForbiddenRequiredInitializerInvocationRule<'_, R>
{
    fn should_check(&self, source_file: P<SourceFile>) -> bool {
        REQUIRED_INITIALIZER_FNS.iter().any(|api| {
            self.imported_symbols_tracker.has_named_import(
                source_file,
                api.function_name,
                api.owning_module,
            ) || self
                .imported_symbols_tracker
                .has_namespace_import(source_file, api.owning_module)
        })
    }

    #[inline]
    fn node_filter(&self) -> RuleNodeFilter {
        RuleNodeFilter::ClassDeclarationOnly
    }

    fn check_node(&self, node: P<Node>) -> Vec<NgDiagnostic> {
        if !is_class_declaration(node) {
            return Vec::new();
        }

        let required_props: Vec<RequiredPropEntry> = node
            .members()
            .iter()
            .copied()
            .filter_map(|m| self.parse_required_prop(m))
            .collect();

        if required_props.is_empty() {
            return Vec::new();
        }

        let mut diagnostics = Vec::new();

        for &decl in node.members() {
            if !is_property_declaration(decl) {
                continue;
            }
            if let Some(init_expr) = decl.initializer() {
                check_forbidden_invocation(init_expr, &required_props, &mut diagnostics);
            }
        }

        if let Some(&ctor) = node
            .members()
            .iter()
            .find(|&&m| is_constructor_declaration(m) && m.body().is_some())
        {
            check_forbidden_invocation(ctor, &required_props, &mut diagnostics);
        }

        diagnostics
    }
}

fn check_forbidden_invocation(
    node: P<Node>,
    required_props: &[RequiredPropEntry],
    diagnostics: &mut Vec<NgDiagnostic>,
) {
    if is_arrow_function(node) || is_function_expression(node) {
        return;
    }

    if is_property_access_expression(node) {
        let pa = node.as_property_access_expression();
        if pa.expression().kind() == Kind::ThisKeyword
            && node
                .parent()
                .is_some_and(|p| is_call_expression(p) && p.as_call_expression().expression() == node)
            && let Some(prop_text) = node_source_text(pa.name())
            && let Some(req) = required_props.iter().find(|r| r.prop_name == prop_text)
        {
            diagnostics.push(make_diagnostic(
                ErrorCode::ForbiddenRequiredInitializerInvocation,
                node,
                format!(
                    "`{}` is a required `{}` and does not have a value in this context.",
                    prop_text, req.initializer_fn
                ),
                None,
            ));
        }
    }

    node.for_each_child(&mut |child| {
        check_forbidden_invocation(child, required_props, diagnostics);
        false
    });
}

fn node_source_text(node: P<Node>) -> Option<String> {
    let sf = get_source_file(node);
    if let Some(file) = sf
        && let Some((start, width)) = node_start_and_width(node, Some(file))
    {
        let s = start as usize;
        let e = s.saturating_add(width as usize);
        if let Some(slice) = file.text().get(s..e) {
            return Some(slice.to_owned());
        }
    }
    match node.kind() {
        Kind::Identifier | Kind::PrivateIdentifier | Kind::StringLiteral => {
            Some(node.text().to_owned())
        }
        _ => None,
    }
}
