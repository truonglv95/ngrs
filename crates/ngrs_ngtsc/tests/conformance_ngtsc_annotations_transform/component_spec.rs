//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/component/test/component_spec.ts`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ngrs_compiler::constant_pool::ConstantPool;
use ngrs_compiler::core::ViewEncapsulation;
use ngrs_ngtsc::annotations::common::{
    InjectableClassRegistry, JitDeclarationRegistry, NoopReferencesRegistry,
};
use ngrs_ngtsc::annotations::component::ComponentResourceLoader;
use ngrs_ngtsc::annotations::{ComponentDecoratorHandler, ComponentHandlerOptions};
use ngrs_ngtsc::cycles::{CycleAnalyzer, ImportGraph};
use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnostic, ng_error_code};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::imports::{
    DeferredSymbolTracker, ImportedSymbolsTracker, ModuleResolver, Reference, ReferenceEmitter,
};
use ngrs_ngtsc::metadata::{
    CompoundMetadataReader, DtsMetadataReader, LocalMetadataRegistry, MetadataReader,
    ResourceRegistry,
};
use ngrs_ngtsc::partial_evaluator::PartialEvaluator;
use ngrs_ngtsc::perf::{NOOP_PERF_RECORDER, noop_perf_recorder};
use ngrs_ngtsc::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use ngrs_ngtsc::resource::ResourceLoaderContext;
use ngrs_ngtsc::scope::{
    LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver, TypeCheckScopeRegistry,
};
use ngrs_ngtsc::transform::CompilationMode;
use ngrs_ngtsc::util::typescript::{node_start, node_start_and_width};
use pretty_assertions::assert_eq;
use tsrs_ast::Node;
use tsrs_core::P;

use crate::test_helpers::{MakeProgramOutput, get_class_declaration, make_program};

type ResolveFn = Box<dyn Fn(&str) -> String>;
type LoadFn = Box<dyn Fn(&str) -> String>;
type PreloadFn = Box<dyn Fn(&str, &ResourceLoaderContext) -> Result<bool, String>>;
type PreprocessFn = Box<dyn Fn(&str, &ResourceLoaderContext) -> Result<String, String>>;

#[derive(Default)]
struct StubResourceLoader {
    can_preload: Cell<bool>,
    can_preprocess: Cell<bool>,
    resolve_fn: RefCell<Option<ResolveFn>>,
    load_fn: RefCell<Option<LoadFn>>,
    preload_fn: RefCell<Option<PreloadFn>>,
    preprocess_fn: RefCell<Option<PreprocessFn>>,
}

impl ComponentResourceLoader for StubResourceLoader {
    fn can_preload(&self) -> bool {
        self.can_preload.get()
    }

    fn can_preprocess(&self) -> bool {
        self.can_preprocess.get()
    }

    fn resolve(&self, file: &str, _base_path: &str) -> Result<String, String> {
        if let Some(cb) = self.resolve_fn.borrow().as_ref() {
            Ok(cb(file))
        } else {
            Ok(file.to_owned())
        }
    }

    fn load(&self, resolved_url: &str) -> Result<String, String> {
        if let Some(cb) = self.load_fn.borrow().as_ref() {
            Ok(cb(resolved_url))
        } else {
            Ok(String::new())
        }
    }

    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        if let Some(cb) = self.preload_fn.borrow().as_ref() {
            cb(resolved_url, context)
        } else {
            panic!("Not implemented")
        }
    }

    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        if let Some(cb) = self.preprocess_fn.borrow().as_ref() {
            cb(data, context)
        } else {
            panic!("Not implemented")
        }
    }
}

#[derive(Default, Clone, Copy)]
struct SetupOpts {
    compilation_mode: Option<CompilationMode>,
    use_poisoned_data: bool,
    external_runtime_styles: bool,
}

fn with_setup<R>(
    prog_out: &MakeProgramOutput,
    opts: SetupOpts,
    f: impl FnOnce(
        &TypeScriptReflectionHost<'static>,
        &ComponentDecoratorHandler<'_, TypeScriptReflectionHost<'static>>,
        &StubResourceLoader,
        &LocalMetadataRegistry,
    ) -> R,
) -> R {
    let compilation_mode = opts.compilation_mode.unwrap_or(CompilationMode::Full);
    let reflection_host = TypeScriptReflectionHost::from_program_with_options(
        prog_out.program,
        compilation_mode == CompilationMode::Local,
        false,
    );
    let evaluator = PartialEvaluator::new(&reflection_host, None);
    let module_resolver = ModuleResolver::from_program(prog_out.program);
    let import_graph = ImportGraph::from_program(prog_out.program, noop_perf_recorder());
    let cycle_analyzer = CycleAnalyzer::new(import_graph);
    let meta_registry = Rc::new(LocalMetadataRegistry::new());
    let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
        prog_out.program,
    )));
    let compound_reader = CompoundMetadataReader::new(vec![
        Box::new(Rc::clone(&meta_registry)),
        Box::new(Rc::clone(&dts_reader)),
    ]);
    let meta_reader: &dyn MetadataReader = &compound_reader;
    let dts_resolver = MetadataDtsModuleScopeResolver::new(dts_reader, None);
    let empty_emitter = ReferenceEmitter::new(Vec::new());
    let scope_registry = Rc::new(LocalModuleScopeRegistry::new(
        meta_registry.as_ref(),
        meta_reader,
        &dts_resolver,
        &empty_emitter,
        None,
    ));
    let ref_emitter = ReferenceEmitter::new(Vec::new());
    let references_registry = NoopReferencesRegistry;
    let injectable_registry = InjectableClassRegistry::new(&reflection_host, false);
    let resource_registry = ResourceRegistry::new();
    let type_check_scope_registry = TypeCheckScopeRegistry::new(
        Rc::clone(&scope_registry),
        meta_reader,
        meta_reader,
    );
    let resource_loader = StubResourceLoader::default();
    let import_tracker = ImportedSymbolsTracker::new();
    let jit_declaration_registry = JitDeclarationRegistry::new();
    let deferred_symbol_tracker =
        RefCell::new(DeferredSymbolTracker::from_program(prog_out.program, false));

    let handler = ComponentDecoratorHandler::new(
        &reflection_host,
        &evaluator,
        meta_registry.as_ref(),
        meta_reader,
        scope_registry.as_ref(),
        scope_registry.as_ref(),
        &resource_registry,
        &resource_loader,
        &module_resolver,
        &cycle_analyzer,
        &ref_emitter,
        &references_registry,
        None,
        &injectable_registry,
        None,
        Some(&NOOP_PERF_RECORDER),
        &import_tracker,
        Some(&deferred_symbol_tracker),
        None,
        &jit_declaration_registry,
        ComponentHandlerOptions {
            enable_i18n_legacy_message_id_format: false,
            use_poisoned_data: opts.use_poisoned_data,
            compilation_mode,
            external_runtime_styles: opts.external_runtime_styles,
            ..ComponentHandlerOptions::default()
        },
    )
    .with_type_check_scope_registry(&type_check_scope_registry);

    f(&reflection_host, &handler, &resource_loader, meta_registry.as_ref())
}

fn node_source_text(node: P<Node>) -> String {
    let sf = tsrs_ast::get_source_file_of_node(node).expect("expected source file");
    let (start, width) = node_start_and_width(node, Some(sf)).expect("expected start/width");
    sf.text()[start as usize..(start + width) as usize].to_owned()
}

#[test]
fn should_produce_a_diagnostic_when_component_has_non_literal_argument() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          const TEST = '';
          @Component(TEST) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let err = handler
            .analyze(&test_cmp, &detected.metadata)
            .expect_err("Analysis should have failed");
        let diag = err.to_diagnostic();
        assert_eq!(diag.code, ng_error_code(ErrorCode::DecoratorArgNotLiteral));
        assert!(diag.file.unwrap().file_name().ends_with("entry.ts"));
        let arg0 = detected.metadata.args.as_ref().unwrap()[0];
        assert_eq!(diag.start, node_start(arg0, None));
    });
}

#[test]
fn should_keep_track_of_inline_template() {
    let template = "<span>inline</span>";
    let entry = format!(
        r"
          import {{Component}} from '@angular/core';

          @Component({{
            template: '{template}',
          }}) class TestCmp {{}}
      "
    );
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/entry.ts", &entry),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let analysis = handler
            .analyze(&test_cmp, &detected.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let tpl = analysis.resources.template.expect("expected template resource");
        assert!(tpl.path.is_none());
        assert_eq!(node_source_text(tpl.node), format!("'{template}'"));
    });
}

#[test]
fn should_keep_track_of_external_template() {
    let template_url = "/myTemplate.ng.html";
    let entry = format!(
        r"
          import {{Component}} from '@angular/core';

          @Component({{
            templateUrl: '{template_url}',
          }}) class TestCmp {{}}
      "
    );
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (template_url, "<div>hello world</div>"),
            ("/entry.ts", &entry),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let analysis = handler
            .analyze(&test_cmp, &detected.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let tpl = analysis.resources.template.expect("expected template resource");
        assert!(tpl.path.as_ref().unwrap().as_str().contains(template_url));
        assert!(node_source_text(tpl.node).contains(&format!("'{template_url}'")));
    });
}

#[test]
fn should_keep_track_of_internal_and_external_styles() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/myStyle.css", "<div>hello world</div>"),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          // These are ignored because we only attempt to store string literals
          const ignoredStyleUrl = 'asdlfkj';
          const ignoredStyle = '';
          @Component({
            template: '',
            styleUrls: ['/myStyle.css', ignoredStyleUrl],
            styles: ['a { color: red; }', 'b { color: blue; }', ignoredStyle, ...[ignoredStyle]],
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let analysis = handler
            .analyze(&test_cmp, &detected.metadata)
            .unwrap()
            .analysis
            .unwrap();
        assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(3));
    });
}

#[test]
fn should_use_an_empty_source_map_url_for_an_indirect_template() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          const TEMPLATE = '<span>indirect</span>';

          @Component({
            template: TEMPLATE,
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let analysis = handler
            .analyze(&test_cmp, &detected.metadata)
            .unwrap()
            .analysis
            .unwrap();
        assert_eq!(analysis.template.file.url, "");
    });
}

#[test]
fn does_not_emit_a_program_with_template_parse_errors() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';
          @Component({
            template: '{{x ? y }}',
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let analysis = handler
            .analyze(&test_cmp, &detected.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let symbol = handler.symbol(&test_cmp, &analysis);
        let resolution = handler.resolve(&test_cmp, &analysis, &symbol).unwrap();
        let mut pool = ConstantPool::default();
        let compile_result = handler.compile_full(
            &test_cmp,
            &analysis,
            resolution.data.as_ref().unwrap(),
            &mut pool,
        );
        assert!(compile_result.is_empty());
    });
}

#[test]
fn should_populate_external_styles_from_style_url_when_external_runtime_styles_is_enabled() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/myStyle.css", "<div>hello world</div>"),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styleUrl: '/myStyle.css',
            styles: ['a { color: red; }', 'b { color: blue; }'],
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(2));
            assert_eq!(
                analysis.meta.external_styles,
                Some(vec!["/myStyle.css".to_owned()])
            );
        },
    );
}

#[test]
fn should_populate_external_styles_from_style_urls_when_external_runtime_styles_is_enabled() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/myStyle.css", "<div>hello world</div>"),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styleUrls: ['/myStyle.css', '/myOtherStyle.css'],
            styles: ['a { color: red; }', 'b { color: blue; }'],
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(2));
            assert_eq!(
                analysis.meta.external_styles,
                Some(vec![
                    "/myStyle.css".to_owned(),
                    "/myOtherStyle.css".to_owned()
                ])
            );
        },
    );
}

#[test]
fn should_keep_default_emulated_view_encapsulation_with_style_urls_when_external_runtime_styles_is_enabled()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/myStyle.css", "<div>hello world</div>"),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styleUrls: ['/myStyle.css', '/myOtherStyle.css'],
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.meta.encapsulation, ViewEncapsulation::Emulated);
        },
    );
}

#[test]
fn should_populate_external_styles_from_template_link_element_when_external_runtime_styles_is_enabled()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/myStyle.css", "<div>hello world</div>"),
            (
                "/entry.ts",
                r#"
          import {Component} from '@angular/core';

          @Component({
            template: '<link rel="stylesheet" href="myTemplateStyle.css" />',
            styles: ['a { color: red; }', 'b { color: blue; }'],
          }) class TestCmp {}
      "#,
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(2));
            assert_eq!(
                analysis.meta.external_styles,
                Some(vec!["myTemplateStyle.css".to_owned()])
            );
        },
    );
}

#[test]
fn should_populate_external_styles_with_resolve_return_values_when_external_runtime_styles_is_enabled()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/myStyle.css", "<div>hello world</div>"),
            (
                "/entry.ts",
                r#"
          import {Component} from '@angular/core';

          @Component({
            template: '<link rel="stylesheet" href="myTemplateStyle.css" />',
            styleUrl: '/myStyle.css',
            styles: ['a { color: red; }', 'b { color: blue; }'],
          }) class TestCmp {}
      "#,
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, resource_loader, _| {
            *resource_loader.resolve_fn.borrow_mut() = Some(Box::new(|v| format!("abc/{v}")));
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(2));
            assert_eq!(
                analysis.meta.external_styles,
                Some(vec![
                    "abc//myStyle.css".to_owned(),
                    "abc/myTemplateStyle.css".to_owned()
                ])
            );
        },
    );
}

#[test]
fn should_populate_external_styles_from_inline_style_transform_when_external_runtime_styles_is_enabled()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styles: ['.abc {}']
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, resource_loader, _| {
            resource_loader.can_preload.set(true);
            resource_loader.can_preprocess.set(true);
            *resource_loader.preprocess_fn.borrow_mut() = Some(Box::new(|data, context| {
                assert_eq!(data, ".abc {}");
                assert_eq!(
                    context.containing_file.to_lowercase(),
                    absolute_from("/entry.ts").as_str().to_lowercase()
                );
                assert_eq!(context.resource_type.as_str(), "style");
                assert_eq!(context.order, Some(0));
                Ok("abc/myInlineStyle.css".to_owned())
            }));

            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            handler.preanalyze(&test_cmp, &detected.metadata).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(1));
            assert_eq!(
                analysis.meta.external_styles,
                Some(vec!["abc/myInlineStyle.css".to_owned()])
            );
            assert_eq!(analysis.meta.styles, Vec::<String>::new());
        },
    );
}

#[test]
fn should_not_populate_external_styles_from_inline_style_when_external_runtime_styles_is_enabled_and_no_transform()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styles: ['.abc {}']
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            handler.preanalyze(&test_cmp, &detected.metadata).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(1));
            assert_eq!(analysis.meta.external_styles, Some(Vec::new()));
            assert_eq!(analysis.meta.styles, vec![".abc {}".to_owned()]);
        },
    );
}

#[test]
fn should_not_populate_external_styles_from_inline_style_when_external_runtime_styles_is_enabled_and_no_preanalyze()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styles: ['.abc {}']
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts {
            external_runtime_styles: true,
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.resources.styles.as_ref().map(indexmap::IndexSet::len), Some(1));
            assert_eq!(analysis.meta.external_styles, Some(Vec::new()));
            assert_eq!(analysis.meta.styles, vec![".abc {}".to_owned()]);
        },
    );
}

#[test]
fn should_replace_inline_style_content_with_transformed_content() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styles: ['.abc {}']
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, resource_loader, _| {
            resource_loader.can_preload.set(true);
            resource_loader.can_preprocess.set(true);
            *resource_loader.preprocess_fn.borrow_mut() = Some(Box::new(|data, context| {
                assert_eq!(data, ".abc {}");
                assert_eq!(
                    context.containing_file.to_lowercase(),
                    absolute_from("/entry.ts").as_str().to_lowercase()
                );
                assert_eq!(context.resource_type.as_str(), "style");
                Ok(".xyz {}".to_owned())
            }));

            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            handler.preanalyze(&test_cmp, &detected.metadata).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.inline_styles, Some(vec![".xyz {}".to_owned()]));
        },
    );
}

#[test]
fn should_replace_template_style_element_content_for_inline_template_with_transformed_content() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '<style>.abc {}</style>',
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, resource_loader, _| {
            resource_loader.can_preload.set(true);
            resource_loader.can_preprocess.set(true);
            *resource_loader.preprocess_fn.borrow_mut() = Some(Box::new(|data, context| {
                assert_eq!(data, ".abc {}");
                assert_eq!(
                    context.containing_file.to_lowercase(),
                    absolute_from("/entry.ts").as_str().to_lowercase()
                );
                assert_eq!(context.resource_type.as_str(), "style");
                Ok(".xyz {}".to_owned())
            }));

            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            handler.preanalyze(&test_cmp, &detected.metadata).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.inline_styles, Some(vec![".xyz {}".to_owned()]));
        },
    );
}

#[test]
fn should_replace_template_style_element_content_for_external_template_with_transformed_content() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            ("/component.ng.html", "<style>.abc {}</style>"),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            templateUrl: '/component.ng.html',
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    let fs_clone = std::sync::Arc::clone(&out.fs);
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, resource_loader, _| {
            resource_loader.can_preload.set(true);
            resource_loader.can_preprocess.set(true);
            *resource_loader.resolve_fn.borrow_mut() =
                Some(Box::new(|v| absolute_from(v).as_str().to_lowercase()));
            *resource_loader.load_fn.borrow_mut() = Some(Box::new(move |v| {
                let p = absolute_from(v);
                fs_clone.read_file(&p).unwrap_or_default()
            }));
            *resource_loader.preload_fn.borrow_mut() = Some(Box::new(|_, _| Ok(true)));
            *resource_loader.preprocess_fn.borrow_mut() = Some(Box::new(|data, context| {
                assert_eq!(data, ".abc {}");
                assert_eq!(
                    context.containing_file.to_lowercase(),
                    absolute_from("/component.ng.html").as_str().to_lowercase()
                );
                assert_eq!(context.resource_type.as_str(), "style");
                Ok(".xyz {}".to_owned())
            }));

            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            handler.preanalyze(&test_cmp, &detected.metadata).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            assert_eq!(analysis.inline_styles, Some(vec![".xyz {}".to_owned()]));
        },
    );
}

#[test]
#[should_panic(expected = "Inline resource processing requires asynchronous preanalyze.")]
fn should_error_if_can_preprocess_is_true_and_async_analyze_is_not_used() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            styles: ['.abc {}']
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, resource_loader, _| {
            resource_loader.can_preload.set(true);
            resource_loader.can_preprocess.set(true);

            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let _ = handler.analyze(&test_cmp, &detected.metadata);
        },
    );
}

#[test]
fn should_not_error_if_component_has_no_inline_styles_and_can_preprocess_is_true() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
          }) class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, resource_loader, _| {
            resource_loader.can_preload.set(true);
            resource_loader.can_preprocess.set(true);
            *resource_loader.preprocess_fn.borrow_mut() = Some(Box::new(|_, _| {
                panic!("preprocessInline should not have been called.");
            }));

            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            handler.preanalyze(&test_cmp, &detected.metadata).unwrap();
            handler
                .analyze(&test_cmp, &detected.metadata)
                .expect("analyze should not fail");
        },
    );
}

#[test]
fn should_evaluate_the_name_of_animations() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/node_modules/@angular/animations/index.d.ts",
                "export declare function trigger(name: any): any",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';
          import {trigger} from '@angular/animations';

          @Component({
            template: '',
            animations: [
              trigger('animationName'),
              [trigger('nestedAnimationName')],
            ],
          })
          class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, _, meta_registry| {
            let test_cmp: ClassDeclaration =
                get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            handler.register(&test_cmp, &analysis);
            let meta = meta_registry
                .get_directive_metadata(&Reference::new(test_cmp))
                .expect("expected directive metadata");
            let anim = meta
                .animation_trigger_names
                .as_ref()
                .expect("expected animationTriggerNames");
            assert_eq!(
                anim.static_trigger_names,
                vec![
                    "animationName".to_owned(),
                    "nestedAnimationName".to_owned()
                ]
            );
            assert!(!anim.includes_dynamic_animations);
        },
    );
}

#[test]
fn should_tell_if_the_animations_include_a_dynamic_value() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/node_modules/@angular/animations/index.d.ts",
                "export declare function trigger(name: any): any",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';
          import {trigger} from '@angular/animations';

          function buildComplexAnimations() {
            const name = 'complex';
            return [trigger(name)];
          }
          @Component({
            template: '',
            animations: [
              trigger('animationName'),
              buildComplexAnimations(),
            ],
          })
          class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, _, meta_registry| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            handler.register(&test_cmp, &analysis);
            let meta = meta_registry
                .get_directive_metadata(&Reference::new(test_cmp))
                .expect("expected directive metadata");
            let anim = meta
                .animation_trigger_names
                .as_ref()
                .expect("expected animationTriggerNames");
            assert_eq!(anim.static_trigger_names, vec!["animationName".to_owned()]);
            assert!(anim.includes_dynamic_animations);
        },
    );
}

#[test]
fn should_treat_complex_animations_expressions_as_dynamic() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/node_modules/@angular/animations/index.d.ts",
                "export declare function trigger(name: any): any",
            ),
            (
                "/entry.ts",
                r"
          import {Component} from '@angular/core';
          import {trigger} from '@angular/animations';

          function buildComplexAnimations() {
            const name = 'complex';
            return [trigger(name)];
          }
          @Component({
            template: '',
            animations: buildComplexAnimations(),
          })
          class TestCmp {}
      ",
            ),
        ],
        None,
        true,
    );
    with_setup(
        &out,
        SetupOpts::default(),
        |reflection_host, handler, _, meta_registry| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let analysis = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .analysis
                .unwrap();
            handler.register(&test_cmp, &analysis);
            let meta = meta_registry
                .get_directive_metadata(&Reference::new(test_cmp))
                .expect("expected directive metadata");
            let anim = meta
                .animation_trigger_names
                .as_ref()
                .expect("expected animationTriggerNames");
            assert!(anim.includes_dynamic_animations);
            assert!(anim.static_trigger_names.is_empty());
        },
    );
}

// ============================================================================
// describe('localCompilation')
// ============================================================================

#[test]
fn local_compilation_should_not_produce_diagnostic_for_cross_file_imports_in_standalone_component()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
            import {Component} from '@angular/core';
            import {SomeModule} from './some_where';

            @Component({
              selector: 'main',
              template: '<span>Hi!</span>',
              imports: [SomeModule],
            }) class TestCmp {}
        ",
            ),
        ],
        None,
        false,
    );
    with_setup(
        &out,
        SetupOpts {
            compilation_mode: Some(CompilationMode::Local),
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let res = handler.analyze(&test_cmp, &detected.metadata).unwrap();
            assert!(res.diagnostics.is_none());
        },
    );
}

#[test]
fn local_compilation_should_populate_foreign_imports_with_foreign_components() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/node_modules/@angular/core/src/render3/foreign_import.ts",
                "export function foreignImport(render: any): any {}",
            ),
            (
                "/entry.ts",
                r"
              import {Component} from '@angular/core';
              import {foreignImport} from '@angular/core/src/render3/foreign_import';

              function FancyButton() {}
              function FancyMenu() {}

              function frameworkImport(component: unknown) {
                return foreignImport(() => {/* render component */});
              }

              @Component({
                selector: 'main',
                template: '',
                foreignImports: [
                  frameworkImport(FancyButton),
                  frameworkImport(FancyMenu),
                ],
              }) class TestCmp {}
            ",
            ),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let res = handler.analyze(&test_cmp, &detected.metadata).unwrap();
        assert!(res.diagnostics.is_none());
        let foreign = res
            .analysis
            .unwrap()
            .foreign_imports
            .expect("expected foreignImports");
        assert_eq!(foreign.len(), 2);
        assert_eq!(foreign[0].name, "FancyButton");
        assert_eq!(foreign[1].name, "FancyMenu");
    });
}

#[test]
fn local_compilation_should_support_import_aliases_in_foreign_imports() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/node_modules/@angular/core/src/render3/foreign_import.ts",
                "export function foreignImport(render: any): any {}",
            ),
            ("/original.ts", "export function Original() {}"),
            (
                "/entry.ts",
                r"
              import {Component} from '@angular/core';
              import {foreignImport} from '@angular/core/src/render3/foreign_import';
              import {Original as Alias} from './original';

              function frameworkImport(component: unknown) {
                return foreignImport(() => {/* render component */});
              }

              @Component({
                selector: 'main',
                template: '',
                foreignImports: [
                  frameworkImport(Alias),
                ],
              }) class TestCmp {}
            ",
            ),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        let res = handler.analyze(&test_cmp, &detected.metadata).unwrap();
        assert!(res.diagnostics.is_none());
        let foreign = res
            .analysis
            .unwrap()
            .foreign_imports
            .expect("expected foreignImports");
        assert_eq!(foreign.len(), 1);
        assert_eq!(foreign[0].name, "Alias");
    });
}

fn analyze_foreign_imports(foreign_imports_expr: &str) -> Option<Vec<NgDiagnostic>> {
    let entry = format!(
        r"
                import {{Component}} from '@angular/core';
                import {{foreignImport}} from '@angular/core/src/render3/foreign_import';

                function FancyButton() {{}}

                function frameworkImport(component?: unknown, extra?: unknown) {{
                  return foreignImport(() => {{/* render component */}});
                }}
                const mod = {{frameworkImport}};
                const imports: any[] = [];

                @Component({{
                  template: '',
                  foreignImports: {foreign_imports_expr},
                }}) class TestCmp {{}}
              "
    );
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/node_modules/@angular/core/src/render3/foreign_import.ts",
                "export function foreignImport(render: any): any {}",
            ),
            ("/entry.ts", &entry),
        ],
        None,
        true,
    );
    with_setup(&out, SetupOpts::default(), |reflection_host, handler, _, _| {
        let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
        let decs = reflection_host
            .get_decorators_of_declaration(test_cmp.node)
            .unwrap();
        let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
        handler
            .analyze(&test_cmp, &detected.metadata)
            .unwrap()
            .diagnostics
    })
}

#[test]
fn invalid_foreign_imports_should_produce_diagnostic_when_entry_is_not_a_call_expression() {
    let diagnostics = analyze_foreign_imports("[FancyButton]").expect("expected diagnostics");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].flatten_message(),
        "Each foreign import must be a call expression, e.g. 'myImport(MyComponent)'."
    );
}

#[test]
fn invalid_foreign_imports_should_produce_diagnostic_when_callee_is_not_a_simple_identifier() {
    let diagnostics =
        analyze_foreign_imports("[mod.frameworkImport(FancyButton)]").expect("expected diagnostics");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].flatten_message(),
        "The foreign import function must be a simple identifier, e.g. 'myImport(MyComponent)'."
    );
}

#[test]
fn invalid_foreign_imports_should_produce_diagnostic_when_call_receives_wrong_number_of_arguments()
{
    let diagnostics = analyze_foreign_imports("[frameworkImport()]").expect("expected diagnostics");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].flatten_message(),
        "Foreign import calls must receive exactly one argument, e.g. 'myImport(MyComponent)'."
    );
}

#[test]
fn invalid_foreign_imports_should_produce_diagnostic_when_argument_is_not_a_simple_identifier() {
    let diagnostics =
        analyze_foreign_imports("[frameworkImport('FancyButton')]").expect("expected diagnostics");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].flatten_message(),
        "The component reference passed to the foreign import must be a simple identifier, e.g. 'myImport(MyComponent)'."
    );
}

#[test]
fn invalid_foreign_imports_should_produce_diagnostic_when_foreign_imports_is_not_an_array_literal()
{
    let diagnostics = analyze_foreign_imports("imports").expect("expected diagnostics");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].flatten_message(),
        "'foreignImports' must be an array of foreign imports, e.g. 'foreignImports: [myImport(MyComponent)]'."
    );
}

#[test]
fn local_compilation_should_produce_diagnostic_for_imports_in_non_standalone_component() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any;",
            ),
            (
                "/entry.ts",
                r"
            import {Component} from '@angular/core';
            import {SomeModule} from './some_where';

            @Component({
              selector: 'main',
              template: '<span>Hi!</span>',
              imports: [SomeModule],
              standalone: false,
            }) class TestCmp {}
        ",
            ),
        ],
        None,
        false,
    );
    with_setup(
        &out,
        SetupOpts {
            compilation_mode: Some(CompilationMode::Local),
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let diags = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .diagnostics
                .expect("expected diagnostics");
            assert!(
                diags.iter().any(|d| {
                    d.code == ng_error_code(ErrorCode::ComponentNotStandalone)
                        && d.flatten_message().contains("'imports' is only valid")
                }),
                "actual: {diags:?}"
            );
        },
    );
}

#[test]
fn local_compilation_should_not_produce_diagnostic_for_cross_file_schemas_in_standalone_component()
{
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any; export const CUSTOM_ELEMENTS_SCHEMA: any;",
            ),
            (
                "/entry.ts",
                r"
            import {Component, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';
            import {SomeModule} from './some_where';

            @Component({
              selector: 'main',
              template: '<span>Hi!</span>',
              schemas: [CUSTOM_ELEMENTS_SCHEMA],
            }) class TestCmp {}
        ",
            ),
        ],
        None,
        false,
    );
    with_setup(
        &out,
        SetupOpts {
            compilation_mode: Some(CompilationMode::Local),
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let res = handler.analyze(&test_cmp, &detected.metadata).unwrap();
            assert!(res.diagnostics.is_none());
        },
    );
}

#[test]
fn local_compilation_should_produce_diagnostic_for_schemas_in_non_standalone_component() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Component: any; export const CUSTOM_ELEMENTS_SCHEMA: any;",
            ),
            (
                "/entry.ts",
                r"
            import {Component, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';
            import {SomeModule} from './some_where';

            @Component({
              selector: 'main',
              standalone: false,
              template: '<span>Hi!</span>',
              schemas: [CUSTOM_ELEMENTS_SCHEMA],
            }) class TestCmp {}
        ",
            ),
        ],
        None,
        false,
    );
    with_setup(
        &out,
        SetupOpts {
            compilation_mode: Some(CompilationMode::Local),
            ..SetupOpts::default()
        },
        |reflection_host, handler, _, _| {
            let test_cmp = get_class_declaration(out.program, "/entry.ts", "TestCmp");
            let decs = reflection_host
                .get_decorators_of_declaration(test_cmp.node)
                .unwrap();
            let detected = handler.detect(&test_cmp, Some(&decs)).unwrap();
            let diags = handler
                .analyze(&test_cmp, &detected.metadata)
                .unwrap()
                .diagnostics
                .expect("expected diagnostics");
            assert!(
                diags.iter().any(|d| {
                    d.code == ng_error_code(ErrorCode::ComponentNotStandalone)
                        && d.flatten_message().contains("'schemas' is only valid")
                }),
                "actual: {diags:?}"
            );
        },
    );
}
