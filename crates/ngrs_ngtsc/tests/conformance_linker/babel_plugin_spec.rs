//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/babel/test/babel_plugin_spec.ts`
//! tested against [`default_linker_plugin`].

use ngrs_ngtsc::linker::{PartialLinkerOptions, default_linker_plugin};

#[test]
fn should_work_as_a_default_linker_plugin_entry_point() {
    let plugin = default_linker_plugin(PartialLinkerOptions::default());
    let result = plugin
        .link_file(
            "/packages/compiler-cli/linker/babel/test/test.js",
            r#"
        import * as i0 from "@angular/core";

        export class MyMod {}
        export class MyComponent {}

        MyMod.ɵmod = i0.ɵɵngDeclareNgModule({ minVersion: "12.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: MyMod, declarations: [MyComponent] });
       "#,
        )
        .unwrap();

    assert!(result.has_linked_declarations);
    assert!(!result.code.contains("ɵɵngDeclareNgModule"));
    assert!(result.code.contains("i0.ɵɵdefineNgModule"));
    assert!(!result.code.contains("declarations: [MyComponent]"));
}

#[test]
fn should_be_configurable_with_linker_jit_mode() {
    let plugin = default_linker_plugin(PartialLinkerOptions {
        linker_jit_mode: Some(true),
        ..PartialLinkerOptions::default()
    });
    let result = plugin
        .link_file(
            "/packages/compiler-cli/linker/babel/test/test.js",
            r#"
        import * as i0 from "@angular/core";

        export class MyMod {}
        export class MyComponent {}

        MyMod.ɵmod = i0.ɵɵngDeclareNgModule({ minVersion: "12.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: MyMod, declarations: [MyComponent] });
       "#,
        )
        .unwrap();

    assert!(result.has_linked_declarations);
    assert!(!result.code.contains("ɵɵngDeclareNgModule"));
    assert!(result.code.contains("i0.ɵɵdefineNgModule"));
    assert!(result.code.contains("declarations: [MyComponent]"));
}
