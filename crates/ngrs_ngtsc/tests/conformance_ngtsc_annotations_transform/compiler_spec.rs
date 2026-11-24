//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/core/test/compiler_spec.ts`.

use std::sync::Arc;

use indexmap::IndexSet;
use ngrs_ngtsc::core::{
    NgCompiler, NgCompilerHost, NgCompilerOptions, fresh_compilation_ticket, resource_change_ticket,
};
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, absolute_from, get_file_system};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::typecheck::api::OptimizeFor;
use pretty_assertions::assert_eq;
use tsrs_compiler::Program;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
};

use crate::test_helpers_2::{MINIMAL_LIB_DTS, get_class_declaration};

fn setup_fs() -> Arc<dyn FileSystem> {
    let fs = get_file_system();
    let core_dir = absolute_from("/node_modules/@angular/core");
    fs.ensure_dir(&core_dir).unwrap();
    fs.write_file(
        &absolute_from("/node_modules/@angular/core/index.d.ts"),
        b"export declare const Component: any;",
        false,
    )
    .unwrap();
    fs.write_file(
        &absolute_from("/__minimal_lib__.d.ts"),
        MINIMAL_LIB_DTS.as_bytes(),
        false,
    )
    .unwrap();
    fs
}

fn write_text(fs: &dyn FileSystem, path: &AbsoluteFsPath, contents: &str) {
    let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(path.as_str()));
    fs.ensure_dir(&parent).unwrap();
    fs.write_file(path, contents.as_bytes(), false).unwrap();
}

fn default_ng_options(strict_templates: bool) -> NgCompilerOptions {
    let ts_opts = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::NODE10,
        experimental_decorators: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });
    let mut opts = NgCompilerOptions::with_ts_options(ts_opts);
    opts.strict_templates = strict_templates;
    opts.use_poisoned_data = false;
    opts
}

fn make_fresh_compiler(
    fs: &Arc<dyn FileSystem>,
    input_files: &[AbsoluteFsPath],
    options: NgCompilerOptions,
) -> (NgCompiler, &'static Program) {
    let mut roots: Vec<String> = vec![absolute_from("/__minimal_lib__.d.ts").into_string()];
    roots.extend(input_files.iter().map(|p| p.as_str().to_owned()));
    let host = NgCompilerHost::wrap(Arc::clone(fs), roots, &options);
    let program = host.create_single_threaded_program(options.ts_options);
    let adapter = host.create_adapter(program, &options);
    let ticket = fresh_compilation_ticket(program, Box::new(adapter), None);
    (NgCompiler::from_ticket(ticket, options), program)
}

#[test]
fn should_also_return_template_diagnostics_when_asked_for_component_diagnostics() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        let component = absolute_from("/cmp.ts");
        write_text(
            &*fs,
            &component,
            r"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test-cmp',
          templateUrl: './template.html',
        })
        export class Cmp {}
      ",
        );
        write_text(&*fs, &absolute_from("/template.html"), "{{does_not_exist.foo}}");

        let options = default_ng_options(true);
        let (mut compiler, _) = make_fresh_compiler(&fs, std::slice::from_ref(&component), options);

        let diags =
            compiler.get_diagnostics_for_file_with_mode(component.as_str(), OptimizeFor::SingleFile);
        assert_eq!(diags.len(), 1, "actual diags: {diags:?}");
        assert!(
            diags[0].flatten_message().contains("does_not_exist"),
            "actual: {}",
            diags[0].flatten_message()
        );
    });
}

#[test]
fn get_components_with_template_file_should_return_the_components_using_a_template_file() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        let template_file = absolute_from("/template.html");
        write_text(
            &*fs,
            &template_file,
            "This is the template, used by components CmpA and CmpC",
        );
        let cmp_a_file = absolute_from("/cmp-a.ts");
        write_text(
            &*fs,
            &cmp_a_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-a',
              templateUrl: './template.html',
            })
            export class CmpA {}
          ",
        );
        let cmp_b_file = absolute_from("/cmp-b.ts");
        write_text(
            &*fs,
            &cmp_b_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-b',
              template: 'CmpB does not use an external template',
            })
            export class CmpB {}
          ",
        );
        let cmp_c_file = absolute_from("/cmp-c.ts");
        write_text(
            &*fs,
            &cmp_c_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-c',
              templateUrl: './template.html',
            })
            export class CmpC {}
          ",
        );

        let options = default_ng_options(false);
        let (mut compiler, program) = make_fresh_compiler(
            &fs,
            &[cmp_a_file.clone(), cmp_b_file.clone(), cmp_c_file.clone()],
            options,
        );
        let cmp_a: ClassDeclaration = get_class_declaration(program, cmp_a_file.as_str(), "CmpA");
        let cmp_c: ClassDeclaration = get_class_declaration(program, cmp_c_file.as_str(), "CmpC");

        let components = compiler.get_components_with_template_file(template_file.as_str());
        let expected: IndexSet<_> = [cmp_a.node, cmp_c.node].into_iter().collect();
        assert_eq!(components, expected);
    });
}

#[test]
fn get_components_with_style_should_return_the_components_using_a_style_file() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        let style_file = absolute_from("/style.css");
        write_text(
            &*fs,
            &style_file,
            "/* This is the style, used by components CmpA and CmpC */",
        );
        let cmp_a_file = absolute_from("/cmp-a.ts");
        write_text(
            &*fs,
            &cmp_a_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-a',
              template: '',
              styleUrls: ['./style.css'],
            })
            export class CmpA {}
          ",
        );
        let cmp_b_file = absolute_from("/cmp-b.ts");
        write_text(
            &*fs,
            &cmp_b_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-b',
              template: '',
              styles: ['/* CmpB does not use external style */'],
            })
            export class CmpB {}
          ",
        );
        let cmp_c_file = absolute_from("/cmp-c.ts");
        write_text(
            &*fs,
            &cmp_c_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-c',
              template: '',
              styleUrls: ['./style.css']
            })
            export class CmpC {}
          ",
        );

        let options = default_ng_options(false);
        let (mut compiler, program) = make_fresh_compiler(
            &fs,
            &[cmp_a_file.clone(), cmp_b_file.clone(), cmp_c_file.clone()],
            options,
        );
        let cmp_a = get_class_declaration(program, cmp_a_file.as_str(), "CmpA");
        let cmp_c = get_class_declaration(program, cmp_c_file.as_str(), "CmpC");

        let components = compiler.get_components_with_style_file(style_file.as_str());
        let expected: IndexSet<_> = [cmp_a.node, cmp_c.node].into_iter().collect();
        assert_eq!(components, expected);
    });
}

#[test]
fn get_directive_resources_should_return_the_component_resources() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        let style_file = absolute_from("/style.css");
        write_text(
            &*fs,
            &style_file,
            "/* This is the template, used by components CmpA */",
        );
        let style_file2 = absolute_from("/style2.css");
        write_text(
            &*fs,
            &style_file2,
            "/* This is the template, used by components CmpA */",
        );
        let template_file = absolute_from("/template.ng.html");
        write_text(
            &*fs,
            &template_file,
            "This is the template, used by components CmpA",
        );
        let cmp_a_file = absolute_from("/cmp-a.ts");
        write_text(
            &*fs,
            &cmp_a_file,
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'cmp-a',
              templateUrl: './template.ng.html',
              styleUrls: ['./style.css', '../../style2.css'],
            })
            export class CmpA {}
          ",
        );

        let options = default_ng_options(false);
        let (mut compiler, program) =
            make_fresh_compiler(&fs, std::slice::from_ref(&cmp_a_file), options);
        let cmp_a = get_class_declaration(program, cmp_a_file.as_str(), "CmpA");

        let resources = compiler
            .get_directive_resources(&cmp_a)
            .expect("expected resources");
        assert_eq!(
            resources.template.as_ref().and_then(|t| t.path.as_ref()),
            Some(&template_file)
        );
        let styles = resources.styles.expect("expected styles set");
        assert_eq!(styles.len(), 2);
        let actual_paths: IndexSet<AbsoluteFsPath> =
            styles.into_iter().filter_map(|r| r.path).collect();
        let expected_paths: IndexSet<AbsoluteFsPath> =
            [style_file, style_file2].into_iter().collect();
        assert_eq!(actual_paths, expected_paths);
    });
}

#[test]
fn get_directive_resources_does_not_return_component_style_resources_if_not_an_array_of_strings() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        write_text(
            &*fs,
            &absolute_from("/style.css"),
            "/* This is the template, used by components CmpA */",
        );
        write_text(
            &*fs,
            &absolute_from("/style2.css"),
            "/* This is the template, used by components CmpA */",
        );
        let cmp_a_file = absolute_from("/cmp-a.ts");
        write_text(
            &*fs,
            &cmp_a_file,
            r"
            import {Component} from '@angular/core';
            const STYLES = ['./style.css', '../../style2.css'];
            @Component({
              selector: 'cmp-a',
              template: '',
              styleUrls: STYLES,
            })
            export class CmpA {}
          ",
        );

        let options = default_ng_options(false);
        let (mut compiler, program) =
            make_fresh_compiler(&fs, std::slice::from_ref(&cmp_a_file), options);
        let cmp_a = get_class_declaration(program, cmp_a_file.as_str(), "CmpA");

        let resources = compiler
            .get_directive_resources(&cmp_a)
            .expect("expected resources");
        assert_eq!(resources.styles.as_ref().map(IndexSet::len), Some(0));
    });
}

#[test]
fn get_resource_dependencies_should_return_resource_dependencies_of_a_component_source_file() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        let component = absolute_from("/cmp.ts");
        write_text(
            &*fs,
            &component,
            r"
          import {Component} from '@angular/core';
          @Component({
            selector: 'test-cmp',
            templateUrl: './template.html',
            styleUrls: ['./style.css'],
          })
          export class Cmp {}
        ",
        );
        write_text(&*fs, &absolute_from("/template.html"), "<h1>Resource</h1>");
        write_text(&*fs, &absolute_from("/style.css"), "h1 { }");

        let options = default_ng_options(true);
        let (mut compiler, _) = make_fresh_compiler(&fs, std::slice::from_ref(&component), options);

        let deps = compiler.get_resource_dependencies(component.as_str());
        assert_eq!(deps.len(), 2, "actual deps: {deps:?}");
        assert!(deps.iter().any(|d| d.ends_with("/template.html")));
        assert!(deps.iter().any(|d| d.ends_with("/style.css")));
    });
}

#[test]
fn resource_only_changes_should_reuse_the_full_compilation_state_for_a_resource_only_change() {
    run_in_each_file_system(|_| {
        let fs = setup_fs();
        let component = absolute_from("/cmp.ts");
        let template = absolute_from("/template.html");
        write_text(
            &*fs,
            &component,
            r"
          import {Component} from '@angular/core';
          @Component({
            selector: 'test-cmp',
            templateUrl: './template.html',
          })
          export class Cmp {}
        ",
        );
        write_text(&*fs, &template, "<h1>Resource</h1>");

        let options = default_ng_options(true);
        let (mut compiler_a, _) =
            make_fresh_compiler(&fs, std::slice::from_ref(&component), options.clone());

        assert_eq!(
            compiler_a
                .get_diagnostics_for_file_with_mode(component.as_str(), OptimizeFor::WholeProgram)
                .len(),
            0
        );
        let state_id_a = compiler_a
            .compilation_state_id()
            .expect("expected analyzed compilation state");

        // Change the resource file and introduce an error.
        write_text(&*fs, &template, "<h1>Resource</h2>");

        // Perform a resource-only incremental step.
        let mut modified = IndexSet::new();
        modified.insert(template.clone());
        let mut compiler_b =
            NgCompiler::from_ticket(resource_change_ticket(compiler_a, modified), options);

        // A resource-only update should reuse the same underlying compilation state.
        assert_eq!(compiler_b.compilation_state_id(), Some(state_id_a));

        // The new template error should be reported in component diagnostics.
        assert_eq!(
            compiler_b
                .get_diagnostics_for_file_with_mode(component.as_str(), OptimizeFor::WholeProgram)
                .len(),
            1
        );
    });
}
