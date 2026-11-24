//! Import generator API (`ImportGenerator` and `ImportRequest`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/api/import_generator.ts`,
//! bridging `crate::imports::manager::{ImportGenerator, ImportRequest}`.

use tsrs_ast::{Node, NodeFactory, NodeFlags};
use tsrs_core::P;

pub use crate::imports::manager::{ImportGenerator, ImportRequest};

impl<G: ImportGenerator + ?Sized> ImportGenerator for &mut G {
    fn add_import(&mut self, request: ImportRequest) -> P<Node> {
        (**self).add_import(request)
    }
}

/// Minimal [`ImportGenerator`] that synthesizes direct `Identifier` (or `QualifiedName`) nodes
/// without recording imports into a file — useful for isolated unit tests of expression/statement
/// translation when no external modules are finalized.
#[derive(Default, Clone)]
pub struct NoopImportGenerator {
    factory: NodeFactory,
}

impl NoopImportGenerator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_factory(factory: NodeFactory) -> Self {
        Self { factory }
    }
}

impl ImportGenerator for NoopImportGenerator {
    fn add_import(&mut self, request: ImportRequest) -> P<Node> {
        match (&request.export_symbol_name, &request.unsafe_alias_override) {
            (_, Some(alias)) => self.factory.new_identifier(self.factory.alloc_text(alias)),
            (Some(sym), None) => self.factory.new_identifier(self.factory.alloc_text(sym)),
            (None, None) => {
                let sanitized: String = request
                    .export_module_specifier
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let ns = self
                    .factory
                    .new_identifier(self.factory.alloc_text(&sanitized));
                if request.as_type_reference {
                    ns
                } else {
                    let _ = NodeFlags::None;
                    ns
                }
            }
        }
    }
}
