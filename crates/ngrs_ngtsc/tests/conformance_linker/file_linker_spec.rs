//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/file_linker_spec.ts`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast as o;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{PathManipulation, ReadonlyFileSystem};
use ngrs_ngtsc::linker::file_linker::partial_linkers::SemVerRange;
use ngrs_ngtsc::linker::{
    AstObject, DEFAULT_LINKER_OPTIONS, DeclarationScope, FatalLinkerError, FileLinker,
    LinkedDefinition, LinkerEnvironment, LinkerRange, PartialLinker, PartialLinkerOptions,
    PartialLinkerSelector, TypeScriptAstHost,
};
use ngrs_ngtsc::logging::{Logger, MockLogger};
use ngrs_ngtsc::translator::{
    AstFactory, ObjectLiteralAssignment, ObjectLiteralProperty, TypeScriptAstFactory,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{Node, is_identifier};
use tsrs_core::P;
use tsrs_printer::{EmitContext, new_emit_context};

use crate::helpers::{generate_with_context, parse_ts};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MockConstantScopeRef;

/// Mock implementation of `DeclarationScope` returning `Some(MockConstantScopeRef)` when
/// `expression` is an identifier and `None` otherwise, simulating shared scope vs local IIFE.
struct MockDeclarationScope;

impl DeclarationScope<MockConstantScopeRef, P<Node>> for MockDeclarationScope {
    fn get_constant_scope_ref(&self, expression: P<Node>) -> Option<MockConstantScopeRef> {
        is_identifier(expression).then_some(MockConstantScopeRef)
    }
}

fn create_file_linker(
    code: &str,
) -> (
    FileLinker<MockConstantScopeRef>,
    Rc<RefCell<TypeScriptAstFactory>>,
    P<EmitContext>,
) {
    let fs = Arc::new(MockFileSystemPosix::new(true));
    let logger = Arc::new(MockLogger::new());
    let ec = new_emit_context();
    let factory = Rc::new(RefCell::new(TypeScriptAstFactory::with_emit_context(
        false, ec,
    )));
    let linker_env = LinkerEnvironment::create(
        Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger) as Arc<dyn Logger>,
        Rc::new(TypeScriptAstHost::new()),
        Rc::clone(&factory),
        PartialLinkerOptions::from(DEFAULT_LINKER_OPTIONS),
    );
    let source_url = fs.resolve(&["/test.js"]);
    let file_linker = FileLinker::new(linker_env, &source_url, code);
    (file_linker, factory, ec)
}

fn prop(name: &str, value: P<Node>) -> ObjectLiteralProperty<P<Node>> {
    ObjectLiteralProperty::Property(ObjectLiteralAssignment {
        property_name: name.to_owned(),
        quoted: false,
        value,
        leading_comments: Vec::new(),
    })
}

// ============================================================================
// isPartialDeclaration()
// ============================================================================

#[test]
fn is_partial_declaration_should_return_true_if_the_callee_is_recognized() {
    let (file_linker, _, _) = create_file_linker("// test code");
    assert!(file_linker.is_partial_declaration("ɵɵngDeclareDirective"));
    assert!(file_linker.is_partial_declaration("ɵɵngDeclareComponent"));
}

#[test]
fn is_partial_declaration_should_return_false_if_the_callee_is_not_recognized() {
    let (file_linker, _, _) = create_file_linker("// test code");
    assert!(!file_linker.is_partial_declaration("$foo"));
}

// ============================================================================
// linkPartialDeclaration()
// ============================================================================

#[test]
fn link_partial_declaration_should_throw_an_error_if_the_function_name_is_not_recognised() {
    let (mut file_linker, factory, _) = create_file_linker("// test code");
    let declaration_arg = {
        let mut f = factory.borrow_mut();
        let min_ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ng_import = f.create_identifier("core");
        f.create_object_literal(vec![
            prop("minVersion", min_ver),
            prop("version", ver),
            prop("ngImport", ng_import),
        ])
    };

    let err = file_linker
        .link_partial_declaration("foo", &[declaration_arg], &MockDeclarationScope)
        .unwrap_err();
    assert_eq!(err.as_str(), "Unknown partial declaration function foo.");
}

#[test]
fn link_partial_declaration_should_throw_an_error_if_the_metadata_object_does_not_have_a_min_version_property()
 {
    let (mut file_linker, factory, _) = create_file_linker("// test code");
    let declaration_arg = {
        let mut f = factory.borrow_mut();
        let ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ng_import = f.create_identifier("core");
        f.create_object_literal(vec![prop("version", ver), prop("ngImport", ng_import)])
    };

    let err = file_linker
        .link_partial_declaration(
            "ɵɵngDeclareDirective",
            &[declaration_arg],
            &MockDeclarationScope,
        )
        .unwrap_err();
    assert_eq!(err.as_str(), "Expected property 'minVersion' to be present.");
}

#[test]
fn link_partial_declaration_should_throw_an_error_if_the_metadata_object_does_not_have_a_version_property()
 {
    let (mut file_linker, factory, _) = create_file_linker("// test code");
    let declaration_arg = {
        let mut f = factory.borrow_mut();
        let min_ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ng_import = f.create_identifier("core");
        f.create_object_literal(vec![prop("minVersion", min_ver), prop("ngImport", ng_import)])
    };

    let err = file_linker
        .link_partial_declaration(
            "ɵɵngDeclareDirective",
            &[declaration_arg],
            &MockDeclarationScope,
        )
        .unwrap_err();
    assert_eq!(err.as_str(), "Expected property 'version' to be present.");
}

#[test]
fn link_partial_declaration_should_throw_an_error_if_the_metadata_object_does_not_have_a_ng_import_property()
 {
    let (mut file_linker, factory, _) = create_file_linker("// test code");
    let declaration_arg = {
        let mut f = factory.borrow_mut();
        let min_ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        f.create_object_literal(vec![prop("minVersion", min_ver), prop("version", ver)])
    };

    let err = file_linker
        .link_partial_declaration(
            "ɵɵngDeclareDirective",
            &[declaration_arg],
            &MockDeclarationScope,
        )
        .unwrap_err();
    assert_eq!(err.as_str(), "Expected property 'ngImport' to be present.");
}

#[test]
fn link_partial_declaration_should_call_link_partial_declaration_on_the_appropriate_partial_compiler()
 {
    struct SpyDirectiveLinker {
        seen_ng_import: Rc<RefCell<Option<P<Node>>>>,
    }

    impl PartialLinker<P<Node>> for SpyDirectiveLinker {
        fn link_partial_declaration(
            &self,
            _constant_pool: &mut ConstantPool,
            meta_obj: &AstObject<'_, P<Node>>,
            _version: &str,
        ) -> Result<LinkedDefinition, FatalLinkerError> {
            *self.seen_ng_import.borrow_mut() = Some(meta_obj.get_node("ngImport")?);
            Ok(LinkedDefinition {
                expression: o::literal("compilation result"),
                statements: Vec::new(),
            })
        }
    }

    let fs = Arc::new(MockFileSystemPosix::new(true));
    let logger = Arc::new(MockLogger::new());
    let ec = new_emit_context();
    let factory = Rc::new(RefCell::new(TypeScriptAstFactory::with_emit_context(
        false, ec,
    )));
    let linker_env = LinkerEnvironment::create(
        Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger) as Arc<dyn Logger>,
        Rc::new(TypeScriptAstHost::new()),
        Rc::clone(&factory),
        PartialLinkerOptions::from(DEFAULT_LINKER_OPTIONS),
    );
    let seen_ng_import = Rc::new(RefCell::new(None));
    let mut map = IndexMap::new();
    map.insert(
        "ɵɵngDeclareDirective".to_owned(),
        vec![LinkerRange::new(
            SemVerRange::Any,
            Rc::new(SpyDirectiveLinker {
                seen_ng_import: Rc::clone(&seen_ng_import),
            }),
        )],
    );
    let selector = PartialLinkerSelector::new(
        map,
        Arc::clone(&logger) as Arc<dyn Logger>,
        linker_env.options.unknown_declaration_version_handling,
    );
    let mut file_linker = FileLinker::with_selector(linker_env, selector);

    let (ng_import, declaration_arg) = {
        let mut f = factory.borrow_mut();
        let ng_import = f.create_identifier("core");
        let min_ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let arg = f.create_object_literal(vec![
            prop("ngImport", ng_import),
            prop("minVersion", min_ver),
            prop("version", ver),
        ]);
        (ng_import, arg)
    };

    let compilation_result = file_linker
        .link_partial_declaration(
            "ɵɵngDeclareDirective",
            &[declaration_arg],
            &MockDeclarationScope,
        )
        .unwrap();

    assert_eq!(
        generate_with_context(compilation_result, None, Some(ec)),
        "\"compilation result\""
    );
    assert_eq!(*seen_ng_import.borrow(), Some(ng_import));
}

// ============================================================================
// block syntax support
// ============================================================================

fn link_component_with_template(version: &str, template: &str) -> String {
    let source = format!(
        r#"
        ɵɵngDeclareComponent({{
          minVersion: "0.0.0-PLACEHOLDER",
          version: "{version}",
          ngImport: core,
          template: `{template}`,
          isInline: true,
          type: SomeComp
        }});
      "#
    );

    let (mut file_linker, _, ec) = create_file_linker(&source);
    let sf = parse_ts("test.ts", &source);
    let call = sf.statements().nodes()[0]
        .as_expression_statement()
        .expression();
    let arg0 = call.as_call_expression().arguments().nodes()[0];
    let result = file_linker
        .link_partial_declaration("ɵɵngDeclareComponent", &[arg0], &MockDeclarationScope)
        .unwrap();
    generate_with_context(result, Some(sf), Some(ec))
}

#[test]
fn block_syntax_should_enable_block_syntax_if_compiled_with_version_17_or_above() {
    for version in ["17.0.0", "17.0.1", "17.1.0", "17.0.0-next.0", "18.0.0"] {
        let linked = link_component_with_template(version, "@defer {}");
        assert!(
            linked.contains("ɵɵdefer("),
            "Expected ɵɵdefer( for version {version}, got:\n{linked}"
        );
    }
}

#[test]
fn block_syntax_should_enable_block_syntax_if_compiled_with_a_local_version() {
    assert!(link_component_with_template("0.0.0-PLACEHOLDER", "@defer {}").contains("ɵɵdefer("));
}

#[test]
fn block_syntax_should_not_enable_block_syntax_if_compiled_with_a_version_older_than_17() {
    assert!(
        link_component_with_template("16.2.0", "@Input() is a decorator. This is a brace }")
            .contains("@Input() is a decorator. This is a brace }")
    );
}

// ============================================================================
// host binding validation
// ============================================================================

fn link_declaration_with_host(declaration_fn: &str, host: &str, version: &str) -> Result<(), String> {
    let component_metadata = if declaration_fn == "ɵɵngDeclareComponent" {
        "template: '', isInline: true,"
    } else {
        ""
    };
    let source = format!(
        r"
        {declaration_fn}({{
          minVersion: '0.0.0-PLACEHOLDER',
          version: '{version}',
          ngImport: core,
          type: SomeType,
          {component_metadata}
          host: {host}
        }});
      "
    );

    let (mut file_linker, _, _) = create_file_linker(&source);
    let sf = parse_ts("test.ts", &source);
    let call = sf.statements().nodes()[0]
        .as_expression_statement()
        .expression();
    let arg0 = call.as_call_expression().arguments().nodes()[0];
    file_linker
        .link_partial_declaration(declaration_fn, &[arg0], &MockDeclarationScope)
        .map(|_| ())
        .map_err(|e| e.as_str().to_owned())
}

#[test]
fn host_binding_validation_should_reject_event_attribute_host_bindings_in_partial_directives() {
    let err1 = link_declaration_with_host(
        "ɵɵngDeclareDirective",
        "{properties: {'attr.onmouseover': 'this.pay'}}",
        "22.0.6",
    )
    .unwrap_err();
    assert!(
        err1.contains("Binding to event attribute 'onmouseover' is disallowed for security reasons"),
        "unexpected error: {err1}"
    );

    let err2 = link_declaration_with_host(
        "ɵɵngDeclareDirective",
        "{properties: {'attr.svg:onclick': 'this.pay'}}",
        "22.0.6",
    )
    .unwrap_err();
    assert!(
        err2.contains("Binding to event attribute 'svg:onclick' is disallowed for security reasons"),
        "unexpected error: {err2}"
    );

    let err3 = link_declaration_with_host(
        "ɵɵngDeclareDirective",
        "{properties: {'attr.:onclick': 'this.pay'}}",
        "22.0.6",
    )
    .unwrap_err();
    assert!(
        err3.contains("Invalid attribute name ':onclick'. Attribute names cannot start with a colon."),
        "unexpected error: {err3}"
    );
}

#[test]
fn host_binding_validation_should_reject_case_insensitive_and_colon_prefixed_event_property_host_bindings_in_partial_components()
 {
    let err1 = link_declaration_with_host(
        "ɵɵngDeclareComponent",
        "{properties: {OnError: 'this.pay'}}",
        "0.0.0-PLACEHOLDER",
    )
    .unwrap_err();
    assert!(
        err1.contains("Binding to event property 'OnError' is disallowed for security reasons"),
        "unexpected error: {err1}"
    );

    let err2 = link_declaration_with_host(
        "ɵɵngDeclareComponent",
        "{properties: {'svg:onclick': 'this.pay'}}",
        "0.0.0-PLACEHOLDER",
    )
    .unwrap_err();
    assert!(
        err2.contains("Binding to event property 'svg:onclick' is disallowed for security reasons"),
        "unexpected error: {err2}"
    );

    let err3 = link_declaration_with_host(
        "ɵɵngDeclareComponent",
        "{properties: {':onclick': 'this.pay'}}",
        "0.0.0-PLACEHOLDER",
    )
    .unwrap_err();
    assert!(
        err3.contains("Invalid property name ':onclick'. Property names cannot start with a colon."),
        "unexpected error: {err3}"
    );
}

// ============================================================================
// legacyOptionalChaining support
// ============================================================================

fn link_directive_with_host_binding(version: &str, expression: &str) -> String {
    let source = format!(
        r#"
        ɵɵngDeclareDirective({{
          minVersion: "0.0.0-PLACEHOLDER",
          version: "{version}",
          ngImport: core,
          host: {{
            properties: {{
              "attr.foo": "{expression}"
            }}
          }},
          type: SomeDir
        }});
      "#
    );

    let (mut file_linker, _, ec) = create_file_linker(&source);
    let sf = parse_ts("test.ts", &source);
    let call = sf.statements().nodes()[0]
        .as_expression_statement()
        .expression();
    let arg0 = call.as_call_expression().arguments().nodes()[0];
    let result = file_linker
        .link_partial_declaration("ɵɵngDeclareDirective", &[arg0], &MockDeclarationScope)
        .unwrap();
    generate_with_context(result, Some(sf), Some(ec))
}

#[test]
fn legacy_optional_chaining_should_use_null_if_compiled_with_a_version_older_than_22() {
    for version in ["21.0.0", "21.2.0", "16.2.0"] {
        let result = link_component_with_template(version, "{{ foo?.bar }}");
        assert!(
            result.contains(" == null"),
            "Expected ` == null` for {version}, got:\n{result}"
        );
    }
}

#[test]
fn legacy_optional_chaining_should_use_undefined_if_compiled_with_version_22_or_above() {
    for version in ["22.0.0", "22.0.1", "22.1.0", "22.0.0-next.0", "23.0.0"] {
        let result = link_component_with_template(version, "{{ foo?.bar }}");
        assert!(
            !result.contains(" == null"),
            "Did not expect ` == null` for {version}, got:\n{result}"
        );
    }
}

#[test]
fn legacy_optional_chaining_should_not_use_null_if_compiled_with_placeholder_version() {
    let result = link_component_with_template("0.0.0-PLACEHOLDER", "{{ foo?.bar }}");
    assert!(!result.contains(" == null"));
}

#[test]
fn legacy_optional_chaining_should_use_null_when_safe_navigation_migration_magic_function_is_used()
{
    for version in ["16.2.0", "22.0.0", "0.0.0-PLACEHOLDER"] {
        let result =
            link_component_with_template(version, "{{ $safeNavigationMigration(foo?.bar) }}");
        assert!(
            result.contains(" == null"),
            "Expected ` == null` with $safeNavigationMigration for {version}, got:\n{result}"
        );
    }
}

#[test]
fn legacy_optional_chaining_directive_host_bindings_older_than_22_use_null() {
    for version in ["21.0.0", "21.2.0", "16.2.0"] {
        let result = link_directive_with_host_binding(version, "foo?.bar");
        assert!(result.contains(" == null"));
    }
}

#[test]
fn legacy_optional_chaining_directive_host_bindings_version_22_or_above_use_undefined() {
    for version in [
        "22.0.0",
        "22.0.1",
        "22.1.0",
        "22.0.0-next.0",
        "23.0.0",
        "0.0.0-PLACEHOLDER",
    ] {
        let result = link_directive_with_host_binding(version, "foo?.bar");
        assert!(!result.contains(" == null"));
    }
}

// ============================================================================
// getConstantStatements()
// ============================================================================

struct ConstantAddingMockLinker {
    call_count: RefCell<i64>,
    replacement: o::Expression,
}

impl PartialLinker<P<Node>> for ConstantAddingMockLinker {
    fn link_partial_declaration(
        &self,
        constant_pool: &mut ConstantPool,
        _meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let mut count = self.call_count.borrow_mut();
        *count += 1;
        let const_array = o::literal_arr(vec![o::literal(*count)]);
        constant_pool.get_const_literal(const_array.clone(), false);
        constant_pool.get_const_literal(const_array, false);
        Ok(LinkedDefinition {
            expression: self.replacement.clone(),
            statements: Vec::new(),
        })
    }
}

fn create_file_linker_with_constant_spy(
    replacement: o::Expression,
) -> (
    FileLinker<MockConstantScopeRef>,
    Rc<RefCell<TypeScriptAstFactory>>,
    P<EmitContext>,
) {
    let fs = Arc::new(MockFileSystemPosix::new(true));
    let logger = Arc::new(MockLogger::new());
    let ec = new_emit_context();
    let factory = Rc::new(RefCell::new(TypeScriptAstFactory::with_emit_context(
        false, ec,
    )));
    let linker_env = LinkerEnvironment::create(
        Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger) as Arc<dyn Logger>,
        Rc::new(TypeScriptAstHost::new()),
        Rc::clone(&factory),
        PartialLinkerOptions::from(DEFAULT_LINKER_OPTIONS),
    );
    let mut map = IndexMap::new();
    map.insert(
        "ɵɵngDeclareDirective".to_owned(),
        vec![LinkerRange::new(
            SemVerRange::Any,
            Rc::new(ConstantAddingMockLinker {
                call_count: RefCell::new(0),
                replacement,
            }),
        )],
    );
    let selector = PartialLinkerSelector::new(
        map,
        Arc::clone(&logger) as Arc<dyn Logger>,
        linker_env.options.unknown_declaration_version_handling,
    );
    (FileLinker::with_selector(linker_env, selector), factory, ec)
}

#[test]
fn get_constant_statements_should_capture_shared_constant_values() {
    let (mut file_linker, factory, ec) =
        create_file_linker_with_constant_spy(o::literal("REPLACEMENT"));

    let declaration_arg = {
        let mut f = factory.borrow_mut();
        let ng_import = f.create_identifier("core");
        let min_ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        f.create_object_literal(vec![
            prop("ngImport", ng_import),
            prop("minVersion", min_ver),
            prop("version", ver),
        ])
    };

    let replacement = file_linker
        .link_partial_declaration(
            "ɵɵngDeclareDirective",
            &[declaration_arg],
            &MockDeclarationScope,
        )
        .unwrap();
    assert_eq!(
        generate_with_context(replacement, None, Some(ec)),
        "\"REPLACEMENT\""
    );

    let results = file_linker.get_constant_statements().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].constant_scope, MockConstantScopeRef);
    let stmts: Vec<String> = results[0]
        .statements
        .iter()
        .map(|&s| generate_with_context(s, None, Some(ec)))
        .collect();
    assert_eq!(stmts, vec!["const _c0 = [1];"]);
}

#[test]
fn get_constant_statements_should_be_empty_when_constants_are_emitted_into_the_replacement_iife() {
    let (mut file_linker, factory, ec) =
        create_file_linker_with_constant_spy(o::literal("REPLACEMENT"));

    let declaration_arg = {
        let mut f = factory.borrow_mut();
        let ng_import = f.create_literal(&o::LiteralValue::String("not-a-module".to_owned()));
        let min_ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        let ver = f.create_literal(&o::LiteralValue::String("0.0.0-PLACEHOLDER".to_owned()));
        f.create_object_literal(vec![
            prop("ngImport", ng_import),
            prop("minVersion", min_ver),
            prop("version", ver),
        ])
    };

    let replacement = file_linker
        .link_partial_declaration(
            "ɵɵngDeclareDirective",
            &[declaration_arg],
            &MockDeclarationScope,
        )
        .unwrap();
    assert_eq!(
        generate_with_context(replacement, None, Some(ec)),
        "function () { const _c0 = [1]; return \"REPLACEMENT\"; }()"
    );

    let results = file_linker.get_constant_statements().unwrap();
    assert!(results.is_empty());
}
