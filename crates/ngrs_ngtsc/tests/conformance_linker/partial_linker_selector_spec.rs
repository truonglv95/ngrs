//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/partial_linkers/partial_linker_selector_spec.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast as o;
use ngrs_ngtsc::linker::file_linker::partial_linkers::SemVerRange;
use ngrs_ngtsc::linker::{
    AstHost, AstObject, FatalLinkerError, LinkedDefinition, LinkerRange, PartialLinker,
    PartialLinkerSelector, Range, UnknownDeclarationVersionHandling,
};
use ngrs_ngtsc::logging::{Logger, MockLogger};
use pretty_assertions::assert_eq;

#[derive(Clone, Copy)]
struct NamedLinker(&'static str);

impl PartialLinker<u8> for NamedLinker {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        _meta_obj: &AstObject<'_, u8>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        Ok(LinkedDefinition::from_expression(o::literal(self.0)))
    }
}

struct DummyHost;

impl AstHost<u8> for DummyHost {
    fn get_symbol_name(&self, _: u8) -> Option<String> {
        None
    }
    fn is_string_literal(&self, _: u8) -> bool {
        false
    }
    fn parse_string_literal(&self, _: u8) -> Result<String, FatalLinkerError> {
        unreachable!()
    }
    fn is_numeric_literal(&self, _: u8) -> bool {
        false
    }
    fn parse_numeric_literal(&self, _: u8) -> Result<f64, FatalLinkerError> {
        unreachable!()
    }
    fn is_boolean_literal(&self, _: u8) -> bool {
        false
    }
    fn parse_boolean_literal(&self, _: u8) -> Result<bool, FatalLinkerError> {
        unreachable!()
    }
    fn is_null(&self, _: u8) -> bool {
        false
    }
    fn is_array_literal(&self, _: u8) -> bool {
        false
    }
    fn parse_array_literal(&self, _: u8) -> Result<Vec<u8>, FatalLinkerError> {
        unreachable!()
    }
    fn is_object_literal(&self, _: u8) -> bool {
        true
    }
    fn parse_object_literal(&self, _: u8) -> Result<IndexMap<String, u8>, FatalLinkerError> {
        Ok(IndexMap::new())
    }
    fn is_function_expression(&self, _: u8) -> bool {
        false
    }
    fn parse_return_value(&self, _: u8) -> Result<u8, FatalLinkerError> {
        unreachable!()
    }
    fn parse_parameters(&self, _: u8) -> Result<Vec<u8>, FatalLinkerError> {
        unreachable!()
    }
    fn is_call_expression(&self, _: u8) -> bool {
        false
    }
    fn parse_callee(&self, _: u8) -> Result<u8, FatalLinkerError> {
        unreachable!()
    }
    fn parse_arguments(&self, _: u8) -> Result<Vec<u8>, FatalLinkerError> {
        unreachable!()
    }
    fn get_range(&self, _: u8) -> Result<Range, FatalLinkerError> {
        unreachable!()
    }
}

fn create_selector(
    handling: UnknownDeclarationVersionHandling,
) -> (PartialLinkerSelector<u8>, Arc<MockLogger>) {
    let logger = Arc::new(MockLogger::new());
    let mut linker_map: IndexMap<String, Vec<LinkerRange<u8>>> = IndexMap::new();
    linker_map.insert(
        "declareA".to_owned(),
        vec![
            LinkerRange::new(
                SemVerRange::parse("<=12.0.0").unwrap(),
                Rc::new(NamedLinker("linkerA")),
            ),
            LinkerRange::new(
                SemVerRange::parse("<=13.0.0").unwrap(),
                Rc::new(NamedLinker("linkerA2")),
            ),
        ],
    );
    linker_map.insert(
        "declareB".to_owned(),
        vec![
            LinkerRange::new(
                SemVerRange::parse("<=12.0.0").unwrap(),
                Rc::new(NamedLinker("linkerB")),
            ),
            LinkerRange::new(
                SemVerRange::parse("<=12.1.0").unwrap(),
                Rc::new(NamedLinker("linkerB2")),
            ),
        ],
    );
    (
        PartialLinkerSelector::new(linker_map, Arc::clone(&logger) as Arc<dyn Logger>, handling),
        logger,
    )
}

fn linker_name(
    selector: &PartialLinkerSelector<u8>,
    fn_name: &str,
    min_version: &str,
    version: &str,
) -> String {
    let linker = selector.get_linker(fn_name, min_version, version).unwrap();
    let mut cp = ConstantPool::default();
    let host = DummyHost;
    let obj = AstObject::parse(0u8, &host).unwrap();
    let def = linker.link_partial_declaration(&mut cp, &obj, version).unwrap();
    match def.expression {
        o::Expression::Literal(lit) => match lit.value {
            o::LiteralValue::String(s) => s,
            _ => unreachable!(),
        },
        _ => unreachable!(),
    }
}

#[test]
fn supports_declaration_should_return_true_if_there_is_at_least_one_linker_that_matches_the_given_function_name()
 {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    assert!(selector.supports_declaration("declareA"));
    assert!(!selector.supports_declaration("invalid"));
}

#[test]
fn supports_declaration_should_return_false_for_methods_on_object() {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    assert!(!selector.supports_declaration("toString"));
}

#[test]
fn get_linker_should_return_the_linker_that_matches_the_name_and_version() {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    assert_eq!(linker_name(&selector, "declareA", "11.1.2", "11.1.4"), "linkerA");
    assert_eq!(linker_name(&selector, "declareA", "12.0.0", "12.1.0"), "linkerA");
    assert_eq!(linker_name(&selector, "declareA", "12.0.1", "12.1.0"), "linkerA2");
    assert_eq!(linker_name(&selector, "declareB", "11.2.5", "11.3.0"), "linkerB");
    assert_eq!(linker_name(&selector, "declareB", "12.0.5", "12.0.5"), "linkerB2");
}

#[test]
fn get_linker_should_return_the_linker_that_matches_the_name_and_version_ignoring_pre_releases() {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    assert_eq!(
        linker_name(&selector, "declareA", "11.1.0-next.1", "11.1.0-next.1"),
        "linkerA"
    );
    assert_eq!(
        linker_name(&selector, "declareA", "11.1.0-next.7", "11.1.0-next.7"),
        "linkerA"
    );
    assert_eq!(
        linker_name(&selector, "declareA", "12.0.0-next.7", "12.0.0-next.7"),
        "linkerA"
    );
    assert_eq!(
        linker_name(&selector, "declareA", "12.0.1-next.7", "12.0.1-next.7"),
        "linkerA2"
    );
}

#[test]
fn get_linker_should_return_the_most_recent_linker_if_version_is_placeholder_regardless_of_min_version()
 {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    assert_eq!(
        linker_name(&selector, "declareA", "11.1.2", "0.0.0-PLACEHOLDER"),
        "linkerA2"
    );
    assert_eq!(
        linker_name(&selector, "declareA", "0.0.0-PLACEHOLDER", "11.1.2"),
        "linkerA"
    );
    assert_eq!(
        linker_name(
            &selector,
            "declareA",
            "0.0.0-PLACEHOLDER",
            "0.0.0-PLACEHOLDER"
        ),
        "linkerA2"
    );
}

#[test]
fn get_linker_should_throw_an_error_if_there_is_no_linker_that_matches_the_given_name() {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    let err = selector.get_linker("$foo", "11.1.2", "11.2.0").err().unwrap();
    assert_eq!(err.as_str(), "Unknown partial declaration function $foo.");
}

#[test]
fn unknown_declaration_version_ignore_should_use_the_most_recent_linker_with_no_log_warning() {
    let (selector, logger) = create_selector(UnknownDeclarationVersionHandling::Ignore);
    assert_eq!(linker_name(&selector, "declareA", "13.1.0", "13.1.5"), "linkerA2");
    assert!(logger.logs().warn.is_empty());
}

#[test]
fn unknown_declaration_version_warn_should_use_the_most_recent_linker_and_log_a_warning() {
    let (selector, logger) = create_selector(UnknownDeclarationVersionHandling::Warn);
    assert_eq!(linker_name(&selector, "declareA", "13.1.0", "14.0.5"), "linkerA2");
    assert_eq!(
        logger.logs().warn,
        vec![vec![
            concat!(
                "This application depends upon a library published using Angular version 14.0.5, ",
                "which requires Angular version 13.1.0 or newer to work correctly.\n",
                "Consider upgrading your application to use a more recent version of Angular.\n",
                "Attempting to continue using this version of Angular."
            )
            .to_owned()
        ]]
    );
}

#[test]
fn unknown_declaration_version_error_should_throw_an_error() {
    let (selector, _) = create_selector(UnknownDeclarationVersionHandling::Error);
    let err = selector
        .get_linker("declareA", "13.1.0", "14.0.5")
        .err()
        .unwrap();
    assert_eq!(
        err.as_str(),
        concat!(
            "This application depends upon a library published using Angular version 14.0.5, ",
            "which requires Angular version 13.1.0 or newer to work correctly.\n",
            "Consider upgrading your application to use a more recent version of Angular."
        )
    );
}
