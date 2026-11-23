//! Port of `@angular/compiler/src/typecheck/ops/context.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/context.ts`

use indexmap::IndexMap;

use crate::core::SchemaMetadata;
use crate::render3::view::t2_api::BoundTarget;

use crate::typecheck::api::{TcbDirectiveMetadata, TcbEnvironment, TcbPipeMetadata, TypeCheckId};
use crate::typecheck::oob::OutOfBandDiagnosticRecorder;
use crate::typecheck::schema::DomSchemaChecker;

use super::scope::ScopeStore;

/// Controls how generics for the component context class will be handled during TCB generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TcbGenericContextBehavior {
    UseEmitter,
    CopyClassNodes,
    FallbackToAny,
}

/// Overall generation context for a type check block.
pub struct Context<'a> {
    pub env: &'a mut dyn TcbEnvironment,
    pub dom_schema_checker: &'a mut dyn DomSchemaChecker,
    pub oob_recorder: &'a mut dyn OutOfBandDiagnosticRecorder,
    pub id: TypeCheckId,
    pub bound_target: &'a dyn BoundTarget<TcbDirectiveMetadata>,
    pipes: Option<&'a IndexMap<String, TcbPipeMetadata>>,
    pub schemas: &'a [SchemaMetadata],
    pub host_is_standalone: bool,
    pub host_preserve_whitespaces: bool,
    next_id: usize,
    pub(crate) scopes: ScopeStore,
}

impl<'a> Context<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        env: &'a mut dyn TcbEnvironment,
        dom_schema_checker: &'a mut dyn DomSchemaChecker,
        oob_recorder: &'a mut dyn OutOfBandDiagnosticRecorder,
        id: TypeCheckId,
        bound_target: &'a dyn BoundTarget<TcbDirectiveMetadata>,
        pipes: Option<&'a IndexMap<String, TcbPipeMetadata>>,
        schemas: &'a [SchemaMetadata],
        host_is_standalone: bool,
        host_preserve_whitespaces: bool,
    ) -> Self {
        Self {
            env,
            dom_schema_checker,
            oob_recorder,
            id,
            bound_target,
            pipes,
            schemas,
            host_is_standalone,
            host_preserve_whitespaces,
            next_id: 1,
            scopes: ScopeStore::default(),
        }
    }

    /// Allocates a new monotonically increasing variable identifier (`_t1`, `_t2`, ...).
    pub fn allocate_id(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("_t{id}")
    }

    /// Looks up pipe metadata by pipe name.
    pub fn get_pipe_by_name(&self, name: &str) -> Option<&TcbPipeMetadata> {
        self.pipes?.get(name)
    }
}
