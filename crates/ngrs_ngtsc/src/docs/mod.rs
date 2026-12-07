//! Angular API documentation extractor (`@angular/compiler-cli/src/ngtsc/docs/`).
//!
//! Extracts serializable [`DocEntry`] reference documentation (classes, `@Component`, `@Directive`
//! with decorator & signal `input()`/`output()`/`model()` bindings, `@Pipe`, `@NgModule`,
//! functions & overloads, `@initializerApiFunction` APIs, interfaces, enums, type aliases,
//! constants, decorators, and merged namespaces) from TypeScript programs via `tsrs_ast`,
//! `tsrs_checker`, `reflection`, and `serde`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/docs/src/`

pub mod class_extractor;
pub mod constant_extractor;
pub mod decorator_extractor;
pub mod entities;
pub mod enum_extractor;
pub mod extractor;
pub mod filters;
pub mod function_extractor;
pub mod generics_extractor;
pub mod import_extractor;
pub mod initializer_api_function_extractor;
pub mod interface_extractor;
pub mod internal;
pub mod jsdoc_extractor;
pub mod namespace_extractor;
pub mod properties_extractor;
pub mod type_alias_extractor;
pub mod type_extractor;
pub mod variable_extractor;

pub use entities::*;
pub use extractor::DocsExtractor;

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::core::{DEFAULT_ANGULAR_CORE_DTS, NgCompiler, NgCompilerOptions};

    /// Builds an in-memory `tsrs_compiler::Program` strictly adhering to Mandatory TSRS Safety Rule #1:
    /// `no_lib: Tristate::True, single_threaded: Tristate::True` on `CompilerOptions` AND
    /// `prog_opts.single_threaded = Tristate::True` on `ProgramOptions`.
    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let mut all_files: Vec<(&str, &str)> = files.to_vec();
        if !all_files
            .iter()
            .any(|(p, _)| *p == "/node_modules/@angular/core/index.d.ts")
        {
            all_files.push((
                "/node_modules/@angular/core/index.d.ts",
                DEFAULT_ANGULAR_CORE_DTS,
            ));
        }

        let root_files: Vec<String> = all_files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();

        let vfs = vfstest::from_map(all_files.iter().map(|&(k, v)| (k, v)), true);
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

    fn extract_single_file(code: &str) -> Result<Vec<DocEntry>, DocsError> {
        let program = make_program(&[("/index.ts", code)]);
        let sf = program.get_source_file("/index.ts").expect("/index.ts");
        DocsExtractor::from_program(program).extract_entries(sf)
    }

    fn extract_files(files: &[(&str, &str)], entry: &str) -> Result<DocsExtractionResult, DocsError> {
        let program = make_program(files);
        let sf = program.get_source_file(entry).expect(entry);
        DocsExtractor::from_program(program).extract_all(sf, "/", &HashSet::new())
    }

    #[test]
    fn extracts_jsdoc_descriptions_tags_links_urls_and_angular_syntax_escaping() {
        let entries = extract_single_file(
            r"
            import { Component } from '@angular/core';

            /**
             * Renders a list using Angular control flow.
             * @Component decorators are cool.
             *
             * ```html
             * @for (item of items; track item) {
             *   @if (item.visible) {
             *     <div>{{item.label}}</div>
             *   } @else {
             *     <span>Hidden</span>
             *   }
             *   @empty {
             *     <div>No items</div>
             *   }
             * }
             * ```
             *
             * @deprecated Use the newer one.
             *     Or use something else.
             * @publicApi
             * @see {@link Component}
             * @see {@link entry()}
             * @see https://angular.dev/guide/signals
             */
            export class Example {
                /**
                 * Save the user.
                 * @param config Setting for saving.
                 * @param timing Long description
                 *     with multiple lines.
                 * @returns Whether it succeeded
                 */
                save(config: object, timing: number): boolean {
                    return false;
                }
            }
            ",
        )
        .unwrap();

        assert_eq!(entries.len(), 1);
        let cls = entries[0].as_class().expect("ClassEntry");
        assert!(cls.description.contains("@Component decorators are cool."));
        assert!(cls.description.contains("@for (item of items; track item)"));
        assert!(cls.description.contains("@if (item.visible)"));
        assert!(cls.description.contains("@else {"));
        assert!(cls.description.contains("@empty {"));
        assert!(cls.raw_comment.starts_with("/**"));
        assert!(cls.raw_comment.ends_with("*/"));

        assert_eq!(
            cls.jsdoc_tags,
            vec![
                JsDocTagEntry {
                    name: "deprecated".to_owned(),
                    comment: "Use the newer one.\nOr use something else.".to_owned(),
                },
                JsDocTagEntry {
                    name: "publicApi".to_owned(),
                    comment: String::new(),
                },
                JsDocTagEntry {
                    name: "see".to_owned(),
                    comment: "{@link Component}".to_owned(),
                },
                JsDocTagEntry {
                    name: "see".to_owned(),
                    comment: "{@link entry()}".to_owned(),
                },
                JsDocTagEntry {
                    name: "see".to_owned(),
                    comment: "https://angular.dev/guide/signals".to_owned(),
                },
            ]
        );

        let save = cls.members[0].as_method().expect("save method");
        assert_eq!(save.description, "Save the user.");
        assert_eq!(
            save.implementation.return_description.as_deref(),
            Some("Whether it succeeded")
        );
        assert_eq!(save.implementation.params[0].description, "Setting for saving.");
        assert_eq!(
            save.implementation.params[1].description,
            "Long description\nwith multiple lines."
        );
    }

    #[test]
    fn filters_unexported_private_theta_underscore_internal_and_docs_private() {
        let entries = extract_single_file(
            r"
            class Unexported {}
            export class ɵPrivateClass {}
            export class _UnderscoreClass {}
            export const ɵPI = 3.14;
            export const _TAO = 6.28;
            export const USED_FOR_NG_TYPE_CHECKING = true;
            export function ɵsave() {}
            export interface _Hidden {}

            /** @docsPrivate Internal implementation detail */
            export class DocsPrivateClass {}

            export class PublicWidget {
                visible = 'ok';
                private secret = 1;
                #esPrivate = 2;
                ɵinternalField = 3;
                _underscoreField = 4;
                /** @internal */
                jsdocInternal = 5;
                // @internal
                lineCommentInternal = 6;
            }
            ",
        )
        .unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name(), "PublicWidget");
        let cls = entries[0].as_class().unwrap();
        assert_eq!(cls.members.len(), 1);
        assert_eq!(cls.members[0].name(), "visible");

        // `@docsPrivate` without a reason must return `DocsError::MissingDocsPrivateReason`!
        let err = extract_single_file(
            r"
            /** @docsPrivate */
            export interface BlaFunction {}
            ",
        )
        .unwrap_err();
        assert_eq!(
            err,
            DocsError::MissingDocsPrivateReason {
                name: "BlaFunction".to_owned()
            }
        );
    }

    #[test]
    fn extracts_classes_inheritance_generics_constructors_and_accessors() {
        let entries = extract_single_file(
            r"
            interface Serializable {}
            class Ancestor {
                id: string = '';
                get age(): number { return 0; }
                set age(v: number) {}
            }
            class Parent extends Ancestor {
                constructor(public parentProp: string) { super(); }
            }

            export abstract class Child<T extends string = 'a'> extends Parent implements Serializable {
                readonly tag: T;
                protected status?: string;
                static version = 1;

                constructor(tag: T);
                constructor(public childProp: number, tag?: T) {
                    super('p');
                    this.tag = tag as T;
                }

                abstract compute(x: number): string;
                abstract compute(x: string): number;

                ident(v: boolean): boolean;
                ident(v: number): number;
                ident(v: boolean | number): boolean | number { return v; }
            }
            ",
        )
        .unwrap();

        assert_eq!(entries.len(), 1);
        let cls = entries[0].as_class().unwrap();
        assert_eq!(entries[0].entry_type(), EntryType::UndecoratedClass);
        assert!(cls.is_abstract);
        assert_eq!(cls.extends.as_deref(), Some("Parent"));
        assert_eq!(cls.implements, vec!["Serializable"]);
        assert_eq!(
            cls.generics,
            vec![GenericEntry {
                name: "T".to_owned(),
                constraint: Some("string".to_owned()),
                default: Some("'a'".to_owned()),
            }]
        );

        let ctor = cls
            .members
            .iter()
            .find(|m| m.name() == "constructor")
            .unwrap()
            .as_method()
            .unwrap();
        assert_eq!(ctor.signatures.len(), 1);
        assert_eq!(ctor.signatures[0].return_type, "Child");
        assert_eq!(ctor.implementation.params.len(), 2);

        let child_prop = cls.members.iter().find(|m| m.name() == "childProp").unwrap();
        assert!(!child_prop.member_tags().contains(&MemberTags::Inherited));

        let parent_prop = cls.members.iter().find(|m| m.name() == "parentProp").unwrap();
        assert!(parent_prop.member_tags().contains(&MemberTags::Inherited));

        // Abstract overloaded `compute` appears only once!
        let compute_count = cls.members.iter().filter(|m| m.name() == "compute").count();
        assert_eq!(compute_count, 1);
        let compute = cls.members.iter().find(|m| m.name() == "compute").unwrap();
        assert!(compute.member_tags().contains(&MemberTags::Abstract));

        // Inherited getter + setter pair `age`
        let age_members: Vec<MemberType> = cls
            .members
            .iter()
            .filter(|m| m.name() == "age")
            .map(MemberEntry::member_type)
            .collect();
        assert_eq!(age_members, vec![MemberType::Getter, MemberType::Setter]);

        // Static `version` has `MemberTags::Static`
        let version = cls.members.iter().find(|m| m.name() == "version").unwrap();
        assert_eq!(version.member_tags(), &[MemberTags::Static]);
    }

    #[test]
    fn extracts_components_directives_signals_pipes_and_ng_modules_via_ng_compiler_and_program() {
        let files = &[
            (
                "/index.ts",
                r"
                import { Component, Directive, EventEmitter, Input, NgModule, Output, Pipe, input, model, output } from '@angular/core';

                @Directive({
                    selector: 'input[ngCombobox],[extraAttr=1]',
                    exportAs: 'ngCombo',
                })
                export class ComboboxDirective {
                    @Input('customLabel') label: string = '';
                    @Input({ required: true }) requiredId: string = '';
                    @Output('closedEvent') closed = new EventEmitter<void>();

                    count = input(0);
                    title = input.required<string>({ alias: 'ariaTitle' });
                    clicked = output<number>({ alias: 'itemClicked' });
                    value = model<string>('init');
                }

                @Component({
                    selector: 'user-card',
                    standalone: false,
                    exportAs: 'userCard',
                    template: '<div>{{ name }}</div>',
                })
                export class UserCardComponent {
                    @Input() name = '';
                    @Input()
                    get userId(): number { return 1; }
                }

                @Pipe({
                    name: 'truncate',
                    pure: false,
                })
                export class TruncatePipe {
                    transform(value: string, limit: number, trail: string): string {
                        return value;
                    }
                }

                @NgModule({
                    declarations: [UserCardComponent],
                    exports: [UserCardComponent],
                })
                export class UserCardModule {}
                ",
            ),
        ];

        // 1. Test full `NgCompiler` integration (`DocsExtractor::extract_from_compiler`)
        let ts_opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });
        let (mut compiler, _fs) =
            NgCompiler::from_files_in_memory(files, NgCompilerOptions::with_ts_options(ts_opts));
        let from_compiler =
            DocsExtractor::extract_from_compiler(&mut compiler, "/index.ts", "/", &HashSet::new())
                .unwrap();

        // 2. Also test standalone `DocsExtractor::from_program` fallback — both must match!
        let from_prog = extract_files(files, "/index.ts").unwrap();
        assert_eq!(from_compiler.entries.len(), 4);
        assert_eq!(from_prog.entries.len(), 4);

        for res in [&from_compiler, &from_prog] {
            // Directive with decorator + signal inputs/outputs/models + selector aliases
            assert_eq!(res.entries[0].entry_type(), EntryType::Directive);
            let dir = res.entries[0].as_directive().unwrap();
            assert!(dir.is_standalone);
            assert_eq!(dir.selector, "input[ngCombobox],[extraAttr=1]");
            assert_eq!(dir.export_as, vec!["ngCombo"]);
            assert_eq!(
                dir.aliases.as_deref(),
                Some(&["ngCombobox".to_owned(), "extraAttr".to_owned()][..])
            );

            let find_prop = |name: &str| {
                dir.members
                    .iter()
                    .find(|m| m.name() == name)
                    .unwrap()
                    .as_property()
                    .unwrap()
            };

            let label = find_prop("label");
            assert!(label.member_tags.contains(&MemberTags::Input));
            assert_eq!(label.input_alias.as_deref(), Some("customLabel"));
            assert_eq!(label.is_required_input, Some(false));

            let req_id = find_prop("requiredId");
            assert_eq!(req_id.input_alias.as_deref(), Some("requiredId"));
            assert_eq!(req_id.is_required_input, Some(true));

            let closed = find_prop("closed");
            assert!(closed.member_tags.contains(&MemberTags::Output));
            assert_eq!(closed.output_alias.as_deref(), Some("closedEvent"));

            let count = find_prop("count");
            assert!(count.member_tags.contains(&MemberTags::Input));
            assert_eq!(count.input_alias.as_deref(), Some("count"));
            assert_eq!(count.is_required_input, Some(false));

            let title = find_prop("title");
            assert!(title.member_tags.contains(&MemberTags::Input));
            assert_eq!(title.input_alias.as_deref(), Some("ariaTitle"));
            assert_eq!(title.is_required_input, Some(true));

            let clicked = find_prop("clicked");
            assert!(clicked.member_tags.contains(&MemberTags::Output));
            assert_eq!(clicked.output_alias.as_deref(), Some("itemClicked"));

            let value = find_prop("value");
            assert!(value.member_tags.contains(&MemberTags::Input));
            assert!(value.member_tags.contains(&MemberTags::Output));
            assert_eq!(value.input_alias.as_deref(), Some("value"));
            assert_eq!(value.output_alias.as_deref(), Some("valueChange"));

            // Non-standalone Component + getter input
            assert_eq!(res.entries[1].entry_type(), EntryType::Component);
            let cmp = res.entries[1].as_directive().unwrap();
            assert!(!cmp.is_standalone);
            assert_eq!(cmp.aliases, None);
            let getter = cmp.members.iter().find(|m| m.name() == "userId").unwrap();
            assert_eq!(getter.member_type(), MemberType::Getter);
            assert!(getter.member_tags().contains(&MemberTags::Input));

            // Pipe
            assert_eq!(res.entries[2].entry_type(), EntryType::Pipe);
            let pipe = res.entries[2].as_pipe().unwrap();
            assert_eq!(pipe.pipe_name.as_deref(), Some("truncate"));
            assert!(pipe.is_standalone);
            assert!(!pipe.is_pure);
            assert_eq!(
                pipe.usage,
                "{{ value_expression | truncate:limit:trail }}"
            );

            // NgModule
            assert_eq!(res.entries[3].entry_type(), EntryType::NgModule);
            assert_eq!(res.entries[3].name(), "UserCardModule");
        }
    }

    #[test]
    fn extracts_functions_overloads_type_predicates_and_initializer_apis() {
        let entries = extract_single_file(
            r#"
            export interface Signal<T> {}
            export interface InputSignal<T> {}

            export interface InputFunction {
                /** Optional input */
                <T>(): InputSignal<T | undefined>;
                /** Initialized input */
                <T>(initialValue: T): InputSignal<T>;
                required: {
                    /** Required input */
                    <T>(): InputSignal<T>;
                };
            }

            /**
             * Declares an Angular signal input.
             * @initializerApiFunction {"showTypesInSignaturePreview": true}
             */
            export const myInput: InputFunction = null!;

            /** Overload docs. */
            export function parse(v: string): number;
            export function parse(v: number): string;
            export function parse(v: string | number): number | string {
                return v;
            }

            export function isSignal(val: unknown): val is Signal<unknown> {
                return false;
            }
            "#,
        )
        .unwrap();

        let init_entry = entries
            .iter()
            .find(|e| e.name() == "myInput")
            .unwrap()
            .as_initializer_api_function()
            .unwrap();
        assert_eq!(init_entry.description, "Declares an Angular signal input.");
        assert_eq!(init_entry.call_function.signatures.len(), 2);
        assert_eq!(
            init_entry.call_function.signatures[0].return_type,
            "InputSignal<T | undefined>"
        );
        assert_eq!(init_entry.sub_functions.len(), 1);
        assert_eq!(init_entry.sub_functions[0].name, "required");
        assert_eq!(
            init_entry
                .docs_metadata
                .as_ref()
                .and_then(|m| m.show_types_in_signature_preview),
            Some(true)
        );

        let parse_fn = entries
            .iter()
            .find(|e| e.name() == "parse")
            .unwrap()
            .as_function()
            .unwrap();
        assert_eq!(parse_fn.signatures.len(), 2);
        assert_eq!(parse_fn.description, "Overload docs.");

        let guard_fn = entries
            .iter()
            .find(|e| e.name() == "isSignal")
            .unwrap()
            .as_function()
            .unwrap();
        assert_eq!(
            guard_fn.implementation.return_type,
            "val is Signal<unknown>"
        );
    }

    #[test]
    fn extracts_interfaces_enums_constants_type_aliases_decorators_namespaces_and_reexports() {
        let res = extract_files(
            &[
                (
                    "/node_modules/@angular/forms/index.d.ts",
                    "export interface FormGroup {}",
                ),
                (
                    "/impl.ts",
                    r"
                    import { FormGroup } from '@angular/forms';

                    export const VERSION = '19.0.0';

                    /**
                     * @object-literal-as-enum
                     */
                    export const Topping = {
                        /** Cheese topping */
                        Cheese: 0,
                        Tomato: 'tomato',
                    } as const;

                    export enum Mode {
                        Fast = 1,
                        Slow,
                    }

                    export type Nullable<T extends object = FormGroup> = T | null;
                    export namespace Nullable {
                        export interface Meta {
                            ok: boolean;
                        }
                    }

                    export interface MyWidget {
                        /** Widget selector. */
                        selector: string;
                    }
                    export interface MyWidgetDecorator {
                        /** Marks a widget class. */
                        (opts?: MyWidget): any;
                    }
                    function makeDecorator(): MyWidgetDecorator { return null!; }
                    export const MyWidget: MyWidgetDecorator = makeDecorator();
                    ",
                ),
                (
                    "/index.ts",
                    r"
                    export { VERSION as NG_VERSION, Topping, Mode, Nullable, MyWidget } from './impl';
                    ",
                ),
            ],
            "/index.ts",
        )
        .unwrap();

        assert_eq!(res.symbols.get("FormGroup").map(String::as_str), Some("@angular/forms"));
        assert_eq!(res.entries.len(), 5);

        // Aliased re-export constant `VERSION as NG_VERSION` -> base literal widened to `string`!
        let ver = res
            .entries
            .iter()
            .find(|e| e.name() == "NG_VERSION")
            .unwrap();
        assert_eq!(ver.entry_type(), EntryType::Constant);
        assert_eq!(ver.as_constant().unwrap().r#type, "string");
        assert_eq!(ver.source().unwrap().file_path, "impl.ts");

        // `@object-literal-as-enum`
        let topping = res
            .entries
            .iter()
            .find(|e| e.name() == "Topping")
            .unwrap()
            .as_enum()
            .unwrap();
        assert_eq!(topping.members.len(), 2);
        assert_eq!(topping.members[0].name, "Cheese");
        assert_eq!(topping.members[0].value, "0");
        assert_eq!(topping.members[0].r#type, "Topping.Cheese");
        assert_eq!(topping.members[0].description, "Cheese topping");

        // Enum
        let mode = res
            .entries
            .iter()
            .find(|e| e.name() == "Mode")
            .unwrap()
            .as_enum()
            .unwrap();
        assert_eq!(mode.members[0].value, "1");
        assert_eq!(mode.members[1].value, "");

        // TypeAlias merged with Namespace
        let nullable = res
            .entries
            .iter()
            .find(|e| e.name() == "Nullable")
            .unwrap()
            .as_type_alias()
            .unwrap();
        assert_eq!(nullable.r#type, "T | null");
        assert_eq!(nullable.members.len(), 1);
        assert_eq!(nullable.members[0].member_type(), MemberType::Interface);
        assert_eq!(nullable.members[0].name(), "Meta");

        // Decorator (`MyWidget` options interface and `MyWidgetDecorator` filtered out, merged into `DecoratorEntry`)
        let dec = res
            .entries
            .iter()
            .find(|e| e.name() == "MyWidget")
            .unwrap()
            .as_decorator()
            .unwrap();
        assert_eq!(dec.decorator_type, DecoratorType::Class);
        assert_eq!(dec.description, "Marks a widget class.");
        assert_eq!(dec.members.as_ref().unwrap().len(), 1);
        assert_eq!(dec.members.as_ref().unwrap()[0].name, "selector");

        // Verify full JSON round-trip (`Serialize` + `Deserialize`)!
        let json = res.entries_to_json_pretty().unwrap();
        assert!(json.contains("\"entryType\": \"constant\""));
        assert!(json.contains("\"entryType\": \"decorator\""));
        let round_tripped: Vec<DocEntry> = serde_json::from_str(&json).unwrap();
        assert_eq!(round_tripped, res.entries);

        let collection = res.into_entry_collection(
            "@angular/demo",
            "angular_demo",
            "demo",
            "angular/angular",
        );
        let collection_json = collection.to_json_pretty().unwrap();
        let decoded_collection: EntryCollection = serde_json::from_str(&collection_json).unwrap();
        assert_eq!(decoded_collection, collection);
    }

    #[test]
    fn extracts_dts_angular_declarations_and_transitive_star_reexports() {
        let res = extract_files(
            &[
                (
                    "/lib.d.ts",
                    r#"
                    import * as i0 from '@angular/core';

                    export declare class FancyCard {
                        title: string;
                        static ɵcmp: i0.ɵɵComponentDeclaration<FancyCard, "fancy-card", ["fancy"], { "title": { "alias": "cardTitle", "required": true } }, { "saved": "savedEvent" }, never, ["*"], true>;
                    }

                    export declare class UpperPipe {
                        transform(value: string): string;
                        static ɵpipe: i0.ɵɵPipeDeclaration<UpperPipe, "upper", true>;
                    }
                    "#,
                ),
                ("/middle.ts", "export * from './lib';"),
                ("/index.ts", "export * from './middle';"),
            ],
            "/index.ts",
        )
        .unwrap();

        assert_eq!(res.entries.len(), 2);
        assert_eq!(res.entries[0].entry_type(), EntryType::Component);
        let cmp = res.entries[0].as_directive().unwrap();
        assert_eq!(cmp.selector, "fancy-card");
        assert_eq!(cmp.export_as, vec!["fancy"]);
        assert!(cmp.is_standalone);
        let title_prop = cmp.members[0].as_property().unwrap();
        assert!(title_prop.member_tags.contains(&MemberTags::Input));
        assert_eq!(title_prop.input_alias.as_deref(), Some("cardTitle"));
        assert_eq!(title_prop.is_required_input, Some(true));

        assert_eq!(res.entries[1].entry_type(), EntryType::Pipe);
        assert_eq!(res.entries[1].as_pipe().unwrap().pipe_name.as_deref(), Some("upper"));
    }

    #[test]
    fn extracts_property_and_param_decorators_and_function_based_initializer_apis() {
        let entries = extract_single_file(
            r"
            abstract class Query {}
            export type ViewChild = Query;

            export interface ViewChildDecorator {
                /** ViewChild query decorator. */
                (
                    selector: string,
                    opts?: {read?: any; emitDistinctChangesOnly?: boolean},
                ): any;
                new (
                    selector: string,
                    opts?: {read?: any; emitDistinctChangesOnly?: boolean},
                ): ViewChild;
            }
            function makePropDecorator(): ViewChildDecorator { return null!; }
            export const ViewChild: ViewChildDecorator = makePropDecorator();

            export interface InjectDecorator {
                /** Parameter DI token decorator. */
                (token: any): any;
            }
            function makeParamDecorator(): InjectDecorator { return null!; }
            export const Inject: InjectDecorator = makeParamDecorator();

            export interface Options<ReadT = void> {}
            export interface Signal<T> {}

            /** Queries children with LocatorT. */
            export function contentChildren<LocatorT>(locator: LocatorT, opts?: Options): Signal<LocatorT>;
            /** Queries children with ReadT. */
            export function contentChildren<LocatorT, ReadT>(locator: LocatorT, opts: Options<ReadT>): Signal<ReadT>;
            /**
             * Overall contentChildren API.
             * @initializerApiFunction
             */
            export function contentChildren<LocatorT, ReadT>(locator: LocatorT, opts?: Options<ReadT>): Signal<ReadT> {
                return null!;
            }
            ",
        )
        .unwrap();

        let vc = entries
            .iter()
            .find(|e| e.name() == "ViewChild")
            .unwrap()
            .as_decorator()
            .unwrap();
        assert_eq!(vc.decorator_type, DecoratorType::Member);
        assert!(vc.members.is_none());
        assert_eq!(vc.signatures.len(), 1);
        assert_eq!(
            vc.signatures[0].parameters[1].r#type,
            "{ read?: any; emitDistinctChangesOnly?: boolean; }"
        );

        let inj = entries
            .iter()
            .find(|e| e.name() == "Inject")
            .unwrap()
            .as_decorator()
            .unwrap();
        assert_eq!(inj.decorator_type, DecoratorType::Parameter);

        let cc = entries
            .iter()
            .find(|e| e.name() == "contentChildren")
            .unwrap()
            .as_initializer_api_function()
            .unwrap();
        assert_eq!(cc.description, "Overall contentChildren API.");
        assert_eq!(cc.call_function.signatures.len(), 2);
        assert!(cc.call_function.implementation.is_some());
        assert!(cc.sub_functions.is_empty());
    }

    #[test]
    fn extracts_interface_call_signatures_inheritance_and_merged_private_value_types() {
        let entries = extract_single_file(
            r"
            interface Base {
                id: string;
            }
            export interface CallableWidget extends Base {
                (label: string): boolean;
                save(v: number): number;
                save(v: string): string;
            }

            /** Documented FormControl */
            export interface FormControl<T> {
                value: T;
            }
            export interface ɵFormControlCtor {
                new (): FormControl<any>;
            }
            export const FormControl: ɵFormControlCtor = null!;
            ",
        )
        .unwrap();

        assert_eq!(entries.len(), 2);
        let callable = entries[0].as_interface().unwrap();
        assert_eq!(callable.extends, vec!["Base"]);
        // 1 call signature + 2 `save` method signatures + 1 inherited `id`
        assert_eq!(callable.members.len(), 4);
        assert_eq!(callable.members[0].name(), "");
        assert_eq!(
            callable.members[0].as_method().unwrap().implementation.return_type,
            "boolean"
        );
        assert!(callable.members[3].member_tags().contains(&MemberTags::Inherited));

        let fc = entries[1].as_interface().unwrap();
        assert_eq!(fc.name, "FormControl");
        assert_eq!(fc.description, "Documented FormControl");
    }
}
