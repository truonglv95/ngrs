//! TypeScript implementation of [`ReflectionHost`] backed by `tsrs_ast`, `tsrs_binder`, and `tsrs_checker`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/reflection/src/typescript.ts`.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::sync::{Arc, RwLock};

use indexmap::IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};
use thiserror::Error;
use tsrs_ast::{
    Kind, ModifierFlags, Node, NodeFactory, NodeId, SourceFile, Symbol, SymbolFlags,
};
use tsrs_checker::{Checker, SignatureKind};
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

use crate::reflection::host::{
    ClassDeclaration, ClassMember, ClassMemberAccessLevel, ClassMemberKind, CtorParameter,
    Declaration, DeclarationNode, Decorator, FunctionDefinition, Import, Parameter, ReflectionHost,
    TypeValueReference, ViaModule, is_decorator_identifier,
};
use crate::reflection::type_to_value::{
    SyntacticDeclMatch, find_syntactic_import_binding, find_syntactic_local_decl,
    resolve_export_from_sf, resolve_exported_decl_in_files, type_node_to_value_expr, type_to_value,
    type_to_value_syntactic,
};
use crate::reflection::util::is_named_class_declaration;

/// Backend strategy abstracting single-threaded borrowed `Checker` vs thread-safe `'static Program`
/// (`CheckerPool`) vs syntactic-only reflection.
pub trait ReflectionBackend {
    fn has_checker(&self) -> bool;
    fn as_program(&self) -> Option<&'static Program>;
    fn with_checker<R>(&self, f: impl FnOnce(&mut Checker) -> R) -> Option<R>;
    fn with_checker_for_node<R>(
        &self,
        node: P<Node>,
        f: impl FnOnce(&mut Checker) -> R,
    ) -> Option<R>;
}

pub enum CheckerBackend<'a> {
    Borrowed(RefCell<&'a mut Checker>),
    Program(&'static Program),
    Syntactic,
}

impl ReflectionBackend for CheckerBackend<'_> {
    #[inline]
    fn has_checker(&self) -> bool {
        !matches!(self, Self::Syntactic)
    }

    #[inline]
    fn as_program(&self) -> Option<&'static Program> {
        match self {
            Self::Program(p) => Some(*p),
            Self::Borrowed(_) | Self::Syntactic => None,
        }
    }

    fn with_checker<R>(&self, f: impl FnOnce(&mut Checker) -> R) -> Option<R> {
        match self {
            Self::Borrowed(cell) => Some(f(&mut cell.borrow_mut())),
            Self::Program(program) => {
                let mut handle = program.get_type_checker(&Context::default());
                Some(f(&mut handle))
            }
            Self::Syntactic => None,
        }
    }

    fn with_checker_for_node<R>(
        &self,
        node: P<Node>,
        f: impl FnOnce(&mut Checker) -> R,
    ) -> Option<R> {
        match self {
            Self::Borrowed(cell) => Some(f(&mut cell.borrow_mut())),
            Self::Program(program) => {
                let ctx = Context::default();
                if let Some(prog_sf) = tsrs_ast::get_source_file_of_node(node)
                    .and_then(|sf| program.get_source_file_by_path(sf.path()))
                {
                    let mut handle = program.get_type_checker_for_file(&ctx, prog_sf);
                    Some(f(&mut handle))
                } else {
                    let mut handle = program.get_type_checker(&ctx);
                    Some(f(&mut handle))
                }
            }
            Self::Syntactic => None,
        }
    }
}

/// `Send + Sync` backend backed by `&'static Program`'s multi-slot `CheckerPool`.
#[derive(Clone)]
pub struct ParallelProgramBackend {
    program: &'static Program,
    checkers_ready: Arc<(std::sync::atomic::AtomicBool, std::sync::Mutex<()>)>,
}

impl ParallelProgramBackend {
    #[inline]
    fn ensure_checkers_initialized(&self) {
        use std::sync::atomic::Ordering;
        if self.program.single_threaded() || self.checkers_ready.0.load(Ordering::Acquire) {
            return;
        }
        let _guard = self.checkers_ready.1.lock().unwrap();
        if self.checkers_ready.0.load(Ordering::Acquire) {
            return;
        }
        let program = self.program;
        if rayon::current_thread_index().is_some() {
            // Initialize `CheckerPoolImpl::state: OnceLock<PoolState>` on a plain non-Rayon OS
            // thread so `tsrs_compiler::worker_pool().install(...)` inside `create_checkers()`
            // never triggers Rayon work-stealing re-entrancy on the calling `ngrs-worker` thread!
            std::thread::scope(|s| {
                s.spawn(|| {
                    drop(program.get_type_checker(&Context::default()));
                });
            });
        } else {
            drop(program.get_type_checker(&Context::default()));
        }
        self.checkers_ready.0.store(true, Ordering::Release);
    }
}

impl ReflectionBackend for ParallelProgramBackend {
    #[inline]
    fn has_checker(&self) -> bool {
        true
    }

    #[inline]
    fn as_program(&self) -> Option<&'static Program> {
        Some(self.program)
    }

    fn with_checker<R>(&self, f: impl FnOnce(&mut Checker) -> R) -> Option<R> {
        self.ensure_checkers_initialized();
        let mut handle = self.program.get_type_checker(&Context::default());
        Some(f(&mut handle))
    }

    fn with_checker_for_node<R>(
        &self,
        node: P<Node>,
        f: impl FnOnce(&mut Checker) -> R,
    ) -> Option<R> {
        self.ensure_checkers_initialized();
        let ctx = Context::default();
        if let Some(prog_sf) = tsrs_ast::get_source_file_of_node(node)
            .and_then(|sf| self.program.get_source_file_by_path(sf.path()))
        {
            let mut handle = self.program.get_type_checker_for_file(&ctx, prog_sf);
            Some(f(&mut handle))
        } else {
            let mut handle = self.program.get_type_checker(&ctx);
            Some(f(&mut handle))
        }
    }
}

/// Cached zero-checker module export resolution entry:
/// `(decl_node, has_runtime_value_decl, via_external_dts_module)`.
type CachedModuleExport = Option<(P<Node>, bool, Option<String>)>;

/// Multi-thread-safe view of a [`Program`]-backed [`TypeScriptReflectionHost`].
pub type ParallelProgramReflectionHost = TypeScriptReflectionHost<'static, ParallelProgramBackend>;

/// Static reflection implementation over TypeScript ASTs using `tsrs_checker::Checker`
/// with syntactic/binder fallback for standalone parsed [`SourceFile`]s.
pub struct TypeScriptReflectionHost<'a, B = CheckerBackend<'a>> {
    backend: B,
    source_files: Arc<FxHashMap<String, P<SourceFile>>>,
    is_local_compilation: bool,
    skip_private_value_declaration_types: bool,
    checkers_ready: Arc<(std::sync::atomic::AtomicBool, std::sync::Mutex<()>)>,
    local_exports_cache: Arc<RwLock<FxHashMap<NodeId, FxHashSet<P<Node>>>>>,
    module_export_cache: Arc<RwLock<FxHashMap<(P<SourceFile>, String), CachedModuleExport>>>,
    module_exports_map_cache:
        Arc<RwLock<FxHashMap<NodeId, Option<IndexMap<String, Declaration>>>>>,
    _marker: PhantomData<&'a ()>,
}

impl Clone for ParallelProgramReflectionHost {
    fn clone(&self) -> Self {
        Self {
            backend: self.backend.clone(),
            source_files: Arc::clone(&self.source_files),
            is_local_compilation: self.is_local_compilation,
            skip_private_value_declaration_types: self.skip_private_value_declaration_types,
            checkers_ready: Arc::clone(&self.checkers_ready),
            local_exports_cache: Arc::clone(&self.local_exports_cache),
            module_export_cache: Arc::clone(&self.module_export_cache),
            module_exports_map_cache: Arc::clone(&self.module_exports_map_cache),
            _marker: PhantomData,
        }
    }
}

impl<'a> TypeScriptReflectionHost<'a, CheckerBackend<'a>> {
    /// Creates a [`TypeScriptReflectionHost`] backed by a mutable [`Checker`] reference.
    pub fn new(checker: &'a mut Checker) -> Self {
        Self::with_options(checker, false, false)
    }

    /// Creates a [`TypeScriptReflectionHost`] with explicit compilation flags.
    ///
    /// - `is_local_compilation`: emits unverified constructor type value references when external declarations are unavailable.
    /// - `skip_private_value_declaration_types`: skips `ɵ`-prefixed private value declarations in favor of the first declaration.
    pub fn with_options(
        checker: &'a mut Checker,
        is_local_compilation: bool,
        skip_private_value_declaration_types: bool,
    ) -> Self {
        Self {
            backend: CheckerBackend::Borrowed(RefCell::new(checker)),
            source_files: Arc::new(FxHashMap::default()),
            is_local_compilation,
            skip_private_value_declaration_types,
            checkers_ready: Arc::new((
                std::sync::atomic::AtomicBool::new(true),
                std::sync::Mutex::new(()),
            )),
            local_exports_cache: Arc::new(RwLock::new(FxHashMap::default())),
            module_export_cache: Arc::new(RwLock::new(FxHashMap::default())),
            module_exports_map_cache: Arc::new(RwLock::new(FxHashMap::default())),
            _marker: PhantomData,
        }
    }

    /// Returns a `Send + Sync` [`ParallelProgramReflectionHost`] sharing this host's caches when
    /// backed by a `'static` [`Program`], or `None` when backed by a single borrowed [`Checker`]
    /// or syntactic map.
    pub fn as_parallel_host(&self) -> Option<ParallelProgramReflectionHost> {
        let CheckerBackend::Program(program) = self.backend else {
            return None;
        };
        Some(TypeScriptReflectionHost {
            backend: ParallelProgramBackend {
                program,
                checkers_ready: Arc::clone(&self.checkers_ready),
            },
            source_files: Arc::clone(&self.source_files),
            is_local_compilation: self.is_local_compilation,
            skip_private_value_declaration_types: self.skip_private_value_declaration_types,
            checkers_ready: Arc::clone(&self.checkers_ready),
            local_exports_cache: Arc::clone(&self.local_exports_cache),
            module_export_cache: Arc::clone(&self.module_export_cache),
            module_exports_map_cache: Arc::clone(&self.module_exports_map_cache),
            _marker: PhantomData,
        })
    }
}

impl<'a, B: ReflectionBackend> TypeScriptReflectionHost<'a, B> {
    /// Registers additional [`SourceFile`]s by file name for syntactic fallback lookups.
    #[must_use]
    pub fn with_source_files(
        mut self,
        files: impl IntoIterator<Item = P<SourceFile>>,
    ) -> Self {
        let map = Arc::make_mut(&mut self.source_files);
        for sf in files {
            map.insert(sf.file_name().to_string(), sf);
        }
        self
    }

    /// Returns whether local compilation mode is enabled.
    #[inline]
    pub fn is_local_compilation(&self) -> bool {
        self.is_local_compilation
    }

    #[inline]
    fn has_checker(&self) -> bool {
        self.backend.has_checker()
    }

    #[inline]
    fn with_checker<R>(&self, f: impl FnOnce(&mut Checker) -> R) -> Option<R> {
        self.backend.with_checker(f)
    }

    #[inline]
    fn with_checker_for_node<R>(
        &self,
        node: P<Node>,
        f: impl FnOnce(&mut Checker) -> R,
    ) -> Option<R> {
        self.backend.with_checker_for_node(node, f)
    }

    fn checker_symbol_at_location(&self, node: P<Node>) -> Option<P<Symbol>> {
        if !tsrs_ast::is_source_file(node) && node.parent().is_none() {
            return None;
        }
        if let Some(sf) = tsrs_ast::get_source_file_of_node(Some(node))
            && sf.symbol().is_none()
        {
            tsrs_binder::bind_source_file(sf);
        }
        self.with_checker_for_node(node, |checker| {
            let sym = checker.get_symbol_at_location_exported(node)?;
            (!checker.is_unknown_symbol(sym)).then_some(sym)
        })
        .flatten()
    }

    fn checker_shorthand_value_symbol(&self, node: P<Node>) -> Option<P<Symbol>> {
        self.with_checker_for_node(node, |checker| {
            let sym = checker.get_shorthand_assignment_value_symbol(Some(node))?;
            (!checker.is_unknown_symbol(sym)).then_some(sym)
        })
        .flatten()
    }

    fn checker_export_specifier_target(&self, node: P<Node>) -> Option<P<Symbol>> {
        self.with_checker_for_node(node, |checker| {
            let sym = checker.get_export_specifier_local_target_symbol(node)?;
            (!checker.is_unknown_symbol(sym)).then_some(sym)
        })
        .flatten()
    }

    fn checker_unwrap_aliases(&self, anchor: Option<P<Node>>, symbol: P<Symbol>) -> Option<P<Symbol>> {
        let loc_opt = anchor
            .or_else(|| symbol.value_declaration())
            .or_else(|| symbol.declarations().first().copied());
        let run = |checker: &mut Checker| {
            let mut cur = symbol;
            while cur.flags().intersects(SymbolFlags::Alias) {
                let next = checker.get_aliased_symbol(cur);
                if next == cur || checker.is_unknown_symbol(next) {
                    return (!checker.is_unknown_symbol(next)).then_some(next);
                }
                cur = next;
            }
            (!checker.is_unknown_symbol(cur)).then_some(cur)
        };
        if let Some(loc) = loc_opt {
            self.with_checker_for_node(loc, run).flatten()
        } else {
            self.with_checker(run).flatten()
        }
    }

    fn checker_exports_of_module(
        &self,
        node: P<Node>,
        module_symbol: P<Symbol>,
    ) -> Option<Vec<P<Symbol>>> {
        self.with_checker_for_node(node, |checker| {
            checker.get_exports_of_module_exported(module_symbol)
        })
    }

    fn checker_call_signature_count(&self, node: P<Node>) -> Option<usize> {
        self.with_checker_for_node(node, |checker| {
            let t = checker.get_type_at_location(node);
            checker.get_signatures_of_type(t, SignatureKind::Call).len()
        })
    }

    fn checker_is_private_symbol(&self, symbol: P<Symbol>) -> bool {
        let Some(val_decl) = symbol.value_declaration() else {
            return false;
        };
        self.with_checker_for_node(val_decl, |checker| {
            checker
                .get_type_of_symbol_at_location(symbol, Some(val_decl))
                .and_then(|t| t.symbol())
                .is_some_and(|s| s.name().starts_with('ɵ'))
        })
        .unwrap_or(false)
    }

    fn resolve_module_export_zero_checker(
        &self,
        program: &'static Program,
        target_sf: P<SourceFile>,
        exported_name: &str,
        depth: usize,
    ) -> CachedModuleExport {
        if depth >= 8 {
            return None;
        }
        let cache_key = (target_sf, exported_name.to_owned());
        if let Some(cached) = self.module_export_cache.read().unwrap().get(&cache_key) {
            return cached.clone();
        }

        if target_sf.statements().nodes().iter().any(|&s| {
            is_non_global_module_decl(s) || s.kind() == Kind::ExportAssignment
        }) {
            return None;
        }
        if target_sf.symbol().is_none() {
            tsrs_binder::bind_source_file(target_sf);
        }

        let mut resolved_out: CachedModuleExport = None;
        if let Some(sf_sym) = target_sf.symbol() {
            if let Some(exp_sym) = sf_sym.exports().and_then(|exp| (*exp).get(exported_name)) {
                if !exp_sym.flags().intersects(SymbolFlags::Alias) {
                    if !exp_sym.flags().intersects(SymbolFlags::ConstEnum) {
                        let has_val = exp_sym.value_declaration().is_some();
                        let decl_opt = exp_sym
                            .value_declaration()
                            .or_else(|| exp_sym.declarations().first().copied())
                            .filter(|&d| {
                                !tsrs_ast::is_shorthand_property_assignment(d)
                                    && !tsrs_ast::is_export_specifier(d)
                            });
                        resolved_out = decl_opt.map(|d| (d, has_val, None));
                    }
                } else if exp_sym.declarations().len() == 1
                    && tsrs_ast::is_export_specifier(exp_sym.declarations()[0])
                {
                    let exp_spec = exp_sym.declarations()[0];
                    let es = exp_spec.as_export_specifier();
                    if !es.is_type_only()
                        && let Some(export_decl) = exp_spec
                            .parent()
                            .and_then(|p| p.parent())
                            .filter(|&n| tsrs_ast::is_export_declaration(n))
                        && !export_decl.as_export_declaration().is_type_only()
                    {
                        let orig_name = es.property_name().unwrap_or_else(|| es.name()).text();
                        if let Some(mod_spec) = export_decl.as_export_declaration().module_specifier()
                        {
                            if tsrs_ast::is_string_literal(mod_spec)
                                && let Some(prog_target) =
                                    program.get_source_file_by_path(target_sf.path())
                                && let Some(res) = program
                                    .get_resolved_module_from_module_specifier(prog_target, mod_spec)
                                && res.is_resolved()
                                && let Some(sub_sf) = program.get_source_file(res.resolved_file_name)
                            {
                                let spec_text = mod_spec.text();
                                let crossed_ext = !target_sf.is_declaration_file()
                                    && sub_sf.is_declaration_file()
                                    && !spec_text.is_empty()
                                    && !spec_text.starts_with('.')
                                    && !spec_text.starts_with('/')
                                    && sub_sf.file_name().replace('\\', "/").contains("/node_modules/");
                                resolved_out = self
                                    .resolve_module_export_zero_checker(
                                        program,
                                        sub_sf,
                                        orig_name,
                                        depth + 1,
                                    )
                                    .map(|(d, hv, deeper)| {
                                        (
                                            d,
                                            hv,
                                            deeper.or_else(|| crossed_ext.then(|| spec_text.to_owned())),
                                        )
                                    });
                            }
                        } else if let Some(local_sym) =
                            target_sf.locals().and_then(|loc| (*loc).get(orig_name))
                        {
                            if !local_sym.flags().intersects(SymbolFlags::Alias) {
                                if !local_sym.flags().intersects(SymbolFlags::ConstEnum) {
                                    let has_val = local_sym.value_declaration().is_some();
                                    let decl_opt = local_sym
                                        .value_declaration()
                                        .or_else(|| local_sym.declarations().first().copied())
                                        .filter(|&d| {
                                            !tsrs_ast::is_shorthand_property_assignment(d)
                                                && !tsrs_ast::is_export_specifier(d)
                                        });
                                    resolved_out = decl_opt.map(|d| (d, has_val, None));
                                }
                            } else if local_sym.declarations().len() == 1
                                && tsrs_ast::is_import_specifier(local_sym.declarations()[0])
                            {
                                let imp_spec = local_sym.declarations()[0];
                                let is = imp_spec.as_import_specifier();
                                if !is.is_type_only()
                                    && let Some(imp_decl) = get_containing_import_declaration(imp_spec)
                                    && imp_decl
                                        .as_import_declaration()
                                        .import_clause()
                                        .is_none_or(|ic| {
                                            ic.as_import_clause().phase_modifier()
                                                != Kind::TypeKeyword
                                        })
                                {
                                    let mod_spec =
                                        imp_decl.as_import_declaration().module_specifier();
                                    let imp_orig =
                                        is.property_name().unwrap_or_else(|| is.name()).text();
                                    if tsrs_ast::is_string_literal(mod_spec)
                                        && let Some(prog_target) =
                                            program.get_source_file_by_path(target_sf.path())
                                        && let Some(res) = program
                                            .get_resolved_module_from_module_specifier(
                                                prog_target,
                                                mod_spec,
                                            )
                                        && res.is_resolved()
                                        && let Some(sub_sf) =
                                            program.get_source_file(res.resolved_file_name)
                                    {
                                        let spec_text = mod_spec.text();
                                        let crossed_ext = !target_sf.is_declaration_file()
                                            && sub_sf.is_declaration_file()
                                            && !spec_text.is_empty()
                                            && !spec_text.starts_with('.')
                                            && !spec_text.starts_with('/')
                                            && sub_sf
                                                .file_name()
                                                .replace('\\', "/")
                                                .contains("/node_modules/");
                                        resolved_out = self
                                            .resolve_module_export_zero_checker(
                                                program,
                                                sub_sf,
                                                imp_orig,
                                                depth + 1,
                                            )
                                            .map(|(d, hv, deeper)| {
                                                (
                                                    d,
                                                    hv,
                                                    deeper.or_else(|| {
                                                        crossed_ext.then(|| spec_text.to_owned())
                                                    }),
                                                )
                                            });
                                    }
                                }
                            }
                        }
                    }
                }
            } else if exported_name != "default" {
                for &stmt in target_sf.statements().nodes() {
                    if !tsrs_ast::is_export_declaration(stmt) {
                        continue;
                    }
                    let ed = stmt.as_export_declaration();
                    if ed.export_clause().is_some() || ed.is_type_only() {
                        continue;
                    }
                    let Some(mod_spec) = ed.module_specifier().filter(|&m| tsrs_ast::is_string_literal(m)) else {
                        continue;
                    };
                    if let Some(prog_target) = program.get_source_file_by_path(target_sf.path())
                        && let Some(res) =
                            program.get_resolved_module_from_module_specifier(prog_target, mod_spec)
                        && res.is_resolved()
                        && let Some(sub_sf) = program.get_source_file(res.resolved_file_name)
                        && let Some((d, hv, deeper)) = self.resolve_module_export_zero_checker(
                            program,
                            sub_sf,
                            exported_name,
                            depth + 1,
                        )
                    {
                        let spec_text = mod_spec.text();
                        let crossed_ext = !target_sf.is_declaration_file()
                            && sub_sf.is_declaration_file()
                            && !spec_text.is_empty()
                            && !spec_text.starts_with('.')
                            && !spec_text.starts_with('/')
                            && sub_sf.file_name().replace('\\', "/").contains("/node_modules/");
                        resolved_out = Some((
                            d,
                            hv,
                            deeper.or_else(|| crossed_ext.then(|| spec_text.to_owned())),
                        ));
                        break;
                    }
                }
            }
        }

        if resolved_out.is_some() {
            self.module_export_cache
                .write()
                .unwrap()
                .insert(cache_key, resolved_out.clone());
        }
        resolved_out
    }

    fn try_get_declaration_zero_checker(&self, id: P<Node>) -> Option<Declaration> {
        let program = self.backend.as_program()?;
        if self.skip_private_value_declaration_types {
            return None;
        }
        let sf = tsrs_ast::get_source_file_of_node(id)?;
        if sf
            .statements()
            .nodes()
            .iter()
            .any(|&s| is_non_global_module_decl(s))
        {
            return None;
        }
        let is_member_rhs = id.parent().is_some_and(|p| {
            (p.kind() == Kind::PropertyAccessExpression
                && p.as_property_access_expression().name() == id)
                || (p.kind() == Kind::QualifiedName && p.as_qualified_name().right() == id)
                || (p.kind() == Kind::PropertyAssignment
                    && p.as_property_assignment().name() == id)
        });
        if is_member_rhs || is_shadowed_locally(id, id.text()) {
            return None;
        }
        if sf.symbol().is_none() {
            tsrs_binder::bind_source_file(sf);
        }
        let locals = sf.locals()?;
        let top_sym = (*locals).get(id.text())?;

        if !top_sym.flags().intersects(SymbolFlags::Alias) {
            if top_sym.declarations().len() != 1 {
                return None;
            }
            let decl = top_sym
                .value_declaration()
                .unwrap_or(top_sym.declarations()[0]);
            if tsrs_ast::is_shorthand_property_assignment(decl)
                || tsrs_ast::is_export_specifier(decl)
                || tsrs_ast::get_source_file_of_node(decl) != Some(sf)
            {
                return None;
            }
            return Some(Declaration {
                node: decl,
                via_module: None,
                identity: None,
            });
        }

        if top_sym.declarations().len() != 1 {
            return None;
        }
        let binding = top_sym.declarations()[0];
        if !tsrs_ast::is_import_specifier(binding) && !tsrs_ast::is_import_clause(binding) {
            return None;
        }
        let import_decl = get_containing_import_declaration(binding)?;
        let mod_spec = import_decl.as_import_declaration().module_specifier();
        if !tsrs_ast::is_string_literal(mod_spec) {
            return None;
        }
        let exported_name = get_exported_name(binding, id);
        let prog_sf = program.get_source_file_by_path(sf.path())?;
        let resolved = program.get_resolved_module_from_module_specifier(prog_sf, mod_spec)?;
        if !resolved.is_resolved() {
            return None;
        }
        let target_sf = program.get_source_file(resolved.resolved_file_name)?;
        let (decl_node, _, via_ext_mod) =
            self.resolve_module_export_zero_checker(program, target_sf, &exported_name, 0)?;
        let imp = Import {
            name: exported_name,
            from: mod_spec.text().to_owned(),
            node: import_decl,
        };
        let via_module = if !target_sf.is_declaration_file()
            && let Some(ext_pkg) = via_ext_mod
        {
            Some(ViaModule::Module(ext_pkg))
        } else {
            compute_via_module(decl_node, Some(id), Some(&imp))
        };
        Some(Declaration {
            node: decl_node,
            via_module,
            identity: None,
        })
    }

    fn try_type_to_value_zero_checker(
        &self,
        type_node: Option<P<Node>>,
    ) -> Option<TypeValueReference> {
        let Some(tn) = type_node else {
            return Some(type_to_value_syntactic(
                None,
                &self.source_files,
                self.is_local_compilation,
            ));
        };
        if !tsrs_ast::is_type_reference_node(tn) {
            return Some(type_to_value_syntactic(
                Some(tn),
                &self.source_files,
                self.is_local_compilation,
            ));
        }
        if self.is_local_compilation {
            return None;
        }
        let program = self.backend.as_program()?;
        let sf = tsrs_ast::get_source_file_of_node(tn)?;
        if sf
            .statements()
            .nodes()
            .iter()
            .any(|&s| is_non_global_module_decl(s))
        {
            return None;
        }
        let type_name = tn.as_type_reference_node().type_name();
        if sf.symbol().is_none() {
            tsrs_binder::bind_source_file(sf);
        }
        let locals = sf.locals()?;

        if tsrs_ast::is_identifier(type_name) {
            if has_enclosing_type_parameter_in_scope(tn, type_name.text())
                || is_shadowed_locally(type_name, type_name.text())
            {
                return None;
            }
            let top_sym = (*locals).get(type_name.text())?;
            if !top_sym.flags().intersects(SymbolFlags::Alias) {
                if !top_sym.flags().intersects(SymbolFlags::ConstEnum)
                    && top_sym.value_declaration().is_some()
                {
                    let expression = type_node_to_value_expr(tn)?;
                    return Some(TypeValueReference::Local {
                        expression,
                        default_import_statement: None,
                        value_unverified: false,
                    });
                }
                return None;
            }
            if top_sym.declarations().len() == 1 {
                let binding = top_sym.declarations()[0];
                if tsrs_ast::is_import_specifier(binding)
                    && !binding.as_import_specifier().is_type_only()
                    && let Some(import_decl) = get_containing_import_declaration(binding)
                    && import_decl
                        .as_import_declaration()
                        .import_clause()
                        .is_none_or(|ic| {
                            ic.as_import_clause().phase_modifier() != Kind::TypeKeyword
                        })
                {
                    let mod_spec = import_decl.as_import_declaration().module_specifier();
                    if tsrs_ast::is_string_literal(mod_spec) {
                        let es = binding.as_import_specifier();
                        let exported_name =
                            es.property_name().unwrap_or_else(|| es.name()).text();
                        let prog_sf = program.get_source_file_by_path(sf.path())?;
                        let resolved =
                            program.get_resolved_module_from_module_specifier(prog_sf, mod_spec)?;
                        if resolved.is_resolved()
                            && let Some(target_sf) =
                                program.get_source_file(resolved.resolved_file_name)
                            && let Some((val_decl, true, _)) = self.resolve_module_export_zero_checker(
                                program,
                                target_sf,
                                exported_name,
                                0,
                            )
                        {
                            return Some(TypeValueReference::Imported {
                                value_declaration: Some(val_decl),
                                module_name: mod_spec.text().to_owned(),
                                imported_name: exported_name.to_owned(),
                                nested_path: None,
                                value_unverified: false,
                                reusable_import: (!self.is_local_compilation
                                    && !matches!(
                                        es.name().text(),
                                        "__ngFactoryType__" | "__ngConditionalFactory__"
                                    ))
                                .then_some(binding),
                            });
                        }
                    }
                }
            }
            return None;
        }

        if tsrs_ast::is_qualified_name(type_name) {
            let qn = type_name.as_qualified_name();
            let left = qn.left();
            let right = qn.right();
            if tsrs_ast::is_identifier(left)
                && tsrs_ast::is_identifier(right)
                && !is_shadowed_locally(left, left.text())
                && let Some(top_sym) = (*locals).get(left.text())
                && top_sym.declarations().len() == 1
            {
                let binding = top_sym.declarations()[0];
                if tsrs_ast::is_namespace_import(binding)
                    && let Some(import_decl) = get_containing_import_declaration(binding)
                    && import_decl
                        .as_import_declaration()
                        .import_clause()
                        .is_none_or(|ic| {
                            ic.as_import_clause().phase_modifier() != Kind::TypeKeyword
                        })
                {
                    let mod_spec = import_decl.as_import_declaration().module_specifier();
                    if tsrs_ast::is_string_literal(mod_spec) {
                        let prog_sf = program.get_source_file_by_path(sf.path())?;
                        let resolved =
                            program.get_resolved_module_from_module_specifier(prog_sf, mod_spec)?;
                        if resolved.is_resolved()
                            && let Some(target_sf) =
                                program.get_source_file(resolved.resolved_file_name)
                            && let Some((val_decl, true, _)) = self.resolve_module_export_zero_checker(
                                program,
                                target_sf,
                                right.text(),
                                0,
                            )
                        {
                            return Some(TypeValueReference::Imported {
                                value_declaration: Some(val_decl),
                                module_name: mod_spec.text().to_owned(),
                                imported_name: right.text().to_owned(),
                                nested_path: None,
                                value_unverified: false,
                                reusable_import: (!self.is_local_compilation
                                    && !matches!(
                                        left.text(),
                                        "__ngFactoryType__" | "__ngConditionalFactory__"
                                    ))
                                .then_some(binding),
                            });
                        }
                    }
                }
            }
        }

        None
    }

    fn get_direct_import_of_identifier(&self, id: P<Node>) -> Option<Import> {
        if let Some(res) = try_bound_direct_import_lookup(id, true) {
            return res;
        }

        if let Some(symbol) = self.checker_symbol_at_location(id) {
            if symbol.declarations().len() == 1 {
                let decl = symbol.declarations()[0];
                if let Some(import_decl) = get_containing_import_declaration(decl) {
                    let spec = import_decl.as_import_declaration().module_specifier();
                    if tsrs_ast::is_string_literal(spec) {
                        return Some(Import {
                            name: get_exported_name(decl, id),
                            from: spec.text().to_string(),
                            node: import_decl,
                        });
                    }
                }
            }
            return None;
        }

        if self.has_checker() {
            return None;
        }

        // Syntactic fallback when no Checker is attached.
        let sf = tsrs_ast::get_source_file_of_node(id)?;
        if is_shadowed_locally(id, id.text()) {
            return None;
        }
        let binding = find_syntactic_import_binding(sf, id.text())?;
        if tsrs_ast::is_namespace_import(binding) {
            // `import * as ns from '...'`: `ns` itself is a namespace binding, not a direct symbol import,
            // matching TypeScript's `getDirectImportOfIdentifier`? Wait: in TS `getDirectImportOfIdentifier`,
            // for `ns` itself, `getContainingImportDeclaration(NamespaceImport)` IS `importDecl` and
            // `getExportedName(NamespaceImport, id)` returns `id.text`!
            // Keep parity with `typescript.ts` lines 296-314!
        }
        let import_decl = get_containing_import_declaration(binding)?;
        let spec = import_decl.as_import_declaration().module_specifier();
        tsrs_ast::is_string_literal(spec).then(|| Import {
            name: get_exported_name(binding, id),
            from: spec.text().to_string(),
            node: import_decl,
        })
    }

    fn get_import_of_namespaced_identifier(
        &self,
        id: P<Node>,
        namespace_identifier: Option<P<Node>>,
    ) -> Option<Import> {
        let namespace_identifier = namespace_identifier?;

        if let Some(res) = try_bound_namespaced_import_lookup(id, namespace_identifier, true) {
            return res;
        }

        if let Some(ns_symbol) = self.checker_symbol_at_location(namespace_identifier) {
            if ns_symbol.declarations().len() != 1 {
                return None;
            }
            let declaration = ns_symbol.declarations()[0];
            if !tsrs_ast::is_namespace_import(declaration) {
                return None;
            }
            let import_declaration = declaration.parent()?.parent()?;
            if !tsrs_ast::is_import_declaration(import_declaration) {
                return None;
            }
            let spec = import_declaration.as_import_declaration().module_specifier();
            if !tsrs_ast::is_string_literal(spec) {
                return None;
            }
            return Some(Import {
                name: id.text().to_string(),
                from: spec.text().to_string(),
                node: import_declaration,
            });
        }

        if self.has_checker() {
            return None;
        }

        // Syntactic fallback.
        let sf = tsrs_ast::get_source_file_of_node(namespace_identifier)?;
        if is_shadowed_locally(namespace_identifier, namespace_identifier.text()) {
            return None;
        }
        let binding = find_syntactic_import_binding(sf, namespace_identifier.text())?;
        if !tsrs_ast::is_namespace_import(binding) {
            return None;
        }
        let import_declaration = binding.parent()?.parent()?;
        if !tsrs_ast::is_import_declaration(import_declaration) {
            return None;
        }
        let spec = import_declaration.as_import_declaration().module_specifier();
        tsrs_ast::is_string_literal(spec).then(|| Import {
            name: id.text().to_string(),
            from: spec.text().to_string(),
            node: import_declaration,
        })
    }

    fn get_declaration_of_symbol(
        &self,
        symbol: P<Symbol>,
        original_id: Option<P<Node>>,
    ) -> Option<Declaration> {
        let candidate_decl = symbol
            .value_declaration()
            .or_else(|| symbol.declarations().first().copied());

        if let Some(val_decl) = candidate_decl {
            if tsrs_ast::is_shorthand_property_assignment(val_decl) {
                let shorthand_symbol = self.checker_shorthand_value_symbol(val_decl)?;
                return self.get_declaration_of_symbol(shorthand_symbol, original_id);
            } else if tsrs_ast::is_export_specifier(val_decl) {
                let target_symbol = self.checker_export_specifier_target(val_decl)?;
                return self.get_declaration_of_symbol(target_symbol, original_id);
            }
        }

        let import_info = original_id.and_then(|id| self.get_import_of_identifier(id));
        let resolved = self.checker_unwrap_aliases(original_id, symbol)?;

        if let Some(val_decl) = resolved.value_declaration()
            && (!self.skip_private_value_declaration_types
                || !self.checker_is_private_symbol(resolved))
        {
            return Some(Declaration {
                node: val_decl,
                via_module: compute_via_module(val_decl, original_id, import_info.as_ref()),
                identity: None,
            });
        }

        let first_decl = resolved.declarations().first().copied()?;
        Some(Declaration {
            node: first_decl,
            via_module: compute_via_module(first_decl, original_id, import_info.as_ref()),
            identity: None,
        })
    }

    fn get_declaration_of_identifier_syntactic(&self, id: P<Node>) -> Option<Declaration> {
        let sf = tsrs_ast::get_source_file_of_node(id)?;
        let import_info = self.get_import_of_identifier(id);

        if let Some(imp) = &import_info {
            let mut visited = FxHashSet::default();
            let resolved = resolve_exported_decl_in_files(
                sf.file_name(),
                &imp.from,
                &imp.name,
                &self.source_files,
                &mut visited,
            )?;
            let decl_node = resolved.node();
            return Some(Declaration {
                node: decl_node,
                via_module: compute_via_module(decl_node, Some(id), Some(imp)),
                identity: None,
            });
        }

        // Handle qualified/property access `ns.Member` on a local `namespace ns { ... }`.
        if let Some(parent) = id.parent() {
            if tsrs_ast::is_qualified_name(parent) && parent.as_qualified_name().right() == id {
                let mut names = vec![id.text().to_string()];
                let mut cur = parent.as_qualified_name().left();
                while tsrs_ast::is_qualified_name(cur) {
                    names.push(cur.as_qualified_name().right().text().to_string());
                    cur = cur.as_qualified_name().left();
                }
                if tsrs_ast::is_identifier(cur) {
                    names.push(cur.text().to_string());
                    names.reverse();
                    let found = find_syntactic_local_decl(sf, &names)?;
                    return Some(Declaration {
                        node: found.node(),
                        via_module: None,
                        identity: None,
                    });
                }
            } else if tsrs_ast::is_property_access_expression(parent)
                && parent.as_property_access_expression().name() == id
            {
                let mut names = vec![id.text().to_string()];
                let mut cur = parent.as_property_access_expression().expression();
                while tsrs_ast::is_property_access_expression(cur) {
                    names.push(cur.as_property_access_expression().name().text().to_string());
                    cur = cur.as_property_access_expression().expression();
                }
                if tsrs_ast::is_identifier(cur) {
                    names.push(cur.text().to_string());
                    names.reverse();
                    let found = find_syntactic_local_decl(sf, &names)?;
                    return Some(Declaration {
                        node: found.node(),
                        via_module: None,
                        identity: None,
                    });
                }
            }
        }

        // Check lexical block scopes / parameters walking upward before top-level file declarations.
        if let Some(local_scoped) = find_enclosing_scoped_declaration(id, id.text()) {
            return Some(Declaration {
                node: local_scoped,
                via_module: None,
                identity: None,
            });
        }

        let found = find_syntactic_local_decl(sf, &[id.text().to_string()])?;
        Some(Declaration {
            node: found.node(),
            via_module: None,
            identity: None,
        })
    }

    fn reflect_decorator(&self, node: P<Node>) -> Option<Decorator> {
        if !tsrs_ast::is_decorator(node) {
            return None;
        }
        let mut decorator_expr = node.as_decorator().expression();
        let mut args: Option<Vec<P<Node>>> = None;

        if tsrs_ast::is_call_expression(decorator_expr) {
            let call = decorator_expr.as_call_expression();
            args = Some(call.arguments().nodes().to_vec());
            decorator_expr = call.expression();
        }

        if !is_decorator_identifier(decorator_expr) {
            return None;
        }

        let decorator_identifier = if tsrs_ast::is_identifier(decorator_expr) {
            decorator_expr
        } else {
            decorator_expr.as_property_access_expression().name()
        };
        let import = self.get_import_of_identifier(decorator_identifier);

        Some(Decorator {
            name: decorator_identifier.text().to_string(),
            identifier: decorator_expr,
            import,
            node,
            args,
        })
    }

    fn get_local_exported_declarations_of_source_file(
        &self,
        file: P<SourceFile>,
    ) -> FxHashSet<P<Node>> {
        let sf_id = tsrs_ast::get_node_id(file.as_node());
        if let Some(cached) = self.local_exports_cache.read().unwrap().get(&sf_id) {
            return cached.clone();
        }

        let mut export_set = FxHashSet::default();

        if file.symbol().is_none() {
            tsrs_binder::bind_source_file(file);
        }
        let mut can_resolve_without_checker = file.symbol().is_some();
        if let Some(sf_sym) = file.symbol()
            && let Some(exports_table) = sf_sym.exports()
        {
            for exported_symbol in exports_table.values() {
                if !exported_symbol.flags().intersects(SymbolFlags::Alias) {
                    if let Some(val_decl) = exported_symbol.value_declaration()
                        && tsrs_ast::get_source_file_of_node(val_decl) == Some(file)
                    {
                        export_set.insert(val_decl);
                    }
                } else if exported_symbol.declarations().len() == 1
                    && tsrs_ast::is_export_specifier(exported_symbol.declarations()[0])
                {
                    let exp_spec = exported_symbol.declarations()[0];
                    let es = exp_spec.as_export_specifier();
                    if let Some(export_decl) = exp_spec
                        .parent()
                        .and_then(|p| p.parent())
                        .filter(|&n| tsrs_ast::is_export_declaration(n))
                    {
                        if export_decl.as_export_declaration().module_specifier().is_some() {
                            continue;
                        }
                        if es.is_type_only() || export_decl.as_export_declaration().is_type_only() {
                            continue;
                        }
                        let orig_name = es.property_name().unwrap_or_else(|| es.name()).text();
                        if let Some(local_sym) = file.locals().and_then(|loc| (*loc).get(orig_name))
                        {
                            if !local_sym.flags().intersects(SymbolFlags::Alias) {
                                if let Some(val_decl) = local_sym.value_declaration()
                                    && tsrs_ast::get_source_file_of_node(val_decl) == Some(file)
                                {
                                    export_set.insert(val_decl);
                                }
                            } else {
                                can_resolve_without_checker = false;
                                break;
                            }
                        }
                    } else {
                        can_resolve_without_checker = false;
                        break;
                    }
                } else {
                    can_resolve_without_checker = false;
                    break;
                }
            }
        }
        if can_resolve_without_checker {
            self.local_exports_cache
                .write()
                .unwrap()
                .insert(sf_id, export_set.clone());
            return export_set;
        }
        export_set.clear();

        if let Some(sf_symbol) = self.checker_symbol_at_location(file.as_node()) {
            if let Some(exports_table) = sf_symbol.exports() {
                for exported_symbol in exports_table.values() {
                    let unwrapped = if exported_symbol.flags().intersects(SymbolFlags::Alias) {
                        self.checker_unwrap_aliases(Some(file.as_node()), exported_symbol)
                    } else {
                        Some(exported_symbol)
                    };
                    if let Some(sym) = unwrapped
                        && let Some(val_decl) = sym.value_declaration()
                        && tsrs_ast::get_source_file_of_node(val_decl) == Some(file)
                    {
                        export_set.insert(val_decl);
                    }
                }
            }
        } else if !self.has_checker() {
            // Syntactic fallback for `export { Foo }` and `export default Foo`.
            for &stmt in file.statements.nodes() {
                if tsrs_ast::is_export_declaration(stmt)
                    && stmt.as_export_declaration().module_specifier().is_none()
                    && let Some(clause) = stmt.as_export_declaration().export_clause()
                    && clause.kind() == Kind::NamedExports
                {
                    for &elem in clause.as_named_exports().elements().nodes() {
                        if tsrs_ast::is_export_specifier(elem) {
                            let spec = elem.as_export_specifier();
                            let local_name =
                                spec.property_name().unwrap_or_else(|| spec.name()).text();
                            if let Some(SyntacticDeclMatch::Value(decl)) =
                                find_syntactic_local_decl(file, &[local_name.to_string()])
                            {
                                export_set.insert(decl);
                            }
                        }
                    }
                } else if tsrs_ast::is_export_assignment(stmt) {
                    let expr = stmt.as_export_assignment().expression();
                    if tsrs_ast::is_identifier(expr)
                        && let Some(SyntacticDeclMatch::Value(decl)) =
                            find_syntactic_local_decl(file, &[expr.text().to_string()])
                    {
                        export_set.insert(decl);
                    }
                }
            }
        }

        self.local_exports_cache
            .write()
            .unwrap()
            .insert(sf_id, export_set.clone());
        export_set
    }
}

impl TypeScriptReflectionHost<'static, CheckerBackend<'static>> {
    /// Creates a [`TypeScriptReflectionHost`] directly from a `'static` [`Program`],
    /// acquiring a [`CheckerHandle`] and indexing the program's [`SourceFile`]s.
    pub fn from_program(program: &'static Program) -> Self {
        Self::from_program_with_options(program, false, false)
    }

    /// Creates a [`TypeScriptReflectionHost`] from a `'static` [`Program`] with explicit flags.
    pub fn from_program_with_options(
        program: &'static Program,
        is_local_compilation: bool,
        skip_private_value_declaration_types: bool,
    ) -> Self {
        let mut source_files = FxHashMap::default();
        for &sf in program.get_source_files() {
            source_files.insert(sf.file_name().to_string(), sf);
        }
        Self {
            backend: CheckerBackend::Program(program),
            source_files: Arc::new(source_files),
            is_local_compilation,
            skip_private_value_declaration_types,
            checkers_ready: Arc::new((
                std::sync::atomic::AtomicBool::new(false),
                std::sync::Mutex::new(()),
            )),
            local_exports_cache: Arc::new(RwLock::new(FxHashMap::default())),
            module_export_cache: Arc::new(RwLock::new(FxHashMap::default())),
            module_exports_map_cache: Arc::new(RwLock::new(FxHashMap::default())),
            _marker: PhantomData,
        }
    }

    /// Creates a syntactic-only [`TypeScriptReflectionHost`] over pre-parsed [`SourceFile`]s
    /// (e.g. produced directly by `tsrs_parser::parse_source_file`).
    pub fn from_source_files(files: impl IntoIterator<Item = P<SourceFile>>) -> Self {
        Self::from_source_files_with_options(files, false)
    }

    /// Creates a syntactic-only [`TypeScriptReflectionHost`] with `is_local_compilation` configured.
    pub fn from_source_files_with_options(
        files: impl IntoIterator<Item = P<SourceFile>>,
        is_local_compilation: bool,
    ) -> Self {
        let mut source_files = FxHashMap::default();
        for sf in files {
            tsrs_binder::bind_source_file(sf);
            source_files.insert(sf.file_name().to_string(), sf);
        }
        Self {
            backend: CheckerBackend::Syntactic,
            source_files: Arc::new(source_files),
            is_local_compilation,
            skip_private_value_declaration_types: false,
            checkers_ready: Arc::new((
                std::sync::atomic::AtomicBool::new(true),
                std::sync::Mutex::new(()),
            )),
            local_exports_cache: Arc::new(RwLock::new(FxHashMap::default())),
            module_export_cache: Arc::new(RwLock::new(FxHashMap::default())),
            module_exports_map_cache: Arc::new(RwLock::new(FxHashMap::default())),
            _marker: PhantomData,
        }
    }

    /// Creates an empty syntactic-only [`TypeScriptReflectionHost`].
    pub fn syntactic() -> Self {
        Self::from_source_files(std::iter::empty())
    }
}

impl<B: ReflectionBackend> ReflectionHost for TypeScriptReflectionHost<'_, B> {
    fn get_decorators_of_declaration(&self, declaration: DeclarationNode) -> Option<Vec<Decorator>> {
        let mut raw_decorators = declaration.decorators();
        if raw_decorators.is_empty() && declaration.kind() == Kind::VariableDeclaration
            && let Some(init) = declaration.as_variable_declaration().initializer() {
                let rhs = tsrs_ast::get_right_most_assigned_expression(init);
                if rhs.kind() == Kind::ClassExpression {
                    raw_decorators = rhs.decorators();
                }
            }
        if raw_decorators.is_empty() {
            return None;
        }
        let reflected: Vec<Decorator> = raw_decorators
            .into_iter()
            .filter_map(|dec| self.reflect_decorator(dec))
            .collect();
        (!reflected.is_empty()).then_some(reflected)
    }

    fn get_members_of_class(&self, clazz: &ClassDeclaration) -> Vec<ClassMember> {
        let class_node = cast_declaration_to_class_or_die(clazz);
        class_node
            .members()
            .iter()
            .filter_map(|&member| {
                let mut reflected = reflect_class_member(member)?;
                reflected.decorators = self.get_decorators_of_declaration(member);
                Some(reflected)
            })
            .collect()
    }

    fn get_constructor_parameters(&self, clazz: &ClassDeclaration) -> Option<Vec<CtorParameter>> {
        let class_node = cast_declaration_to_class_or_die(clazz);
        let is_declaration_file = tsrs_ast::get_source_file_of_node(class_node)
            .is_some_and(|sf| sf.is_declaration_file.get());

        // For non-declaration files, select the constructor implementation (with a `body`)
        // rather than overload signatures; for `.d.ts` files, select the first constructor.
        let ctor = class_node.members().iter().copied().find(|&member| {
            tsrs_ast::is_constructor_declaration(member)
                && (is_declaration_file || member.body().is_some())
        })?;

        let params = ctor
            .parameters()
            .iter()
            .map(|&param_node| {
                let name_node = param_node.as_parameter_declaration().name();
                let name = parameter_name(name_node);
                let decorators = self.get_decorators_of_declaration(param_node);

                let original_type_node = param_node.type_node();
                let mut effective_type_node = original_type_node;

                // Unwrap simple nullable union types like `foo: Foo | null` into `Foo`.
                if let Some(tn) = effective_type_node
                    && tsrs_ast::is_union_type_node(tn)
                {
                    let non_null_types: Vec<P<Node>> = tn
                        .as_union_type_node()
                        .types()
                        .nodes()
                        .iter()
                        .copied()
                        .filter(|&child| !is_null_type_node(child))
                        .collect();
                    if non_null_types.len() == 1 {
                        effective_type_node = Some(non_null_types[0]);
                    }
                }

                let type_value_reference = if let Some(fast) =
                    self.try_type_to_value_zero_checker(effective_type_node)
                {
                    fast
                } else if self.has_checker() {
                    self.with_checker_for_node(param_node, |checker| {
                        type_to_value(effective_type_node, checker, self.is_local_compilation)
                    })
                    .unwrap()
                } else {
                    type_to_value_syntactic(
                        effective_type_node,
                        &self.source_files,
                        self.is_local_compilation,
                    )
                };

                CtorParameter {
                    name,
                    name_node,
                    type_value_reference,
                    type_node: original_type_node,
                    decorators,
                }
            })
            .collect();

        Some(params)
    }

    fn get_definition_of_function(&self, node: P<Node>) -> Option<FunctionDefinition> {
        if !tsrs_ast::is_function_declaration(node)
            && !tsrs_ast::is_method_declaration(node)
            && !tsrs_ast::is_function_expression(node)
            && !tsrs_ast::is_arrow_function(node)
        {
            return None;
        }

        let body = node.body().map(|body_node| {
            if tsrs_ast::is_block(body_node) {
                body_node.statements().to_vec()
            } else {
                let factory = NodeFactory::default();
                let ret = factory.new_return_statement(Some(body_node));
                ret.set_parent(Some(node));
                vec![ret]
            }
        });

        let signature_count = if matches!(node.kind(), Kind::ArrowFunction | Kind::FunctionExpression)
        {
            1
        } else {
            let syn_count = syntactic_signature_count(node);
            if syn_count == 1
                && node
                    .symbol()
                    .is_some_and(|sym| sym.declarations().len() == 1)
            {
                1
            } else {
                self.checker_call_signature_count(node)
                    .unwrap_or(syn_count)
            }
        };

        let type_parameters = node
            .type_parameter_list()
            .map(|list| list.nodes().to_vec());

        let parameters = node
            .parameters()
            .iter()
            .map(|&param| {
                let name = parameter_name(param.as_parameter_declaration().name());
                let initializer = param.initializer();
                let type_node = param.type_node();
                Parameter {
                    name,
                    node: param,
                    initializer,
                    type_node,
                }
            })
            .collect();

        Some(FunctionDefinition {
            node,
            body,
            parameters,
            type_parameters,
            signature_count,
        })
    }

    fn get_import_of_identifier(&self, id: P<Node>) -> Option<Import> {
        if !tsrs_ast::is_identifier(id) {
            return None;
        }
        if let Some(direct) = self.get_direct_import_of_identifier(id) {
            return Some(direct);
        }
        let parent = id.parent()?;
        if tsrs_ast::is_qualified_name(parent) && parent.as_qualified_name().right() == id {
            self.get_import_of_namespaced_identifier(id, get_qualified_name_root(parent))
        } else if tsrs_ast::is_property_access_expression(parent)
            && parent.as_property_access_expression().name() == id
        {
            self.get_import_of_namespaced_identifier(id, get_far_left_identifier(parent))
        } else {
            None
        }
    }

    fn get_declaration_of_identifier(&self, id: P<Node>) -> Option<Declaration> {
        if !tsrs_ast::is_identifier(id) {
            return None;
        }
        if let Some(fast_decl) = self.try_get_declaration_zero_checker(id) {
            return Some(fast_decl);
        }
        if let Some(symbol) = self.checker_symbol_at_location(id)
            && let Some(decl) = self.get_declaration_of_symbol(symbol, Some(id)) {
                return Some(decl);
            }
        if !self.has_checker() || !self.source_files.is_empty() {
            // Only fall back syntactically when no Checker is attached.
            if !self.has_checker() {
                return self.get_declaration_of_identifier_syntactic(id);
            }
        }
        None
    }

    fn get_exports_of_module(&self, node: P<Node>) -> Option<IndexMap<String, Declaration>> {
        assert!(
            tsrs_ast::is_source_file(node),
            "get_exports_of_module() called on non-SourceFile in TS code"
        );

        let sf_id = tsrs_ast::get_node_id(node);
        if let Some(cached) = self.module_exports_map_cache.read().unwrap().get(&sf_id) {
            return cached.clone();
        }

        let sf = node.as_source_file_p();
        if let Some(program) = self.backend.as_program()
            && !self.skip_private_value_declaration_types
            && !sf
                .statements()
                .nodes()
                .iter()
                .any(|&s| is_non_global_module_decl(s) || s.kind() == Kind::ExportAssignment)
        {
            if sf.symbol().is_none() {
                tsrs_binder::bind_source_file(sf);
            }
            if let Some(sf_sym) = sf.symbol()
                && let Some(exports_table) = sf_sym.exports()
            {
                let has_wildcard_reexport = sf.statements().nodes().iter().any(|&s| {
                    tsrs_ast::is_export_declaration(s)
                        && s.as_export_declaration().export_clause().is_none()
                        && !s.as_export_declaration().is_type_only()
                });
                if !has_wildcard_reexport {
                    let mut fast_map = IndexMap::with_capacity(exports_table.len());
                    let mut all_ok = true;
                    for export_symbol in exports_table.values() {
                        let name = export_symbol.name();
                        if let Some((decl_node, _, via_ext_mod)) =
                            self.resolve_module_export_zero_checker(program, sf, name, 0)
                        {
                            fast_map.insert(
                                name.to_string(),
                                Declaration {
                                    node: decl_node,
                                    via_module: via_ext_mod.map(ViaModule::Module),
                                    identity: None,
                                },
                            );
                        } else {
                            all_ok = false;
                            break;
                        }
                    }
                    if all_ok {
                        let out = Some(fast_map);
                        self.module_exports_map_cache
                            .write()
                            .unwrap()
                            .insert(sf_id, out.clone());
                        return out;
                    }
                }
            }
        }

        if self.has_checker() {
            let symbol = self.checker_symbol_at_location(node)?;
            let exports = self.checker_exports_of_module(node, symbol)?;
            let mut map = IndexMap::new();
            for export_symbol in exports {
                if let Some(decl) = self.get_declaration_of_symbol(export_symbol, None) {
                    map.insert(export_symbol.name().to_string(), decl);
                }
            }
            let out = Some(map);
            self.module_exports_map_cache
                .write()
                .unwrap()
                .insert(sf_id, out.clone());
            return out;
        }

        // Syntactic fallback when running without a Checker.
        if !tsrs_ast::is_external_or_common_js_module(sf) {
            self.module_exports_map_cache
                .write()
                .unwrap()
                .insert(sf_id, None);
            return None;
        }
        let out = Some(collect_syntactic_exports_of_source_file(sf, &self.source_files));
        self.module_exports_map_cache
            .write()
            .unwrap()
            .insert(sf_id, out.clone());
        out
    }

    fn is_class(&self, node: P<Node>) -> bool {
        is_named_class_declaration(node) || ClassDeclaration::try_from_node(node).is_some()
    }

    fn has_base_class(&self, clazz: &ClassDeclaration) -> bool {
        self.get_base_class_expression(clazz).is_some()
    }

    fn get_base_class_expression(&self, clazz: &ClassDeclaration) -> Option<P<Node>> {
        let class_node = clazz.class_like_node()?;
        let extends_elem = tsrs_ast::get_class_extends_heritage_element(class_node)?;
        if tsrs_ast::is_expression_with_type_arguments(extends_elem) {
            Some(extends_elem.as_expression_with_type_arguments().expression())
        } else {
            extends_elem.expression()
        }
    }

    fn get_generic_arity_of_class(&self, clazz: &ClassDeclaration) -> Option<usize> {
        let class_node = clazz.class_like_node()?;
        Some(class_node.type_parameters().len())
    }

    fn get_variable_value(&self, declaration: P<Node>) -> Option<P<Node>> {
        if !tsrs_ast::is_variable_declaration(declaration) {
            return None;
        }
        declaration.as_variable_declaration().initializer()
    }

    fn is_statically_exported(&self, decl: P<Node>) -> bool {
        let mut top_level = decl;
        if tsrs_ast::is_variable_declaration(decl)
            && let Some(parent) = decl.parent()
            && tsrs_ast::is_variable_declaration_list(parent)
            && let Some(grand_parent) = parent.parent()
        {
            top_level = grand_parent;
        }

        if tsrs_ast::has_syntactic_modifier(top_level, ModifierFlags::Export) {
            return true;
        }

        let Some(parent) = top_level.parent() else {
            return false;
        };
        if !tsrs_ast::is_source_file(parent) {
            return false;
        }

        let Some(sf) = tsrs_ast::get_source_file_of_node(decl) else {
            return false;
        };
        let local_exports = self.get_local_exported_declarations_of_source_file(sf);
        local_exports.contains(&decl)
    }

    fn get_adjacent_name_of_class(&self, clazz: &ClassDeclaration) -> P<Node> {
        if let Some(class_like) = clazz.class_like_node()
            && let Some(inner_name) = class_like.name().filter(|&n| tsrs_ast::is_identifier(n))
        {
            return inner_name;
        }
        clazz.name_node
    }
}

/// Error returned when [`reflect_type_entity_to_declaration`] cannot resolve a `ts.EntityName`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct TypeEntityToDeclarationError {
    pub message: String,
}

impl TypeEntityToDeclarationError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Result of [`reflect_type_entity_to_declaration`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflectedTypeEntity {
    pub node: DeclarationNode,
    pub from: Option<String>,
}

/// Resolves a `ts.EntityName` (`Identifier` or `QualifiedName`) to its underlying declaration
/// and originating namespace import module specifier (if qualified via `import * as ns`).
pub fn reflect_type_entity_to_declaration(
    type_entity: P<Node>,
    checker: &mut Checker,
) -> Result<ReflectedTypeEntity, TypeEntityToDeclarationError> {
    if !tsrs_ast::is_source_file(type_entity) && type_entity.parent().is_none() {
        return Err(TypeEntityToDeclarationError::new(
            "Cannot resolve unparented type entity to symbol",
        ));
    }

    let Some(mut real_symbol) = checker.get_symbol_at_location_exported(type_entity) else {
        return Err(TypeEntityToDeclarationError::new(
            "Cannot resolve type entity to symbol",
        ));
    };
    if checker.is_unknown_symbol(real_symbol) {
        return Err(TypeEntityToDeclarationError::new(
            "Cannot resolve type entity to symbol",
        ));
    }

    while real_symbol.flags().intersects(SymbolFlags::Alias) {
        let next = checker.get_aliased_symbol(real_symbol);
        if next == real_symbol || checker.is_unknown_symbol(next) {
            break;
        }
        real_symbol = next;
    }

    let node = if let Some(val_decl) = real_symbol.value_declaration() {
        val_decl
    } else if real_symbol.declarations().len() == 1 {
        real_symbol.declarations()[0]
    } else {
        return Err(TypeEntityToDeclarationError::new(
            "Cannot resolve type entity symbol to declaration",
        ));
    };

    if tsrs_ast::is_qualified_name(type_entity) {
        let left = type_entity.as_qualified_name().left();
        if !tsrs_ast::is_identifier(left) {
            return Err(TypeEntityToDeclarationError::new(
                "Cannot handle qualified name with non-identifier lhs",
            ));
        }
        let Some(lhs_symbol) = checker.get_symbol_at_location_exported(left) else {
            return Err(TypeEntityToDeclarationError::new(
                "Cannot resolve qualified type entity lhs to symbol",
            ));
        };
        if lhs_symbol.declarations().len() != 1 {
            return Err(TypeEntityToDeclarationError::new(
                "Cannot resolve qualified type entity lhs to symbol",
            ));
        }
        let decl = lhs_symbol.declarations()[0];
        if tsrs_ast::is_namespace_import(decl) {
            let import_decl = decl
                .parent()
                .and_then(|clause| clause.parent())
                .filter(|&n| tsrs_ast::is_import_declaration(n))
                .ok_or_else(|| {
                    TypeEntityToDeclarationError::new("Namespace import missing ImportDeclaration")
                })?;
            let spec = import_decl.as_import_declaration().module_specifier();
            if !tsrs_ast::is_string_literal(spec) {
                return Err(TypeEntityToDeclarationError::new(
                    "Module specifier is not a string",
                ));
            }
            Ok(ReflectedTypeEntity {
                node,
                from: Some(spec.text().to_string()),
            })
        } else if tsrs_ast::is_module_declaration(decl) {
            Ok(ReflectedTypeEntity { node, from: None })
        } else {
            Err(TypeEntityToDeclarationError::new("Unknown import type?"))
        }
    } else {
        Ok(ReflectedTypeEntity { node, from: None })
    }
}

/// Returns the string name of `decl` if it has an `Identifier` name.
pub fn reflect_name_of_declaration(decl: DeclarationNode) -> Option<&'static str> {
    let id = reflect_identifier_of_declaration(decl)?;
    let text = id.text();
    (!text.is_empty()).then_some(text)
}

/// Returns the `Identifier` naming a `ClassDeclaration`, `FunctionDeclaration`, or `VariableDeclaration`.
pub fn reflect_identifier_of_declaration(decl: DeclarationNode) -> Option<P<Node>> {
    if tsrs_ast::is_class_declaration(decl) || tsrs_ast::is_function_declaration(decl) {
        decl.name().filter(|&n| tsrs_ast::is_identifier(n))
    } else if tsrs_ast::is_variable_declaration(decl) {
        let name = decl.as_variable_declaration().name();
        tsrs_ast::is_identifier(name).then_some(name)
    } else {
        None
    }
}

/// A non-static [`ClassMember`] paired with matching [`Decorator`]s from [`filter_to_members_with_decorator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecoratedClassMember {
    pub member: ClassMember,
    pub decorators: Vec<Decorator>,
}

/// Filters non-static class members to those decorated with `name` (optionally imported from `module`).
pub fn filter_to_members_with_decorator(
    members: &[ClassMember],
    name: &str,
    module: Option<&str>,
) -> Vec<DecoratedClassMember> {
    members
        .iter()
        .filter(|member| !member.is_static)
        .filter_map(|member| {
            let decs = member.decorators.as_ref()?;
            let matched: Vec<Decorator> = decs
                .iter()
                .filter(|dec| {
                    if let Some(imp) = &dec.import {
                        imp.name == name && module.is_none_or(|m| imp.from == m)
                    } else {
                        dec.name == name && module.is_none()
                    }
                })
                .cloned()
                .collect();
            (!matched.is_empty()).then(|| DecoratedClassMember {
                member: member.clone(),
                decorators: matched,
            })
        })
        .collect()
}

/// Reflects a single `ClassElement` syntactically (excluding decorator import resolution).
pub fn reflect_class_member(node: P<Node>) -> Option<ClassMember> {
    let (kind, value) = match node.kind() {
        Kind::PropertyDeclaration => (ClassMemberKind::Property, node.initializer()),
        Kind::GetAccessor => (ClassMemberKind::Getter, None),
        Kind::SetAccessor => (ClassMemberKind::Setter, None),
        Kind::MethodDeclaration => (ClassMemberKind::Method, None),
        Kind::Constructor => (ClassMemberKind::Constructor, None),
        _ => return None,
    };

    let (name, name_node) = if tsrs_ast::is_constructor_declaration(node) {
        ("constructor".to_string(), None)
    } else {
        let member_name = node.name()?;
        match member_name.kind() {
            Kind::Identifier | Kind::StringLiteral | Kind::PrivateIdentifier => {
                (member_name.text().to_string(), Some(member_name))
            }
            _ => return None,
        }
    };

    let (access_level, is_static) = extract_modifiers_of_member(node);

    Some(ClassMember {
        node: Some(node),
        implementation: Some(node),
        kind,
        type_node: node.type_node(),
        access_level,
        name,
        name_node,
        value,
        is_static,
        decorators: None,
    })
}

/// Finds the first member in `members` matching `name` and `is_static`.
pub fn find_member<'a>(
    members: &'a [ClassMember],
    name: &str,
    is_static: bool,
) -> Option<&'a ClassMember> {
    members
        .iter()
        .find(|member| member.is_static == is_static && member.name == name)
}

/// Reflects static key-value properties of an `ObjectLiteralExpression` into an ordered map.
pub fn reflect_object_literal(node: P<Node>) -> IndexMap<String, P<Node>> {
    let mut map = IndexMap::new();
    if !tsrs_ast::is_object_literal_expression(node) {
        return map;
    }
    for &prop in node.as_object_literal_expression().properties().nodes() {
        if tsrs_ast::is_property_assignment(prop) {
            let pa = prop.as_property_assignment();
            if let Some(name) = property_name_to_string(pa.name()) {
                map.insert(name.to_string(), pa.initializer());
            }
        } else if tsrs_ast::is_shorthand_property_assignment(prop) {
            let spa = prop.as_shorthand_property_assignment();
            let name_node = spa.name();
            map.insert(name_node.text().to_string(), name_node);
        }
    }
    map
}

/// Returns the closest ancestor `ImportDeclaration` of `node`, stopping at `SourceFile`.
pub fn get_containing_import_declaration(node: P<Node>) -> Option<P<Node>> {
    let mut parent = node.parent();
    while let Some(p) = parent {
        if tsrs_ast::is_source_file(p) {
            break;
        }
        if tsrs_ast::is_import_declaration(p) {
            return Some(p);
        }
        parent = p.parent();
    }
    None
}

fn extract_modifiers_of_member(node: P<Node>) -> (ClassMemberAccessLevel, bool) {
    let mut is_static = false;
    let mut is_readonly = false;
    let mut access_level = ClassMemberAccessLevel::PublicWritable;

    for &modifier in node.modifier_nodes() {
        match modifier.kind() {
            Kind::StaticKeyword => is_static = true,
            Kind::PrivateKeyword => access_level = ClassMemberAccessLevel::Private,
            Kind::ProtectedKeyword => access_level = ClassMemberAccessLevel::Protected,
            Kind::ReadonlyKeyword => is_readonly = true,
            _ => {}
        }
    }

    if is_readonly && access_level == ClassMemberAccessLevel::PublicWritable {
        access_level = ClassMemberAccessLevel::PublicReadonly;
    }
    if node.name().is_some_and(tsrs_ast::is_private_identifier) {
        access_level = ClassMemberAccessLevel::EcmaScriptPrivate;
    }

    (access_level, is_static)
}

fn cast_declaration_to_class_or_die(clazz: &ClassDeclaration) -> P<Node> {
    clazz.class_like_node().unwrap_or_else(|| {
        panic!(
            "Reflecting on a {:?} instead of a ClassDeclaration.",
            clazz.node.kind()
        )
    })
}

#[inline]
fn parameter_name(name_node: P<Node>) -> Option<String> {
    tsrs_ast::is_identifier(name_node).then(|| name_node.text().to_string())
}

#[inline]
fn property_name_to_string(node: P<Node>) -> Option<&'static str> {
    matches!(
        node.kind(),
        Kind::Identifier | Kind::StringLiteral | Kind::NumericLiteral
    )
    .then(|| node.text())
}

#[inline]
fn is_null_type_node(node: P<Node>) -> bool {
    node.kind() == Kind::NullKeyword
        || (tsrs_ast::is_literal_type_node(node)
            && node.as_literal_type_node().literal().kind() == Kind::NullKeyword)
}

fn get_qualified_name_root(mut qualified_name: P<Node>) -> Option<P<Node>> {
    while tsrs_ast::is_qualified_name(qualified_name.as_qualified_name().left()) {
        qualified_name = qualified_name.as_qualified_name().left();
    }
    let left = qualified_name.as_qualified_name().left();
    tsrs_ast::is_identifier(left).then_some(left)
}

fn get_far_left_identifier(mut property_access: P<Node>) -> Option<P<Node>> {
    while tsrs_ast::is_property_access_expression(
        property_access.as_property_access_expression().expression(),
    ) {
        property_access = property_access.as_property_access_expression().expression();
    }
    let expr = property_access.as_property_access_expression().expression();
    tsrs_ast::is_identifier(expr).then_some(expr)
}

fn get_exported_name(decl: P<Node>, original_id: P<Node>) -> String {
    if tsrs_ast::is_import_specifier(decl) {
        let spec = decl.as_import_specifier();
        spec.property_name()
            .unwrap_or_else(|| spec.name())
            .text()
            .to_string()
    } else {
        original_id.text().to_string()
    }
}

fn compute_via_module(
    declaration: P<Node>,
    original_id: Option<P<Node>>,
    import_info: Option<&Import>,
) -> Option<ViaModule> {
    if import_info.is_none()
        && let Some(orig_id) = original_id
    {
        let decl_sf = tsrs_ast::get_source_file_of_node(declaration);
        let orig_sf = tsrs_ast::get_source_file_of_node(orig_id);
        if decl_sf.is_some() && orig_sf.is_some() && decl_sf != orig_sf {
            return Some(ViaModule::Ambient);
        }
    }

    if let Some(imp) = import_info {
        if !imp.from.is_empty() && !imp.from.starts_with('.') {
            return Some(ViaModule::Module(imp.from.clone()));
        }
        if imp.from.starts_with('.')
            && let Some(decl_sf) = tsrs_ast::get_source_file_of_node(declaration)
            && decl_sf.is_declaration_file()
            && decl_sf.file_name().replace('\\', "/").contains("/node_modules/")
            && original_id
                .and_then(tsrs_ast::get_source_file_of_node)
                .is_none_or(|orig_sf| {
                    !orig_sf.is_declaration_file()
                        && !orig_sf.file_name().replace('\\', "/").contains("/node_modules/")
                })
            && let Some(inferred_pkg) =
                crate::imports::emitter::infer_package_specifier_from_node_modules_dts(
                    decl_sf.file_name(),
                )
        {
            return Some(ViaModule::Module(inferred_pkg));
        }
    }

    None
}

fn syntactic_signature_count(node: P<Node>) -> usize {
    match node.kind() {
        Kind::FunctionDeclaration => {
            let Some(name) = node.name().filter(|&n| tsrs_ast::is_identifier(n)) else {
                return 1;
            };
            let Some(parent) = node.parent().filter(|&p| p.can_have_statements()) else {
                return 1;
            };
            let overloads = parent
                .statements()
                .iter()
                .filter(|&&stmt| {
                    tsrs_ast::is_function_declaration(stmt)
                        && stmt.body().is_none()
                        && stmt.name().is_some_and(|n| n.text() == name.text())
                })
                .count();
            overloads.max(1)
        }
        Kind::MethodDeclaration => {
            let Some(name) = node.name().and_then(property_name_to_string) else {
                return 1;
            };
            let Some(parent) = node.parent().filter(|&p| tsrs_ast::is_class_like(p)) else {
                return 1;
            };
            let is_static = tsrs_ast::has_static_modifier(node);
            let overloads = parent
                .members()
                .iter()
                .filter(|&&m| {
                    tsrs_ast::is_method_declaration(m)
                        && m.body().is_none()
                        && tsrs_ast::has_static_modifier(m) == is_static
                        && m.name().and_then(property_name_to_string) == Some(name)
                })
                .count();
            overloads.max(1)
        }
        _ => 1,
    }
}

fn is_shadowed_locally(id: P<Node>, name: &str) -> bool {
    find_enclosing_scoped_declaration(id, name).is_some()
}

fn has_enclosing_type_parameter_in_scope(start: P<Node>, name: &str) -> bool {
    let mut current = start.parent();
    while let Some(node) = current {
        if tsrs_ast::is_source_file(node) {
            break;
        }
        let can_have_type_params = matches!(
            node.kind(),
            Kind::ClassDeclaration
                | Kind::ClassExpression
                | Kind::InterfaceDeclaration
                | Kind::TypeAliasDeclaration
                | Kind::JSTypeAliasDeclaration
        ) || tsrs_ast::is_function_like_declaration(node);
        if can_have_type_params
            && let Some(list) = node.type_parameter_list()
        {
            for &tp in list.nodes() {
                if tp.name().is_some_and(|n| n.text() == name) {
                    return true;
                }
            }
        }
        current = node.parent();
    }
    false
}

fn find_enclosing_scoped_declaration(start: P<Node>, name: &str) -> Option<P<Node>> {
    let mut current = start.parent();
    while let Some(node) = current {
        if tsrs_ast::is_source_file(node) {
            break;
        }
        if tsrs_ast::is_function_like_declaration(node) {
            for &param in node.parameters() {
                let pname = param.as_parameter_declaration().name();
                if tsrs_ast::is_identifier(pname) && pname.text() == name {
                    return Some(param);
                }
            }
        }
        if node.kind() == Kind::Block || node.kind() == Kind::ModuleBlock {
            for &stmt in node.statements() {
                match stmt.kind() {
                    Kind::ClassDeclaration | Kind::FunctionDeclaration | Kind::EnumDeclaration => {
                        if stmt.name().is_some_and(|n| n.text() == name) {
                            return Some(stmt);
                        }
                    }
                    Kind::VariableStatement => {
                        let list = stmt.as_variable_statement().declaration_list();
                        for &decl in list.as_variable_declaration_list().declarations().nodes() {
                            if decl
                                .name()
                                .is_some_and(|n| tsrs_ast::is_identifier(n) && n.text() == name)
                            {
                                return Some(decl);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        current = node.parent();
    }
    None
}

fn collect_syntactic_exports_of_source_file(
    sf: P<SourceFile>,
    source_files: &FxHashMap<String, P<SourceFile>>,
) -> IndexMap<String, Declaration> {
    let mut exports = IndexMap::new();

    for &stmt in sf.statements.nodes() {
        if tsrs_ast::has_syntactic_modifier(stmt, ModifierFlags::Export) {
            if tsrs_ast::has_syntactic_modifier(stmt, ModifierFlags::Default) {
                exports.insert(
                    "default".to_string(),
                    Declaration {
                        node: stmt,
                        via_module: None,
                        identity: None,
                    },
                );
                continue;
            }
            match stmt.kind() {
                Kind::ClassDeclaration
                | Kind::FunctionDeclaration
                | Kind::InterfaceDeclaration
                | Kind::TypeAliasDeclaration
                | Kind::EnumDeclaration => {
                    if let Some(name) = stmt.name().filter(|&n| tsrs_ast::is_identifier(n)) {
                        exports.insert(
                            name.text().to_string(),
                            Declaration {
                                node: stmt,
                                via_module: None,
                                identity: None,
                            },
                        );
                    }
                }
                Kind::VariableStatement => {
                    let list = stmt.as_variable_statement().declaration_list();
                    for &decl in list.as_variable_declaration_list().declarations().nodes() {
                        if let Some(name) = decl.name().filter(|&n| tsrs_ast::is_identifier(n)) {
                            exports.insert(
                                name.text().to_string(),
                                Declaration {
                                    node: decl,
                                    via_module: None,
                                    identity: None,
                                },
                            );
                        }
                    }
                }
                _ => {}
            }
        } else if tsrs_ast::is_export_declaration(stmt) {
            let export_decl = stmt.as_export_declaration();
            if let Some(clause) = export_decl.export_clause() {
                if clause.kind() == Kind::NamedExports {
                    for &elem in clause.as_named_exports().elements().nodes() {
                        if tsrs_ast::is_export_specifier(elem) {
                            let spec = elem.as_export_specifier();
                            let exported_as = spec.name().text().to_string();
                            let mut visited = FxHashSet::default();
                            if let Some(resolved) =
                                resolve_export_from_sf(sf, &exported_as, source_files, &mut visited)
                            {
                                exports.insert(
                                    exported_as,
                                    Declaration {
                                        node: resolved.node(),
                                        via_module: None,
                                        identity: None,
                                    },
                                );
                            }
                        }
                    }
                }
            } else if let Some(mod_spec) = export_decl
                .module_specifier()
                .filter(|&m| tsrs_ast::is_string_literal(m))
                && let Some(target_sf) = crate::reflection::type_to_value::resolve_module_in_map(
                    sf.file_name(),
                    mod_spec.text(),
                    source_files,
                )
            {
                let nested = collect_syntactic_exports_of_source_file(target_sf, source_files);
                for (name, decl) in nested {
                    if name != "default" {
                        exports.entry(name).or_insert(decl);
                    }
                }
            }
        } else if tsrs_ast::is_export_assignment(stmt)
            && !stmt.as_export_assignment().is_export_equals()
        {
            let expr = stmt.as_export_assignment().expression();
            let node = if tsrs_ast::is_identifier(expr)
                && let Some(found) = find_syntactic_local_decl(sf, &[expr.text().to_string()])
            {
                found.node()
            } else {
                stmt
            };
            exports.insert(
                "default".to_string(),
                Declaration {
                    node,
                    via_module: None,
                    identity: None,
                },
            );
        }
    }

    exports
}

#[inline]
pub(crate) fn is_non_global_module_decl(stmt: P<Node>) -> bool {
    stmt.kind() == Kind::ModuleDeclaration && !tsrs_ast::is_global_scope_augmentation(stmt)
}

/// Pure read-only lookup of a direct ES import on an already-bound `SourceFile`
/// (`Some(Some(imp))` = imported, `Some(None)` = definitely local/unimported, `None` = requires
/// `ReflectionHost` / `Checker`).
pub(crate) fn try_bound_direct_import_lookup(
    id: P<Node>,
    allow_bind_if_needed: bool,
) -> Option<Option<Import>> {
    let sf = tsrs_ast::get_source_file_of_node(id)?;
    if sf
        .statements()
        .nodes()
        .iter()
        .any(|&s| is_non_global_module_decl(s))
    {
        return None;
    }
    let is_member_rhs = id.parent().is_some_and(|p| {
        (p.kind() == Kind::PropertyAccessExpression
            && p.as_property_access_expression().name() == id)
            || (p.kind() == Kind::QualifiedName && p.as_qualified_name().right() == id)
            || (p.kind() == Kind::PropertyAssignment && p.as_property_assignment().name() == id)
            || (p.kind() == Kind::ImportSpecifier
                && p.as_import_specifier().property_name() == Some(id))
            || (p.kind() == Kind::ExportSpecifier
                && p.as_export_specifier().property_name().is_some()
                && p.as_export_specifier().name() == id)
    });
    if is_member_rhs || is_shadowed_locally(id, id.text()) {
        return Some(None);
    }
    if sf.symbol().is_none() {
        if !allow_bind_if_needed {
            let Some(binding) =
                crate::reflection::type_to_value::find_syntactic_import_binding(sf, id.text())
            else {
                return Some(None);
            };
            let Some(import_decl) = get_containing_import_declaration(binding) else {
                return Some(None);
            };
            let spec = import_decl.as_import_declaration().module_specifier();
            return Some(tsrs_ast::is_string_literal(spec).then(|| Import {
                name: get_exported_name(binding, id),
                from: spec.text().to_string(),
                node: import_decl,
            }));
        }
        tsrs_binder::bind_source_file(sf);
    }
    let locals = sf.locals()?;
    let Some(top_sym) = (*locals).get(id.text()) else {
        return Some(None);
    };
    if top_sym.declarations().len() != 1 {
        return Some(None);
    }
    let decl = top_sym.declarations()[0];
    let Some(import_decl) = get_containing_import_declaration(decl) else {
        return Some(None);
    };
    let spec = import_decl.as_import_declaration().module_specifier();
    Some(tsrs_ast::is_string_literal(spec).then(|| Import {
        name: get_exported_name(decl, id),
        from: spec.text().to_string(),
        node: import_decl,
    }))
}

fn try_bound_namespaced_import_lookup(
    id: P<Node>,
    namespace_identifier: P<Node>,
    allow_bind_if_needed: bool,
) -> Option<Option<Import>> {
    let sf = tsrs_ast::get_source_file_of_node(namespace_identifier)?;
    if sf
        .statements()
        .nodes()
        .iter()
        .any(|&s| is_non_global_module_decl(s))
    {
        return None;
    }
    if is_shadowed_locally(namespace_identifier, namespace_identifier.text()) {
        return Some(None);
    }
    if sf.symbol().is_none() {
        if !allow_bind_if_needed {
            return None;
        }
        tsrs_binder::bind_source_file(sf);
    }
    let locals = sf.locals()?;
    let Some(ns_sym) = (*locals).get(namespace_identifier.text()) else {
        return Some(None);
    };
    if ns_sym.declarations().len() != 1 {
        return Some(None);
    }
    let declaration = ns_sym.declarations()[0];
    if !tsrs_ast::is_namespace_import(declaration) {
        return Some(None);
    }
    let Some(import_declaration) = declaration.parent().and_then(|p| p.parent()) else {
        return Some(None);
    };
    if !tsrs_ast::is_import_declaration(import_declaration) {
        return Some(None);
    }
    let spec = import_declaration.as_import_declaration().module_specifier();
    Some(tsrs_ast::is_string_literal(spec).then(|| Import {
        name: id.text().to_string(),
        from: spec.text().to_string(),
        node: import_declaration,
    }))
}

pub(crate) fn can_resolve_bound_identifier_parallel(id: P<Node>) -> bool {
    if !tsrs_ast::is_identifier(id) {
        return false;
    }
    if id.parent().is_none() {
        return true;
    }
    if let Some(p) = id.parent() {
        if tsrs_ast::is_qualified_name(p) && p.as_qualified_name().right() == id {
            return get_qualified_name_root(p)
                .and_then(|ns| try_bound_namespaced_import_lookup(id, ns, false))
                .is_some();
        }
        if tsrs_ast::is_property_access_expression(p)
            && p.as_property_access_expression().name() == id
        {
            return get_far_left_identifier(p)
                .and_then(|ns| try_bound_namespaced_import_lookup(id, ns, false))
                .is_some();
        }
    }
    try_bound_direct_import_lookup(id, false).is_some()
}
