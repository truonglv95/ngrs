//! `.d.ts` static Ivy declaration field emission (`IvyDeclarationField`,
//! `IvyDeclarationDtsTransform`, and `DtsTransformRegistry`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/declaration.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::Type;
use ngrs_compiler::render3::util::is_unsafe_object_key;
use tsrs_ast::{
    Kind, Node, NodeFactory, NodeVisitorHooks, SourceFile, TokenFlags, is_class_declaration,
    new_node_visitor,
};
use tsrs_core::P;
use tsrs_printer::{EmitContext, EmitFlags};

use crate::imports::{ImportRewriter, ReferenceEmitter};
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::translator::{
    ImportManager, default_translator_emit_context, import_typescript_transform,
    preset_import_manager_force_namespace_imports, translate_type,
};
use crate::util::typescript::{get_source_file, is_dts_path};

use super::api::{CompileResult, DtsTransform};

/// Static Ivy declaration field (`static ɵfac: ...; static ɵcmp: ...;`, etc.) added to a class in
/// `.d.ts` output.
///
/// Mirrors `IvyDeclarationField` in `@angular/compiler-cli/src/ngtsc/transform/src/declaration.ts`.
#[derive(Debug, Clone)]
pub struct IvyDeclarationField {
    pub name: String,
    pub type_: Type,
}

impl IvyDeclarationField {
    /// Creates a new [`IvyDeclarationField`].
    pub fn new(name: impl Into<String>, type_: Type) -> Self {
        Self {
            name: name.into(),
            type_,
        }
    }
}

impl From<&CompileResult> for IvyDeclarationField {
    fn from(result: &CompileResult) -> Self {
        Self {
            name: result.name.clone(),
            type_: result.type_.clone(),
        }
    }
}

impl From<CompileResult> for IvyDeclarationField {
    fn from(result: CompileResult) -> Self {
        Self {
            name: result.name,
            type_: result.type_,
        }
    }
}

/// [`DtsTransform`] that appends recorded static Ivy declaration fields (`static ɵfac`,
/// `static ɵcmp`, `static ɵdir`, `static ɵpipe`, `static ɵprov`, `static ɵmod`,
/// `static ngAcceptInputType_*`, etc.) to `ClassDeclaration`s in `.d.ts` files.
///
/// Mirrors `IvyDeclarationDtsTransform` in
/// `@angular/compiler-cli/src/ngtsc/transform/src/declaration.ts`.
#[derive(Default)]
pub struct IvyDeclarationDtsTransform {
    declaration_fields: RefCell<IndexMap<ClassDeclaration, Vec<IvyDeclarationField>>>,
}

impl IvyDeclarationDtsTransform {
    /// Creates an empty [`IvyDeclarationDtsTransform`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the `.d.ts` static fields to emit for `decl`.
    pub fn add_fields(&self, decl: ClassDeclaration, fields: Vec<IvyDeclarationField>) {
        self.declaration_fields.borrow_mut().insert(decl, fields);
    }

    /// Returns the recorded fields for `decl`, if any.
    pub fn fields_for(&self, decl: &ClassDeclaration) -> Option<Vec<IvyDeclarationField>> {
        self.declaration_fields.borrow().get(decl).cloned()
    }

    /// Returns `true` if no fields have been recorded on this transform.
    pub fn is_empty(&self) -> bool {
        self.declaration_fields.borrow().is_empty()
    }

    fn lookup_fields(
        &self,
        clazz: P<Node>,
        emit_context: Option<P<EmitContext>>,
    ) -> Option<(ClassDeclaration, Vec<IvyDeclarationField>)> {
        let store = self.declaration_fields.borrow();
        let original_node = emit_context
            .and_then(|ctx| ctx.most_original(Some(clazz)))
            .unwrap_or(clazz);

        if let Some(cls) = ClassDeclaration::try_from_node(original_node)
            && let Some(fields) = store.get(&cls)
        {
            return Some((cls, fields.clone()));
        }

        // Fallback when transforming an independently parsed `.d.ts` file whose `ClassDeclaration`
        // was not linked via `EmitContext::set_original` to the original `.ts` AST node: match by
        // top-level class name.
        if let Some(dts_cls) = ClassDeclaration::try_from_node(clazz) {
            for (orig_cls, fields) in store.iter() {
                if orig_cls.name == dts_cls.name {
                    return Some((orig_cls.clone(), fields.clone()));
                }
            }
        }

        None
    }
}

impl DtsTransform for IvyDeclarationDtsTransform {
    fn transform_class(
        &self,
        clazz: P<Node>,
        elements: &[P<Node>],
        reflector: &dyn ReflectionHost,
        ref_emitter: &ReferenceEmitter<'_>,
        imports: &mut ImportManager,
        emit_context: Option<P<EmitContext>>,
    ) -> P<Node> {
        let Some((original_cls, fields)) = self.lookup_fields(clazz, emit_context) else {
            return clazz;
        };
        if fields.is_empty() {
            return clazz;
        }

        let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
        let factory = ctx.factory.as_node_factory();
        // Use the `.d.ts` file containing `clazz` as import target when available so `ImportManager`
        // records imports against the `.d.ts` file being transformed, falling back to `original_cls`.
        let target_sf = get_source_file(clazz)
            .or_else(|| get_source_file(original_cls.node))
            .expect("ClassDeclaration must belong to a SourceFile");

        let mut new_members = Vec::with_capacity(elements.len() + fields.len());
        new_members.extend_from_slice(elements);

        for decl in &fields {
            let static_mod =
                factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)]);
            let type_ref =
                translate_type(&decl.type_, target_sf, reflector, ref_emitter, imports);
            mark_for_emit_as_single_line(type_ref, ctx);

            let prop_name = if is_unsafe_object_key(&decl.name) {
                factory.new_string_literal(factory.alloc_text(&decl.name), TokenFlags::None)
            } else {
                factory.new_identifier(factory.alloc_text(&decl.name))
            };

            let prop = factory.new_property_declaration(
                Some(static_mod),
                prop_name,
                None,
                Some(type_ref),
                None,
            );
            new_members.push(prop);
        }

        let cd = clazz.as_class_declaration();
        factory.update_class_declaration(
            clazz,
            clazz.modifiers(),
            cd.name(),
            cd.type_parameters(),
            cd.heritage_clauses(),
            factory.new_node_list(new_members),
        )
    }
}

/// Registry tracking per-`SourceFile` [`DtsTransform`]s so `.d.ts` declaration emission knows
/// which files require Ivy static field declarations.
///
/// Mirrors `DtsTransformRegistry` in `@angular/compiler-cli/src/ngtsc/transform/src/declaration.ts`.
#[derive(Default)]
pub struct DtsTransformRegistry {
    ivy_declaration_transforms: RefCell<IndexMap<String, Rc<IvyDeclarationDtsTransform>>>,
}

impl DtsTransformRegistry {
    /// Creates an empty [`DtsTransformRegistry`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns (creating if needed) the [`IvyDeclarationDtsTransform`] for `sf`.
    pub fn get_ivy_declaration_transform(&self, sf: P<SourceFile>) -> Rc<IvyDeclarationDtsTransform> {
        let key = normalize_dts_lookup_key(sf.file_name());
        let mut map = self.ivy_declaration_transforms.borrow_mut();
        Rc::clone(
            map.entry(key)
                .or_insert_with(|| Rc::new(IvyDeclarationDtsTransform::new())),
        )
    }

    /// Returns all active [`DtsTransform`]s for `sf` (when `sf` is a `.d.ts` declaration file),
    /// or `None` if `sf` is not a declaration file or has no registered transforms.
    pub fn get_all_transforms(
        &self,
        sf: P<SourceFile>,
        emit_context: Option<P<EmitContext>>,
    ) -> Option<Vec<Rc<dyn DtsTransform>>> {
        let is_dts = sf.is_declaration_file.get() || is_dts_path(sf.file_name());
        if !is_dts {
            return None;
        }

        let original_sf = emit_context
            .and_then(|ctx| ctx.most_original(Some(sf.as_node())))
            .filter(|&n| tsrs_ast::is_source_file(n))
            .map_or(sf, |n| n.as_source_file_p());

        let key = normalize_dts_lookup_key(original_sf.file_name());
        let map = self.ivy_declaration_transforms.borrow();
        let ivy_transform = map.get(&key)?;
        if ivy_transform.is_empty() {
            return None;
        }
        let dyn_transform: Rc<dyn DtsTransform> = Rc::clone(ivy_transform) as Rc<dyn DtsTransform>;
        Some(vec![dyn_transform])
    }
}

/// Transforms a `.d.ts` `SourceFile` using all registered [`DtsTransform`]s in `transform_registry`
/// (adding `static ɵfac: ...; static ɵcmp: ...;` declarations and required namespace imports).
///
/// Mirrors `declarationTransformFactory` / `DtsTransformer` in
/// `@angular/compiler-cli/src/ngtsc/transform/src/declaration.ts`.
pub fn transform_dts_source_file(
    sf: P<SourceFile>,
    transform_registry: &DtsTransformRegistry,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    import_rewriter: Option<Box<dyn ImportRewriter>>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    let Some(transforms) = transform_registry.get_all_transforms(sf, emit_context) else {
        return sf;
    };

    apply_dts_transforms_to_source_file(
        sf,
        &transforms,
        reflector,
        ref_emitter,
        import_rewriter,
        emit_context,
    )
}

/// Applies an explicit slice of [`DtsTransform`]s to `sf` and inserts any generated namespace
/// imports (`import * as i0 from '@angular/core';`).
pub fn apply_dts_transforms_to_source_file(
    sf: P<SourceFile>,
    transforms: &[Rc<dyn DtsTransform>],
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    import_rewriter: Option<Box<dyn ImportRewriter>>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    if transforms.is_empty() {
        return sf;
    }

    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let factory: NodeFactory = ctx.factory.as_node_factory().clone();
    let mut config = preset_import_manager_force_namespace_imports();
    if let Some(rewriter) = import_rewriter {
        config = config.with_rewriter(rewriter);
    }
    let imports = Rc::new(RefCell::new(
        ImportManager::with_factory(config, factory.clone()),
    ));

    let imports_cb = Rc::clone(&imports);
    // SAFETY: `node_visitor` is dropped before returning from this function, so borrowed references
    // captured in `visit_fn` strictly outlive all invocations.
    let transforms_static: &'static [Rc<dyn DtsTransform>] =
        unsafe { std::mem::transmute(transforms) };
    let reflector_static: &'static dyn ReflectionHost = unsafe { std::mem::transmute(reflector) };
    let ref_emitter_static: &'static ReferenceEmitter<'static> =
        unsafe { std::mem::transmute(ref_emitter) };

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        if is_class_declaration(node) {
            let mut new_clazz = node;
            for transform in transforms_static {
                let members: Vec<P<Node>> = new_clazz.members().to_vec();
                new_clazz = transform.transform_class(
                    new_clazz,
                    &members,
                    reflector_static,
                    ref_emitter_static,
                    &mut imports_cb.borrow_mut(),
                    Some(ctx),
                );
            }
            Some(new_clazz)
        } else {
            ts_visitor.visit_each_child(Some(node))
        }
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
    let visited_sf = node_visitor
        .visit_node(Some(sf.as_node()))
        .map_or(sf, |n| n.as_source_file_p());
    drop(node_visitor);

    let manager = imports.borrow();
    import_typescript_transform(&manager, visited_sf, &[], Some(ctx))
}

/// Recursively marks `node` and all of its descendants with [`EmitFlags::SingleLine`] on `ctx`.
pub fn mark_for_emit_as_single_line(node: P<Node>, ctx: P<EmitContext>) {
    ctx.set_emit_flags(node, EmitFlags::SingleLine);
    node.for_each_child(&mut |child| {
        mark_for_emit_as_single_line(child, ctx);
        false
    });
}

fn normalize_dts_lookup_key(file_name: &str) -> String {
    crate::util::path::strip_extension(file_name).to_owned()
}
