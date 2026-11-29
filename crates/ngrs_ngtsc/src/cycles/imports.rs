//! Cached program-local import graph (`ImportGraph`) for cycle detection.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/cycles/src/imports.ts`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

use indexmap::IndexSet;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Kind, Node, SourceFile, is_export_declaration, is_import_declaration, is_named_imports,
    is_source_file,
};
use tsrs_checker::Checker;
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

use crate::perf::{PerfPhase, PerfRecorder, noop_perf_recorder};

enum GraphBackend<'a> {
    Program(&'static Program),
    Borrowed(RefCell<&'a mut Checker>),
}

/// Cached directed graph of value imports and re-exports between local (non-`.d.ts`)
/// [`SourceFile`]s in a TypeScript [`Program`].
///
/// Mirrors `ImportGraph` in `@angular/compiler-cli/src/ngtsc/cycles/src/imports.ts`.
pub struct ImportGraph<'a> {
    backend: GraphBackend<'a>,
    perf: Arc<dyn PerfRecorder>,
    imports: RefCell<FxHashMap<P<SourceFile>, IndexSet<P<SourceFile>>>>,
}

impl<'a> ImportGraph<'a> {
    /// Creates an [`ImportGraph`] backed by a borrowed [`Checker`] and [`PerfRecorder`].
    pub fn new(checker: &'a mut Checker, perf: Arc<dyn PerfRecorder>) -> Self {
        Self {
            backend: GraphBackend::Borrowed(RefCell::new(checker)),
            perf,
            imports: RefCell::new(FxHashMap::default()),
        }
    }

    /// Creates an [`ImportGraph`] backed by a `tsrs_compiler::Program` and [`PerfRecorder`].
    ///
    /// Acquires `program.get_type_checker(...)` only transiently when scanning an uncached file and
    /// releases the lock before returning, preventing deadlocks with `TypeScriptReflectionHost`.
    pub fn from_program(program: &'static Program, perf: Arc<dyn PerfRecorder>) -> Self {
        Self {
            backend: GraphBackend::Program(program),
            perf,
            imports: RefCell::new(FxHashMap::default()),
        }
    }

    /// Creates an [`ImportGraph`] backed by `program` using [`noop_perf_recorder`].
    pub fn from_program_noop(program: &'static Program) -> Self {
        Self::from_program(program, noop_perf_recorder())
    }

    /// Lists the direct (non-transitive) local [`SourceFile`] imports of `sf`.
    ///
    /// Results are cached per [`SourceFile`].
    pub fn imports_of(&self, sf: P<SourceFile>) -> IndexSet<P<SourceFile>> {
        if let Some(cached) = self.imports.borrow().get(&sf).cloned() {
            return cached;
        }
        let scanned = self.scan_imports(sf);
        self.imports.borrow_mut().insert(sf, scanned.clone());
        scanned
    }

    /// Computes all transitive local [`SourceFile`] imports reachable from `sf` (excluding `sf`
    /// itself unless `sf` is part of a cycle that imports `sf`).
    pub fn transitive_imports_of(&self, sf: P<SourceFile>) -> IndexSet<P<SourceFile>> {
        let mut visited = IndexSet::new();
        let mut queue = VecDeque::new();

        for direct in self.imports_of(sf) {
            if visited.insert(direct) {
                queue.push_back(direct);
            }
        }

        while let Some(current) = queue.pop_front() {
            for next in self.imports_of(current) {
                if visited.insert(next) {
                    queue.push_back(next);
                }
            }
        }

        visited
    }

    /// Finds the shortest import path from `start` to `end` using breadth-first search, returning
    /// `None` if no path exists.
    ///
    /// Mirrors `ImportGraph.findPath(start, end)` in `cycles/src/imports.ts`.
    pub fn find_path(
        &self,
        start: P<SourceFile>,
        end: P<SourceFile>,
    ) -> Option<Vec<P<SourceFile>>> {
        if start == end {
            return Some(vec![start]);
        }

        // Store arena nodes as `(source_file, optional_parent_index)` inside a flat `Vec` for
        // zero-overhead parent backtracking.
        let mut nodes: Vec<(P<SourceFile>, Option<usize>)> = vec![(start, None)];
        let mut found: FxHashSet<P<SourceFile>> = FxHashSet::default();
        found.insert(start);
        let mut queue: VecDeque<usize> = VecDeque::from([0]);

        while let Some(curr_idx) = queue.pop_front() {
            let curr_sf = nodes[curr_idx].0;
            for imported_file in self.imports_of(curr_sf) {
                if found.insert(imported_file) {
                    let next_idx = nodes.len();
                    nodes.push((imported_file, Some(curr_idx)));
                    if imported_file == end {
                        return Some(reconstruct_path(&nodes, next_idx));
                    }
                    queue.push_back(next_idx);
                }
            }
        }

        None
    }

    /// Records a synthetic import edge `sf -> imported` not present in the original `Program` AST
    /// (ignored if `imported` is a `.d.ts` declaration file).
    pub fn add_synthetic_import(&self, sf: P<SourceFile>, imported: P<SourceFile>) {
        if is_local_file(imported) {
            // Ensure `sf`'s initial AST imports have been scanned before inserting `imported`.
            let _ = self.imports_of(sf);
            self.imports
                .borrow_mut()
                .entry(sf)
                .or_default()
                .insert(imported);
        }
    }

    fn scan_imports(&self, sf: P<SourceFile>) -> IndexSet<P<SourceFile>> {
        self.perf.in_phase(PerfPhase::CycleDetection, || {
            let mut imports = IndexSet::new();

            let mut candidate_specifiers: Vec<P<Node>> = Vec::new();
            for &stmt in sf.statements().nodes() {
                if is_import_declaration(stmt) {
                    let import_decl = stmt.as_import_declaration();
                    if let Some(clause) = import_decl.import_clause()
                        && is_type_only_import_clause(clause)
                    {
                        // Exclude type-only imports as they are always elided during emit.
                        continue;
                    }
                    candidate_specifiers.push(import_decl.module_specifier());
                } else if is_export_declaration(stmt) {
                    let export_decl = stmt.as_export_declaration();
                    if export_decl.is_type_only() {
                        continue;
                    }
                    if let Some(spec) = export_decl.module_specifier() {
                        candidate_specifiers.push(spec);
                    }
                }
            }

            if candidate_specifiers.is_empty() {
                return imports;
            }

            match &self.backend {
                GraphBackend::Program(program) => {
                    let mut unresolved_for_checker: Vec<P<Node>> = Vec::new();
                    for spec in candidate_specifiers {
                        if let Some(module_sf) = program
                            .get_resolved_module_from_module_specifier(sf, spec)
                            .filter(|m| m.is_resolved())
                            .and_then(|m| program.get_source_file(m.resolved_file_name))
                        {
                            if is_local_file(module_sf) {
                                imports.insert(module_sf);
                            }
                        } else {
                            unresolved_for_checker.push(spec);
                        }
                    }
                    if !unresolved_for_checker.is_empty() {
                        let mut checker = program.get_type_checker(&Context::default());
                        for spec in unresolved_for_checker {
                            if let Some(module_sf) = resolve_specifier_via_checker(&mut checker, spec)
                                && is_local_file(module_sf)
                            {
                                imports.insert(module_sf);
                            }
                        }
                    }
                }
                GraphBackend::Borrowed(cell) => {
                    let mut checker = cell.borrow_mut();
                    for spec in candidate_specifiers {
                        if let Some(module_sf) = resolve_specifier_via_checker(&mut checker, spec)
                            && is_local_file(module_sf)
                        {
                            imports.insert(module_sf);
                        }
                    }
                }
            }

            imports
        })
    }
}

fn resolve_specifier_via_checker(checker: &mut Checker, spec: P<Node>) -> Option<P<SourceFile>> {
    let symbol = checker.get_symbol_at_location_exported(spec)?;
    if checker.is_unknown_symbol(symbol) {
        return None;
    }
    let module_file = symbol.value_declaration()?;
    is_source_file(module_file).then(|| module_file.as_source_file_p())
}

#[inline]
fn is_local_file(sf: P<SourceFile>) -> bool {
    !sf.is_declaration_file()
}

fn is_type_only_import_clause(node: P<Node>) -> bool {
    let clause = node.as_import_clause();
    // `import type { foo } from '...'` or `import type Foo from '...'`
    if clause.phase_modifier() == Kind::TypeKeyword {
        return true;
    }

    // `import { type a, type b } from '...'` (only when there is no value default binding)
    if clause.name().is_none()
        && let Some(named_bindings) = clause.named_bindings()
        && is_named_imports(named_bindings)
    {
        return named_bindings
            .as_named_imports()
            .elements()
            .nodes()
            .iter()
            .all(|&spec| spec.as_import_specifier().is_type_only());
    }

    false
}

fn reconstruct_path(nodes: &[(P<SourceFile>, Option<usize>)], end_idx: usize) -> Vec<P<SourceFile>> {
    let mut path = Vec::new();
    let mut cursor = Some(end_idx);
    while let Some(idx) = cursor {
        path.push(nodes[idx].0);
        cursor = nodes[idx].1;
    }
    path.reverse();
    path
}
