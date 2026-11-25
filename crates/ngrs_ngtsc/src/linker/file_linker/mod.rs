//! File-level partial linker orchestration (`FileLinker`, `DeclarationScope`, `EmitScope`,
//! `LocalEmitScope`, `LinkerEnvironment`, `LinkerOptions`, `needs_linking`, `Translator`, and all
//! `partial_linkers`).
//!
//! Reference: `_submodules/angular/packages/compiler-cli/linker/src/file_linker/`

pub mod declaration_scope;
pub mod emit_scopes;
#[allow(clippy::module_inception)]
pub mod file_linker;
pub mod get_source_file;
pub mod linker_environment;
pub mod linker_options;
pub mod needs_linking;
pub mod partial_linkers;
pub mod translator;

pub use declaration_scope::{
    ConstantScopePath, DeclarationScope, SourceType, TsrsDeclarationScope,
    is_source_file_es_module,
};
pub use emit_scopes::{EmitScope, LocalEmitScope};
pub use file_linker::{ConstantStatementsEntry, FileLinker, NO_STATEMENTS};
pub use get_source_file::{GetSourceFileFn, create_get_source_file};
pub use linker_environment::LinkerEnvironment;
pub use linker_options::{
    DEFAULT_LINKER_OPTIONS, LinkerOptions, PartialLinkerOptions,
    UnknownDeclarationVersionHandling,
};
pub use needs_linking::needs_linking;
pub use partial_linkers::{
    DECLARATION_FUNCTIONS, LinkedDefinition, LinkerRange, PartialClassMetadataAsyncLinkerVersion1,
    PartialClassMetadataLinkerVersion1, PartialComponentLinkerVersion1,
    PartialDirectiveLinkerVersion1, PartialFactoryLinkerVersion1, PartialInjectableLinkerVersion1,
    PartialInjectorLinkerVersion1, PartialLinker, PartialLinkerSelector,
    PartialNgModuleLinkerVersion1, PartialPipeLinkerVersion1, PartialServiceLinkerVersion1,
    create_linker_map,
};
pub use translator::Translator;
