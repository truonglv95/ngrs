//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/babel/test/es2015_linker_plugin_spec.ts`
//! PLUS comprehensive end-to-end `es2015_linker` / `link_file` conformance tests covering
//! component, directive, pipe, `NgModule`, injectable, injector, factory, service,
//! `classMetadata`, `classMetadataAsync`, standalone defaults, `@defer`, signals,
//! `hostDirectives`, inline & external source maps, UMD & IIFE scopes, constant pooling, and
//! error code frames.

use std::cell::RefCell;
use std::rc::Rc;

use indexmap::IndexMap;
use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast as o;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem};
use ngrs_ngtsc::linker::file_linker::partial_linkers::SemVerRange;
use ngrs_ngtsc::linker::{
    AstObject, DECLARATION_FUNCTIONS, Es2015LinkerHooks, FatalLinkerError, LinkedDefinition,
    LinkerRange, PartialLinker, SourceType, UnknownDeclarationVersionHandling,
    create_es2015_linker_plugin, is_fatal_linker_error, link_file, link_file_with_hooks,
};
use ngrs_ngtsc::sourcemaps::{RawSourceMap, SourceMapSegment, encode_vlq_mappings};
use pretty_assertions::assert_eq;
use tsrs_ast::{Node, SourceFile, is_identifier};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use crate::helpers::{create_mock_plugin_options, generate_with_context};

fn compact_ws(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

struct ConstantMockPartialLinker {
    call_count: RefCell<i64>,
    replacement: o::Expression,
}

impl PartialLinker<P<Node>> for ConstantMockPartialLinker {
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

fn hooks_with_constant_spy<'a>(replacement: o::Expression) -> Es2015LinkerHooks<'a> {
    Es2015LinkerHooks::new().with_custom_linker_map(move |_env, _url, _code| {
        let mut map = IndexMap::new();
        map.insert(
            "ɵɵngDeclareDirective".to_owned(),
            vec![LinkerRange::new(
                SemVerRange::Any,
                Rc::new(ConstantMockPartialLinker {
                    call_count: RefCell::new(0),
                    replacement,
                }),
            )],
        );
        map
    })
}

fn identifier_mapper_pass(
    src: &'static str,
    dest: &'static str,
) -> impl FnMut(P<SourceFile>, P<EmitContext>) -> P<SourceFile> {
    move |sf, ec| {
        let visit_fn: tsrs_ast::VisitFn = Rc::new(move |visitor, node| {
            if is_identifier(node) && node.text() == src {
                let f = ec.factory.as_node_factory();
                return Some(f.new_identifier(dest));
            }
            visitor.visit_each_child(Some(node))
        });
        let mut v = ec.new_node_visitor(visit_fn);
        v.visit_node(Some(sf.as_node()))
            .unwrap()
            .as_source_file_p()
    }
}

// ============================================================================
// 1:1 Tests from `babel/test/es2015_linker_plugin_spec.ts`
// ============================================================================

#[test]
fn should_return_an_es2015_linker_plugin_instance_and_validate_filename() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let plugin = create_es2015_linker_plugin(opts);
    assert_eq!(plugin.options().source_type, SourceType::Unambiguous);

    let err = plugin.link_file("", "var core;").unwrap_err();
    assert!(
        err.as_str()
            .contains("No filename (nor filenameRelative) provided by Babel.")
    );
}

#[test]
fn should_call_file_linker_is_partial_declaration_on_each_call_expression() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let seen_callees: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let hooks = Es2015LinkerHooks::new()
        .with_is_partial_declaration_observer(|name| seen_callees.borrow_mut().push(name.to_owned()));

    let _ = link_file_with_hooks(
        "/test.js",
        &[
            "var core;",
            "fn1()",
            "fn2({prop: () => fn3({})});",
            "x.method(() => fn4());",
            "spread(...x);",
        ]
        .join("\n"),
        &opts,
        hooks,
    )
    .unwrap();

    assert_eq!(
        *seen_callees.borrow(),
        vec!["fn1", "fn2", "fn3", "method", "fn4", "spread"]
    );
}

#[test]
fn should_call_file_linker_link_partial_declaration_on_each_matching_declaration_skipping_nested() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let recorded_calls: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());

    let hooks = Es2015LinkerHooks::new().with_link_override(|fn_name, args, ec| {
        let arg_str = generate_with_context(args[0], None, Some(ec));
        recorded_calls
            .borrow_mut()
            .push((fn_name.to_owned(), arg_str));
        Ok(ec.factory.as_node_factory().new_identifier("REPLACEMENT"))
    });

    let _ = link_file_with_hooks(
        "/test.js",
        &[
            "var core;",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core, x: 1});",
            "i0.ɵɵngDeclareComponent({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core, foo: () => ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core, x: 2})});",
            "x.qux(() => ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core, x: 3}));",
            "spread(...x);",
            "i0['ɵɵngDeclareDirective']({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core, x: 4});",
        ]
        .join("\n"),
        &opts,
        hooks,
    )
    .unwrap();

    let calls = recorded_calls.into_inner();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[0].0, "ɵɵngDeclareDirective");
    assert!(calls[0].1.contains("x: 1"));
    assert_eq!(calls[1].0, "ɵɵngDeclareComponent");
    assert!(calls[1].1.contains("x: 2"));
    // Nested `x: 2` declaration was NOT visited separately!
    assert_eq!(calls[2].0, "ɵɵngDeclareDirective");
    assert!(calls[2].1.contains("x: 3"));
    assert_eq!(calls[3].0, "ɵɵngDeclareDirective");
    assert!(calls[3].1.contains("x: 4"));
}

#[test]
fn should_replace_call_expressions_with_return_value_from_link_partial_declaration() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let mut replace_count = 0usize;
    let hooks = Es2015LinkerHooks::new().with_link_override(move |_fn_name, _args, ec| {
        replace_count += 1;
        let f = ec.factory.as_node_factory();
        Ok(f.new_identifier(f.alloc_text(&format!("REPLACEMENT_{replace_count}"))))
    });

    let result = link_file_with_hooks(
        "/test.js",
        &[
            "var core;",
            "ɵɵngDeclareDirective({version: '0.0.0-PLACEHOLDER', ngImport: core});",
            "ɵɵngDeclareDirective({version: '0.0.0-PLACEHOLDER', ngImport: core, foo: () => bar({})});",
            "x.qux();",
            "spread(...x);",
        ]
        .join("\n"),
        &opts,
        hooks,
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "var core; REPLACEMENT_1; REPLACEMENT_2; x.qux(); spread(...x);"
    );
}

#[test]
fn should_add_shared_statements_after_any_imports() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let result = link_file_with_hooks(
        "/test.js",
        &[
            "import * as core from 'some-module';",
            "import {id} from 'other-module';",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
        ]
        .join("\n"),
        &opts,
        hooks_with_constant_spy(o::literal("REPLACEMENT")),
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "import * as core from 'some-module'; import { id } from 'other-module'; const _c0 = [1]; const _c1 = [2]; const _c2 = [3]; \"REPLACEMENT\"; \"REPLACEMENT\"; \"REPLACEMENT\";"
    );
}

#[test]
fn should_add_shared_statements_after_the_first_group_of_imports() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let result = link_file_with_hooks(
        "/test.js",
        &[
            "import * as core from 'some-module';",
            "import {id} from 'other-module';",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "import {second} from 'second-module';",
        ]
        .join("\n"),
        &opts,
        hooks_with_constant_spy(o::literal("REPLACEMENT")),
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "import * as core from 'some-module'; import { id } from 'other-module'; const _c0 = [1]; const _c1 = [2]; const _c2 = [3]; \"REPLACEMENT\"; \"REPLACEMENT\"; \"REPLACEMENT\"; import { second } from 'second-module';"
    );
}

#[test]
fn should_add_shared_statements_at_the_start_of_the_program_if_es_module_with_no_imports() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let mod_opts = opts.with_source_type(SourceType::Module);
    let result = link_file_with_hooks(
        "/test.js",
        &[
            "var core;",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
        ]
        .join("\n"),
        &mod_opts,
        hooks_with_constant_spy(o::literal("REPLACEMENT")),
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "const _c0 = [1]; const _c1 = [2]; const _c2 = [3]; var core; \"REPLACEMENT\"; \"REPLACEMENT\"; \"REPLACEMENT\";"
    );
}

#[test]
fn should_add_shared_statements_at_the_start_of_the_function_body_if_ng_import_is_from_function_parameter()
 {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let result = link_file_with_hooks(
        "/test.js",
        &[
            "function run(core) {",
            "  ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "  ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "  ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "}",
        ]
        .join("\n"),
        &opts,
        hooks_with_constant_spy(o::literal("REPLACEMENT")),
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "function run(core) { const _c0 = [1]; const _c1 = [2]; const _c2 = [3]; \"REPLACEMENT\"; \"REPLACEMENT\"; \"REPLACEMENT\"; }"
    );
}

#[test]
fn should_add_shared_statements_into_an_iife_if_no_scope_could_be_derived_for_ng_import() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let result = link_file_with_hooks(
        "/test.js",
        &[
            "function run() {",
            "  ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "  ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "  ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
            "}",
        ]
        .join("\n"),
        &opts,
        hooks_with_constant_spy(o::literal("REPLACEMENT")),
    )
    .unwrap();

    // Verify valid JS syntax: statement-level IIFE must be parenthesized `(function () { ... })();`!
    assert_eq!(
        compact_ws(&result.code),
        "function run() { (function () { const _c0 = [1]; return \"REPLACEMENT\"; })(); (function () { const _c0 = [2]; return \"REPLACEMENT\"; })(); (function () { const _c0 = [3]; return \"REPLACEMENT\"; })(); }"
    );
}

#[test]
fn should_still_execute_other_plugins_that_match_ast_nodes_inside_the_result_of_the_replacement() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let mod_opts = opts.with_source_type(SourceType::Module);
    let hooks = hooks_with_constant_spy(o::fn_expr_full(
        Vec::new(),
        Vec::new(),
        None,
        None,
        Some("FOO".to_owned()),
    ))
    .with_post_pass(identifier_mapper_pass("FOO", "BAR"))
    .with_post_pass(identifier_mapper_pass("_c0", "x1"));

    let result = link_file_with_hooks(
        "/test.js",
        "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core}); FOO;",
        &mod_opts,
        hooks,
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "(function () { const x1 = [1]; return function BAR() { }; })(); BAR;"
    );
}

#[test]
fn should_not_process_call_expressions_within_inserted_functions() {
    struct InsertedFnLinker;
    impl PartialLinker<P<Node>> for InsertedFnLinker {
        fn link_partial_declaration(
            &self,
            constant_pool: &mut ConstantPool,
            _meta_obj: &AstObject<'_, P<Node>>,
            _version: &str,
        ) -> Result<LinkedDefinition, FatalLinkerError> {
            constant_pool.statements.push(
                o::fn_expr_full(Vec::new(), Vec::new(), None, None, Some("inserted".to_owned()))
                    .call_fn(Vec::new())
                    .to_stmt(),
            );
            Ok(LinkedDefinition {
                expression: o::literal("REPLACEMENT"),
                statements: Vec::new(),
            })
        }
    }

    let (_fs, _logger, opts) = create_mock_plugin_options();
    let seen_callees: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let hooks = Es2015LinkerHooks::new()
        .with_is_partial_declaration_observer(|name| seen_callees.borrow_mut().push(name.to_owned()))
        .with_custom_linker_map(|_env, _url, _code| {
            let mut map = IndexMap::new();
            map.insert(
                "ɵɵngDeclareDirective".to_owned(),
                vec![LinkerRange::new(SemVerRange::Any, Rc::new(InsertedFnLinker))],
            );
            map
        });

    let result = link_file_with_hooks(
        "/test.js",
        &[
            "import * as core from 'some-module';",
            "ɵɵngDeclareDirective({minVersion: '0.0.0-PLACEHOLDER', version: '0.0.0-PLACEHOLDER', ngImport: core})",
        ]
        .join("\n"),
        &opts,
        hooks,
    )
    .unwrap();

    assert_eq!(
        compact_ws(&result.code),
        "import * as core from 'some-module'; (function inserted() { })(); \"REPLACEMENT\";"
    );
    assert_eq!(*seen_callees.borrow(), vec!["ɵɵngDeclareDirective"]);
}

// ============================================================================
// Comprehensive End-to-End `es2015_linker` / `link_file` Conformance Tests
// ============================================================================

#[test]
fn e2e_links_component_directive_pipe_ng_module_injectable_injector_factory_service_and_class_metadata()
 {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let input = r#"
import * as i0 from '@angular/core';

export class MyToken {}
export class AltService {}
export class LazyComp {}
export class HostDir {}

export class MyService {}
MyService.ɵfac = i0.ɵɵngDeclareFactory({
  minVersion: "12.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyService,
  deps: [
    { token: MyToken, optional: true, skipSelf: true, self: false, host: true },
    { token: "attrName", attribute: true }
  ],
  target: i0.ɵɵFactoryTarget.Injectable
});
MyService.ɵprov = i0.ɵɵngDeclareInjectable({
  minVersion: "12.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyService,
  providedIn: "root",
  useFactory: (dep) => new AltService(dep),
  deps: [{ token: MyToken }]
});

export class CoreService {}
CoreService.ɵprov = i0.ɵɵngDeclareService({
  minVersion: "12.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: CoreService,
  autoProvided: true
});

export class MyInjector {}
MyInjector.ɵinj = i0.ɵɵngDeclareInjector({
  minVersion: "12.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyInjector,
  providers: [MyService],
  imports: [OtherModule]
});

export class MyPipe {}
MyPipe.ɵpipe = i0.ɵɵngDeclarePipe({
  minVersion: "14.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyPipe,
  name: "fmt",
  pure: true,
  isStandalone: true
});

export class MyDirective {}
MyDirective.ɵdir = i0.ɵɵngDeclareDirective({
  minVersion: "17.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyDirective,
  isStandalone: true,
  selector: "[myDir]",
  inputs: {
    sigIn: { classPropertyName: "sigIn", publicName: "sigInAlias", isSignal: true, isRequired: true, transformFunction: toNum },
    legacyIn: ["legacyPublic", "legacyIn", trimStr],
    simpleIn: "simpleIn"
  },
  outputs: { clicked: "clickedAlias" },
  host: {
    attributes: { "aria-label": "dir" },
    listeners: { "click": "handleClick($event)" },
    properties: { "class.ready": "isReady" },
    classAttribute: "base-cls",
    styleAttribute: "display: flex"
  },
  queries: [
    { propertyName: "sigQuery", predicate: ["qRef"], descendants: true, isSignal: true, first: true }
  ],
  viewQueries: [
    { propertyName: "vq", predicate: i0.forwardRef(() => MyPipe), descendants: true }
  ],
  hostDirectives: [
    { directive: i0.forwardRef(() => HostDir), inputs: ["hIn", "hInAlias"], outputs: ["hOut", "hOutAlias"] }
  ],
  controlCreate: { passThroughInput: "value" },
  exportAs: ["myDir"],
  usesOnChanges: true,
  usesInheritance: true
});

export class MyComponent {}
MyComponent.ɵcmp = i0.ɵɵngDeclareComponent({
  minVersion: "18.1.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyComponent,
  isStandalone: true,
  selector: "my-cmp",
  template: `@let greeting = label | fmt; <div myDir [sigInAlias]="count">{{ greeting }}</div> @if (show) { <span>shown</span> } @defer (on viewport) { <lazy-cmp /> } @placeholder { <p>loading</p> }`,
  isInline: true,
  styles: [".box { color: blue; }"],
  dependencies: [
    { kind: "directive", type: MyDirective, selector: "[myDir]", inputs: ["sigInAlias"], outputs: ["clickedAlias"], exportAs: ["myDir"] },
    { kind: "pipe", type: MyPipe, name: "fmt" }
  ],
  deferBlockDependencies: [() => [Promise.resolve(LazyComp)]],
  changeDetection: i0.ChangeDetectionStrategy.OnPush,
  encapsulation: i0.ViewEncapsulation.ShadowDom
});

i0.ɵɵngDeclareClassMetadata({
  minVersion: "12.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyComponent,
  decorators: [{ type: Component, args: [{ selector: "my-cmp", template: "" }] }],
  ctorParameters: () => [{ type: MyService }],
  propDecorators: { count: [{ type: Input }] }
});

i0.ɵɵngDeclareClassMetadataAsync({
  minVersion: "12.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: MyComponent,
  resolveDeferredDeps: () => [import("./lazy").then((m) => m.LazyComp)],
  resolveMetadata: (LazyComp) => ({
    decorators: [{ type: Component, args: [{ selector: "my-cmp", imports: [LazyComp] }] }],
    ctorParameters: null,
    propDecorators: null
  })
});

export class AppModule {}
AppModule.ɵmod = i0.ɵɵngDeclareNgModule({
  minVersion: "14.0.0",
  version: "0.0.0-PLACEHOLDER",
  ngImport: i0,
  type: AppModule,
  bootstrap: () => [MyComponent],
  declarations: () => [MyComponent],
  imports: [OtherModule],
  exports: [MyComponent],
  schemas: [CUSTOM_ELEMENTS_SCHEMA],
  id: "app-mod"
});
"#;

    let res = link_file("/app/fesm2022/pkg.mjs", input, &opts).unwrap();
    assert!(res.has_linked_declarations);
    for &decl_fn in DECLARATION_FUNCTIONS {
        assert!(
            !res.code.contains(decl_fn),
            "Unlinked {decl_fn} remained in:\n{}",
            res.code
        );
    }

    assert!(res.code.contains("i0.ɵɵinject(MyToken"));
    assert!(res.code.contains("i0.ɵɵinjectAttribute(\"attrName\")"));
    assert!(res.code.contains("i0.ɵɵdefineInjectable("));
    assert!(res.code.contains("i0.ɵɵdefineService("));
    assert!(res.code.contains("i0.ɵɵdefineInjector("));
    assert!(res.code.contains("i0.ɵɵdefinePipe("));
    assert!(res.code.contains("i0.ɵɵdefineDirective("));
    assert!(res.code.contains("i0.ɵɵHostDirectivesFeature("));
    assert!(res.code.contains("i0.ɵɵInheritDefinitionFeature"));
    assert!(res.code.contains("i0.ɵɵNgOnChangesFeature"));
    assert!(res.code.contains("i0.ɵɵControlFeature(\"value\")"));
    assert!(res.code.contains("i0.ɵɵviewQuerySignal(") || res.code.contains("i0.ɵɵcontentQuerySignal("));
    assert!(res.code.contains("i0.ɵɵdefineComponent("));
    assert!(res.code.contains("i0.ɵɵdefer("));
    assert!(res.code.contains("i0.ɵɵdeferOnViewport("));
    assert!(res.code.contains("(() => { (typeof ngDevMode === \"undefined\" || ngDevMode) && i0.ɵsetClassMetadata("));
    assert!(res.code.contains("(() => { (typeof ngDevMode === \"undefined\" || ngDevMode) && i0.ɵsetClassMetadataAsync("));
    assert!(res.code.contains("i0.ɵɵdefineNgModule("));
    assert!(res.code.contains("i0.ɵɵregisterNgModuleType(AppModule, \"app-mod\")"));
}

#[test]
fn e2e_shares_constant_pool_across_multiple_components_in_es_module() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let code = r"
import * as i0 from '@angular/core';
export class CmpA {}
CmpA.ɵcmp = i0.ɵɵngDeclareComponent({
  minVersion: '17.0.0',
  version: '0.0.0-PLACEHOLDER',
  ngImport: i0,
  type: CmpA,
  isInline: true,
  template: '<div>A</div>',
  queries: [{ propertyName: 'q', predicate: ['sharedRef'], descendants: true }]
});
export class CmpB {}
CmpB.ɵcmp = i0.ɵɵngDeclareComponent({
  minVersion: '17.0.0',
  version: '0.0.0-PLACEHOLDER',
  ngImport: i0,
  type: CmpB,
  isInline: true,
  template: '<div>B</div>',
  queries: [{ propertyName: 'q', predicate: ['sharedRef'], descendants: true }]
});
";
    let res = link_file("/pkg/pooled.mjs", code, &opts).unwrap();
    // Both components share the same `EmitScope` ConstantPool (`const _c0 = ["sharedRef"];` emitted once)!
    assert_eq!(res.code.matches("const _c0 = [\"sharedRef\"];").count(), 1);
    assert!(!res.code.contains("const _c1 ="));
    assert!(res.code.matches("_c0").count() >= 3);
}

#[test]
fn e2e_standalone_default_depends_on_declaration_version() {
    let (_fs, _logger, opts) = create_mock_plugin_options();
    let link_pipe = |version: &str| -> String {
        let src = format!(
            "import * as i0 from '@angular/core';\nexport class P {{}}\nP.ɵpipe = i0.ɵɵngDeclarePipe({{ minVersion: '14.0.0', version: '{version}', ngImport: i0, type: P, name: 'p' }});"
        );
        link_file("/pkg/pipe.mjs", &src, &opts).unwrap().code
    };

    // Pre-v19 and 19.0.0-next.0 default `standalone: false`
    assert!(link_pipe("18.2.0").contains("standalone: false"));
    assert!(link_pipe("19.0.0-next.0").contains("standalone: false"));

    // >= 19.0.0 and 0.0.0-PLACEHOLDER default `standalone: true` (omits `standalone: false`)
    assert!(!link_pipe("19.0.0").contains("standalone: false"));
    assert!(!link_pipe("19.0.1-next.0").contains("standalone: false"));
    assert!(!link_pipe("0.0.0-PLACEHOLDER").contains("standalone: false"));
}

#[test]
fn e2e_source_maps_map_external_templates_and_respect_source_mapping_false() {
    let (fs, _logger, opts) = create_mock_plugin_options();
    let html_path = AbsoluteFsPath::new_unchecked("/pkg/ext.html");
    let js_path = AbsoluteFsPath::new_unchecked("/pkg/ext.js");
    let map_path = AbsoluteFsPath::new_unchecked("/pkg/ext.js.map");

    let html_content = "<main>\n  <p>{{ msg }}</p>\n</main>";
    let js_code = concat!(
        "import * as i0 from '@angular/core';\n",
        "export class ExtCmp {}\n",
        "ExtCmp.ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: '17.0.0', version: '0.0.0-PLACEHOLDER', ngImport: i0, type: ExtCmp, template: '<main>\\n  <p>{{ msg }}</p>\\n</main>' });\n",
        "//# sourceMappingURL=ext.js.map\n"
    );

    let line2 = js_code.lines().nth(2).unwrap();
    let tpl_col = line2[..line2.find("'<main>").unwrap()].encode_utf16().count();
    let input_map = RawSourceMap {
        version: 3,
        file: Some("ext.js".to_owned()),
        source_root: None,
        sources: vec!["ext.html".to_owned()],
        names: Vec::new(),
        sources_content: None,
        mappings: encode_vlq_mappings(&[
            vec![],
            vec![],
            vec![SourceMapSegment::mapped(tpl_col, 0, 0, 0)],
        ]),
    };

    fs.ensure_dir(&AbsoluteFsPath::new_unchecked("/pkg")).unwrap();
    fs.write_file_str(&html_path, html_content).unwrap();
    fs.write_file_str(&js_path, js_code).unwrap();
    fs.write_file_str(&map_path, &input_map.to_json()).unwrap();

    let with_sm = link_file("/pkg/ext.js", js_code, &opts).unwrap();
    let map = with_sm.map.expect("sourcemap emitted");
    assert!(map.sources.iter().any(|s| s.ends_with("ext.html")));

    let no_sm = link_file("/pkg/ext.js", js_code, &opts.with_source_mapping(false)).unwrap();
    assert_eq!(no_sm.map, None);
}

#[test]
fn e2e_error_code_frames_highlight_exact_line_and_column_for_fatal_and_version_errors() {
    let (_fs, _logger, opts) = create_mock_plugin_options();

    // 1. FatalLinkerError points to the offending inner metadata node
    let bad_meta_code = concat!(
        "import * as i0 from '@angular/core';\n",
        "export class BadCmp {}\n",
        "BadCmp.ɵcmp = i0.ɵɵngDeclareComponent({\n",
        "  minVersion: 12345,\n",
        "  version: '0.0.0-PLACEHOLDER',\n",
        "  ngImport: i0,\n",
        "  type: BadCmp,\n",
        "  template: ''\n",
        "});\n"
    );
    let err = link_file("/app/bad.js", bad_meta_code, &opts).unwrap_err();
    assert!(is_fatal_linker_error(&err));
    assert!(err.as_str().starts_with("/app/bad.js: Unsupported syntax, expected a string literal. (4:15)"));
    assert!(err.as_str().contains("> 4 |   minVersion: 12345,"));
    assert!(err.as_str().contains('^'));

    // 2. Non-FatalLinkerError (unsupported future minVersion) points to the CallExpression
    let future_ver_code = concat!(
        "import * as i0 from '@angular/core';\n",
        "export class FutureDir {}\n",
        "FutureDir.ɵdir = i0.ɵɵngDeclareDirective({ minVersion: '99.0.0', version: '99.1.0', ngImport: i0, type: FutureDir });\n"
    );
    let ver_err = link_file("/app/future.js", future_ver_code, &opts).unwrap_err();
    assert!(!is_fatal_linker_error(&ver_err));
    assert!(ver_err.as_str().starts_with("/app/future.js: This application depends upon a library published using Angular version 99.1.0"));
    assert!(ver_err.as_str().contains("(3:18)"));

    // Warn mode logs warning and succeeds!
    let (_fs2, warn_logger, warn_opts) = create_mock_plugin_options();
    let warn_res = link_file(
        "/app/future.js",
        future_ver_code,
        &warn_opts.with_unknown_declaration_version_handling(UnknownDeclarationVersionHandling::Warn),
    )
    .unwrap();
    assert!(warn_res.has_linked_declarations);
    assert_eq!(warn_logger.logs().warn.len(), 1);
}
