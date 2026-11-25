//! Versioned partial linkers converting `ɵɵngDeclare*` calls into `ɵɵdefine*` Ivy definitions.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/linker/src/file_linker/partial_linkers/`

pub mod partial_class_metadata_async_linker_1;
pub mod partial_class_metadata_linker_1;
pub mod partial_component_linker_1;
pub mod partial_directive_linker_1;
pub mod partial_factory_linker_1;
pub mod partial_injectable_linker_1;
pub mod partial_injector_linker_1;
pub mod partial_linker;
pub mod partial_linker_selector;
pub mod partial_ng_module_linker_1;
pub mod partial_pipe_linker_1;
pub mod partial_service_linker_1;
pub mod util;

pub use partial_class_metadata_async_linker_1::PartialClassMetadataAsyncLinkerVersion1;
pub use partial_class_metadata_linker_1::{
    PartialClassMetadataLinkerVersion1, to_r3_class_metadata,
};
pub use partial_component_linker_1::PartialComponentLinkerVersion1;
pub use partial_directive_linker_1::{
    PartialDirectiveLinkerVersion1, create_source_span, to_r3_directive_meta,
};
pub use partial_factory_linker_1::{PartialFactoryLinkerVersion1, to_r3_factory_meta};
pub use partial_injectable_linker_1::{PartialInjectableLinkerVersion1, to_r3_injectable_meta};
pub use partial_injector_linker_1::{PartialInjectorLinkerVersion1, to_r3_injector_meta};
pub use partial_linker::{LinkedDefinition, PartialLinker};
pub use partial_linker_selector::{
    DECLARATION_FUNCTIONS, LinkerRange, NG_DECLARE_CLASS_METADATA,
    NG_DECLARE_CLASS_METADATA_ASYNC, NG_DECLARE_COMPONENT, NG_DECLARE_DIRECTIVE,
    NG_DECLARE_FACTORY, NG_DECLARE_INJECTABLE, NG_DECLARE_INJECTOR, NG_DECLARE_NG_MODULE,
    NG_DECLARE_PIPE, NG_DECLARE_SERVICE, PartialLinkerSelector, create_linker_map, get_range,
};
pub use partial_ng_module_linker_1::{PartialNgModuleLinkerVersion1, to_r3_ng_module_meta};
pub use partial_pipe_linker_1::{PartialPipeLinkerVersion1, to_r3_pipe_meta};
pub use partial_service_linker_1::{PartialServiceLinkerVersion1, to_r3_service_meta};
pub use util::{
    CURRENT_COMPILER_VERSION, LinkerEnum, PLACEHOLDER_VERSION, SemVer, SemVerRange,
    extract_forward_ref, get_default_standalone_value, get_dependency, parse_enum, wrap_reference,
};
