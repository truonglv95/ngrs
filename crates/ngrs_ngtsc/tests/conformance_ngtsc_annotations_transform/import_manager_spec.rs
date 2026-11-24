//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/translator/test/import_manager_spec.ts`.

use indexmap::IndexMap;
use ngrs_ngtsc::transform::emit_transformed_js_with_program;
use ngrs_ngtsc::translator::{
    ImportManager, ImportManagerConfig, ImportRequest, create_ts_transform_for_import_manager,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{Node, NodeFactory, SourceFile, SourceFileParseOptions};
use tsrs_compiler::Program;
use tsrs_core::{CompilerOptions, ModuleKind, NewLineKind, P, ScriptKind, ScriptTarget, Tristate};
use tsrs_parser::parse_source_file;
use tsrs_printer::{PrintHandlers, PrinterOptions, new_emit_context, new_printer};

use crate::test_helpers_1::{create_vfs_program, omit_leading_whitespace};

struct TestProgram {
    program: &'static Program,
    test_file: P<SourceFile>,
}

impl TestProgram {
    fn emit(&self, manager: &ImportManager, new_statements: Vec<P<Node>>) -> String {
        let emit_ctx = new_emit_context();
        let mut extra = IndexMap::new();
        extra.insert(self.test_file.file_name().to_owned(), new_statements);
        let transformer = create_ts_transform_for_import_manager(manager, Some(extra), Some(emit_ctx));
        let transformed_sf = transformer.transform_source_file(self.test_file);
        let js = emit_transformed_js_with_program(self.program, transformed_sf, emit_ctx);
        omit_leading_whitespace(&js)
    }
}

fn create_test_program(text: &str) -> TestProgram {
    let mut files = IndexMap::new();
    files.insert("/test.ts".to_owned(), text.to_owned());

    let options = CompilerOptions {
        root_dir: "/".to_owned(),
        module: ModuleKind::ES_NEXT,
        target: ScriptTarget::ES_NEXT,
        skip_lib_check: Tristate::True,
        types: Some(Vec::new()),
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };

    let program = create_vfs_program(&files, vec!["/test.ts".to_owned()], options, true);
    let test_file = program
        .get_source_file("/test.ts")
        .expect("Could not get test source file from program.");
    TestProgram { program, test_file }
}

fn expr_stmt(expr: P<Node>) -> P<Node> {
    NodeFactory::default().new_expression_statement(expr)
}

#[test]
fn should_be_possible_to_import_a_symbol() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let ref_ = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(ref_)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input } from "@angular/core";
      input;
    "#
        )
    );
}

#[test]
fn should_be_possible_to_import_a_namespace() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let ref_ = manager.add_import(ImportRequest::namespace(tp.test_file, "@angular/core"));
    let res = tp.emit(&manager, vec![expr_stmt(ref_)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import * as i0 from "@angular/core";
      i0;
    "#
        )
    );
}

#[test]
fn should_be_possible_to_import_multiple_symbols() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input, output } from "@angular/core";
      input;
      output;
    "#
        )
    );
}

#[test]
fn should_be_possible_to_import_multiple_namespaces() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let core_ns = manager.add_import(ImportRequest::namespace(tp.test_file, "@angular/core"));
    let interop_ns = manager.add_import(ImportRequest::namespace(
        tp.test_file,
        "@angular/core/rxjs-interop",
    ));
    let res = tp.emit(&manager, vec![expr_stmt(core_ns), expr_stmt(interop_ns)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import * as i0 from "@angular/core";
      import * as i1 from "@angular/core/rxjs-interop";
      i0;
      i1;
    "#
        )
    );
}

#[test]
fn should_be_possible_to_generate_a_namespace_import_and_re_use_it_for_future_symbols() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let core_ns = manager.add_import(ImportRequest::namespace(tp.test_file, "@angular/core"));
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(core_ns), expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import * as i0 from "@angular/core";
      i0;
      i0.output;
    "#
        )
    );
}

#[test]
fn should_always_generate_a_new_namespace_import_if_there_is_only_a_named_import() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let core_ns = manager.add_import(ImportRequest::namespace(tp.test_file, "@angular/core"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(core_ns)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import * as i0 from "@angular/core";
      import { input } from "@angular/core";
      input;
      i0;
    "#
        )
    );
}

#[test]
fn should_be_able_to_re_use_existing_source_file_namespace_imports_for_symbols() {
    let tp = create_test_program(
        r"
      import * as existingImport from '@angular/core';
    ",
    );
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import * as existingImport from '@angular/core';
      existingImport.input;
    "
        )
    );
}

#[test]
fn should_re_use_existing_source_file_namespace_imports_for_a_namespace_request() {
    let tp = create_test_program(
        r"
      import * as existingImport from '@angular/core';
    ",
    );
    let mut manager = ImportManager::default();
    let core_ref = manager.add_import(ImportRequest::namespace(tp.test_file, "@angular/core"));
    let res = tp.emit(&manager, vec![expr_stmt(core_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import * as existingImport from '@angular/core';
      existingImport;
    "
        )
    );
}

#[test]
fn should_be_able_to_re_use_existing_source_named_bindings() {
    let tp = create_test_program(
        r"
      import {input} from '@angular/core';
    ",
    );
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import { input } from '@angular/core';
      input;
    "
        )
    );
}

#[test]
fn should_be_able_to_add_symbols_to_an_existing_source_file_named_import() {
    let tp = create_test_program(
        r"
      import {input} from '@angular/core';

      const x = input();
    ",
    );
    let mut manager = ImportManager::default();
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import { input, output } from '@angular/core';
      output;
      const x = input();
    "
        )
    );
}

#[test]
fn should_be_able_to_add_symbols_to_an_existing_source_file_named_import_while_still_eliding_unused_specifiers_of_the_updated_import()
{
    let tp = create_test_program(
        r"
        import {input} from '@angular/core';
      ",
    );
    let mut manager = ImportManager::default();
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
        import { output } from '@angular/core';
        output;
      "
        )
    );
}

#[test]
fn should_not_re_use_an_original_file_import_if_re_use_is_disabled() {
    let tp = create_test_program(
        r"
      import {input} from '@angular/core';
    ",
    );
    let mut manager = ImportManager::new(ImportManagerConfig {
        disable_original_source_file_reuse: true,
        ..ImportManagerConfig::default()
    });
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      import { output } from "@angular/core";
      output;
    "#
        )
    );
}

#[test]
fn should_not_re_use_an_original_namespace_import_if_re_use_is_disabled() {
    let tp = create_test_program(
        r"
      import * as existingCore from '@angular/core';
    ",
    );
    let mut manager = ImportManager::new(ImportManagerConfig {
        disable_original_source_file_reuse: true,
        ..ImportManagerConfig::default()
    });
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      import { output } from "@angular/core";
      output;
    "#
        )
    );
}

#[test]
fn should_be_able_to_always_prefer_namespace_imports_for_new_imports() {
    let tp = create_test_program("");
    let mut manager = ImportManager::new(ImportManagerConfig {
        force_generate_namespaces_for_new_imports: true,
        ..ImportManagerConfig::default()
    });
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import * as i0 from "@angular/core";
      i0.input;
      i0.output;
    "#
        )
    );
}

#[test]
fn should_be_able_to_always_prefer_namespace_imports_for_new_imports_but_still_re_use_source_file_namespace_imports()
{
    let tp = create_test_program(
        r"
        import * as existingNamespace from '@angular/core';
       ",
    );
    let mut manager = ImportManager::new(ImportManagerConfig {
        force_generate_namespaces_for_new_imports: true,
        ..ImportManagerConfig::default()
    });
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
        import * as existingNamespace from '@angular/core';
        existingNamespace.input;
        existingNamespace.output;
      "
        )
    );
}

#[test]
fn should_be_able_to_always_prefer_namespace_imports_for_new_imports_but_still_re_use_source_file_individual_imports()
{
    let tp = create_test_program(
        r"
        import {Dir} from 'bla';

        const x = new Dir();
       ",
    );
    let mut manager = ImportManager::new(ImportManagerConfig {
        force_generate_namespaces_for_new_imports: true,
        ..ImportManagerConfig::default()
    });
    let bla_ref = manager.add_import(ImportRequest::named(tp.test_file, "bla", "Dir"));
    let res = tp.emit(&manager, vec![expr_stmt(bla_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
        import { Dir } from 'bla';
        Dir;
        const x = new Dir();
      "
        )
    );
}

#[test]
fn should_not_change_existing_unrelated_imports() {
    let tp = create_test_program(
        r"
      import {MyComp} from './bla';

      console.log(MyComp);
    ",
    );
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      import { MyComp } from './bla';
      import { input } from "@angular/core";
      input;
      console.log(MyComp);
    "#
        )
    );
}

#[test]
fn should_be_able_to_add_a_side_effect_import() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    manager.add_side_effect_import(tp.test_file, "@angular/core");
    let res = tp.emit(&manager, Vec::new());
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import "@angular/core";
    "#
        )
    );
}

#[test]
fn should_avoid_conflicts_with_existing_top_level_identifiers() {
    let tp = create_test_program(
        r"
      const input = 1;
    ",
    );
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input as input_1 } from "@angular/core";
      input_1;
      const input = 1;
    "#
        )
    );
}

#[test]
fn should_avoid_conflicts_with_existing_deep_identifiers() {
    let tp = create_test_program(
        r"
      function x() {
        const p = () => {
          const input = 1;
        };
      }
    ",
    );
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input as input_1 } from "@angular/core";
      input_1;
      function x() {
        const p = () => {
          const input = 1;
        };
      }
    "#
        )
    );
}

#[test]
fn should_avoid_an_import_specifier_alias_if_similar_import_is_generated_in_different() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();

    let other_sf = parse_source_file(
        SourceFileParseOptions {
            file_name: "/other_file.ts".to_owned(),
            path: tsrs_core::tspath::Path::new("/other_file.ts"),
            ..Default::default()
        },
        "",
        ScriptKind::TS,
    );
    manager.add_import(ImportRequest::named(other_sf, "@angular/core", "input"));

    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        "use strict";
        import { input } from "@angular/core";
        input;
    "#
        )
    );
}

#[test]
fn should_avoid_an_import_alias_specifier_if_identifier_is_free_to_use() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input } from "@angular/core";
      input;
    "#
        )
    );
}

#[test]
fn should_avoid_collisions_with_generated_identifiers() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let input_ref2 =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core2", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(input_ref2)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input } from "@angular/core";
      import { input as input_1 } from "@angular/core2";
      input;
      input_1;
    "#
        )
    );
}

#[test]
fn should_re_use_previous_similar_generated_imports() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let input_ref2 =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    assert_eq!(input_ref, input_ref2);

    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(input_ref2)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input } from "@angular/core";
      input;
      input;
    "#
        )
    );
}

#[test]
fn should_not_re_use_original_source_file_type_only_imports() {
    let tp = create_test_program(
        r"
      import type {input} from '@angular/core';
    ",
    );
    let mut manager = ImportManager::default();
    let ref_ = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "bla"));
    let res = tp.emit(&manager, vec![expr_stmt(ref_)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      import { bla } from "@angular/core";
      bla;
    "#
        )
    );
}

#[test]
fn should_not_re_use_original_source_file_type_only_import_specifiers() {
    let tp = create_test_program(
        r"
      import {type input} from '@angular/core'; // existing.
    ",
    );
    let mut manager = ImportManager::default();
    let ref_ = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "bla"));
    let res = tp.emit(&manager, vec![expr_stmt(ref_)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import { bla } from '@angular/core'; // existing.
      bla;
    "
        )
    );
}

#[test]
fn should_allow_for_a_specific_alias_to_be_passed_in() {
    let tp = create_test_program(
        r#"
      import { input } from "@angular/core";

      input();
    "#,
    );
    let mut manager = ImportManager::default();
    let foo_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("bar"),
    );
    let res = tp.emit(&manager, vec![expr_stmt(foo_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        import { input, foo as bar } from "@angular/core";
        bar;
        input();
      "#
        )
    );
}

#[test]
fn should_allow_for_a_specific_alias_to_be_passed_in_when_reuse_is_disabled() {
    let tp = create_test_program(
        r#"
      import { input } from "@angular/core";

      input();
    "#,
    );
    let mut manager = ImportManager::new(ImportManagerConfig {
        disable_original_source_file_reuse: true,
        ..ImportManagerConfig::default()
    });
    let foo_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("bar"),
    );
    let res = tp.emit(&manager, vec![expr_stmt(foo_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        import { input } from "@angular/core";
        import { foo as bar } from "@angular/core";
        bar;
        input();
      "#
        )
    );
}

#[test]
fn should_reuse_a_pre_existing_import_that_has_the_same_name_and_alias() {
    let tp = create_test_program(
        r#"
      import { foo as bar } from "@angular/core";
      bar();
    "#,
    );
    let mut manager = ImportManager::default();
    let foo_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("bar"),
    );
    let res = tp.emit(&manager, vec![expr_stmt(foo_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        import { foo as bar } from "@angular/core";
        bar;
        bar();
      "#
        )
    );
}

#[test]
fn should_reuse_import_if_both_the_name_and_alias_are_the_same_when_added_through_add_import() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let first_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("bar"),
    );
    let second_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("bar"),
    );
    let res = tp.emit(&manager, vec![expr_stmt(first_ref), expr_stmt(second_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        "use strict";
        import { foo as bar } from "@angular/core";
        bar;
        bar;
      "#
        )
    );
}

#[test]
fn should_not_reuse_import_if_symbol_is_imported_under_a_different_alias() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let bar_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("bar"),
    );
    let baz_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "foo").with_unsafe_alias("baz"),
    );
    let res = tp.emit(&manager, vec![expr_stmt(bar_ref), expr_stmt(baz_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        "use strict";
        import { foo as bar, foo as baz } from "@angular/core";
        bar;
        baz;
      "#
        )
    );
}

#[test]
fn should_not_attempt_to_de_duplicate_imports_with_an_explicit_alias() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let foo_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "foo"));
    let bar_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "bar").with_unsafe_alias("foo"),
    );
    let res = tp.emit(&manager, vec![expr_stmt(foo_ref), expr_stmt(bar_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
        "use strict";
        import { foo, bar as foo } from "@angular/core";
        foo;
        foo;
      "#
        )
    );
}

#[test]
fn should_remove_a_pre_existing_import_from_a_declaration() {
    let tp = create_test_program(
        r"
      import { input, output, model } from '@angular/core';
      input();
      output();
      model();
    ",
    );
    let mut manager = ImportManager::default();
    manager.remove_import(tp.test_file, "output", "@angular/core");
    let res = tp.emit(&manager, Vec::new());
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import { input, model } from '@angular/core';
      input();
      output();
      model();
    "
        )
    );
}

#[test]
fn should_remove_the_entire_declaration_if_all_pre_existing_imports_are_removed() {
    let tp = create_test_program(
        r"
      import { input, output } from '@angular/core';
      input();
      output();
    ",
    );
    let mut manager = ImportManager::default();
    manager.remove_import(tp.test_file, "input", "@angular/core");
    manager.remove_import(tp.test_file, "output", "@angular/core");
    assert_eq!(
        tp.emit(&manager, Vec::new()),
        omit_leading_whitespace(
            r"
      input();
      output();
      export {};
    "
        )
    );
}

#[test]
fn should_remove_a_pre_existing_aliased_import() {
    let tp = create_test_program(
        r"
      import { input, output as foo } from '@angular/core';
      input();
      foo();
    ",
    );
    let mut manager = ImportManager::default();
    manager.remove_import(tp.test_file, "output", "@angular/core");
    assert_eq!(
        tp.emit(&manager, Vec::new()),
        omit_leading_whitespace(
            r"
      import { input } from '@angular/core';
      input();
      foo();
    "
        )
    );
}

#[test]
fn should_remove_all_pre_existing_instances_of_a_specific_import() {
    let tp = create_test_program(
        r"
      import { input, input as foo } from '@angular/core';
      import { input as bar } from '@angular/core';
      input();
      foo();
      bar();
    ",
    );
    let mut manager = ImportManager::default();
    manager.remove_import(tp.test_file, "input", "@angular/core");
    assert_eq!(
        tp.emit(&manager, Vec::new()),
        omit_leading_whitespace(
            r"
      input();
      foo();
      bar();
      export {};
    "
        )
    );
}

#[test]
fn should_be_able_to_remove_from_an_import_that_is_being_modified() {
    let tp = create_test_program(
        r"
      import { input } from '@angular/core';
      input();
    ",
    );
    let mut manager = ImportManager::default();
    let ref_ = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "foo"));
    manager.remove_import(tp.test_file, "input", "@angular/core");
    let res = tp.emit(&manager, vec![expr_stmt(ref_)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r"
      import { foo } from '@angular/core';
      foo;
      input();
    "
        )
    );
}

#[test]
fn should_be_able_to_remove_a_symbol_from_a_newly_created_import_declaration() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let output_ref =
        manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "output"));
    manager.remove_import(tp.test_file, "input", "@angular/core");

    let res = tp.emit(&manager, vec![expr_stmt(input_ref), expr_stmt(output_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { output } from "@angular/core";
      input;
      output;
    "#
        )
    );
}

#[test]
fn should_add_a_symbol_if_add_import_is_called_after_remove_import() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    manager.remove_import(tp.test_file, "input", "@angular/core");
    let ref_ = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));
    let res = tp.emit(&manager, vec![expr_stmt(ref_)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      import { input } from "@angular/core";
      input;
    "#
        )
    );
}

#[test]
fn should_remove_a_newly_added_aliased_import() {
    let tp = create_test_program("");
    let mut manager = ImportManager::default();
    let input_ref = manager.add_import(
        ImportRequest::named(tp.test_file, "@angular/core", "input").with_unsafe_alias("foo"),
    );
    manager.remove_import(tp.test_file, "input", "@angular/core");
    let res = tp.emit(&manager, vec![expr_stmt(input_ref)]);
    assert_eq!(
        res,
        omit_leading_whitespace(
            r#"
      "use strict";
      foo;
    "#
        )
    );
}

#[test]
fn should_work_when_using_an_isolated_transform() {
    let tp = create_test_program(r#"import { input } from "@angular/core";"#);
    let mut manager = ImportManager::default();
    let ref_ = manager.add_import(ImportRequest::named(tp.test_file, "@angular/core", "input"));

    let emit_ctx = new_emit_context();
    let mut extra = IndexMap::new();
    extra.insert(tp.test_file.file_name().to_owned(), vec![expr_stmt(ref_)]);
    let transformer = create_ts_transform_for_import_manager(&manager, Some(extra), Some(emit_ctx));
    let transformed = transformer.transform_source_file(tp.test_file);

    let mut printer = new_printer(
        PrinterOptions {
            new_line: NewLineKind::LF,
            never_ascii_escape: true,
            ..PrinterOptions::default()
        },
        PrintHandlers::default(),
        Some(emit_ctx),
    );
    let output = printer.emit_source_file(transformed);
    assert_eq!(
        output,
        omit_leading_whitespace(
            r#"
      import { input } from "@angular/core";
      input;
    "#
        )
        .trim_start()
    );
}
