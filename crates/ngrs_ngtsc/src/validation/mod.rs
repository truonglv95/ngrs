//! Port of `@angular/compiler-cli/src/ngtsc/validation/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/validation/`

pub mod rules;
pub mod source_file_validator;

pub use rules::{
    ALL_INITIALIZER_FNS, ForbiddenRequiredInitializerInvocationRule,
    ForbiddenRequiredInitializersInvocationRule, INPUT_INITIALIZER_FN, InitializerApiFunction,
    InitializerApiUsageRule, InitializerFunctionMetadata, MODEL_INITIALIZER_FN,
    OUTPUT_INITIALIZER_FNS, QUERY_INITIALIZER_FNS, REQUIRED_INITIALIZER_FNS,
    SimpleTemplateUsageTracker, SourceFileValidationRule, SourceFileValidatorRule,
    StandaloneImportUsageTracker, UnusedStandaloneImportsRule, try_parse_initializer_api,
};
pub use source_file_validator::{ParallelSourceFileValidator, SourceFileValidator};

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use ngrs_compiler::typecheck::api::{TcbDiagnosticBehavior, TypeCheckingConfig};
    use pretty_assertions::assert_eq;
    use tsrs_ast::Node;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
    use crate::imports::{ImportedSymbolsTracker, Reference};
    use crate::metadata::{DirectiveMeta, LocalMetadataRegistry, MetadataRegistry, PipeMeta};
    use crate::reflection::{
        ClassDeclaration, ReflectionHost, TypeScriptReflectionHost, reflect_object_literal,
    };

    const CORE_DTS: &str = r"
        export declare function Component(meta: any): ClassDecorator;
        export declare function Directive(meta?: any): ClassDecorator;
        export declare function Pipe(meta: any): ClassDecorator;
        export declare function Injectable(meta?: any): ClassDecorator;
        export declare const input: {
            <T>(initial?: T): () => T;
            required<T>(): () => T;
        };
        export declare const model: {
            <T>(initial?: T): () => T;
            required<T>(): () => T;
        };
        export declare function output<T = void>(): any;
        export declare const viewChild: {
            <T>(locator: any): () => T | undefined;
            required<T>(locator: any): () => T;
        };
        export declare function viewChildren<T>(locator: any): () => readonly T[];
        export declare const contentChild: {
            <T>(locator: any): () => T | undefined;
            required<T>(locator: any): () => T;
        };
        export declare function contentChildren<T>(locator: any): () => readonly T[];
    ";

    const RXJS_INTEROP_DTS: &str = r"
        export declare function outputFromObservable<T>(obs: any): any;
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
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    #[test]
    fn initializer_api_usage_rule_validates_all_apis_and_locations() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/node_modules/@angular/core/rxjs-interop/index.d.ts",
                RXJS_INTEROP_DTS,
            ),
            (
                "/valid.ts",
                r"
                import { Component, Directive, input, output, model, viewChild, viewChildren, contentChild, contentChildren } from '@angular/core';
                import * as core from '@angular/core';
                import { outputFromObservable } from '@angular/core/rxjs-interop';

                @Component({ selector: 'app-ok', template: '' })
                export class ValidCmp {
                    a = input(0);
                    b = input.required<string>();
                    c = output<number>();
                    d = outputFromObservable(null);
                    e = model('hi');
                    f = viewChild('el');
                    g = viewChildren('item');
                    h = contentChild.required('slot');
                    i = contentChildren('part');
                    j = core.input.required<boolean>();
                    shadowed() {
                        const input = (x: number) => x;
                        return input(1);
                    }
                }

                @Directive({ selector: '[validDir]' })
                export class ValidDir {
                    x = input(1);
                }
                ",
            ),
            (
                "/invalid.ts",
                r"
                import { Component, Injectable, input, model, output, viewChild } from '@angular/core';

                const topLevel = input(1);

                @Injectable()
                export class NotADirective {
                    prop = model.required<number>();
                }

                @Component({ selector: 'app-bad', template: '' })
                export class BadInMethodCmp {
                    constructor() {
                        const x = viewChild('ref');
                    }
                    doSomething() {
                        return output();
                    }
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let tracker = ImportedSymbolsTracker::new();
        let usage = SimpleTemplateUsageTracker::new(LocalMetadataRegistry::new());
        let validator = SourceFileValidator::new(
            &host,
            &tracker,
            &usage,
            TypeCheckingConfig::default(),
        );

        let valid_sf = program.get_source_file("/valid.ts").unwrap();
        assert_eq!(validator.get_diagnostics_for_file(valid_sf), None);

        let invalid_sf = program.get_source_file("/invalid.ts").unwrap();
        let diags = validator
            .get_diagnostics_for_file(invalid_sf)
            .expect("expected initializer diagnostics");
        assert_eq!(diags.len(), 4);
        for d in &diags {
            assert_eq!(
                d.code,
                ng_error_code(ErrorCode::UnsupportedInitializerApiUsage)
            );
        }
        assert!(
            diags[0]
                .flatten_message()
                .contains("Unsupported call to the input function. This function can only be called in the initializer of a class member.")
        );
        assert!(
            diags[1]
                .flatten_message()
                .contains("Unsupported call to the model.required function. This function can only be used as the initializer of a property on a @Component or @Directive class.")
        );
        assert!(
            diags[2]
                .flatten_message()
                .contains("Unsupported call to the viewChild function.")
        );
        assert!(
            diags[3]
                .flatten_message()
                .contains("Unsupported call to the output function.")
        );
    }

    #[test]
    fn forbidden_required_initializer_invocation_rule_flags_eager_reads_and_allows_callbacks() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/cmp.ts",
                r"
                import { Component, input, model, viewChild } from '@angular/core';

                @Component({ selector: 'app-req', template: '' })
                export class ReqCmp {
                    reqInput = input.required<string>();
                    optInput = input('ok');
                    reqModel = model.required<number>();
                    reqQuery = viewChild.required('btn');

                    badDerived = this.reqInput();
                    okOptional = this.optInput();
                    okLazyArrow = () => this.reqInput();
                    okLazyFn = function(this: ReqCmp) { return this.reqModel(); };

                    constructor() {
                        const bad1 = this.reqModel();
                        const bad2 = this.reqQuery();
                        const okRef = this.reqInput;
                        const okCb = () => this.reqQuery();
                    }

                    ngOnInit() {
                        return this.reqInput();
                    }
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let tracker = ImportedSymbolsTracker::new();
        let usage = SimpleTemplateUsageTracker::new(LocalMetadataRegistry::new());
        let validator = SourceFileValidator::new(
            &host,
            &tracker,
            &usage,
            TypeCheckingConfig::default(),
        );

        let sf = program.get_source_file("/cmp.ts").unwrap();
        let diags = validator
            .get_diagnostics_for_file(sf)
            .expect("expected forbidden required initializer diagnostics");
        assert_eq!(diags.len(), 3);
        for d in &diags {
            assert_eq!(
                d.code,
                ng_error_code(ErrorCode::ForbiddenRequiredInitializerInvocation)
            );
        }
        assert_eq!(
            diags[0].flatten_message(),
            "`reqInput` is a required `input` and does not have a value in this context."
        );
        assert_eq!(
            diags[1].flatten_message(),
            "`reqModel` is a required `model` and does not have a value in this context."
        );
        assert_eq!(
            diags[2].flatten_message(),
            "`reqQuery` is a required `viewChild` and does not have a value in this context."
        );
    }

    #[test]
    fn unused_standalone_imports_rule_reports_partial_and_all_unused_and_skips_shared_exports() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/app.ts",
                r"
                import { Component, Directive, Pipe } from '@angular/core';

                @Directive({ selector: '[usedDir]', standalone: true })
                export class UsedDir {}

                @Directive({ selector: '[unusedDir]', standalone: true })
                export class UnusedDir {}

                @Directive({ selector: '[sharedDir]', standalone: true })
                export class SharedDir {}

                @Pipe({ name: 'unusedPipe', standalone: true })
                export class UnusedPipe {}

                export const EXPORTED_SHARED = [SharedDir];

                @Component({
                    selector: 'partial-cmp',
                    standalone: true,
                    imports: [UsedDir, UnusedDir, UnusedPipe, ...EXPORTED_SHARED],
                    template: '<div usedDir></div>',
                })
                export class PartialUnusedCmp {}

                @Component({
                    selector: 'all-unused-cmp',
                    standalone: true,
                    imports: [UnusedDir, UnusedPipe],
                    template: '<div>plain</div>',
                })
                export class AllUnusedCmp {}
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let tracker = ImportedSymbolsTracker::new();
        let meta_reg = Rc::new(LocalMetadataRegistry::new());

        let used_dir = get_class(program, "/app.ts", "UsedDir");
        let unused_dir = get_class(program, "/app.ts", "UnusedDir");
        let shared_dir = get_class(program, "/app.ts", "SharedDir");
        let unused_pipe = get_class(program, "/app.ts", "UnusedPipe");
        let partial_cmp = get_class(program, "/app.ts", "PartialUnusedCmp");
        let all_unused_cmp = get_class(program, "/app.ts", "AllUnusedCmp");

        let mut used_dir_meta = DirectiveMeta::new(Reference::new(used_dir.clone()));
        used_dir_meta.is_standalone = true;
        meta_reg.register_directive_metadata(used_dir_meta.clone());

        let mut unused_dir_meta = DirectiveMeta::new(Reference::new(unused_dir.clone()));
        unused_dir_meta.is_standalone = true;
        meta_reg.register_directive_metadata(unused_dir_meta);

        let mut shared_dir_meta = DirectiveMeta::new(Reference::new(shared_dir.clone()));
        shared_dir_meta.is_standalone = true;
        meta_reg.register_directive_metadata(shared_dir_meta);

        let mut unused_pipe_meta =
            PipeMeta::new(Reference::new(unused_pipe.clone()), Some("unusedPipe".to_owned()));
        unused_pipe_meta.is_standalone = true;
        meta_reg.register_pipe_metadata(unused_pipe_meta);

        // Extract `rawImports` and identifier references from `@Component({...})` AST
        let extract_raw_imports = |cls: &ClassDeclaration| -> P<Node> {
            let decs = host.get_decorators_of_declaration(cls.node).unwrap();
            let props = reflect_object_literal(decs[0].args.as_ref().unwrap()[0]);
            *props.get("imports").unwrap()
        };

        let partial_raw = extract_raw_imports(&partial_cmp);
        let partial_elems = partial_raw.as_array_literal_expression().elements().nodes();
        let mut ref_used = Reference::new(used_dir);
        ref_used.add_identifier(partial_elems[0]);
        let mut ref_unused_dir = Reference::new(unused_dir.clone());
        ref_unused_dir.add_identifier(partial_elems[1]);
        let mut ref_unused_pipe = Reference::new(unused_pipe.clone());
        ref_unused_pipe.add_identifier(partial_elems[2]);

        // `SharedDir` inside `export const EXPORTED_SHARED = [SharedDir]`
        let sf = program.get_source_file("/app.ts").unwrap();
        let shared_ident = sf.statements().nodes()[5]
            .as_variable_statement()
            .declaration_list()
            .as_variable_declaration_list()
            .declarations()
            .nodes()[0]
            .initializer()
            .unwrap()
            .as_array_literal_expression()
            .elements()
            .nodes()[0];
        let mut ref_shared = Reference::new(shared_dir);
        ref_shared.add_identifier(shared_ident);

        let mut partial_meta = DirectiveMeta::new(Reference::new(partial_cmp.clone()));
        partial_meta.is_component = true;
        partial_meta.is_standalone = true;
        partial_meta.raw_imports = Some(partial_raw);
        partial_meta.imports = Some(vec![ref_used, ref_unused_dir, ref_unused_pipe, ref_shared]);
        meta_reg.register_directive_metadata(partial_meta);

        let all_raw = extract_raw_imports(&all_unused_cmp);
        let all_elems = all_raw.as_array_literal_expression().elements().nodes();
        let mut all_ref1 = Reference::new(unused_dir);
        all_ref1.add_identifier(all_elems[0]);
        let mut all_ref2 = Reference::new(unused_pipe);
        all_ref2.add_identifier(all_elems[1]);

        let mut all_meta = DirectiveMeta::new(Reference::new(all_unused_cmp.clone()));
        all_meta.is_component = true;
        all_meta.is_standalone = true;
        all_meta.raw_imports = Some(all_raw);
        all_meta.imports = Some(vec![all_ref1, all_ref2]);
        meta_reg.register_directive_metadata(all_meta);

        let usage = SimpleTemplateUsageTracker::new(Rc::clone(&meta_reg));
        usage.record_component_usage(partial_cmp, vec![used_dir_meta], Vec::new());
        usage.record_component_usage(all_unused_cmp, Vec::new(), Vec::new());

        let cfg = TypeCheckingConfig {
            unused_standalone_imports: TcbDiagnosticBehavior::Error,
            ..TypeCheckingConfig::default()
        };
        let validator = SourceFileValidator::new(&host, &tracker, &usage, cfg);

        let diags = validator
            .get_diagnostics_for_file(sf)
            .expect("expected unused standalone import diagnostics");
        assert_eq!(diags.len(), 3);
        for d in &diags {
            assert_eq!(d.code, ng_error_code(ErrorCode::UnusedStandaloneImports));
            assert_eq!(d.category, NgDiagnosticCategory::Error);
        }
        assert_eq!(
            diags[0].flatten_message(),
            "UnusedDir is not used within the template of PartialUnusedCmp"
        );
        assert_eq!(
            diags[1].flatten_message(),
            "UnusedPipe is not used within the template of PartialUnusedCmp"
        );
        assert_eq!(diags[2].flatten_message(), "All imports are unused");
    }
}
