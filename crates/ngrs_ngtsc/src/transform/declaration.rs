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

/// Pre-translated Ivy static declaration fields for a `.d.ts` file, ready to be spliced into
/// `ClassDeclaration`s and imported on Rayon worker threads without touching `ReflectionHost` or
/// `ReferenceEmitter`.
pub struct PreparedDtsIvyTransform {
    by_class_name: IndexMap<String, Vec<(String, P<Node>)>>,
    finalized_imports: crate::imports::manager::FinalizedImports,
}

/// Translates all recorded [`IvyDeclarationField`] types for `sf` on the main thread (populating
/// `ImportManager` via `reflector` + `ref_emitter`) so AST cloning, `EmitFlags::SingleLine`
/// marking, class member injection, and import insertion can run in parallel on Rayon workers via
/// [`execute_prepared_dts_ivy_transform`].
pub fn prepare_dts_ivy_transform(
    sf: P<SourceFile>,
    transform_registry: &DtsTransformRegistry,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    emit_context: P<EmitContext>,
) -> Option<PreparedDtsIvyTransform> {
    let is_dts = sf.is_declaration_file.get() || is_dts_path(sf.file_name());
    if !is_dts {
        return None;
    }
    let original_sf = emit_context
        .most_original(Some(sf.as_node()))
        .filter(|&n| tsrs_ast::is_source_file(n))
        .map_or(sf, |n| n.as_source_file_p());
    let key = normalize_dts_lookup_key(original_sf.file_name());
    let map = transform_registry.ivy_declaration_transforms.borrow();
    let ivy_transform = map.get(&key)?;
    let store = ivy_transform.declaration_fields.borrow();
    if store.is_empty() {
        return None;
    }

    let factory: NodeFactory = emit_context.factory.as_node_factory().clone();
    let config = preset_import_manager_force_namespace_imports();
    let mut imports = ImportManager::with_factory(config, factory);
    let mut by_class_name: IndexMap<String, Vec<(String, P<Node>)>> =
        IndexMap::with_capacity(store.len());

    for (orig_cls, fields) in store.iter() {
        if fields.is_empty() {
            continue;
        }
        let mut translated = Vec::with_capacity(fields.len());
        for decl in fields {
            let type_ref = translate_type(&decl.type_, sf, reflector, ref_emitter, &mut imports);
            translated.push((decl.name.clone(), type_ref));
        }
        by_class_name.insert(orig_cls.name.clone(), translated);
    }

    if by_class_name.is_empty() {
        return None;
    }

    Some(PreparedDtsIvyTransform {
        by_class_name,
        finalized_imports: imports.finalize(),
    })
}

/// Snapshot of [`IvyDeclarationField`]s for a `.d.ts` file whose Output AST [`Type`]s all pass
/// [`crate::translator::type_translator::can_translate_output_type_parallel`], allowing full
/// `translate_type` + class update + import insertion to run inside a single Rayon worker pass.
pub type ParallelDtsFields = std::sync::Arc<Vec<(String, Vec<IvyDeclarationField>)>>;

/// Extracts all `.d.ts` files in `transform_registry` whose recorded [`IvyDeclarationField`]s can
/// be translated directly on Rayon worker threads without `ReflectionHost` / `ReferenceEmitter`.
/// Keys with `TransplantedType` or non-bound `.d.ts` wrapped nodes are omitted from the returned
/// map so callers fall back to [`prepare_dts_ivy_transform`] on the main thread for those files.
pub fn extract_parallel_dts_fields_map(
    transform_registry: &DtsTransformRegistry,
) -> rustc_hash::FxHashMap<String, Option<ParallelDtsFields>> {
    use crate::translator::type_translator::can_translate_output_type_parallel;
    let map = transform_registry.ivy_declaration_transforms.borrow();
    let mut out = rustc_hash::FxHashMap::with_capacity_and_hasher(
        map.len(),
        rustc_hash::FxBuildHasher,
    );
    for (key, ivy_tx) in map.iter() {
        let store = ivy_tx.declaration_fields.borrow();
        if store.is_empty() {
            continue;
        }
        let all_parallel = store.values().all(|fields| {
            fields
                .iter()
                .all(|decl| can_translate_output_type_parallel(&decl.type_))
        });
        if all_parallel {
            let classes: Vec<(String, Vec<IvyDeclarationField>)> = store
                .iter()
                .filter(|(_, fields)| !fields.is_empty())
                .map(|(cls, fields)| (cls.name.clone(), fields.clone()))
                .collect();
            if !classes.is_empty() {
                out.insert(key.clone(), Some(std::sync::Arc::new(classes)));
            }
        } else {
            out.insert(key.clone(), None);
        }
    }
    out
}

/// Lookup key helper matching `DtsTransformRegistry`'s normalized file stem.
pub fn dts_lookup_key_for_file(file_name: &str) -> String {
    normalize_dts_lookup_key(file_name)
}

/// Worker-safe counterpart of [`prepare_dts_ivy_transform`] consuming [`ParallelDtsFields`].
pub fn prepare_dts_ivy_transform_parallel(
    sf: P<SourceFile>,
    fields_by_class: &[(String, Vec<IvyDeclarationField>)],
    emit_context: P<EmitContext>,
) -> Option<PreparedDtsIvyTransform> {
    use crate::translator::type_translator::translate_type_parallel;
    if fields_by_class.is_empty() {
        return None;
    }
    let factory: NodeFactory = emit_context.factory.as_node_factory().clone();
    let config = preset_import_manager_force_namespace_imports();
    let mut imports = ImportManager::with_factory(config, factory);
    let mut by_class_name: IndexMap<String, Vec<(String, P<Node>)>> =
        IndexMap::with_capacity(fields_by_class.len());
    for (cls_name, fields) in fields_by_class {
        let mut translated = Vec::with_capacity(fields.len());
        for decl in fields {
            let type_ref = translate_type_parallel(&decl.type_, sf, &mut imports);
            translated.push((decl.name.clone(), type_ref));
        }
        by_class_name.insert(cls_name.clone(), translated);
    }
    Some(PreparedDtsIvyTransform {
        by_class_name,
        finalized_imports: imports.finalize(),
    })
}

fn update_dts_class_with_ivy_fields(
    clazz: P<Node>,
    by_class_name: &IndexMap<String, Vec<(String, P<Node>)>>,
    emit_context: P<EmitContext>,
    factory: &NodeFactory,
) -> Option<P<Node>> {
    let dts_cls = ClassDeclaration::try_from_node(clazz)?;
    let fields = by_class_name.get(&dts_cls.name)?;
    if fields.is_empty() {
        return None;
    }
    let existing = clazz.members();
    let mut new_members = Vec::with_capacity(existing.len() + fields.len());
    new_members.extend_from_slice(existing);
    for (field_name, type_ref) in fields {
        mark_for_emit_as_single_line(*type_ref, emit_context);
        let static_mod =
            factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)]);
        let prop_name = if is_unsafe_object_key(field_name) {
            factory.new_string_literal(factory.alloc_text(field_name), TokenFlags::None)
        } else {
            factory.new_identifier(factory.alloc_text(field_name))
        };
        let prop = factory.new_property_declaration(
            Some(static_mod),
            prop_name,
            None,
            Some(*type_ref),
            None,
        );
        new_members.push(prop);
    }
    let cd = clazz.as_class_declaration();
    Some(factory.update_class_declaration(
        clazz,
        clazz.modifiers(),
        cd.name(),
        cd.type_parameters(),
        cd.heritage_clauses(),
        factory.new_node_list(new_members),
    ))
}

/// Applies a [`PreparedDtsIvyTransform`] to `sf` (safe to run on Rayon worker threads after
/// `tsrs_ast::use_id_blocks()`).
pub fn execute_prepared_dts_ivy_transform(
    sf: P<SourceFile>,
    prepared: PreparedDtsIvyTransform,
    emit_context: P<EmitContext>,
) -> P<SourceFile> {
    let factory: NodeFactory = emit_context.factory.as_node_factory().clone();

    let has_module_decl = sf
        .statements()
        .nodes()
        .iter()
        .any(|n| n.kind() == Kind::ModuleDeclaration);

    let visited_sf = if !has_module_decl {
        let mut changed = false;
        let stmts = sf.statements().nodes();
        let mut new_stmts = Vec::with_capacity(stmts.len());
        for &stmt in stmts {
            if is_class_declaration(stmt)
                && let Some(updated) = update_dts_class_with_ivy_fields(
                    stmt,
                    &prepared.by_class_name,
                    emit_context,
                    &factory,
                )
            {
                changed = true;
                new_stmts.push(updated);
            } else {
                new_stmts.push(stmt);
            }
        }
        if changed {
            factory
                .update_source_file(
                    sf.as_node(),
                    factory.new_node_list(new_stmts),
                    sf.end_of_file_token,
                )
                .as_source_file_p()
        } else {
            sf
        }
    } else {
        // SAFETY: `node_visitor` is dropped immediately below before `prepared` or `factory` go
        // out of scope.
        let by_class_static: &'static IndexMap<String, Vec<(String, P<Node>)>> =
            unsafe { std::mem::transmute(&prepared.by_class_name) };
        let factory_static: &'static NodeFactory = unsafe { std::mem::transmute(&factory) };
        let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
            if is_class_declaration(node) {
                Some(
                    update_dts_class_with_ivy_fields(
                        node,
                        by_class_static,
                        emit_context,
                        factory_static,
                    )
                    .unwrap_or(node),
                )
            } else {
                ts_visitor.visit_each_child(Some(node))
            }
        });
        let mut node_visitor = new_node_visitor(
            Some(visit_fn),
            Some(factory.clone()),
            NodeVisitorHooks::default(),
        );
        let out = node_visitor
            .visit_node(Some(sf.as_node()))
            .map_or(sf, |n| n.as_source_file_p());
        drop(node_visitor);
        out
    };

    let file_name = visited_sf.file_name();
    if !prepared.finalized_imports.affected_files.contains(file_name) {
        return visited_sf;
    }

    let mut existing_imports = Vec::new();
    let mut body = Vec::new();
    for &stmt in visited_sf.statements().nodes() {
        if prepared.finalized_imports.deleted_imports.contains(&stmt) {
            continue;
        }
        if tsrs_ast::is_import_declaration(stmt)
            || tsrs_ast::is_import_equals_declaration(stmt)
            || tsrs_ast::is_namespace_import(stmt)
        {
            existing_imports.push(stmt);
        } else {
            body.push(stmt);
        }
    }
    let added = prepared
        .finalized_imports
        .new_imports
        .get(file_name)
        .map_or(&[][..], Vec::as_slice);
    let mut all_stmts =
        Vec::with_capacity(existing_imports.len() + added.len() + body.len());
    all_stmts.extend(existing_imports);
    all_stmts.extend_from_slice(added);
    all_stmts.extend(body);
    factory
        .update_source_file(
            visited_sf.as_node(),
            factory.new_node_list(all_stmts),
            visited_sf.end_of_file_token,
        )
        .as_source_file_p()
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
