//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/component_indexing_spec.ts`.

use ngrs_compiler::indexer::{AbsoluteSourceSpan, PropertyIdentifier, TopLevelIdentifier};
use pretty_assertions::assert_eq;
use serde_json::json;
use tsrs_ast::get_source_file_of_node;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions};

fn setup() -> (NgtscTestEnvironment, String, String) {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    env.tsconfig(json!({}));
    let test_source_file = env
        .fs
        .resolve(&[env.base_path.as_str(), "test.ts"])
        .into_string();
    let test_template_file = env
        .fs
        .resolve(&[env.base_path.as_str(), "test.html"])
        .into_string();
    (env, test_source_file, test_template_file)
}

#[test]
fn should_generate_component_metadata() {
    let (env, test_source_file, _) = setup();
    let component_content = r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div></div>',
        })
        export class TestCmp {}
    ";
    env.write(&test_source_file, component_content);
    let indexed = env.drive_indexer();
    assert_eq!(indexed.len(), 1);

    let (&decl, indexed_comp) = indexed.iter().next().unwrap();
    let sf = get_source_file_of_node(decl).unwrap();
    let start = decl.pos().source_offset().unwrap() as usize;
    let end = decl.end().source_offset().unwrap() as usize;
    assert!(sf.text()[start..end].contains("export class TestCmp {}"));
    assert_eq!(indexed_comp.name, "TestCmp");
    assert_eq!(indexed_comp.selector.as_deref(), Some("test-cmp"));
    assert_eq!(indexed_comp.file_url, test_source_file);
}

#[test]
fn should_index_inline_templates() {
    let (env, test_source_file, _) = setup();
    let component_content = r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '{{foo}}',
        })
        export class TestCmp { foo = 0; }
      ";
    env.write(&test_source_file, component_content);
    let indexed = env.drive_indexer();
    let (_, indexed_comp) = indexed.iter().next().unwrap();
    let template = &indexed_comp.template;

    assert_eq!(template.file_url, test_source_file);
    assert_eq!(template.identifiers.len(), 1);
    assert!(
        template
            .identifiers
            .contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(127, 130),
                None,
            )))
    );
}

#[test]
fn should_index_external_templates() {
    let (env, test_source_file, test_template_file) = setup();
    env.write(
        &test_source_file,
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: './test.html',
        })
        export class TestCmp { foo = 0; }
      ",
    );
    env.write(&test_template_file, "{{foo}}");
    let indexed = env.drive_indexer();
    let (_, indexed_comp) = indexed.iter().next().unwrap();
    let template = &indexed_comp.template;

    assert_eq!(template.file_url, test_template_file);
    assert_eq!(template.identifiers.len(), 1);
    assert!(
        template
            .identifiers
            .contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(2, 5),
                None,
            )))
    );
}

#[test]
fn should_index_templates_compiled_without_preserving_whitespace() {
    let (env, test_source_file, test_template_file) = setup();
    env.tsconfig(json!({ "preserveWhitespaces": false }));
    env.write(
        &test_source_file,
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: './test.html',
        })
        export class TestCmp { foo = 0; }
      ",
    );
    env.write(&test_template_file, "  \n  {{foo}}");
    let indexed = env.drive_indexer();
    let (_, indexed_comp) = indexed.iter().next().unwrap();
    let template = &indexed_comp.template;

    assert_eq!(template.file_url, test_template_file);
    assert_eq!(template.identifiers.len(), 1);
    assert!(
        template
            .identifiers
            .contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(7, 10),
                None,
            )))
    );
}

#[test]
fn should_generate_information_about_used_components() {
    let (env, test_source_file, test_template_file) = setup();
    env.write(
        &test_source_file,
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: './test.html',
          standalone: false,
        })
        export class TestCmp {}
      ",
    );
    env.write(&test_template_file, "<div></div>");
    env.write(
        "test_import.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        import {TestCmp} from './test';

        @Component({
          templateUrl: './test_import.html',
          standalone: false,
        })
        export class TestImportCmp {}

        @NgModule({
          declarations: [
            TestCmp,
            TestImportCmp,
          ],
          bootstrap: [TestImportCmp]
        })
        export class TestModule {}
      ",
    );
    env.write("test_import.html", "<test-cmp></test-cmp>");
    let indexed = env.drive_indexer();
    assert_eq!(indexed.len(), 2);

    assert!(indexed.values().any(|comp| comp.name == "TestCmp"));
    assert!(indexed.values().any(|comp| comp.name == "TestImportCmp"));
}
