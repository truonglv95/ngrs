// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_constructor_spec.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, MappedPropertyValue};
use ngrs_compiler::typecheck::api::{TcbInputMapping, TypeCtorFields, TypeCtorMetadata};
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, LogicalFileSystem, NgtscCompilerHost, absolute_from, get_file_system,
};
use ngrs_ngtsc::imports::{
    AbsoluteModuleStrategy, LocalIdentifierStrategy, LogicalProjectStrategy, ModuleResolver,
    Reference, ReferenceEmitter,
};
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::program_driver::{
    InliningMode, ProgramDriver, TsCreateProgramDriver, UpdateMode,
};
use ngrs_ngtsc::reflection::{ClassDeclaration, TypeScriptReflectionHost};
use ngrs_ngtsc::typecheck::{
    ShimTypeCheckingData, TemplateSourceManager, TypeCheckContextImpl, TypeCheckFile,
    TypeCheckingHost,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{SourceFile, is_identifier, is_method_declaration};
use tsrs_compiler::Program;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;

use crate::test_support::{all_enabled_config, get_class, init_fs};

const LIB_D_TS: &str = r"
    type Partial<T> = { [P in keyof T]?: T[P]; };
    type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
    type NonNullable<T> = T extends null | undefined ? never : T;
";

struct TestTypeCheckingHost {
    source_manager: Rc<TemplateSourceManager>,
}

impl TestTypeCheckingHost {
    fn new() -> Self {
        Self {
            source_manager: Rc::new(TemplateSourceManager::new()),
        }
    }
}

impl TypeCheckingHost for TestTypeCheckingHost {
    fn get_source_manager(&mut self, _sf_path: &AbsoluteFsPath) -> Rc<TemplateSourceManager> {
        Rc::clone(&self.source_manager)
    }

    fn should_check_class(&mut self, _node: &ClassDeclaration) -> bool {
        true
    }

    fn record_shim_data(&mut self, _sf_path: &AbsoluteFsPath, _data: ShimTypeCheckingData) {}

    fn record_complete(&mut self, _sf_path: &AbsoluteFsPath) {}
}

fn make_ctor_program(main_contents: &str) -> (&'static Program, NgtscCompilerHost) {
    init_fs();
    let fs = get_file_system();
    fs.write_file_str(&absolute_from("/lib.d.ts"), LIB_D_TS)
        .unwrap();
    fs.write_file_str(&absolute_from("/main.ts"), main_contents)
        .unwrap();

    let opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        strict_null_checks: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(opts),
        vec!["/lib.d.ts".to_owned(), "/main.ts".to_owned()],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);
    (program, host)
}

fn find_type_ctor_text(sf: P<SourceFile>, class_name: &str) -> String {
    let cls = get_class(sf, class_name);
    for &member in cls.node.as_class_declaration().members().nodes() {
        if is_method_declaration(member)
            && let Some(name) = member.name()
            && is_identifier(name)
            && name.text() == "ngTypeCtor"
        {
            let start = ngrs_ngtsc::util::node_start(member, Some(sf)).unwrap() as usize;
            let end = member.end().source_offset().unwrap() as usize;
            return sf.text()[start..end].to_owned();
        }
    }
    panic!("ngTypeCtor not found on {class_name}");
}

#[test]
fn should_not_produce_an_empty_source_file_when_there_is_nothing_to_typecheck() {
    init_fs();
    let ref_emitter = ReferenceEmitter::new(Vec::new());
    let mut file = TypeCheckFile::new(
        absolute_from("/_typecheck_.ts"),
        all_enabled_config(),
        &ref_emitter,
        true,
    );
    let sf = file.render();
    assert!(sf.contains("export const IS_A_MODULE = true;"), "sf: {sf}");
}

#[test]
fn compiles_a_basic_type_constructor() {
    let (program, host) = make_ctor_program(
        r"
class TestClass<T extends string> {
  value: T;
}

TestClass.ngTypeCtor({value: 'test'});
        ",
    );
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let logical_fs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
    let emitter = ReferenceEmitter::new(vec![
        Box::new(LocalIdentifierStrategy),
        Box::new(AbsoluteModuleStrategy::new(
            program,
            ModuleResolver::from_program(program),
            TypeScriptReflectionHost::from_program(program),
        )),
        Box::new(LogicalProjectStrategy::new(&reflection_host, &logical_fs)),
    ]);
    let mut tc_host = TestTypeCheckingHost::new();
    let mut ctx = TypeCheckContextImpl::new(
        all_enabled_config(),
        host.use_case_sensitive_file_names(),
        None,
        &emitter,
        &reflection_host,
        &mut tc_host,
        InliningMode::InlineOps,
        &NOOP_PERF_RECORDER,
    );

    let main_sf = program.get_source_file("/main.ts").unwrap();
    let test_class = get_class(main_sf, "TestClass");
    let mut inputs_map = IndexMap::new();
    inputs_map.insert(
        "value".to_owned(),
        MappedPropertyValue::Entry(TcbInputMapping {
            class_property_name: "value".to_owned(),
            binding_property_name: "value".to_owned(),
            required: false,
            is_signal: false,
            transform_type: None,
        }),
    );

    ctx.add_inline_type_ctor(
        &absolute_from("/main.ts"),
        main_sf,
        Reference::new(test_class),
        TypeCtorMetadata {
            fn_name: "ngTypeCtor".to_owned(),
            body: true,
            fields: TypeCtorFields {
                inputs: ClassPropertyMapping::from_mapped_object(inputs_map),
            },
            coerced_input_fields: IndexSet::new(),
        },
    );
    let updates = ctx.finalize();
    assert_eq!(updates.len(), 1);
}

#[test]
fn should_not_consider_query_fields() {
    let (program, host) = make_ctor_program("class TestClass { value: any; }");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let logical_fs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
    let emitter = ReferenceEmitter::new(vec![
        Box::new(LocalIdentifierStrategy),
        Box::new(AbsoluteModuleStrategy::new(
            program,
            ModuleResolver::from_program(program),
            TypeScriptReflectionHost::from_program(program),
        )),
        Box::new(LogicalProjectStrategy::new(&reflection_host, &logical_fs)),
    ]);
    let mut tc_host = TestTypeCheckingHost::new();
    let mut ctx = TypeCheckContextImpl::new(
        all_enabled_config(),
        host.use_case_sensitive_file_names(),
        None,
        &emitter,
        &reflection_host,
        &mut tc_host,
        InliningMode::InlineOps,
        &NOOP_PERF_RECORDER,
    );

    let main_sf = program.get_source_file("/main.ts").unwrap();
    let test_class = get_class(main_sf, "TestClass");
    let mut inputs_map = IndexMap::new();
    inputs_map.insert(
        "value".to_owned(),
        MappedPropertyValue::Entry(TcbInputMapping {
            class_property_name: "value".to_owned(),
            binding_property_name: "value".to_owned(),
            required: false,
            is_signal: false,
            transform_type: None,
        }),
    );

    ctx.add_inline_type_ctor(
        &absolute_from("/main.ts"),
        main_sf,
        Reference::new(test_class),
        TypeCtorMetadata {
            fn_name: "ngTypeCtor".to_owned(),
            body: true,
            fields: TypeCtorFields {
                inputs: ClassPropertyMapping::from_mapped_object(inputs_map),
            },
            coerced_input_fields: IndexSet::new(),
        },
    );

    let mut program_strategy = TsCreateProgramDriver::from_ngtsc_host(program, &host, Vec::new());
    program_strategy.update_files(ctx.finalize(), UpdateMode::Complete);
    let updated_sf = program_strategy
        .get_program()
        .get_source_file("/main.ts")
        .unwrap();
    let ctor_text = find_type_ctor_text(updated_sf, "TestClass");
    assert!(!ctor_text.contains("queryField"), "ctor_text: {ctor_text}");
}

#[test]
fn should_coerce_input_types() {
    let (program, host) = make_ctor_program("class TestClass { value: any; }");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let logical_fs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
    let emitter = ReferenceEmitter::new(vec![
        Box::new(LocalIdentifierStrategy),
        Box::new(AbsoluteModuleStrategy::new(
            program,
            ModuleResolver::from_program(program),
            TypeScriptReflectionHost::from_program(program),
        )),
        Box::new(LogicalProjectStrategy::new(&reflection_host, &logical_fs)),
    ]);
    let mut tc_host = TestTypeCheckingHost::new();
    let mut ctx = TypeCheckContextImpl::new(
        all_enabled_config(),
        host.use_case_sensitive_file_names(),
        None,
        &emitter,
        &reflection_host,
        &mut tc_host,
        InliningMode::InlineOps,
        &NOOP_PERF_RECORDER,
    );

    let main_sf = program.get_source_file("/main.ts").unwrap();
    let test_class = get_class(main_sf, "TestClass");
    let mut inputs_map = IndexMap::new();
    inputs_map.insert(
        "foo".to_owned(),
        MappedPropertyValue::Entry(TcbInputMapping {
            class_property_name: "foo".to_owned(),
            binding_property_name: "foo".to_owned(),
            required: false,
            is_signal: false,
            transform_type: None,
        }),
    );
    inputs_map.insert(
        "bar".to_owned(),
        MappedPropertyValue::Entry(TcbInputMapping {
            class_property_name: "bar".to_owned(),
            binding_property_name: "bar".to_owned(),
            required: false,
            is_signal: false,
            transform_type: None,
        }),
    );
    inputs_map.insert(
        "baz".to_owned(),
        MappedPropertyValue::Entry(TcbInputMapping {
            class_property_name: "baz".to_owned(),
            binding_property_name: "baz".to_owned(),
            required: false,
            is_signal: false,
            transform_type: Some("boolean | string".to_owned()),
        }),
    );

    let coerced: IndexSet<String> = ["bar", "baz"].into_iter().map(str::to_owned).collect();

    ctx.add_inline_type_ctor(
        &absolute_from("/main.ts"),
        main_sf,
        Reference::new(test_class),
        TypeCtorMetadata {
            fn_name: "ngTypeCtor".to_owned(),
            body: true,
            fields: TypeCtorFields {
                inputs: ClassPropertyMapping::from_mapped_object(inputs_map),
            },
            coerced_input_fields: coerced,
        },
    );

    let mut program_strategy = TsCreateProgramDriver::from_ngtsc_host(program, &host, Vec::new());
    program_strategy.update_files(ctx.finalize(), UpdateMode::Complete);
    let updated_sf = program_strategy
        .get_program()
        .get_source_file("/main.ts")
        .unwrap();
    let raw_ctor_text = find_type_ctor_text(updated_sf, "TestClass");
    let collapsed: String = raw_ctor_text
        .split([' ', '\r', '\n'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        collapsed.contains(
            r#"init: Pick<TestClass, "foo"> & { bar: typeof TestClass.ngAcceptInputType_bar; baz: boolean | string; }"#
        ),
        "collapsed: {collapsed}"
    );
}
