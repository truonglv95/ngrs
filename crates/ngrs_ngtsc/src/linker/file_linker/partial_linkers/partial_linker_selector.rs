//! Partial linker registry and version-based selector (`PartialLinkerSelector`, `LinkerRange`,
//! `create_linker_map`, `DECLARATION_FUNCTIONS`).
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_linker_selector.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::fatal_linker_error::LinkerError;
use super::super::get_source_file::create_get_source_file;
use super::super::linker_environment::LinkerEnvironment;
use super::super::linker_options::UnknownDeclarationVersionHandling;
use super::partial_class_metadata_async_linker_1::PartialClassMetadataAsyncLinkerVersion1;
use super::partial_class_metadata_linker_1::PartialClassMetadataLinkerVersion1;
use super::partial_component_linker_1::PartialComponentLinkerVersion1;
use super::partial_directive_linker_1::PartialDirectiveLinkerVersion1;
use super::partial_factory_linker_1::PartialFactoryLinkerVersion1;
use super::partial_injectable_linker_1::PartialInjectableLinkerVersion1;
use super::partial_injector_linker_1::PartialInjectorLinkerVersion1;
use super::partial_linker::PartialLinker;
use super::partial_ng_module_linker_1::PartialNgModuleLinkerVersion1;
use super::partial_pipe_linker_1::PartialPipeLinkerVersion1;
use super::partial_service_linker_1::PartialServiceLinkerVersion1;
use super::util::{CURRENT_COMPILER_VERSION, PLACEHOLDER_VERSION, SemVer, SemVerRange};
use crate::file_system::AbsoluteFsPath;
use crate::logging::Logger;

pub const NG_DECLARE_DIRECTIVE: &str = "ɵɵngDeclareDirective";
pub const NG_DECLARE_CLASS_METADATA: &str = "ɵɵngDeclareClassMetadata";
pub const NG_DECLARE_COMPONENT: &str = "ɵɵngDeclareComponent";
pub const NG_DECLARE_FACTORY: &str = "ɵɵngDeclareFactory";
pub const NG_DECLARE_INJECTABLE: &str = "ɵɵngDeclareInjectable";
pub const NG_DECLARE_INJECTOR: &str = "ɵɵngDeclareInjector";
pub const NG_DECLARE_NG_MODULE: &str = "ɵɵngDeclareNgModule";
pub const NG_DECLARE_PIPE: &str = "ɵɵngDeclarePipe";
pub const NG_DECLARE_CLASS_METADATA_ASYNC: &str = "ɵɵngDeclareClassMetadataAsync";
pub const NG_DECLARE_SERVICE: &str = "ɵɵngDeclareService";

/// All partial declaration function names recognized by the Ivy Linker.
///
/// Mirrors `declarationFunctions` in `partial_linker_selector.ts`.
pub const DECLARATION_FUNCTIONS: &[&str] = &[
    NG_DECLARE_DIRECTIVE,
    NG_DECLARE_CLASS_METADATA,
    NG_DECLARE_COMPONENT,
    NG_DECLARE_FACTORY,
    NG_DECLARE_INJECTABLE,
    NG_DECLARE_INJECTOR,
    NG_DECLARE_NG_MODULE,
    NG_DECLARE_PIPE,
    NG_DECLARE_CLASS_METADATA_ASYNC,
    NG_DECLARE_SERVICE,
];

/// Associates a [`SemVerRange`] with a [`PartialLinker`] implementation.
///
/// Mirrors `LinkerRange<TExpression>` in `partial_linker_selector.ts`.
pub struct LinkerRange<TExpression: Copy = P<Node>> {
    pub range: SemVerRange,
    pub linker: Rc<dyn PartialLinker<TExpression>>,
}

impl<TExpression: Copy> Clone for LinkerRange<TExpression> {
    fn clone(&self) -> Self {
        Self {
            range: self.range.clone(),
            linker: Rc::clone(&self.linker),
        }
    }
}

impl<TExpression: Copy> LinkerRange<TExpression> {
    /// Creates a new [`LinkerRange`].
    pub fn new(range: SemVerRange, linker: Rc<dyn PartialLinker<TExpression>>) -> Self {
        Self { range, linker }
    }
}

/// Builds the default mapping from partial declaration function names (`ɵɵngDeclare*`) to their
/// versioned [`PartialLinker`] collections.
///
/// Mirrors `createLinkerMap` in `partial_linker_selector.ts`.
pub fn create_linker_map(
    environment: &LinkerEnvironment,
    source_url: &AbsoluteFsPath,
    code: &str,
) -> IndexMap<String, Vec<LinkerRange<P<Node>>>> {
    let mut linkers: IndexMap<String, Vec<LinkerRange<P<Node>>>> =
        IndexMap::with_capacity(DECLARATION_FUNCTIONS.len());
    let latest_version_range =
        get_range("<=", CURRENT_COMPILER_VERSION).expect("valid compiler version");

    let enable_css_var_namespacing = environment.options.enable_css_var_namespacing;
    let enable_dom_only = environment.options.enable_dom_only;

    linkers.insert(
        NG_DECLARE_DIRECTIVE.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(
                PartialDirectiveLinkerVersion1::new(source_url.clone(), code.to_owned())
                    .with_css_var_namespacing(enable_css_var_namespacing),
            ),
        )],
    );
    linkers.insert(
        NG_DECLARE_CLASS_METADATA_ASYNC.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialClassMetadataAsyncLinkerVersion1::new()),
        )],
    );
    linkers.insert(
        NG_DECLARE_CLASS_METADATA.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialClassMetadataLinkerVersion1::new()),
        )],
    );
    linkers.insert(
        NG_DECLARE_COMPONENT.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(
                PartialComponentLinkerVersion1::new(
                    create_get_source_file(
                        source_url.clone(),
                        code.to_owned(),
                        environment.source_file_loader.clone(),
                    ),
                    source_url.clone(),
                    code.to_owned(),
                )
                .with_css_var_namespacing(enable_css_var_namespacing)
                .with_dom_only(enable_dom_only),
            ),
        )],
    );
    linkers.insert(
        NG_DECLARE_FACTORY.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialFactoryLinkerVersion1::new()),
        )],
    );
    linkers.insert(
        NG_DECLARE_INJECTABLE.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialInjectableLinkerVersion1::new()),
        )],
    );
    linkers.insert(
        NG_DECLARE_INJECTOR.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialInjectorLinkerVersion1::new()),
        )],
    );
    linkers.insert(
        NG_DECLARE_NG_MODULE.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialNgModuleLinkerVersion1::new(
                environment.options.linker_jit_mode,
            )),
        )],
    );
    linkers.insert(
        NG_DECLARE_PIPE.to_owned(),
        vec![LinkerRange::new(
            latest_version_range.clone(),
            Rc::new(PartialPipeLinkerVersion1::new()),
        )],
    );
    linkers.insert(
        NG_DECLARE_SERVICE.to_owned(),
        vec![LinkerRange::new(
            latest_version_range,
            Rc::new(PartialServiceLinkerVersion1::new()),
        )],
    );

    linkers
}

/// Selects the appropriate [`PartialLinker`] for a partial declaration based on its function name,
/// `minVersion`, and `version`.
///
/// Mirrors `PartialLinkerSelector<TExpression>` in
/// `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_linker_selector.ts`.
pub struct PartialLinkerSelector<TExpression: Copy = P<Node>> {
    linkers: IndexMap<String, Vec<LinkerRange<TExpression>>>,
    logger: Arc<dyn Logger>,
    unknown_declaration_version_handling: UnknownDeclarationVersionHandling,
}

impl<TExpression: Copy> PartialLinkerSelector<TExpression> {
    /// Creates a new [`PartialLinkerSelector`].
    pub fn new(
        linkers: IndexMap<String, Vec<LinkerRange<TExpression>>>,
        logger: Arc<dyn Logger>,
        unknown_declaration_version_handling: UnknownDeclarationVersionHandling,
    ) -> Self {
        Self {
            linkers,
            logger,
            unknown_declaration_version_handling,
        }
    }

    /// Returns `true` if there is at least one [`PartialLinker`] registered for `function_name`.
    #[inline]
    pub fn supports_declaration(&self, function_name: &str) -> bool {
        self.linkers.contains_key(function_name)
    }

    /// Returns the [`PartialLinker`] matching `function_name`, `min_version`, and `version`, or an
    /// error if `function_name` is unknown or `min_version` is unsupported under
    /// [`UnknownDeclarationVersionHandling::Error`].
    pub fn get_linker(
        &self,
        function_name: &str,
        min_version: &str,
        version: &str,
    ) -> Result<&Rc<dyn PartialLinker<TExpression>>, LinkerError> {
        let Some(linker_ranges) = self.linkers.get(function_name) else {
            return Err(LinkerError::message(format!(
                "Unknown partial declaration function {function_name}."
            )));
        };

        let last_linker = &linker_ranges
            .last()
            .ok_or_else(|| {
                LinkerError::message(format!(
                    "No partial linkers registered for {function_name}."
                ))
            })?
            .linker;

        if version == PLACEHOLDER_VERSION {
            return Ok(last_linker);
        }

        let declaration_range = get_range(">=", min_version).map_err(LinkerError::message)?;
        for LinkerRange {
            range: linker_range,
            linker,
        } in linker_ranges
        {
            if declaration_range.intersects(linker_range) {
                return Ok(linker);
            }
        }

        let message = format!(
            "This application depends upon a library published using Angular version {version}, \
which requires Angular version {min_version} or newer to work correctly.\n\
Consider upgrading your application to use a more recent version of Angular."
        );

        match self.unknown_declaration_version_handling {
            UnknownDeclarationVersionHandling::Error => Err(LinkerError::message(message)),
            UnknownDeclarationVersionHandling::Warn => {
                self.logger.warn(&[&format!(
                    "{message}\nAttempting to continue using this version of Angular."
                )]);
                Ok(last_linker)
            }
            UnknownDeclarationVersionHandling::Ignore => Ok(last_linker),
        }
    }
}

/// Computes a [`SemVerRange`] from `comparator` (`"<="` or `">="`) and `version_str`, stripping
/// any prerelease suffix.
///
/// Mirrors `getRange` in `partial_linker_selector.ts`.
pub fn get_range(comparator: &str, version_str: &str) -> Result<SemVerRange, String> {
    if version_str == "0.0.0" && PLACEHOLDER_VERSION == "0.0.0" {
        return Ok(SemVerRange::Any);
    }
    let version = SemVer::parse(version_str)?.without_prerelease();
    match comparator {
        "<=" => Ok(SemVerRange::LessOrEqual(version.release_tuple())),
        ">=" => Ok(SemVerRange::GreaterOrEqual(version.release_tuple())),
        other => Err(format!("Unsupported semver comparator: {other}")),
    }
}
