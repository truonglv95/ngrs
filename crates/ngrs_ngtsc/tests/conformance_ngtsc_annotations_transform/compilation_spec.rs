//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/transform/test/compilation_spec.ts`.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast::{BOOL_TYPE, literal};
use ngrs_ngtsc::diagnostics::FatalDiagnosticError;
use ngrs_ngtsc::file_system::testing::{MockOsKind, init_mock_file_system};
use ngrs_ngtsc::file_system::{AbsoluteFsPath, NgtscCompilerHost, absolute_from, get_file_system};
use ngrs_ngtsc::incremental::NOOP_INCREMENTAL_BUILD;
use ngrs_ngtsc::incremental::semantic_graph::SemanticSymbolRef;
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::reflection::{ClassDeclaration, Decorator, TypeScriptReflectionHost};
use ngrs_ngtsc::transform::{
    AnalysisOutput, CompilationMode, CompileResult, DecoratorHandler, DetectResult,
    DtsTransformRegistry, HandlerPrecedence, ResolveResult, SourceFileTypeIdentifier,
    TraitCompiler, TraitCompilerOptions, TraitState,
};
use pretty_assertions::assert_eq;
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};
use tsrs_tsoptions::new_parsed_command_line;

struct FakeSfTypeIdentifier;

impl SourceFileTypeIdentifier for FakeSfTypeIdentifier {
    fn is_shim(&self, _sf: P<SourceFile>) -> bool {
        false
    }

    fn is_resource(&self, _sf: P<SourceFile>) -> bool {
        false
    }
}

fn make_program_in_fs(filename: &AbsoluteFsPath, contents: &str) -> &'static Program {
    let fs = get_file_system();
    fs.ensure_dir(&filename.dirname()).expect("ensure_dir");
    fs.write_file_str(filename, contents).expect("write_file");

    let opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(opts),
        vec![filename.as_str().to_owned()],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    host.create_single_threaded_program(cmd)
}

fn get_class_decl(program: &'static Program, file: &AbsoluteFsPath, name: &str) -> ClassDeclaration {
    let sf = program
        .get_source_file(file.as_str())
        .unwrap_or_else(|| panic!("missing source file {file}"));
    for &stmt in sf.statements().nodes() {
        if let Some(cls) = ClassDeclaration::try_from_node(stmt)
            && cls.name == name
        {
            return cls;
        }
    }
    panic!("class {name} not found in {file}");
}

// ============================================================================
// Handlers
// ============================================================================

struct FakePanicDecoratorHandler;

impl DecoratorHandler for FakePanicDecoratorHandler {
    type Metadata = ();
    type Analysis = ();
    type Resolution = ();

    fn name(&self) -> &'static str {
        "FakeDecoratorHandler"
    }

    fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Primary
    }

    fn detect(
        &self,
        _node: &ClassDeclaration,
        _decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        panic!("detect should not have been called");
    }

    fn analyze(
        &self,
        _node: &ClassDeclaration,
        _metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        panic!("analyze should not have been called");
    }

    fn symbol(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
    ) -> Option<SemanticSymbolRef> {
        panic!("symbol should not have been called");
    }

    fn compile_full(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        panic!("compileFull should not have been called");
    }

    fn compile_local(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        panic!("compileLocal should not have been called");
    }
}

struct ModeDecoratorHandler {
    handler_name: &'static str,
    target_class: &'static str,
    supports_partial: bool,
}

impl DecoratorHandler for ModeDecoratorHandler {
    type Metadata = ();
    type Analysis = ();
    type Resolution = ();

    fn name(&self) -> &str {
        self.handler_name
    }

    fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Primary
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        _decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        if node.name != self.target_class {
            return None;
        }
        Some(DetectResult::new(Some(node.node), None, ()))
    }

    fn analyze(
        &self,
        _node: &ClassDeclaration,
        _metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        Ok(AnalysisOutput::of(()))
    }

    fn compile_full(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        vec![CompileResult::new(
            "compileFull",
            Some(literal(true)),
            Vec::new(),
            BOOL_TYPE,
        )]
    }

    fn compile_partial(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        self.supports_partial.then(|| {
            vec![CompileResult::new(
                "compilePartial",
                Some(literal(true)),
                Vec::new(),
                BOOL_TYPE,
            )]
        })
    }

    fn compile_local(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        vec![CompileResult::new(
            "compileLocal",
            Some(literal(true)),
            Vec::new(),
            BOOL_TYPE,
        )]
    }
}

#[derive(Default)]
#[allow(clippy::struct_field_names)]
struct SpyCounters {
    resolve_calls: Cell<usize>,
    register_calls: Cell<usize>,
    update_resources_calls: Cell<usize>,
}

struct TestDecoratorHandler {
    spies: Rc<SpyCounters>,
}

impl DecoratorHandler for TestDecoratorHandler {
    type Metadata = ();
    type Analysis = ();
    type Resolution = ();

    fn name(&self) -> &'static str {
        "TestDecoratorHandler"
    }

    fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Primary
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        _decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        if node.name != "Test" {
            return None;
        }
        Some(DetectResult::new(Some(node.node), None, ()))
    }

    fn analyze(
        &self,
        _node: &ClassDeclaration,
        _metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        Ok(AnalysisOutput::of(()))
    }

    fn register(&self, _node: &ClassDeclaration, _analysis: &Self::Analysis) {
        self.spies.register_calls.set(self.spies.register_calls.get() + 1);
    }

    fn resolve(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        self.spies.resolve_calls.set(self.spies.resolve_calls.get() + 1);
        Ok(ResolveResult::default())
    }

    fn update_resources(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
        self.spies
            .update_resources_calls
            .set(self.spies.update_resources_calls.get() + 1);
    }

    fn compile_full(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        vec![CompileResult::new(
            "compileFull",
            Some(literal(true)),
            Vec::new(),
            BOOL_TYPE,
        )]
    }

    fn compile_local(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        vec![CompileResult::new(
            "compileLocal",
            Some(literal(true)),
            Vec::new(),
            BOOL_TYPE,
        )]
    }
}

struct FakeComponentHandler {
    standalone: bool,
}

impl DecoratorHandler for FakeComponentHandler {
    type Metadata = ();
    type Analysis = bool;
    type Resolution = ();

    fn name(&self) -> &'static str {
        "FakeComponentHandler"
    }

    fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Primary
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        _decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        if node.name != "Cmp" {
            return None;
        }
        Some(DetectResult::new(Some(node.node), None, ()))
    }

    fn is_standalone(&self, _analysis: &Self::Analysis) -> bool {
        self.standalone
    }

    fn analyze(
        &self,
        _node: &ClassDeclaration,
        _metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        Ok(AnalysisOutput::of(self.standalone))
    }

    fn compile_full(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        panic!("Should not be called");
    }

    fn compile_local(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        panic!("Should not be called");
    }
}

// ============================================================================
// Tests (9 `it` blocks)
// ============================================================================

#[test]
fn should_not_run_decoration_handlers_against_declaration_files() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.d.ts");
    let program = make_program_in_fs(&filename, "export declare class SomeDirective {}");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let mut compiler = TraitCompiler::new(
        vec![Box::new(FakePanicDecoratorHandler)],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_perf(&NOOP_PERF_RECORDER)
            .with_incremental_build(&NOOP_INCREMENTAL_BUILD)
            .with_compile_non_exported_classes(true)
            .with_compilation_mode(CompilationMode::Full)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);

    assert!(source_file.is_declaration_file());
    assert!(compiler.get_analyzed_records().is_empty());
}

#[test]
fn compilation_mode_should_run_partial_compilation_when_implemented_if_compilation_mode_is_partial()
{
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(
        &filename,
        "export class Full {}\nexport class Partial {}",
    );
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let mut compiler = TraitCompiler::new(
        vec![
            Box::new(ModeDecoratorHandler {
                handler_name: "PartialDecoratorHandler",
                target_class: "Partial",
                supports_partial: true,
            }),
            Box::new(ModeDecoratorHandler {
                handler_name: "FullDecoratorHandler",
                target_class: "Full",
                supports_partial: false,
            }),
        ],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_perf(&NOOP_PERF_RECORDER)
            .with_incremental_build(&NOOP_INCREMENTAL_BUILD)
            .with_compile_non_exported_classes(true)
            .with_compilation_mode(CompilationMode::Partial)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);
    compiler.resolve();

    let partial_decl = get_class_decl(program, &filename, "Partial");
    let partial_res = compiler
        .compile(partial_decl.node, &mut ConstantPool::default())
        .unwrap();
    assert_eq!(partial_res.len(), 1);
    assert_eq!(partial_res[0].name, "compilePartial");

    let full_decl = get_class_decl(program, &filename, "Full");
    let full_res = compiler
        .compile(full_decl.node, &mut ConstantPool::default())
        .unwrap();
    assert_eq!(full_res.len(), 1);
    assert_eq!(full_res[0].name, "compileFull");
}

#[test]
fn compilation_mode_should_run_local_compilation_when_compilation_mode_is_local() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(&filename, "export class Full {}\nexport class Local {}");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let mut compiler = TraitCompiler::new(
        vec![
            Box::new(ModeDecoratorHandler {
                handler_name: "LocalDecoratorHandler",
                target_class: "Local",
                supports_partial: false,
            }),
            Box::new(ModeDecoratorHandler {
                handler_name: "FullDecoratorHandler",
                target_class: "Full",
                supports_partial: false,
            }),
        ],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_perf(&NOOP_PERF_RECORDER)
            .with_incremental_build(&NOOP_INCREMENTAL_BUILD)
            .with_compile_non_exported_classes(true)
            .with_compilation_mode(CompilationMode::Local)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);
    compiler.resolve();

    let local_decl = get_class_decl(program, &filename, "Local");
    let local_res = compiler
        .compile(local_decl.node, &mut ConstantPool::default())
        .unwrap();
    assert_eq!(local_res.len(), 1);
    assert_eq!(local_res[0].name, "compileLocal");

    let full_decl = get_class_decl(program, &filename, "Full");
    let full_res = compiler
        .compile(full_decl.node, &mut ConstantPool::default())
        .unwrap();
    assert_eq!(full_res.len(), 1);
    assert_eq!(full_res[0].name, "compileLocal");
}

#[test]
fn compilation_mode_should_run_full_compilation_if_compilation_mode_is_full() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(
        &filename,
        "export class Full {}\nexport class Partial {}\nexport class Local {}",
    );
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let mut compiler = TraitCompiler::new(
        vec![
            Box::new(ModeDecoratorHandler {
                handler_name: "LocalDecoratorHandler",
                target_class: "Local",
                supports_partial: false,
            }),
            Box::new(ModeDecoratorHandler {
                handler_name: "PartialDecoratorHandler",
                target_class: "Partial",
                supports_partial: true,
            }),
            Box::new(ModeDecoratorHandler {
                handler_name: "FullDecoratorHandler",
                target_class: "Full",
                supports_partial: false,
            }),
        ],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_perf(&NOOP_PERF_RECORDER)
            .with_incremental_build(&NOOP_INCREMENTAL_BUILD)
            .with_compile_non_exported_classes(true)
            .with_compilation_mode(CompilationMode::Full)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);
    compiler.resolve();

    for cls_name in ["Local", "Partial", "Full"] {
        let decl = get_class_decl(program, &filename, cls_name);
        let res = compiler
            .compile(decl.node, &mut ConstantPool::default())
            .unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].name, "compileFull");
    }
}

#[test]
fn local_compilation_should_invoke_resolve_phase() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(&filename, "export class Test {}");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let spies = Rc::new(SpyCounters::default());
    let mut compiler = TraitCompiler::new(
        vec![Box::new(TestDecoratorHandler {
            spies: Rc::clone(&spies),
        })],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_compilation_mode(CompilationMode::Local)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);
    compiler.resolve();

    assert_eq!(spies.resolve_calls.get(), 1);
}

#[test]
fn local_compilation_should_invoke_register_phase() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(&filename, "export class Test {}");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let spies = Rc::new(SpyCounters::default());
    let mut compiler = TraitCompiler::new(
        vec![Box::new(TestDecoratorHandler {
            spies: Rc::clone(&spies),
        })],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_compilation_mode(CompilationMode::Local)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);
    compiler.resolve();

    assert_eq!(spies.register_calls.get(), 1);
}

#[test]
fn local_compilation_should_not_call_update_resources() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(&filename, "export class Test {}");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let spies = Rc::new(SpyCounters::default());
    let mut compiler = TraitCompiler::new(
        vec![Box::new(TestDecoratorHandler {
            spies: Rc::clone(&spies),
        })],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_compilation_mode(CompilationMode::Local)
            .with_source_file_type_identifier(&sf_id),
    );
    let decl = get_class_decl(program, &filename, "Test");
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);
    compiler.resolve();
    compiler.update_resources(decl.node);

    assert_eq!(spies.update_resources_calls.get(), 0);
}

#[test]
fn non_exported_classes_should_skip_non_exported_non_standalone_components() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(&filename, "class Cmp {} // Not exported!");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let mut compiler = TraitCompiler::new(
        vec![Box::new(FakeComponentHandler { standalone: false })],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_compile_non_exported_classes(false)
            .with_compilation_mode(CompilationMode::Full)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);

    let cmp_decl = get_class_decl(program, &filename, "Cmp");
    let record = compiler.record_for(&cmp_decl).expect("expected ClassRecord");
    assert_eq!(record.traits.len(), 1);
    assert_eq!(record.traits[0].state, TraitState::Analyzed);
    assert!(record.traits[0].analysis.is_none());
}

#[test]
fn non_exported_classes_should_not_skip_non_exported_standalone_components() {
    init_mock_file_system(MockOsKind::Unix, None);
    let filename = absolute_from("/test.ts");
    let program = make_program_in_fs(&filename, "class Cmp {} // Not exported!");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let dts_reg = DtsTransformRegistry::new();
    let sf_id = FakeSfTypeIdentifier;
    let mut compiler = TraitCompiler::new(
        vec![Box::new(FakeComponentHandler { standalone: true })],
        &reflection_host,
        TraitCompilerOptions::new(&dts_reg)
            .with_compile_non_exported_classes(false)
            .with_compilation_mode(CompilationMode::Full)
            .with_source_file_type_identifier(&sf_id),
    );
    let source_file = program.get_source_file(filename.as_str()).unwrap();
    compiler.analyze_sync(source_file);

    let cmp_decl = get_class_decl(program, &filename, "Cmp");
    let record = compiler.record_for(&cmp_decl).expect("expected ClassRecord");
    assert_eq!(record.traits.len(), 1);
    assert_ne!(record.traits[0].state, TraitState::Skipped);
    assert!(record.traits[0].analysis.is_some());
}
