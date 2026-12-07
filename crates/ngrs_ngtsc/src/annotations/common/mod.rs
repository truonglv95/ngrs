//! Shared utilities, registries, DI reflection, metadata/debug-info extraction, schema parsing,
//! evaluation helpers, and diagnostics for Angular decorator handlers (`@Component`, `@Directive`,
//! `@Pipe`, `@Injectable`, `@NgModule`, and services).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/common/`

pub mod api;
pub mod debug_info;
pub mod di;
pub mod diagnostics;
pub mod evaluation;
pub mod factory;
pub mod injectable_registry;
pub mod input_transforms;
pub mod jit_declaration_registry;
pub mod metadata;
pub mod references_registry;
pub mod schema;
pub mod util;

pub use api::{
    ComponentResourceType, NoopResourceLoader, ResourceLoader, ResourceLoaderContext,
};
pub use debug_info::{R3ClassDebugInfo, compile_class_debug_info, extract_class_debug_info};
pub use di::{
    ConstructorDepError, ConstructorDeps, R3DependencyMetadata,
    create_unsuitable_injection_token_error, get_constructor_dependencies,
    get_valid_constructor_dependencies, unwrap_constructor_dependencies,
    validate_constructor_dependencies,
};
pub use diagnostics::{
    ClassWithCtor, InjectableKind, assert_local_compilation_unresolved_const,
    check_inheritance_of_injectable, create_value_has_wrong_type_error, find_inherited_ctor,
    get_directive_diagnostics, get_provider_diagnostics,
    get_undecorated_class_with_angular_features_diagnostic, make_duplicate_declaration_error,
    validate_host_directives,
};
pub use evaluation::{
    is_array, is_class_reference_array, is_resolved_class_reference_array,
    is_resolved_string_array, is_string_array, resolve_encapsulation_enum_value_locally,
    resolve_enum_value, resolve_literal, resolve_literal_uncached,
};
pub use factory::{CompileFactoryFn, compile_declare_factory, compile_ng_factory_def_field};
pub use injectable_registry::{InjectableClassRegistry, InjectableMeta, InjectableRegistry};
pub use input_transforms::compile_input_transform_fields;
pub use jit_declaration_registry::JitDeclarationRegistry;
pub use metadata::{
    CompileClassMetadataFn, R3ClassMetadata, R3ClassMetadataCtorParameter, R3CtorParameters,
    UndecoratedMetadataExtractor, compile_class_metadata, compile_component_class_metadata,
    compile_component_declare_class_metadata, compile_declare_class_metadata,
    compile_ng_class_metadata, extract_class_metadata, extract_class_metadata_with_extractors,
    remove_identifier_reference, remove_identifier_references,
};
pub use references_registry::{NoopReferencesRegistry, ReferencesRegistry};
pub use schema::extract_schemas;
pub use util::{
    CORE_MODULE, CombinedForeignFunctionResolver, ForwardRefResolver, combine_resolvers,
    compile_results, create_forward_ref_resolver, create_source_span, expand_forward_ref,
    find_angular_decorator, get_angular_decorators, get_origin_node_for_diagnostics,
    is_abstract_class_declaration, is_angular_core,
    is_angular_core_reference_with_potential_aliasing, is_angular_decorator,
    is_expression_forward_reference, is_wrapped_ts_node_expr, parse_standalone_option,
    read_base_class, resolve_imported_file, resolve_providers_requiring_factory,
    to_factory_metadata, to_r3_reference, try_unwrap_forward_ref, unwrap_expression,
    value_reference_to_expression, wrap_function_expressions_in_parens, wrap_type_reference,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::core::{CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA, ViewEncapsulation};
    use ngrs_compiler::property_mapping::{ClassPropertyMapping, MappedPropertyValue};
    use ngrs_compiler::render3::{FactoryTarget, R3FactoryDeps};
    use pretty_assertions::assert_eq;
    use rustc_hash::FxHashMap;
    use tsrs_ast::Node;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, NgDiagnosticMessageText, ng_error_code};
    use crate::imports::Reference;
    use crate::metadata::{DecoratorInputTransform, InputMapping};
    use crate::partial_evaluator::PartialEvaluator;
    use crate::reflection::{
        ClassDeclaration, ReflectionHost, TypeScriptReflectionHost, reflect_object_literal,
    };
    use crate::translator::{
        ImportManager, TranslatorOptions, preset_import_manager_force_namespace_imports,
        print_node_with_context, translate_statement,
    };

    const CORE_DTS: &str = r"
        export declare function Component(meta?: any): any;
        export declare function Directive(meta?: any): any;
        export declare function Injectable(meta?: any): any;
        export declare function Input(alias?: any): any;
        export declare function Inject(token: any): any;
        export declare function Optional(): any;
        export declare function Self(): any;
        export declare function SkipSelf(): any;
        export declare function Host(): any;
        export declare function Attribute(name: string): any;
        export declare function forwardRef(fn: () => any): any;
        export declare class Injector {}
        export declare const CUSTOM_ELEMENTS_SCHEMA: any;
        export declare const NO_ERRORS_SCHEMA: any;
        export enum ViewEncapsulation {
            Emulated = 0,
            None = 2,
            ShadowDom = 3,
        }
    ";

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });

        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));

        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program.get_source_file(file_name).unwrap();
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    fn get_var_init(program: &'static Program, file_name: &str, var_name: &str) -> P<Node> {
        let sf = program.get_source_file(file_name).unwrap();
        for &stmt in sf.statements().nodes() {
            if tsrs_ast::is_variable_statement(stmt) {
                let list = stmt.as_variable_statement().declaration_list();
                for &decl in list.as_variable_declaration_list().declarations().nodes() {
                    if decl.name().is_some_and(|n| n.text() == var_name) {
                        return decl.initializer().unwrap();
                    }
                }
            }
        }
        panic!("var {var_name} not found in {file_name}");
    }

    #[test]
    fn di_constructor_dependencies_flags_attributes_and_errors() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/app.ts",
                r"
                import {Injectable, Inject, Optional, Self, SkipSelf, Host, Attribute, Injector, forwardRef} from '@angular/core';
                export interface MissingValue {}
                const TOKEN = 'MY_TOKEN';

                @Injectable()
                export class ValidService {
                    constructor(
                        inj: Injector,
                        @Inject(TOKEN) @Optional() @Self() tok: any,
                        @SkipSelf() @Host() inj2: Injector,
                        @Attribute('role') role: string,
                        @Inject(forwardRef(() => LaterService)) later: any,
                    ) {}
                }
                export class LaterService {}

                @Injectable()
                export class InvalidService {
                    constructor(bad: MissingValue) {}
                }
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let valid_cls = get_class(program, "/app.ts", "ValidService");
        let deps = get_valid_constructor_dependencies(&valid_cls, &host, false).unwrap();
        let R3FactoryDeps::Valid(dep_list) = &deps else {
            panic!("expected Valid deps, got {deps:?}");
        };
        assert_eq!(dep_list.len(), 5);
        assert!(dep_list[1].optional && dep_list[1].self_);
        assert!(dep_list[2].skip_self && dep_list[2].host);
        assert!(dep_list[3].attribute_name_type.is_some());
        assert!(dep_list[4].token.is_some());

        // Factory compilation
        let fac_meta = to_factory_metadata(
            &valid_cls.name,
            wrap_type_reference(&valid_cls),
            0,
            deps,
            FactoryTarget::Injectable,
        );
        let fac_res = compile_ng_factory_def_field(&fac_meta);
        assert_eq!(fac_res.name, "ɵfac");
        assert!(fac_res.initializer.is_some());

        // Invalid interface token -> `unwrap_constructor_dependencies` vs `validate_constructor_dependencies`
        let invalid_cls = get_class(program, "/app.ts", "InvalidService");
        let raw_invalid = get_constructor_dependencies(&invalid_cls, &host, false).unwrap();
        assert_eq!(
            unwrap_constructor_dependencies(raw_invalid.clone()),
            R3FactoryDeps::Invalid
        );
        let err = validate_constructor_dependencies(&invalid_cls, raw_invalid).unwrap_err();
        assert_eq!(err.code, ErrorCode::ParamMissingToken);
        assert!(
            err.to_diagnostic()
                .flatten_message()
                .contains("No suitable injection token for parameter 'bad' of class 'InvalidService'")
        );
    }

    #[test]
    fn extract_and_compile_class_metadata_and_debug_info() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/src/app/target.ts",
                r"
                import {Component, Inject, Injector, Input} from '@angular/core';
                const FOO = 'foo';

                @Component('metadata')
                export class Target {
                    @Input() 'has-dashes' = 123;
                    @Input('aliasVal') normal = 456;
                    @Input() #secret = 789;
                    constructor(@Inject(FOO) foo: any, bar: Injector) {}
                }
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let sf = program.get_source_file("/src/app/target.ts").unwrap();
        let target_cls = get_class(program, "/src/app/target.ts", "Target");

        let meta = extract_class_metadata(target_cls.node, &host, false, false)
            .unwrap()
            .expect("expected R3ClassMetadata");
        let stmt = compile_ng_class_metadata(&meta, None);
        let mut im = ImportManager::new(preset_import_manager_force_namespace_imports());
        let ts_stmt = translate_statement(sf, &stmt, &mut im, TranslatorOptions::default());
        let printed = print_node_with_context(ts_stmt, Some(sf), None)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            printed.contains("i0.ɵsetClassMetadata(Target"),
            "unexpected metadata emit:\n{printed}"
        );
        assert!(
            printed.contains("\"has-dashes\": [{ type: Input }]")
                && printed.contains("normal: [{ type: Input, args: ['aliasVal'] }]")
                && !printed.contains("secret"),
            "unexpected propDecorators emit:\n{printed}"
        );

        let debug_info = extract_class_debug_info(
            target_cls.node,
            &host,
            &["/src".to_owned()],
            str::to_owned,
            true,
        )
        .expect("expected debug info");
        assert!(debug_info.forbid_orphan_rendering);
        assert!(debug_info.file_path.is_some());
    }

    #[test]
    fn schemas_enums_providers_diagnostics_and_input_transforms() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/app.ts",
                r"
                import {Component, Injectable, CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA, ViewEncapsulation, forwardRef} from '@angular/core';

                export class UndecoratedDep {
                    constructor(x: string) {}
                }

                @Injectable()
                export class DecoratedDep {
                    constructor() {}
                }

                export class BaseUndecorated {
                    constructor(a: string) {}
                }

                @Injectable()
                export class DerivedInjectable extends BaseUndecorated {}

                @Component({
                    schemas: [CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA],
                    encapsulation: ViewEncapsulation.ShadowDom,
                    standalone: false,
                    providers: [UndecoratedDep, DecoratedDep],
                })
                export class MyComp {}

                const dynExpr = unknownGlobal;
                const fwd = forwardRef(() => DecoratedDep);
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);

        let comp_cls = get_class(program, "/app.ts", "MyComp");
        let decs = host.get_decorators_of_declaration(comp_cls.node).unwrap();
        let comp_dec = find_angular_decorator(&decs, "Component", false).unwrap();

        let mut lit_cache = FxHashMap::default();
        let obj_lit = resolve_literal(comp_dec, &mut lit_cache).unwrap();
        let props: IndexMap<String, P<Node>> = reflect_object_literal(obj_lit);

        // 1. Schemas
        let schemas = extract_schemas(props["schemas"], &evaluator, "Component").unwrap();
        assert_eq!(schemas, vec![CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA]);

        // 2. Enum resolution (full + local)
        let encap = resolve_enum_value(
            &evaluator,
            &props,
            "encapsulation",
            "ViewEncapsulation",
            false,
        )
        .unwrap();
        assert_eq!(encap, Some(ViewEncapsulation::ShadowDom as i32));
        assert_eq!(
            resolve_encapsulation_enum_value_locally(props.get("encapsulation").copied()),
            Some(ViewEncapsulation::ShadowDom as i32)
        );

        // 3. Standalone option
        assert!(!parse_standalone_option(Some(comp_dec), &evaluator, true));

        // 4. `try_unwrap_forward_ref`
        let fwd_init = get_var_init(program, "/app.ts", "fwd");
        let unwrapped = try_unwrap_forward_ref(fwd_init, &host).unwrap();
        assert_eq!(unwrapped.text(), "DecoratedDep");

        // 5. Provider diagnostics & inheritance diagnostics
        let injectable_reg = InjectableClassRegistry::new(&host, false);
        let decorated_dep = get_class(program, "/app.ts", "DecoratedDep");
        injectable_reg.register_injectable(
            decorated_dep,
            InjectableMeta::new(R3FactoryDeps::Valid(Vec::new())),
        );

        let providers =
            resolve_providers_requiring_factory(props["providers"], &host, &evaluator);
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].node.name, "UndecoratedDep");
        let prov_diags = get_provider_diagnostics(&providers, props["providers"], &injectable_reg);
        assert_eq!(prov_diags.len(), 1);
        assert_eq!(
            prov_diags[0].code,
            ng_error_code(ErrorCode::UndecoratedProvider)
        );

        let derived_cls = get_class(program, "/app.ts", "DerivedInjectable");
        let inh_diag = check_inheritance_of_injectable(
            &derived_cls,
            &injectable_reg,
            &host,
            true,
            InjectableKind::Injectable,
        )
        .expect("expected inherited undecorated ctor diagnostic");
        assert_eq!(
            inh_diag.code,
            ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor)
        );

        // 6. `create_value_has_wrong_type_error` on dynamic value
        let dyn_init = get_var_init(program, "/app.ts", "dynExpr");
        let dyn_val = evaluator.evaluate(dyn_init);
        let wrong_type_err =
            create_value_has_wrong_type_error(dyn_init, &dyn_val, "Error message");
        let NgDiagnosticMessageText::Chain(chain) = &wrong_type_err.diagnostic_message else {
            panic!("expected diagnostic chain");
        };
        assert_eq!(chain.message_text, "Error message");
        assert_eq!(
            chain.next[0].message_text,
            "Value could not be determined statically."
        );
        assert_eq!(wrong_type_err.related_information.len(), 1);

        // 7. `compile_input_transform_fields`
        let mut raw_inputs = IndexMap::new();
        let mut synthetic_type_ref = Reference::new(comp_cls.name_node);
        synthetic_type_ref.synthetic = true;
        raw_inputs.insert(
            "disabled".to_owned(),
            MappedPropertyValue::Entry(InputMapping::new(
                "disabled",
                "disabled",
                false,
                false,
                Some(DecoratorInputTransform {
                    node: comp_cls.name_node,
                    r#type: synthetic_type_ref,
                }),
            )),
        );
        let mapping = ClassPropertyMapping::from_mapped_object(raw_inputs);
        let coercion_fields = compile_input_transform_fields(&mapping);
        assert_eq!(coercion_fields.len(), 1);
        assert_eq!(coercion_fields[0].name, "ngAcceptInputType_disabled");
        assert!(coercion_fields[0].initializer.is_none());
    }
}
