//! Concrete [`SemanticSymbol`] implementations for Angular declarations:
//! [`DirectiveSymbol`], [`ComponentSymbol`], [`PipeSymbol`], [`NgModuleSymbol`],
//! [`InjectableSymbol`], and [`OpaqueSymbol`].
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/annotations/directive/src/symbol.ts`
//! - `@angular/compiler-cli/src/ngtsc/annotations/component/src/symbol.ts`
//! - `@angular/compiler-cli/src/ngtsc/annotations/src/pipe.ts`
//! - `@angular/compiler-cli/src/ngtsc/annotations/ng_module/src/handler.ts` (`NgModuleSymbol`)
//! - `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/graph.ts` (`OpaqueSymbol`)

use std::any::Any;
use std::sync::RwLock;

use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};
use ngrs_compiler::typecheck::api::TemplateGuardMeta;

use super::api::{
    SemanticReference, SemanticSymbol, SemanticSymbolRef, SemanticSymbolSet,
    get_symbol_identifier, get_symbol_path,
};
use super::type_parameters::{SemanticTypeParameter, are_type_parameters_equal};
use super::util::{is_array_equal, is_reference_equal, is_set_equal, is_symbol_equal};
use crate::file_system::AbsoluteFsPath;
use crate::metadata::{DirectiveTypeCheckMeta, InputMapping};
use crate::reflection::ClassDeclaration;

/// Represents an external or unregistered declaration in the semantic dependency graph.
///
/// Mirrors `OpaqueSymbol` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/graph.ts`.
#[derive(Debug)]
pub struct OpaqueSymbol {
    decl: ClassDeclaration,
    path: AbsoluteFsPath,
    identifier: Option<String>,
}

impl OpaqueSymbol {
    pub fn new(decl: ClassDeclaration) -> Self {
        let path = get_symbol_path(&decl);
        let identifier = get_symbol_identifier(&decl);
        Self {
            decl,
            path,
            identifier,
        }
    }
}

impl SemanticSymbol for OpaqueSymbol {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn decl(&self) -> &ClassDeclaration {
        &self.decl
    }

    fn path(&self) -> &AbsoluteFsPath {
        &self.path
    }

    fn identifier(&self) -> Option<&str> {
        self.identifier.as_deref()
    }

    fn is_public_api_affected(&self, _previous_symbol: &dyn SemanticSymbol) -> bool {
        false
    }

    fn is_type_check_api_affected(&self, _previous_symbol: &dyn SemanticSymbol) -> bool {
        false
    }
}

/// Shared directive/component public and type-check API state.
///
/// Used by both [`DirectiveSymbol`] and [`ComponentSymbol`] so converting a `@Directive` to a
/// `@Component` (or vice versa) with identical selector/inputs/outputs/exportAs preserves public
/// API compatibility, matching `DirectiveSymbol` in Angular.
#[derive(Debug)]
pub struct DirectiveSymbolData {
    pub decl: ClassDeclaration,
    pub path: AbsoluteFsPath,
    pub identifier: Option<String>,
    pub selector: Option<String>,
    pub inputs: ClassPropertyMapping<InputMapping>,
    pub outputs: ClassPropertyMapping<InputOrOutput>,
    pub export_as: Option<Vec<String>>,
    pub type_check_meta: DirectiveTypeCheckMeta,
    pub type_parameters: Option<Vec<SemanticTypeParameter>>,
    base_class: RwLock<Option<SemanticSymbolRef>>,
}

impl DirectiveSymbolData {
    pub fn new(
        decl: ClassDeclaration,
        selector: Option<String>,
        inputs: ClassPropertyMapping<InputMapping>,
        outputs: ClassPropertyMapping<InputOrOutput>,
        export_as: Option<Vec<String>>,
        type_check_meta: DirectiveTypeCheckMeta,
        type_parameters: Option<Vec<SemanticTypeParameter>>,
    ) -> Self {
        let path = get_symbol_path(&decl);
        let identifier = get_symbol_identifier(&decl);
        Self {
            decl,
            path,
            identifier,
            selector,
            inputs,
            outputs,
            export_as,
            type_check_meta,
            type_parameters,
            base_class: RwLock::new(None),
        }
    }

    pub fn base_class(&self) -> Option<SemanticSymbolRef> {
        self.base_class
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn set_base_class(&self, base_class: Option<SemanticSymbolRef>) {
        *self
            .base_class
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = base_class;
    }

    pub fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        let Some(prev) = previous_symbol.as_directive_data() else {
            return true;
        };

        let curr_in_names = self.inputs.property_names();
        let prev_in_names = prev.inputs.property_names();
        let curr_out_names = self.outputs.property_names();
        let prev_out_names = prev.outputs.property_names();

        self.selector != prev.selector
            || !is_array_equal(
                Some(curr_in_names.as_slice()),
                Some(prev_in_names.as_slice()),
                PartialEq::eq,
            )
            || !is_array_equal(
                Some(curr_out_names.as_slice()),
                Some(prev_out_names.as_slice()),
                PartialEq::eq,
            )
            || !is_array_equal(
                self.export_as.as_deref(),
                prev.export_as.as_deref(),
                PartialEq::eq,
            )
    }

    pub fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        if self.is_public_api_affected(previous_symbol) {
            return true;
        }

        let Some(prev) = previous_symbol.as_directive_data() else {
            return true;
        };

        let curr_inputs: Vec<&InputMapping> = self.inputs.iter().collect();
        let prev_inputs: Vec<&InputMapping> = prev.inputs.iter().collect();
        if !is_array_equal(
            Some(curr_inputs.as_slice()),
            Some(prev_inputs.as_slice()),
            |a, b| is_input_mapping_equal(a, b),
        ) {
            return true;
        }

        let curr_outputs: Vec<&InputOrOutput> = self.outputs.iter().collect();
        let prev_outputs: Vec<&InputOrOutput> = prev.outputs.iter().collect();
        if !is_array_equal(
            Some(curr_outputs.as_slice()),
            Some(prev_outputs.as_slice()),
            |a, b| is_input_or_output_equal(a, b),
        ) {
            return true;
        }

        if !are_type_parameters_equal(
            self.type_parameters.as_deref(),
            prev.type_parameters.as_deref(),
        ) {
            return true;
        }

        if !is_type_check_meta_equal(&self.type_check_meta, &prev.type_check_meta) {
            return true;
        }

        if !is_base_class_equal(self.base_class().as_ref(), prev.base_class().as_ref()) {
            return true;
        }

        false
    }
}

fn is_input_mapping_equal(current: &InputMapping, previous: &InputMapping) -> bool {
    current.class_property_name == previous.class_property_name
        && current.binding_property_name == previous.binding_property_name
        && current.is_signal == previous.is_signal
        && current.required == previous.required
}

fn is_input_or_output_equal(current: &InputOrOutput, previous: &InputOrOutput) -> bool {
    current.class_property_name == previous.class_property_name
        && current.binding_property_name == previous.binding_property_name
        && current.is_signal == previous.is_signal
}

fn is_template_guard_equal(current: &TemplateGuardMeta, previous: &TemplateGuardMeta) -> bool {
    current.input_name == previous.input_name && current.r#type == previous.r#type
}

fn is_type_check_meta_equal(
    current: &DirectiveTypeCheckMeta,
    previous: &DirectiveTypeCheckMeta,
) -> bool {
    if current.has_ng_template_context_guard != previous.has_ng_template_context_guard {
        return false;
    }
    if current.is_generic != previous.is_generic {
        return false;
    }
    if !is_array_equal(
        Some(current.ng_template_guards.as_slice()),
        Some(previous.ng_template_guards.as_slice()),
        is_template_guard_equal,
    ) {
        return false;
    }
    if !is_set_equal(
        Some(current.coerced_input_fields.iter()),
        Some(previous.coerced_input_fields.iter()),
        PartialEq::eq,
    ) {
        return false;
    }
    if !is_set_equal(
        Some(current.restricted_input_fields.iter()),
        Some(previous.restricted_input_fields.iter()),
        PartialEq::eq,
    ) {
        return false;
    }
    if !is_set_equal(
        Some(current.string_literal_input_fields.iter()),
        Some(previous.string_literal_input_fields.iter()),
        PartialEq::eq,
    ) {
        return false;
    }
    if !is_set_equal(
        Some(current.undeclared_input_fields.iter()),
        Some(previous.undeclared_input_fields.iter()),
        PartialEq::eq,
    ) {
        return false;
    }
    true
}

fn is_base_class_equal(
    current: Option<&SemanticSymbolRef>,
    previous: Option<&SemanticSymbolRef>,
) -> bool {
    match (current, previous) {
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
        (Some(curr), Some(prev)) => is_symbol_equal(curr.as_symbol(), prev.as_symbol()),
    }
}

/// Semantic symbol for an Angular `@Directive`.
///
/// Mirrors `DirectiveSymbol` in `@angular/compiler-cli/src/ngtsc/annotations/directive/src/symbol.ts`.
#[derive(Debug)]
pub struct DirectiveSymbol {
    data: DirectiveSymbolData,
}

impl DirectiveSymbol {
    pub fn new(
        decl: ClassDeclaration,
        selector: Option<String>,
        inputs: ClassPropertyMapping<InputMapping>,
        outputs: ClassPropertyMapping<InputOrOutput>,
        export_as: Option<Vec<String>>,
        type_check_meta: DirectiveTypeCheckMeta,
        type_parameters: Option<Vec<SemanticTypeParameter>>,
    ) -> Self {
        Self {
            data: DirectiveSymbolData::new(
                decl,
                selector,
                inputs,
                outputs,
                export_as,
                type_check_meta,
                type_parameters,
            ),
        }
    }

    pub fn data(&self) -> &DirectiveSymbolData {
        &self.data
    }

    pub fn set_base_class(&self, base_class: Option<SemanticSymbolRef>) {
        self.data.set_base_class(base_class);
    }
}

impl SemanticSymbol for DirectiveSymbol {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn decl(&self) -> &ClassDeclaration {
        &self.data.decl
    }

    fn path(&self) -> &AbsoluteFsPath {
        &self.data.path
    }

    fn identifier(&self) -> Option<&str> {
        self.data.identifier.as_deref()
    }

    fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        self.data.is_public_api_affected(previous_symbol)
    }

    fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        self.data.is_type_check_api_affected(previous_symbol)
    }

    fn as_directive_data(&self) -> Option<&DirectiveSymbolData> {
        Some(&self.data)
    }

    fn base_class(&self) -> Option<SemanticSymbolRef> {
        self.data.base_class()
    }
}

#[derive(Debug, Default)]
struct ComponentScopeState {
    used_directives: Vec<SemanticReference>,
    used_pipes: Vec<SemanticReference>,
    is_remotely_scoped: bool,
}

/// Semantic symbol for an Angular `@Component` (inheriting directive API semantics plus template
/// `usedDirectives`, `usedPipes`, and `isRemotelyScoped` emit/TCB invalidation).
///
/// Mirrors `ComponentSymbol` in `@angular/compiler-cli/src/ngtsc/annotations/component/src/symbol.ts`.
#[derive(Debug)]
pub struct ComponentSymbol {
    data: DirectiveSymbolData,
    scope: RwLock<ComponentScopeState>,
}

impl ComponentSymbol {
    pub fn new(
        decl: ClassDeclaration,
        selector: Option<String>,
        inputs: ClassPropertyMapping<InputMapping>,
        outputs: ClassPropertyMapping<InputOrOutput>,
        export_as: Option<Vec<String>>,
        type_check_meta: DirectiveTypeCheckMeta,
        type_parameters: Option<Vec<SemanticTypeParameter>>,
    ) -> Self {
        Self {
            data: DirectiveSymbolData::new(
                decl,
                selector,
                inputs,
                outputs,
                export_as,
                type_check_meta,
                type_parameters,
            ),
            scope: RwLock::new(ComponentScopeState::default()),
        }
    }

    pub fn data(&self) -> &DirectiveSymbolData {
        &self.data
    }

    pub fn set_base_class(&self, base_class: Option<SemanticSymbolRef>) {
        self.data.set_base_class(base_class);
    }

    pub fn set_used_directives(&self, used_directives: Vec<SemanticReference>) {
        self.scope
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .used_directives = used_directives;
    }

    pub fn used_directives(&self) -> Vec<SemanticReference> {
        self.scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .used_directives
            .clone()
    }

    pub fn set_used_pipes(&self, used_pipes: Vec<SemanticReference>) {
        self.scope
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .used_pipes = used_pipes;
    }

    pub fn used_pipes(&self) -> Vec<SemanticReference> {
        self.scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .used_pipes
            .clone()
    }

    pub fn set_remotely_scoped(&self, is_remotely_scoped: bool) {
        self.scope
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_remotely_scoped = is_remotely_scoped;
    }

    pub fn is_remotely_scoped(&self) -> bool {
        self.scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_remotely_scoped
    }
}

impl SemanticSymbol for ComponentSymbol {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn decl(&self) -> &ClassDeclaration {
        &self.data.decl
    }

    fn path(&self) -> &AbsoluteFsPath {
        &self.data.path
    }

    fn identifier(&self) -> Option<&str> {
        self.data.identifier.as_deref()
    }

    fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        self.data.is_public_api_affected(previous_symbol)
    }

    fn is_emit_affected(
        &self,
        previous_symbol: &dyn SemanticSymbol,
        public_api_affected: &SemanticSymbolSet,
    ) -> Option<bool> {
        let Some(prev) = previous_symbol.as_any().downcast_ref::<ComponentSymbol>() else {
            return Some(true);
        };

        let curr_scope = self
            .scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prev_scope = prev
            .scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let is_symbol_unaffected = |current: &SemanticReference, previous: &SemanticReference| {
            is_reference_equal(current, previous) && !public_api_affected.contains(&current.symbol)
        };

        let affected = curr_scope.is_remotely_scoped != prev_scope.is_remotely_scoped
            || !is_array_equal(
                Some(curr_scope.used_directives.as_slice()),
                Some(prev_scope.used_directives.as_slice()),
                is_symbol_unaffected,
            )
            || !is_array_equal(
                Some(curr_scope.used_pipes.as_slice()),
                Some(prev_scope.used_pipes.as_slice()),
                is_symbol_unaffected,
            );

        Some(affected)
    }

    fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        self.data.is_type_check_api_affected(previous_symbol)
    }

    fn is_type_check_block_affected(
        &self,
        previous_symbol: &dyn SemanticSymbol,
        type_check_api_affected: &SemanticSymbolSet,
    ) -> Option<bool> {
        let Some(prev) = previous_symbol.as_any().downcast_ref::<ComponentSymbol>() else {
            return Some(true);
        };

        let curr_scope = self
            .scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prev_scope = prev
            .scope
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let is_inheritance_chain_affected = |symbol: &SemanticSymbolRef| -> bool {
            let mut current = Some(symbol.clone());
            while let Some(sym) = current {
                if sym.as_directive_data().is_none() {
                    break;
                }
                if type_check_api_affected.contains(&sym) {
                    return true;
                }
                current = sym.base_class();
            }
            false
        };

        let is_directive_unaffected =
            |current: &SemanticReference, previous: &SemanticReference| {
                is_reference_equal(current, previous)
                    && !is_inheritance_chain_affected(&current.symbol)
            };

        let is_pipe_unaffected = |current: &SemanticReference, previous: &SemanticReference| {
            is_reference_equal(current, previous)
                && !type_check_api_affected.contains(&current.symbol)
        };

        let affected = !is_array_equal(
            Some(curr_scope.used_directives.as_slice()),
            Some(prev_scope.used_directives.as_slice()),
            is_directive_unaffected,
        ) || !is_array_equal(
            Some(curr_scope.used_pipes.as_slice()),
            Some(prev_scope.used_pipes.as_slice()),
            is_pipe_unaffected,
        );

        Some(affected)
    }

    fn as_directive_data(&self) -> Option<&DirectiveSymbolData> {
        Some(&self.data)
    }

    fn base_class(&self) -> Option<SemanticSymbolRef> {
        self.data.base_class()
    }
}

/// Semantic symbol for an Angular `@Pipe`.
///
/// Mirrors `PipeSymbol` in `@angular/compiler-cli/src/ngtsc/annotations/src/pipe.ts`.
#[derive(Debug)]
pub struct PipeSymbol {
    decl: ClassDeclaration,
    path: AbsoluteFsPath,
    identifier: Option<String>,
    pub name: String,
}

impl PipeSymbol {
    pub fn new(decl: ClassDeclaration, name: impl Into<String>) -> Self {
        let path = get_symbol_path(&decl);
        let identifier = get_symbol_identifier(&decl);
        Self {
            decl,
            path,
            identifier,
            name: name.into(),
        }
    }
}

impl SemanticSymbol for PipeSymbol {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn decl(&self) -> &ClassDeclaration {
        &self.decl
    }

    fn path(&self) -> &AbsoluteFsPath {
        &self.path
    }

    fn identifier(&self) -> Option<&str> {
        self.identifier.as_deref()
    }

    fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        let Some(prev) = previous_symbol.as_any().downcast_ref::<PipeSymbol>() else {
            return true;
        };
        self.name != prev.name
    }

    fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        self.is_public_api_affected(previous_symbol)
    }
}

/// Entry recorded on [`NgModuleSymbol`] for a component whose selector scope had to be emitted
/// remotely inside the `NgModule` (e.g. due to an import cycle).
#[derive(Debug, Clone)]
pub struct RemotelyScopedComponent {
    pub component: SemanticSymbolRef,
    pub used_directives: Vec<SemanticReference>,
    pub used_pipes: Vec<SemanticReference>,
}

#[derive(Debug, Default)]
struct NgModuleMutableState {
    remotely_scoped_components: Vec<RemotelyScopedComponent>,
    transitive_imports_from_standalone_components: SemanticSymbolSet,
}

/// Semantic symbol for an Angular `@NgModule`.
///
/// Mirrors `NgModuleSymbol` in
/// `@angular/compiler-cli/src/ngtsc/annotations/ng_module/src/handler.ts`.
#[derive(Debug)]
pub struct NgModuleSymbol {
    decl: ClassDeclaration,
    path: AbsoluteFsPath,
    identifier: Option<String>,
    pub has_providers: bool,
    state: RwLock<NgModuleMutableState>,
}

impl NgModuleSymbol {
    pub fn new(decl: ClassDeclaration, has_providers: bool) -> Self {
        let path = get_symbol_path(&decl);
        let identifier = get_symbol_identifier(&decl);
        Self {
            decl,
            path,
            identifier,
            has_providers,
            state: RwLock::new(NgModuleMutableState::default()),
        }
    }

    pub fn add_remotely_scoped_component(
        &self,
        component: SemanticSymbolRef,
        used_directives: Vec<SemanticReference>,
        used_pipes: Vec<SemanticReference>,
    ) {
        self.state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remotely_scoped_components
            .push(RemotelyScopedComponent {
                component,
                used_directives,
                used_pipes,
            });
    }

    pub fn add_transitive_import_from_standalone_component(&self, imported_symbol: SemanticSymbolRef) {
        self.state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .transitive_imports_from_standalone_components
            .insert(imported_symbol);
    }
}

impl SemanticSymbol for NgModuleSymbol {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn decl(&self) -> &ClassDeclaration {
        &self.decl
    }

    fn path(&self) -> &AbsoluteFsPath {
        &self.path
    }

    fn identifier(&self) -> Option<&str> {
        self.identifier.as_deref()
    }

    fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        let Some(prev) = previous_symbol.as_any().downcast_ref::<NgModuleSymbol>() else {
            return true;
        };
        self.has_providers != prev.has_providers
    }

    fn is_emit_affected(
        &self,
        previous_symbol: &dyn SemanticSymbol,
        _public_api_affected: &SemanticSymbolSet,
    ) -> Option<bool> {
        let Some(prev) = previous_symbol.as_any().downcast_ref::<NgModuleSymbol>() else {
            return Some(true);
        };

        let curr_state = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prev_state = prev
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if curr_state.remotely_scoped_components.len() != prev_state.remotely_scoped_components.len()
        {
            return Some(true);
        }

        for curr_entry in &curr_state.remotely_scoped_components {
            let prev_entry = prev_state.remotely_scoped_components.iter().find(|pe| {
                is_symbol_equal(pe.component.as_symbol(), curr_entry.component.as_symbol())
            });
            let Some(prev_entry) = prev_entry else {
                return Some(true);
            };

            if !is_array_equal(
                Some(curr_entry.used_directives.as_slice()),
                Some(prev_entry.used_directives.as_slice()),
                is_reference_equal,
            ) {
                return Some(true);
            }
            if !is_array_equal(
                Some(curr_entry.used_pipes.as_slice()),
                Some(prev_entry.used_pipes.as_slice()),
                is_reference_equal,
            ) {
                return Some(true);
            }
        }

        if curr_state.transitive_imports_from_standalone_components.len()
            != prev_state.transitive_imports_from_standalone_components.len()
        {
            return Some(true);
        }

        for transitive_import in &curr_state.transitive_imports_from_standalone_components {
            let prev_entry = prev_state
                .transitive_imports_from_standalone_components
                .iter()
                .find(|pe| is_symbol_equal(pe.as_symbol(), transitive_import.as_symbol()));
            let Some(prev_entry) = prev_entry else {
                return Some(true);
            };
            if transitive_import.is_public_api_affected(prev_entry.as_symbol()) {
                return Some(true);
            }
        }

        Some(false)
    }

    fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        previous_symbol
            .as_any()
            .downcast_ref::<NgModuleSymbol>()
            .is_none()
    }
}

/// Semantic symbol for an Angular `@Injectable` service class.
#[derive(Debug)]
pub struct InjectableSymbol {
    decl: ClassDeclaration,
    path: AbsoluteFsPath,
    identifier: Option<String>,
    pub provided_in: Option<String>,
}

impl InjectableSymbol {
    pub fn new(decl: ClassDeclaration, provided_in: Option<String>) -> Self {
        let path = get_symbol_path(&decl);
        let identifier = get_symbol_identifier(&decl);
        Self {
            decl,
            path,
            identifier,
            provided_in,
        }
    }
}

impl SemanticSymbol for InjectableSymbol {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn decl(&self) -> &ClassDeclaration {
        &self.decl
    }

    fn path(&self) -> &AbsoluteFsPath {
        &self.path
    }

    fn identifier(&self) -> Option<&str> {
        self.identifier.as_deref()
    }

    fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        let Some(prev) = previous_symbol.as_any().downcast_ref::<InjectableSymbol>() else {
            return true;
        };
        self.provided_in != prev.provided_in
    }

    fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool {
        previous_symbol
            .as_any()
            .downcast_ref::<InjectableSymbol>()
            .is_none()
    }
}
