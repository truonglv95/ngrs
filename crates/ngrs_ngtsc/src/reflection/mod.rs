//! Port of `@angular/compiler-cli/src/ngtsc/reflection/`
//!
//! Provides static reflection over TypeScript ASTs (`tsrs_ast`), symbol tables (`tsrs_binder`),
//! and semantic type checking (`tsrs_checker`) for Angular decorator analysis, class member
//! inspection, constructor dependency injection, `forwardRef` function evaluation, and
//! module import/re-export resolution.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/reflection/`

pub mod host;
pub mod type_to_value;
pub mod typescript;
pub mod util;

pub use host::*;
pub use type_to_value::{
    entity_name_to_value, type_node_to_value_expr, type_to_value, type_to_value_syntactic,
};
pub use typescript::{
    DecoratedClassMember, ParallelProgramReflectionHost, ReflectedTypeEntity,
    TypeEntityToDeclarationError, TypeScriptReflectionHost, filter_to_members_with_decorator,
    find_member, get_containing_import_declaration, reflect_class_member,
    reflect_identifier_of_declaration, reflect_name_of_declaration, reflect_object_literal,
    reflect_type_entity_to_declaration,
};
pub use util::{
    class_member_access_level_to_string, is_named_class_declaration, is_named_function_declaration,
    is_named_variable_declaration,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_ast::{Kind, Node, SourceFile, SourceFileParseOptions};
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptKind, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_parser::parse_source_file;
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;

    /// Builds an in-memory `tsrs_compiler::Program` over virtual TypeScript files.
    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files
            .iter()
            .filter(|(path, _)| !path.starts_with("/node_modules/"))
            .map(|(path, _)| (*path).to_string())
            .collect();

        let vfs = vfstest::from_map(
            files.iter().map(|&(k, v)| (k, v)),
            true, /* use_case_sensitive_file_names */
        );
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
                current_directory: "/".to_string(),
            },
        ));

        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    /// Parses a standalone TypeScript snippet via `tsrs_parser::parse_source_file`.
    fn parse_snippet(file_name: &'static str, source: &'static str) -> P<SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.to_string(),
            path: tsrs_core::tspath::Path::from(file_name),
            external_module_indicator_options: tsrs_ast::ExternalModuleIndicatorOptions::default(),
        };
        parse_source_file(opts, source, ScriptKind::TS)
    }

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        get_class_in_sf(sf, class_name)
    }

    fn get_class_in_sf(sf: P<SourceFile>, class_name: &str) -> ClassDeclaration {
        for &stmt in sf.statements.nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
            if tsrs_ast::is_variable_statement(stmt) {
                let list = stmt.as_variable_statement().declaration_list();
                for &decl in list.as_variable_declaration_list().declarations().nodes() {
                    if let Some(cls) = ClassDeclaration::try_from_node(decl)
                        && cls.name == class_name
                    {
                        return cls;
                    }
                }
            }
        }
        panic!("class {class_name} not found in {}", sf.file_name());
    }

    fn get_var_decl(sf: P<SourceFile>, var_name: &str) -> P<Node> {
        for &stmt in sf.statements.nodes() {
            if tsrs_ast::is_variable_statement(stmt) {
                let list = stmt.as_variable_statement().declaration_list();
                for &decl in list.as_variable_declaration_list().declarations().nodes() {
                    if decl.name().is_some_and(|n| n.text() == var_name) {
                        return decl;
                    }
                }
            }
        }
        panic!("variable {var_name} not found in {}", sf.file_name());
    }

    fn get_fn_decl(sf: P<SourceFile>, fn_name: &str) -> P<Node> {
        for &stmt in sf.statements.nodes() {
            if tsrs_ast::is_function_declaration(stmt)
                && stmt.body().is_some()
                && stmt.name().is_some_and(|n| n.text() == fn_name)
            {
                return stmt;
            }
        }
        panic!("function {fn_name} not found in {}", sf.file_name());
    }

    fn expr_to_dotted_string(node: P<Node>) -> String {
        if tsrs_ast::is_identifier(node) {
            node.text().to_string()
        } else if tsrs_ast::is_property_access_expression(node) {
            let pa = node.as_property_access_expression();
            format!(
                "{}.{}",
                expr_to_dotted_string(pa.expression()),
                pa.name().text()
            )
        } else {
            panic!("unexpected expression kind: {:?}", node.kind())
        }
    }

    #[test]
    fn reflects_direct_aliased_and_namespaced_decorators() {
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
                export declare function Component(meta: any): ClassDecorator;
                export declare function Injectable(meta?: any): ClassDecorator;
                export declare function Directive(meta?: any): ClassDecorator;
                ",
            ),
            (
                "/entry.ts",
                r"
                import { Component, Directive as NgDir } from '@angular/core';
                import * as core from '@angular/core';

                function LocalDecorator(target: any) {}

                @Component({ selector: 'app-root', template: '<h1>Hi</h1>' })
                export class AppComponent {}

                @core.Injectable()
                @NgDir({ selector: '[myDir]' })
                @LocalDecorator
                class MyService {}
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let app_cls = get_class(program, "/entry.ts", "AppComponent");
        assert_eq!(app_cls.source_file_path, "/entry.ts");
        assert_ne!(app_cls.id.0, 0);

        let app_decs = host
            .get_decorators_of_declaration(app_cls.node)
            .expect("AppComponent decorators");
        assert_eq!(app_decs.len(), 1);
        assert_eq!(app_decs[0].name, "Component");
        assert!(tsrs_ast::is_identifier(app_decs[0].identifier));
        assert_eq!(
            app_decs[0]
                .import
                .as_ref()
                .map(|i| (i.name.as_str(), i.from.as_str())),
            Some(("Component", "@angular/core"))
        );
        let args = app_decs[0].args.as_ref().expect("Component call args");
        assert_eq!(args.len(), 1);
        let props = reflect_object_literal(args[0]);
        assert!(props.contains_key("selector"));
        assert!(props.contains_key("template"));

        let svc_cls = get_class(program, "/entry.ts", "MyService");
        let svc_decs = host
            .get_decorators_of_declaration(svc_cls.node)
            .expect("MyService decorators");
        assert_eq!(svc_decs.len(), 3);

        // `@core.Injectable()` -> namespaced decorator
        assert_eq!(svc_decs[0].name, "Injectable");
        assert!(tsrs_ast::is_property_access_expression(
            svc_decs[0].identifier
        ));
        assert_eq!(
            svc_decs[0]
                .import
                .as_ref()
                .map(|i| (i.name.as_str(), i.from.as_str())),
            Some(("Injectable", "@angular/core"))
        );
        assert_eq!(svc_decs[0].args.as_ref().map(Vec::len), Some(0));

        // `@NgDir(...)` -> aliased import resolves exported name `Directive`
        assert_eq!(svc_decs[1].name, "NgDir");
        assert_eq!(
            svc_decs[1]
                .import
                .as_ref()
                .map(|i| (i.name.as_str(), i.from.as_str())),
            Some(("Directive", "@angular/core"))
        );

        // `@LocalDecorator` -> uninvoked local decorator (`args: None`, `import: None`)
        assert_eq!(svc_decs[2].name, "LocalDecorator");
        assert!(svc_decs[2].import.is_none());
        assert!(svc_decs[2].args.is_none());
    }

    #[test]
    fn reflects_class_members_modifiers_ivy_statics_and_signal_initializers() {
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
                export declare function Input(alias?: string): PropertyDecorator;
                export declare function Output(alias?: string): PropertyDecorator;
                export declare function input<T>(initial?: T): any;
                export declare function output<T>(): any;
                export declare function model<T>(initial?: T): any;
                export declare function viewChild(locator: any): any;
                ",
            ),
            (
                "/entry.ts",
                r"
                import { Input, Output, input, output, model, viewChild } from '@angular/core';

                export class WidgetComponent {
                    static ɵcmp: unknown = {};
                    static ɵdir: unknown = {};
                    static ɵmod: unknown = {};
                    static ɵpipe: unknown = {};
                    static ɵprov: unknown = {};
                    static ɵfac: () => WidgetComponent = () => new WidgetComponent();

                    @Input('customTitle') title = 'default';
                    @Output() clicked = output<void>();

                    readonly count = input(0);
                    value = model('init');
                    headerEl = viewChild('hdr');

                    protected status = 'ok';
                    private internalId = 42;
                    #esSecret = 'hidden';
                    'hyphen-prop' = true;

                    get label(): string { return this.title; }
                    set label(v: string) { this.title = v; }

                    constructor() {}

                    onClick(): void {}
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let cls = get_class(program, "/entry.ts", "WidgetComponent");
        let members = host.get_members_of_class(&cls);

        // Static Ivy fields `ɵcmp`, `ɵdir`, `ɵmod`, `ɵpipe`, `ɵprov`, `ɵfac`
        for ivy_field in ["ɵcmp", "ɵdir", "ɵmod", "ɵpipe", "ɵprov", "ɵfac"] {
            let m = find_member(&members, ivy_field, true)
                .unwrap_or_else(|| panic!("missing static {ivy_field}"));
            assert_eq!(m.kind, ClassMemberKind::Property);
            assert!(m.is_static);
            assert!(m.value.is_some());
        }

        // Decorated `@Input('customTitle') title`
        let decorated_inputs =
            filter_to_members_with_decorator(&members, "Input", Some("@angular/core"));
        assert_eq!(decorated_inputs.len(), 1);
        assert_eq!(decorated_inputs[0].member.name, "title");
        assert_eq!(
            decorated_inputs[0].member.access_level,
            ClassMemberAccessLevel::PublicWritable
        );
        assert_eq!(
            decorated_inputs[0].decorators[0].args.as_ref().map(Vec::len),
            Some(1)
        );

        // Signal initializers (`input()`, `model()`, `viewChild()`)
        let count_prop = find_member(&members, "count", false).expect("count");
        assert_eq!(
            count_prop.access_level,
            ClassMemberAccessLevel::PublicReadonly
        );
        assert_eq!(
            class_member_access_level_to_string(count_prop.access_level),
            "public readonly"
        );
        assert!(tsrs_ast::is_call_expression(
            count_prop.value.expect("input(0) initializer")
        ));

        let model_prop = find_member(&members, "value", false).expect("value");
        assert!(tsrs_ast::is_call_expression(
            model_prop.value.expect("model() initializer")
        ));

        let vc_prop = find_member(&members, "headerEl", false).expect("headerEl");
        assert!(tsrs_ast::is_call_expression(
            vc_prop.value.expect("viewChild() initializer")
        ));

        // Visibility & ES private `#esSecret`
        let prot = find_member(&members, "status", false).expect("status");
        assert_eq!(prot.access_level, ClassMemberAccessLevel::Protected);

        let priv_ts = find_member(&members, "internalId", false).expect("internalId");
        assert_eq!(priv_ts.access_level, ClassMemberAccessLevel::Private);

        let priv_es = find_member(&members, "#esSecret", false).expect("#esSecret");
        assert_eq!(
            priv_es.access_level,
            ClassMemberAccessLevel::EcmaScriptPrivate
        );
        assert_eq!(
            class_member_access_level_to_string(priv_es.access_level),
            "ES private"
        );

        let str_prop = find_member(&members, "hyphen-prop", false).expect("hyphen-prop");
        assert_eq!(str_prop.kind, ClassMemberKind::Property);

        // Getter, Setter, Constructor, Method
        assert_eq!(
            members
                .iter()
                .filter(|m| m.name == "label")
                .map(|m| m.kind)
                .collect::<Vec<_>>(),
            vec![ClassMemberKind::Getter, ClassMemberKind::Setter]
        );
        assert_eq!(
            find_member(&members, "constructor", false).map(|m| m.kind),
            Some(ClassMemberKind::Constructor)
        );
        assert_eq!(
            find_member(&members, "onClick", false).map(|m| m.kind),
            Some(ClassMemberKind::Method)
        );
    }

    #[test]
    fn reflects_constructor_di_parameters_and_type_to_value_cases() {
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
                export declare function Inject(token: any): ParameterDecorator;
                export declare function Optional(): ParameterDecorator;
                export declare function Self(): ParameterDecorator;
                export declare function SkipSelf(): ParameterDecorator;
                export declare function Host(): ParameterDecorator;
                export declare function Attribute(name: string): ParameterDecorator;
                export class InjectionToken<T> { constructor(desc: string); }
                ",
            ),
            (
                "/services.ts",
                r"
                export class ApiService {}
                export class AuthService {}
                export default class DefaultLogger {}
                export interface ConfigShape { url: string; }
                ",
            ),
            (
                "/entry.ts",
                r"
                import {
                    Inject,
                    Optional,
                    Self,
                    SkipSelf,
                    Host,
                    Attribute,
                    InjectionToken,
                } from '@angular/core';
                import DefaultLogger, { ApiService, AuthService as AliasedAuth, ConfigShape } from './services';
                import * as ns from './services';
                import type { ApiService as TypeOnlyApi } from './services';

                const API_URL = new InjectionToken<string>('API_URL');
                class LocalRepo {}
                export declare class NsBar {}
                declare namespace localNs {
                    export { NsBar };
                }

                export class Consumer {
                    constructor(a: LocalRepo);
                    constructor(
                        localRepo: LocalRepo,
                        api: ApiService,
                        auth: AliasedAuth,
                        nsApi: ns.ApiService,
                        logger: DefaultLogger,
                        @Optional() @Self() nullableApi: ApiService | null,
                        @SkipSelf() @Host() @Inject(API_URL) url: string,
                        @Attribute('role') role: string | number,
                        cfg: ConfigShape,
                        typeOnly: TypeOnlyApi,
                        bareNs: ns,
                        untyped,
                        localQualified: localNs.NsBar,
                    ) {}
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let cls = get_class(program, "/entry.ts", "Consumer");
        let params = host
            .get_constructor_parameters(&cls)
            .expect("Consumer constructor params");

        // Selected implementation constructor (13 params), not the 1-arg overload!
        assert_eq!(params.len(), 13);

        // 0: `localRepo: LocalRepo` -> Local
        assert_eq!(params[0].name.as_deref(), Some("localRepo"));
        match &params[0].type_value_reference {
            TypeValueReference::Local {
                expression,
                default_import_statement,
                value_unverified,
            } => {
                assert_eq!(expr_to_dotted_string(*expression), "LocalRepo");
                assert!(default_import_statement.is_none());
                assert!(!value_unverified);
            }
            other => panic!("expected Local for LocalRepo, got {other:?}"),
        }

        // 1: `api: ApiService` -> Imported("./services", "ApiService")
        match &params[1].type_value_reference {
            TypeValueReference::Imported {
                module_name,
                imported_name,
                nested_path,
                value_declaration,
                ..
            } => {
                assert_eq!(module_name, "./services");
                assert_eq!(imported_name, "ApiService");
                assert!(nested_path.is_none());
                assert!(value_declaration.is_some());
            }
            other => panic!("expected Imported for ApiService, got {other:?}"),
        }

        // 2: `auth: AliasedAuth` -> Imported("./services", "AuthService")
        match &params[2].type_value_reference {
            TypeValueReference::Imported {
                module_name,
                imported_name,
                ..
            } => {
                assert_eq!(module_name, "./services");
                assert_eq!(imported_name, "AuthService");
            }
            other => panic!("expected Imported for AliasedAuth, got {other:?}"),
        }

        // 3: `nsApi: ns.ApiService` -> Imported("./services", "ApiService")
        match &params[3].type_value_reference {
            TypeValueReference::Imported {
                module_name,
                imported_name,
                nested_path,
                ..
            } => {
                assert_eq!(module_name, "./services");
                assert_eq!(imported_name, "ApiService");
                assert!(nested_path.is_none());
            }
            other => panic!("expected Imported for ns.ApiService, got {other:?}"),
        }

        // 4: `logger: DefaultLogger` -> Local with `default_import_statement: Some(...)`
        match &params[4].type_value_reference {
            TypeValueReference::Local {
                expression,
                default_import_statement,
                ..
            } => {
                assert_eq!(expr_to_dotted_string(*expression), "DefaultLogger");
                assert!(default_import_statement.is_some());
            }
            other => panic!("expected Local default import, got {other:?}"),
        }

        // 5: `@Optional() @Self() nullableApi: ApiService | null` -> unwrapped Imported + 2 decorators
        let dec5 = params[5].decorators.as_ref().expect("@Optional @Self");
        assert_eq!(
            dec5.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            vec!["Optional", "Self"]
        );
        assert!(params[5].type_value_reference.is_imported());
        assert_eq!(params[5].type_node.map(|n| n.kind()), Some(Kind::UnionType));

        // 6: `@SkipSelf() @Host() @Inject(API_URL) url: string` -> UnsupportedTypeNode (`string`) + 3 decorators
        let dec6 = params[6]
            .decorators
            .as_ref()
            .expect("@SkipSelf @Host @Inject");
        assert_eq!(
            dec6.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            vec!["SkipSelf", "Host", "Inject"]
        );
        assert_eq!(dec6[2].args.as_ref().map(Vec::len), Some(1));
        assert!(matches!(
            params[6].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::UnsupportedTypeNode { .. })
        ));

        // 7: `@Attribute('role') role: string | number` -> UnsupportedTypeNode (union) + `@Attribute`
        let dec7 = params[7].decorators.as_ref().expect("@Attribute");
        assert_eq!(dec7[0].name, "Attribute");
        assert!(matches!(
            params[7].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::UnsupportedTypeNode { .. })
        ));

        // 8: `cfg: ConfigShape` -> NoValueDeclaration (interface)
        assert!(matches!(
            params[8].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::NoValueDeclaration { .. })
        ));

        // 9: `typeOnly: TypeOnlyApi` -> TypeOnlyImport
        assert!(matches!(
            params[9].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::TypeOnlyImport { .. })
        ));

        // 10: `bareNs: ns` -> NamespaceImport
        assert!(matches!(
            params[10].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::NamespaceImport { .. })
        ));

        // 11: `untyped` -> MissingType
        assert!(matches!(
            params[11].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::MissingType)
        ));

        // 12: `localQualified: localNs.NsBar` -> Local(`localNs.NsBar`)
        match &params[12].type_value_reference {
            TypeValueReference::Local { expression, .. } => {
                assert_eq!(expr_to_dotted_string(*expression), "localNs.NsBar");
            }
            other => panic!("expected Local for localNs.NsBar, got {other:?}"),
        }
    }

    #[test]
    fn reflects_forward_ref_arrow_functions_and_function_definitions() {
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
                export declare function Inject(token: any): ParameterDecorator;
                export declare function forwardRef<T>(fn: () => T): T;
                ",
            ),
            (
                "/entry.ts",
                r"
                import { Inject, forwardRef } from '@angular/core';

                export class Consumer {
                    constructor(
                        @Inject(forwardRef(() => LaterService)) svc: unknown,
                        @Inject(forwardRef(function () { return LaterService; })) svc2: unknown,
                    ) {}
                }

                export class LaterService {}

                export function helper<T>(x: T): T;
                export function helper<T>(x: T, y = 1): T {
                    return x;
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let cls = get_class(program, "/entry.ts", "Consumer");
        let later_cls = get_class(program, "/entry.ts", "LaterService");
        let params = host.get_constructor_parameters(&cls).expect("ctor params");

        // Concise arrow `forwardRef(() => LaterService)` synthesizes a single `ReturnStatement`
        for idx in [0usize, 1usize] {
            let inject_dec = &params[idx].decorators.as_ref().unwrap()[0];
            assert_eq!(inject_dec.name, "Inject");
            let forward_ref_call = inject_dec.args.as_ref().unwrap()[0];
            assert!(tsrs_ast::is_call_expression(forward_ref_call));
            let fn_arg = forward_ref_call.arguments()[0];

            let fn_def = host
                .get_definition_of_function(fn_arg)
                .expect("forwardRef callback definition");
            let body = fn_def.body.expect("callback body");
            assert_eq!(body.len(), 1);
            assert_eq!(body[0].kind(), Kind::ReturnStatement);
            let ret_expr = body[0]
                .as_return_statement()
                .expression()
                .expect("return expr");
            let resolved_decl = host
                .get_declaration_of_identifier(ret_expr)
                .expect("LaterService decl");
            assert_eq!(resolved_decl.node, later_cls.node);
            assert!(resolved_decl.via_module.is_none());
        }

        // Overloaded generic function declaration `helper<T>(x: T, y = 1)`
        let sf = program.get_source_file("/entry.ts").unwrap();
        let helper_node = get_fn_decl(sf, "helper");
        let helper_def = host
            .get_definition_of_function(helper_node)
            .expect("helper definition");
        assert_eq!(helper_def.signature_count, 1);
        assert_eq!(helper_def.type_parameters.as_ref().map(Vec::len), Some(1));
        assert_eq!(helper_def.parameters.len(), 2);
        assert_eq!(helper_def.parameters[0].name.as_deref(), Some("x"));
        assert!(helper_def.parameters[0].initializer.is_none());
        assert_eq!(helper_def.parameters[1].name.as_deref(), Some("y"));
        assert!(helper_def.parameters[1].initializer.is_some());
    }

    #[test]
    fn resolves_imports_reexports_via_module_ambient_and_module_exports() {
        let program = make_program(&[
            (
                "/node_modules/absolute/index.ts",
                "export class Target {}",
            ),
            (
                "/ambient.d.ts",
                "declare class GlobalWidget {}",
            ),
            (
                "/local1.ts",
                "export { Target as AliasTarget } from 'absolute';",
            ),
            (
                "/local2.ts",
                "export { AliasTarget as Target } from './local1';",
            ),
            (
                "/exports_mod.ts",
                r"
                export { Target as Target1 } from 'absolute';
                export { AliasTarget } from './local1';
                export { Target as AliasTarget2 } from './local2';
                export * from 'absolute';
                ",
            ),
            (
                "/entry.ts",
                r"
                import { Target } from './local2';
                import { Target as DirectTarget } from 'absolute';
                import * as abs from 'absolute';

                const target = Target;
                const directTarget = DirectTarget;
                let nsRef: abs.Target;
                let globalRef: GlobalWidget;
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let abs_target = get_class(program, "/node_modules/absolute/index.ts", "Target");
        let entry_sf = program.get_source_file("/entry.ts").unwrap();

        // Relative re-export chain: `via_module` is `None`, `node` resolves all the way to `/node_modules/absolute/index.ts`
        let target_var = get_var_decl(entry_sf, "target");
        let target_id = target_var.initializer().unwrap();
        let target_decl = host
            .get_declaration_of_identifier(target_id)
            .expect("target decl");
        assert_eq!(target_decl.node, abs_target.node);
        assert_eq!(target_decl.via_module, None);

        // Direct bare-module import: `via_module` is `Some(ViaModule::Module("absolute"))`
        let direct_var = get_var_decl(entry_sf, "directTarget");
        let direct_id = direct_var.initializer().unwrap();
        let direct_decl = host
            .get_declaration_of_identifier(direct_id)
            .expect("directTarget decl");
        assert_eq!(direct_decl.node, abs_target.node);
        assert_eq!(direct_decl.via_module_name(), Some("absolute"));

        // Namespaced type reference `abs.Target`: both `get_import_of_identifier` and `get_declaration_of_identifier`
        let ns_var = get_var_decl(entry_sf, "nsRef");
        let ns_target_id = ns_var
            .type_node()
            .unwrap()
            .as_type_reference_node()
            .type_name()
            .as_qualified_name()
            .right();
        let ns_imp = host
            .get_import_of_identifier(ns_target_id)
            .expect("namespaced import");
        assert_eq!(ns_imp.name, "Target");
        assert_eq!(ns_imp.from, "absolute");

        let ns_decl = host
            .get_declaration_of_identifier(ns_target_id)
            .expect("namespaced decl");
        assert_eq!(ns_decl.node, abs_target.node);
        assert_eq!(ns_decl.via_module_name(), Some("absolute"));

        // Cross-file ambient reference without import -> `ViaModule::Ambient`
        let global_var = get_var_decl(entry_sf, "globalRef");
        let global_id = global_var
            .type_node()
            .unwrap()
            .as_type_reference_node()
            .type_name();
        let global_decl = host
            .get_declaration_of_identifier(global_id)
            .expect("ambient GlobalWidget");
        assert!(global_decl.is_ambient());

        // `get_exports_of_module` over `/exports_mod.ts`
        let exports_sf = program.get_source_file("/exports_mod.ts").unwrap();
        let exported_map = host
            .get_exports_of_module(exports_sf.as_node())
            .expect("exports of /exports_mod.ts");
        assert_eq!(
            exported_map.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["Target1", "AliasTarget", "AliasTarget2", "Target"]
        );
        for decl in exported_map.values() {
            assert_eq!(decl.node, abs_target.node);
            assert!(decl.via_module.is_none());
        }
    }

    #[test]
    fn reflects_inheritance_generics_exports_variable_values_and_adjacent_names() {
        let program = make_program(&[(
            "/entry.ts",
            r"
            class BaseDir<T> {}
            export class ChildDir<T, U> extends BaseDir<T> {}
            class IndirectlyExported {}
            class PrivateLocal {}
            export const VarClass = class InnerClassName {};
            const CONFIG = { standalone: true };
            export { IndirectlyExported };
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let sf = program.get_source_file("/entry.ts").unwrap();

        let base_cls = get_class(program, "/entry.ts", "BaseDir");
        let child_cls = get_class(program, "/entry.ts", "ChildDir");
        let indirect_cls = get_class(program, "/entry.ts", "IndirectlyExported");
        let private_cls = get_class(program, "/entry.ts", "PrivateLocal");
        let var_cls = get_class(program, "/entry.ts", "VarClass");

        assert!(host.is_class(child_cls.node));
        assert!(host.is_class(var_cls.node));

        assert!(!host.has_base_class(&base_cls));
        assert!(host.has_base_class(&child_cls));
        assert_eq!(
            host.get_base_class_expression(&child_cls)
                .map(|n| n.text().to_string()),
            Some("BaseDir".to_string())
        );

        assert_eq!(host.get_generic_arity_of_class(&base_cls), Some(1));
        assert_eq!(host.get_generic_arity_of_class(&child_cls), Some(2));
        assert_eq!(host.get_generic_arity_of_class(&private_cls), Some(0));

        assert!(host.is_statically_exported(child_cls.node));
        assert!(host.is_statically_exported(indirect_cls.node));
        assert!(host.is_statically_exported(var_cls.node));
        assert!(!host.is_statically_exported(private_cls.node));

        // Adjacent name: `ChildDir` -> `"ChildDir"`, `const VarClass = class InnerClassName {}` -> `"InnerClassName"`
        assert_eq!(host.get_adjacent_name_of_class(&child_cls).text(), "ChildDir");
        assert_eq!(
            host.get_adjacent_name_of_class(&var_cls).text(),
            "InnerClassName"
        );

        let config_var = get_var_decl(sf, "CONFIG");
        let config_val = host
            .get_variable_value(config_var)
            .expect("CONFIG initializer");
        assert!(tsrs_ast::is_object_literal_expression(config_val));
    }

    #[test]
    fn syntactic_fallback_works_directly_with_parse_source_file() {
        let dep_sf = parse_snippet(
            "/dep.ts",
            r"
            export class DepService {}
            export interface DepConfig {}
            ",
        );
        let entry_sf = parse_snippet(
            "/entry.ts",
            r"
            import { Component, Inject, forwardRef } from '@angular/core';
            import { DepService as AliasedDep, DepConfig } from './dep';
            import type { DepService as TypeOnlyDep } from './dep';

            class LocalHelper {}

            @Component({ selector: 'x-comp', template: '' })
            export class StandaloneComp {
                constructor(
                    dep: AliasedDep,
                    local: LocalHelper,
                    cfg: DepConfig,
                    typeOnly: TypeOnlyDep,
                    @Inject(forwardRef(() => LocalHelper)) fwd: unknown,
                ) {}
            }
            ",
        );

        let host = TypeScriptReflectionHost::from_source_files([dep_sf, entry_sf]);
        let cls = get_class_in_sf(entry_sf, "StandaloneComp");

        let decs = host
            .get_decorators_of_declaration(cls.node)
            .expect("syntactic decorators");
        assert_eq!(decs.len(), 1);
        assert_eq!(decs[0].name, "Component");
        assert_eq!(
            decs[0]
                .import
                .as_ref()
                .map(|i| (i.name.as_str(), i.from.as_str())),
            Some(("Component", "@angular/core"))
        );

        let params = host
            .get_constructor_parameters(&cls)
            .expect("syntactic ctor params");
        assert_eq!(params.len(), 5);

        match &params[0].type_value_reference {
            TypeValueReference::Imported {
                module_name,
                imported_name,
                value_declaration,
                ..
            } => {
                assert_eq!(module_name, "./dep");
                assert_eq!(imported_name, "DepService");
                assert!(value_declaration.is_some());
            }
            other => panic!("expected syntactic Imported, got {other:?}"),
        }
        assert!(params[1].type_value_reference.is_local());
        assert!(matches!(
            params[2].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::NoValueDeclaration { .. })
        ));
        assert!(matches!(
            params[3].type_value_reference.unavailable_reason(),
            Some(UnavailableValue::TypeOnlyImport { .. })
        ));

        // Syntactic `forwardRef` resolution
        let fwd_call = params[4].decorators.as_ref().unwrap()[0].args.as_ref().unwrap()[0];
        let fn_def = host
            .get_definition_of_function(fwd_call.arguments()[0])
            .expect("syntactic forwardRef fn");
        let ret_id = fn_def.body.unwrap()[0]
            .as_return_statement()
            .expression()
            .unwrap();
        let resolved_local = host
            .get_declaration_of_identifier(ret_id)
            .expect("syntactic LocalHelper");
        assert_eq!(
            reflect_name_of_declaration(resolved_local.node),
            Some("LocalHelper")
        );
        assert!(host.is_statically_exported(cls.node));
    }

    #[test]
    fn supports_local_compilation_and_reflect_type_entity_to_declaration() {
        let program = make_program(&[
            ("/dep.ts", "export class KnownDep {}"),
            (
                "/entry.ts",
                r"
                import * as depNs from './dep';
                import { MissingExternalService } from '@uninstalled/pkg';

                export class LocalModeComp {
                    constructor(ext: MissingExternalService) {}
                }

                let entityRef: depNs.KnownDep;
                ",
            ),
        ]);

        let local_host = TypeScriptReflectionHost::from_program_with_options(program, true, false);
        let cls = get_class(program, "/entry.ts", "LocalModeComp");
        let params = local_host.get_constructor_parameters(&cls).unwrap();
        assert_eq!(params.len(), 1);
        match &params[0].type_value_reference {
            TypeValueReference::Imported {
                module_name,
                imported_name,
                value_declaration,
                value_unverified,
                ..
            } => {
                assert_eq!(module_name, "@uninstalled/pkg");
                assert_eq!(imported_name, "MissingExternalService");
                assert!(value_declaration.is_none());
                assert!(*value_unverified);
            }
            other => panic!("expected unverified Imported in local compilation, got {other:?}"),
        }

        let entry_sf = program.get_source_file("/entry.ts").unwrap();
        let entity_var = get_var_decl(entry_sf, "entityRef");
        let type_entity = entity_var
            .type_node()
            .unwrap()
            .as_type_reference_node()
            .type_name();
        let mut checker = program.get_type_checker(&tsrs_compiler::Context::default());
        let reflected = reflect_type_entity_to_declaration(type_entity, &mut checker)
            .expect("reflect depNs.KnownDep");
        let known_dep = get_class(program, "/dep.ts", "KnownDep");
        assert_eq!(reflected.node, known_dep.node);
        assert_eq!(reflected.from.as_deref(), Some("./dep"));
    }
}
