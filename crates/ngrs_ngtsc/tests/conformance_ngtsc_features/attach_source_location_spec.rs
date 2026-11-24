//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/attach_source_location_spec.ts`.

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions};

fn setup() -> NgtscTestEnvironment {
    NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common())
}

#[test]
fn should_not_attach_template_source_locations_by_default() {
    let env = setup();
    env.tsconfig(json!({}));
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <div><span>
                <strong>Hello</strong>
              </span></div>
            `,
          })
          class Comp {}
         ",
    );
    env.drive_main();
    let content = env.get_contents("test.js");
    assert!(
        !content.contains("ɵɵattachSourceLocations"),
        "content:\n{content}"
    );
}

#[test]
fn should_attach_the_source_location_in_an_inline_template() {
    let env = setup();
    env.tsconfig(json!({ "enableTemplateSourceLocations": true }));
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <div><span>
                <strong>Hello</strong>
              </span></div>
            `,
          })
          class Comp {}
         ",
    );
    env.drive_main();
    let content = env.get_contents("test.js");
    assert!(
        content.contains(r#"ɵɵdomElementStart(0, "div")(1, "span")(2, "strong");"#),
        "content:\n{content}"
    );
    assert!(
        content.contains(
            r#"ɵɵattachSourceLocations("test.ts", [[0, 114, 5, 14], [1, 119, 5, 19], [2, 142, 6, 16]]);"#
        ),
        "content:\n{content}"
    );
}

#[test]
fn should_attach_the_source_location_in_an_external_template() {
    let env = setup();
    env.tsconfig(json!({ "enableTemplateSourceLocations": true }));
    env.write(
        "test.html",
        r"
        <div><span>
          <strong>Hello</strong>
        </span></div>
      ",
    );
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({templateUrl: './test.html'})
          class Comp {}
        ",
    );
    env.drive_main();
    let content = env.get_contents("test.js");
    assert!(
        content.contains(r#"ɵɵdomElementStart(0, "div")(1, "span")(2, "strong");"#),
        "content:\n{content}"
    );
    assert!(
        content.contains(
            r#"ɵɵattachSourceLocations("test.html", [[0, 9, 1, 8], [1, 14, 1, 13], [2, 31, 2, 10]]);"#
        ),
        "content:\n{content}"
    );
}

#[test]
fn should_attach_the_source_location_to_structural_directives() {
    let env = setup();
    env.tsconfig(json!({ "enableTemplateSourceLocations": true }));
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {CommonModule} from '@angular/common';

          @Component({
            imports: [CommonModule],
            template: `
              <div *ngIf="true">
                <span></span>
              </div>
            `,
          })
          class Comp {}
        "#,
    );
    env.drive_main();
    let content = env.get_contents("test.js");
    assert!(content.contains("ɵɵtemplate(0,"), "content:\n{content}");
    assert!(
        content.contains(r#"ɵɵelementStart(0, "div");"#),
        "content:\n{content}"
    );
    assert!(
        content.contains(r#"ɵɵelement(1, "span");"#),
        "content:\n{content}"
    );
    assert!(
        content.contains(
            r#"ɵɵattachSourceLocations("test.ts", [[0, 207, 7, 14], [1, 242, 8, 16]]);"#
        ),
        "content:\n{content}"
    );
}

#[test]
fn should_not_attach_the_source_location_to_ng_container() {
    let env = setup();
    env.tsconfig(json!({ "enableTemplateSourceLocations": true }));
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <ng-container>
                <div>
                  <ng-container>
                    <span></span>
                  </ng-container>
                </div>
              </ng-container>
            `,
          })
          class Comp {}
        ",
    );
    env.drive_main();
    let content = env.get_contents("test.js");
    assert!(
        content.contains("ɵɵdomElementContainerStart(0);"),
        "content:\n{content}"
    );
    assert!(
        content.contains(r#"ɵɵdomElementStart(1, "div");"#),
        "content:\n{content}"
    );
    assert!(
        content.contains("ɵɵdomElementContainerStart(2);"),
        "content:\n{content}"
    );
    assert!(
        content.contains(r#"ɵɵdomElement(3, "span");"#),
        "content:\n{content}"
    );
    assert!(
        content.contains(
            r#"ɵɵattachSourceLocations("test.ts", [[1, 145, 6, 16], [3, 204, 8, 20]]);"#
        ),
        "content:\n{content}"
    );
}
