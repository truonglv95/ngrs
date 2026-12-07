//! Port of `@angular/compiler-cli/src/ngtsc/metadata/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/metadata/`

pub mod api;
pub mod dts;
pub mod host_directives_resolver;
pub mod inheritance;
pub mod ng_module_index;
pub mod providers;
pub mod registry;
pub mod resource_registry;
pub mod util;

pub use api::{
    BaseClass, BaseInputsCache, DecoratorInputTransform, DirectiveMeta, DirectiveTypeCheckMeta,
    ForeignComponentMeta, HostDirectiveMeta, HostDirectiveTarget, InputMapping, MetaKind,
    MetadataReader, MetadataReaderWithIndex, MetadataRegistry, ModelMapping, NgModuleIndex,
    NgModuleMeta, PipeMeta,
};
pub use dts::{DtsMetadataReader, module_with_providers_type_argument};
pub use host_directives_resolver::HostDirectivesResolver;
pub use inheritance::flatten_inherited_directive_metadata;
pub use ng_module_index::NgModuleIndexImpl;
pub use providers::ExportedProviderStatusResolver;
pub use registry::{CompoundMetadataReader, CompoundMetadataRegistry, LocalMetadataRegistry};
pub use resource_registry::{
    DirectiveResources, ExternalResource, Resource, ResourceRegistry, is_external_resource,
};
pub use util::{
    ExtractedReferences, create_foreign_component_matcher, create_t2_foreign_component_matcher,
    extra_reference_from_type_query, extract_directive_type_check_meta,
    extract_references_from_type, has_injectable_fields, is_host_directive_meta_for_global_mode,
    read_base_class, read_boolean_type, read_map_type, read_string_array_type, read_string_type,
};

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use indexmap::{IndexMap, IndexSet};
    use ngrs_compiler::render3::view::t2_api::{DirectiveMeta as T2DirectiveMeta, MatchSource};
    use ngrs_compiler::typecheck::api::{TemplateGuardMeta, TemplateGuardType};
    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::file_system::AbsoluteFsPath;
    use crate::imports::{OwningModule, Reference};
    use crate::reflection::{ClassDeclaration, TypeScriptReflectionHost};

    const CORE_DTS: &str = r"
        export declare class TemplateRef<C = any> {}
        export declare class ViewContainerRef {}
        export interface ModuleWithProviders<T> { ngModule: T; providers?: any[]; }
        export type ɵɵDirectiveDeclaration<
            T,
            Selector,
            ExportAs,
            InputMap,
            OutputMap,
            QueryFields,
            NgContentSelectors = never,
            IsStandalone = false,
            HostDirectives = never
        > = unknown;
        export type ɵɵComponentDeclaration<
            T,
            Selector,
            ExportAs,
            InputMap,
            OutputMap,
            QueryFields,
            NgContentSelectors,
            IsStandalone = false,
            HostDirectives = never
        > = unknown;
        export type ɵɵPipeDeclaration<T, Name, IsStandalone = false> = unknown;
        export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;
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
    fn dts_reader_extracts_cmp_dir_pipe_and_structural_directives() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/lib.d.ts",
                r#"
                import { TemplateRef, ViewContainerRef } from '@angular/core';
                import * as i0 from '@angular/core';

                export declare class NonStructuralDir {
                    constructor(vcr: ViewContainerRef);
                    static ɵdir: i0.ɵɵDirectiveDeclaration<NonStructuralDir, "[nonStruct]", ["nsDir"], { "one": "oneAlias" }, { "closed": "closedAlias" }, ["q1"]>;
                }

                export declare class StructuralDir<T> {
                    constructor(vcr: ViewContainerRef, tpl: TemplateRef<T>);
                    readonly count: any;
                    'str-input': string;
                    doWork(): void;
                    static ngTemplateContextGuard<T>(dir: StructuralDir<T>, ctx: unknown): ctx is T;
                    static ngTemplateGuard_count: 'binding';
                    static ngTemplateGuard_other(dir: StructuralDir<any>, expr: unknown): boolean;
                    static ngAcceptInputType_count: number | string;
                    static ngAcceptInputType_sigInput: number | string;
                    static ɵdir: i0.ɵɵDirectiveDeclaration<StructuralDir<any>, "[myIf]", never, {
                        "count": { "alias": "myIf", "required": true };
                        "sigInput": { "alias": "sigInput", "required": false, "isSignal": true };
                        "str-input": { "alias": "strInput", "required": false };
                        "ghost": { "alias": "ghost", "required": false };
                    }, {}, never, never, true>;
                }

                export declare class FancyCmp {
                    static ɵcmp: i0.ɵɵComponentDeclaration<FancyCmp, "fancy-cmp", ["fancy"], { "title": { "alias": "title", "required": false } }, { "saved": "saved" }, never, ["*", ".slot"], true>;
                }

                export declare class FormatPipe {
                    static ɵpipe: i0.ɵɵPipeDeclaration<FormatPipe, "fmt", true>;
                }
                "#,
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reader = DtsMetadataReader::new(host);

        // 1. Pre-v16 non-structural directive
        let non_struct = get_class(program, "/lib.d.ts", "NonStructuralDir");
        let ns_meta = reader
            .get_directive_metadata(&Reference::new(non_struct))
            .expect("NonStructuralDir metadata");
        assert!(!ns_meta.is_component);
        assert!(!ns_meta.is_structural);
        assert!(!ns_meta.is_standalone);
        assert_eq!(ns_meta.selector.as_deref(), Some("[nonStruct]"));
        assert_eq!(ns_meta.export_as, Some(vec!["nsDir".to_owned()]));
        assert_eq!(ns_meta.queries, vec!["q1".to_owned()]);
        assert_eq!(
            ns_meta.inputs.to_direct_mapped_object(),
            IndexMap::from([("one".to_owned(), "oneAlias".to_owned())])
        );
        assert_eq!(
            ns_meta.outputs.to_direct_mapped_object(),
            IndexMap::from([("closed".to_owned(), "closedAlias".to_owned())])
        );

        // 2. Post-v16 generic structural directive + type-check metadata
        let struct_dir = get_class(program, "/lib.d.ts", "StructuralDir");
        let st_meta = reader
            .get_directive_metadata(&Reference::new(struct_dir))
            .expect("StructuralDir metadata");
        assert!(st_meta.is_structural);
        assert!(st_meta.is_standalone);
        assert!(st_meta.is_generic);
        assert!(st_meta.has_ng_template_context_guard);
        assert_eq!(st_meta.export_as, None);
        assert!(
            st_meta
                .inputs
                .get_by_class_property_name("count")
                .unwrap()
                .required
        );
        assert!(
            st_meta
                .inputs
                .get_by_class_property_name("sigInput")
                .unwrap()
                .is_signal
        );
        // `ngAcceptInputType_sigInput` is ignored because `sigInput` is signal-based!
        assert!(st_meta.coerced_input_fields.contains("count"));
        assert!(!st_meta.coerced_input_fields.contains("sigInput"));
        assert!(st_meta.restricted_input_fields.contains("count"));
        assert!(st_meta.string_literal_input_fields.contains("str-input"));
        assert!(st_meta.undeclared_input_fields.contains("ghost"));
        assert!(st_meta.public_methods.contains("doWork"));
        assert_eq!(st_meta.ng_template_guards.len(), 2);
        assert_eq!(
            st_meta.ng_template_guards[0],
            TemplateGuardMeta {
                input_name: "count".to_owned(),
                r#type: TemplateGuardType::Binding,
            }
        );
        assert_eq!(
            st_meta.ng_template_guards[1],
            TemplateGuardMeta {
                input_name: "other".to_owned(),
                r#type: TemplateGuardType::Invocation,
            }
        );

        // Verify `T2DirectiveMeta` trait projection + `TcbDirectiveMetadata` conversion
        assert_eq!(T2DirectiveMeta::name(&st_meta), "StructuralDir");
        assert!(T2DirectiveMeta::inputs(&st_meta).has_binding_property_name("myIf"));
        let tcb_meta = st_meta.to_default_tcb_directive_metadata();
        assert_eq!(tcb_meta.name, "StructuralDir");
        assert!(tcb_meta.is_structural);
        assert!(tcb_meta.inputs.has_binding_property_name("myIf"));

        // 3. `ɵcmp` standalone component
        let fancy_cmp = get_class(program, "/lib.d.ts", "FancyCmp");
        let cmp_meta = reader
            .get_directive_metadata(&Reference::new(fancy_cmp))
            .expect("FancyCmp metadata");
        assert!(cmp_meta.is_component);
        assert!(cmp_meta.is_standalone);
        assert!(cmp_meta.assumed_to_export_providers);
        assert_eq!(
            cmp_meta.ng_content_selectors,
            Some(vec!["*".to_owned(), ".slot".to_owned()])
        );

        // 4. `ɵpipe` standalone pipe
        let fmt_pipe = get_class(program, "/lib.d.ts", "FormatPipe");
        let pipe_meta = reader
            .get_pipe_metadata(&Reference::new(fmt_pipe))
            .expect("FormatPipe metadata");
        assert_eq!(pipe_meta.name.as_deref(), Some("fmt"));
        assert!(pipe_meta.is_standalone);
        assert_eq!(
            pipe_meta.to_default_tcb_pipe_metadata().unwrap().name,
            "fmt"
        );
    }

    #[test]
    fn dts_reader_extracts_ng_module_owning_modules_poisoning_and_mwp() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/node_modules/absolute/index.d.ts",
                r#"
                import * as i0 from '@angular/core';
                export declare class AbsoluteDir {
                    static ɵdir: i0.ɵɵDirectiveDeclaration<AbsoluteDir, "[abs]", never, {}, {}, never>;
                }
                export declare class MwpModule {
                    static ɵmod: i0.ɵɵNgModuleDeclaration<MwpModule, never, never, never>;
                }
                "#,
            ),
            (
                "/relative.d.ts",
                r#"
                import * as i0 from '@angular/core';
                export declare class RelativeDir {
                    static ɵdir: i0.ɵɵDirectiveDeclaration<RelativeDir, "[rel]", never, {}, {}, never>;
                }
                "#,
            ),
            (
                "/external.d.ts",
                r"
                import * as i0 from '@angular/core';
                import * as i1 from 'absolute';
                import * as i2 from './relative';
                import * as missing from './does_not_exist';

                export declare class ExternalModule {
                    static ɵmod: i0.ɵɵNgModuleDeclaration<
                        ExternalModule,
                        [typeof i2.RelativeDir],
                        [i0.ModuleWithProviders<i1.MwpModule>],
                        [typeof i1.AbsoluteDir, typeof i2.RelativeDir]
                    >;
                }

                export declare class PoisonedModule {
                    static ɵmod: i0.ɵɵNgModuleDeclaration<
                        PoisonedModule,
                        [],
                        never,
                        [typeof missing.BrokenDir, typeof i2.RelativeDir]
                    >;
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reader = DtsMetadataReader::new(host);

        let ext_mod = get_class(program, "/external.d.ts", "ExternalModule");
        let incoming_owning = OwningModule::new("pkg/entry", "/app/main.ts");
        let mod_meta = reader
            .get_ng_module_metadata(&Reference::with_owning_module(
                ext_mod,
                Some(incoming_owning.clone()),
            ))
            .expect("ExternalModule metadata");

        assert!(!mod_meta.is_poisoned);
        assert!(mod_meta.may_declare_providers);
        assert_eq!(mod_meta.declarations.len(), 1);
        assert_eq!(mod_meta.imports.len(), 1);
        assert_eq!(mod_meta.imports[0].node.name, "MwpModule");
        assert_eq!(mod_meta.exports.len(), 2);
        // Absolute import gets `OwningModule("absolute", "/external.d.ts")`
        assert_eq!(
            mod_meta.exports[0].best_guess_owning_module,
            Some(OwningModule::new("absolute", "/external.d.ts"))
        );
        // Relative import retains incoming `OwningModule("pkg/entry", "/app/main.ts")`
        assert_eq!(
            mod_meta.exports[1].best_guess_owning_module,
            Some(incoming_owning)
        );

        let poisoned_mod = get_class(program, "/external.d.ts", "PoisonedModule");
        let poisoned_meta = reader
            .get_ng_module_metadata(&Reference::new(poisoned_mod))
            .expect("PoisonedModule metadata");
        assert!(poisoned_meta.is_poisoned);
        assert_eq!(poisoned_meta.exports.len(), 1);
        assert_eq!(poisoned_meta.exports[0].node.name, "RelativeDir");
    }

    #[test]
    fn flattens_inheritance_and_resolves_transitive_host_directives() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/lib.d.ts",
                r#"
                import * as i0 from '@angular/core';

                export declare class LeafHostDir {
                    static ɵdir: i0.ɵɵDirectiveDeclaration<LeafHostDir, "[leaf]", never, { "leafIn": "leafPublic" }, { "leafOut": "leafEvent" }, never, never, true, never>;
                }

                export declare class MidHostDir {
                    static ɵdir: i0.ɵɵDirectiveDeclaration<MidHostDir, "[mid]", never, { "midIn": "midAlias" }, {}, never, never, true, [
                        { directive: typeof LeafHostDir; inputs: { "leafPublic": "realiasedLeaf" }; outputs: { "leafEvent": "realiasedEvent" }; }
                    ]>;
                }

                export declare class BaseDir {
                    static ɵdir: i0.ɵɵDirectiveDeclaration<BaseDir, "[base]", never, { "baseInput": "baseAlias", "shared": "fromBase" }, { "baseOut": "baseOut" }, ["baseQuery"]>;
                }

                export interface MixinShape { disabled: boolean; }
                export type Ctor<T> = new (...args: any[]) => T;
                declare const BaseWithMixin: typeof BaseDir & Ctor<MixinShape>;

                export declare class ChildDir extends BaseWithMixin {
                    static ɵdir: i0.ɵɵDirectiveDeclaration<ChildDir, "[child]", never, { "shared": "fromChild", "childInput": "childInput" }, {}, ["childQuery"], never, true, [
                        { directive: typeof MidHostDir; inputs: { "midAlias": "exposedMid" }; outputs: {}; }
                    ]>;
                }
                "#,
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reader = Rc::new(DtsMetadataReader::new(host));

        let child_cls = get_class(program, "/lib.d.ts", "ChildDir");
        let flattened =
            flatten_inherited_directive_metadata(&reader, &Reference::new(child_cls.clone()))
                .expect("flattened ChildDir");
        assert_eq!(flattened.base_class, None);
        assert_eq!(
            flattened.inputs.to_direct_mapped_object(),
            IndexMap::from([
                ("baseInput".to_owned(), "baseAlias".to_owned()),
                ("shared".to_owned(), "fromChild".to_owned()),
                ("childInput".to_owned(), "childInput".to_owned()),
            ])
        );
        assert_eq!(
            flattened.outputs.to_direct_mapped_object(),
            IndexMap::from([("baseOut".to_owned(), "baseOut".to_owned())])
        );
        assert_eq!(flattened.queries, vec!["baseQuery", "childQuery"]);

        let host_resolver = HostDirectivesResolver::new(Rc::clone(&reader));
        let host_matches = host_resolver.resolve(&flattened);
        assert_eq!(host_matches.len(), 2);
        assert_eq!(host_matches[0].name, "LeafHostDir");
        assert_eq!(host_matches[0].match_source, MatchSource::HostDirective);
        assert_eq!(
            host_matches[0].inputs.to_direct_mapped_object(),
            IndexMap::from([("leafIn".to_owned(), "realiasedLeaf".to_owned())])
        );
        assert_eq!(
            host_matches[0].outputs.to_direct_mapped_object(),
            IndexMap::from([("leafOut".to_owned(), "realiasedEvent".to_owned())])
        );

        assert_eq!(host_matches[1].name, "MidHostDir");
        assert_eq!(
            host_matches[1].inputs.to_direct_mapped_object(),
            IndexMap::from([("midIn".to_owned(), "exposedMid".to_owned())])
        );
        assert!(host_matches[1].outputs.is_empty());
    }

    #[test]
    fn registries_ng_module_index_provider_resolver_and_resource_registry() {
        let program = make_program(&[(
            "/app.ts",
            r"
            export class DirA {}
            export class PipeA {}
            export class ModInner {}
            export class ModOuter {}
            export class StandaloneCmp {}
            ",
        )]);

        let dir_a = get_class(program, "/app.ts", "DirA");
        let pipe_a = get_class(program, "/app.ts", "PipeA");
        let mod_inner = get_class(program, "/app.ts", "ModInner");
        let mod_outer = get_class(program, "/app.ts", "ModOuter");
        let standalone_cmp = get_class(program, "/app.ts", "StandaloneCmp");

        let local_reg = Rc::new(LocalMetadataRegistry::new());
        let mirror_reg = Rc::new(LocalMetadataRegistry::new());
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_reg)),
            Box::new(Rc::clone(&mirror_reg)),
        ]);

        let dir_meta = DirectiveMeta::new(Reference::new(dir_a.clone()));
        let pipe_meta = PipeMeta::new(Reference::new(pipe_a.clone()), Some("pipeA".to_owned()));

        let mut inner_meta = NgModuleMeta::new(Reference::new(mod_inner.clone()));
        inner_meta.declarations = vec![Reference::new(dir_a.clone()), Reference::new(pipe_a.clone())];
        inner_meta.exports = vec![Reference::new(dir_a.clone()), Reference::new(pipe_a.clone())];
        inner_meta.may_declare_providers = true;

        let mut outer_meta = NgModuleMeta::new(Reference::new(mod_outer.clone()));
        outer_meta.imports = vec![Reference::new(mod_inner.clone())];
        outer_meta.exports = vec![Reference::new(mod_inner.clone())];

        let mut cmp_meta = DirectiveMeta::new(Reference::new(standalone_cmp.clone()));
        cmp_meta.is_component = true;
        cmp_meta.is_standalone = true;
        cmp_meta.imports = Some(vec![Reference::new(mod_outer.clone())]);

        compound_reg.register_directive_metadata(dir_meta);
        compound_reg.register_directive_metadata(cmp_meta);
        compound_reg.register_pipe_metadata(pipe_meta);
        compound_reg.register_ng_module_metadata(inner_meta);
        compound_reg.register_ng_module_metadata(outer_meta);

        let compound_reader = CompoundMetadataReader::new(vec![Box::new(Rc::clone(&mirror_reg))]);
        assert!(compound_reader
            .get_directive_metadata(&Reference::new(dir_a.clone()))
            .is_some());

        // `NgModuleIndexImpl`
        let index = NgModuleIndexImpl::new(&compound_reader, Rc::clone(&local_reg));
        let exporting_dir: Vec<String> = index
            .get_ng_modules_exporting(&dir_a)
            .into_iter()
            .map(|r| r.node.name.clone())
            .collect();
        assert_eq!(exporting_dir, vec!["ModInner", "ModOuter"]);

        // `ExportedProviderStatusResolver`
        let provider_resolver = ExportedProviderStatusResolver::new(&compound_reader);
        assert!(provider_resolver.may_export_providers(&Reference::new(standalone_cmp.clone())));
        assert!(!provider_resolver.may_export_providers(&Reference::new(dir_a.clone())));
        assert!(!provider_resolver.may_export_providers(&Reference::new(pipe_a)));

        // `ResourceRegistry`
        let res_reg = ResourceRegistry::new();
        let tpl_path = AbsoluteFsPath::try_new("/app.html").unwrap();
        let css_path = AbsoluteFsPath::try_new("/app.css").unwrap();
        let tpl_res = Resource::external(tpl_path.clone(), standalone_cmp.node);
        let inline_css = Resource::inline(standalone_cmp.node);
        let ext_css = Resource::external(css_path.clone(), standalone_cmp.node);
        assert!(is_external_resource(&tpl_res));
        assert!(!is_external_resource(&inline_css));

        res_reg.register_resources(
            DirectiveResources {
                template: Some(tpl_res.clone()),
                styles: Some(IndexSet::from([inline_css, ext_css])),
                host_bindings: None,
            },
            standalone_cmp.clone(),
        );
        assert_eq!(res_reg.get_template(&standalone_cmp), Some(tpl_res));
        assert_eq!(res_reg.get_styles(&standalone_cmp).len(), 2);
        assert!(
            res_reg
                .get_components_with_template(&tpl_path)
                .contains(&standalone_cmp)
        );
        assert!(
            res_reg
                .get_components_with_style(&css_path)
                .contains(&standalone_cmp)
        );
    }
}
