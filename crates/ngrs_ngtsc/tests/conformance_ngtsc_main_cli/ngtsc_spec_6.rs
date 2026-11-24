//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 6: lines 8307-9582).

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ngrs_ngtsc::core::typescript_support::{
    restore_type_script_version_for_testing, set_type_script_version_for_testing,
};
use ngrs_ngtsc::core::{CustomTsTransformer, NgCustomTransformers};
use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, trim};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
}

#[test]
fn aliasing_reexports_should_reexport_directive_from_different_file_under_private_symbol_name() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'dir',
            standalone: false,
          })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {Directive, NgModule} from '@angular/core';
          import {Dir} from './dir';

          @Directive({
            selector: '[inline]',
            standalone: false,
          })
          export class InlineDir {}

          @NgModule({
            declarations: [Dir, InlineDir],
            exports: [Dir, InlineDir],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    let js = env.get_contents("module.js");
    let dts = env.get_contents("module.d.ts");
    assert!(js.contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#), "{js}");
    assert!(!js.contains("ɵngExportɵModuleɵInlineDir"));
    assert!(dts.contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#), "{dts}");
    assert!(!dts.contains("ɵngExportɵModuleɵInlineDir"));
}

#[test]
fn aliasing_reexports_should_reexport_directive_from_exported_ngmodule_under_private_symbol_name() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive, NgModule} from '@angular/core';

          @Directive({
            selector: 'dir',
            standalone: false,
          })
          export class Dir {}

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class DirModule {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {DirModule} from './dir';

          @NgModule({
            exports: [DirModule],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("module.js")
        .contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#));
    assert!(env
        .get_contents("module.d.ts")
        .contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#));
}

#[test]
fn aliasing_reexports_should_not_reexport_directive_not_exported_from_ngmodule() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
             import {Directive} from '@angular/core';

             @Directive({
               selector: 'dir',
               standalone: false,
             })
             export class Dir {}
           "#,
    );
    env.write(
        "module.ts",
        r#"
             import {NgModule} from '@angular/core';
             import {Dir} from './dir';

             @NgModule({
               declarations: [Dir],
               exports: [],
             })
             export class Module {}
           "#,
    );

    env.drive_main();
    assert!(!env.get_contents("module.js").contains("ɵngExportɵModuleɵDir"));
    assert!(!env.get_contents("module.d.ts").contains("ɵngExportɵModuleɵDir"));
}

#[test]
fn aliasing_reexports_should_not_reexport_directive_already_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'dir',
            standalone: false,
          })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class Module {}

          export {Dir};
        "#,
    );

    env.drive_main();
    assert!(!env.get_contents("module.js").contains("ɵngExportɵModuleɵDir"));
    assert!(!env.get_contents("module.d.ts").contains("ɵngExportɵModuleɵDir"));
}

#[test]
fn aliasing_reexports_should_not_reexport_directive_from_exported_external_ngmodule() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class ExternalDir {
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
          }

          export declare class ExternalModule {
            static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }
          "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {ExternalModule} from 'external';

          @NgModule({
            exports: [ExternalModule],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    assert!(!env
        .get_contents("module.js")
        .contains("ɵngExportɵExternalModuleɵExternalDir"));
}

#[test]
fn aliasing_reexports_should_error_when_two_directives_with_same_declared_name_are_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: 'dir', standalone: false })
          export class Dir {}
        "#,
    );
    env.write(
        "dir2.ts",
        r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: 'dir', standalone: false })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';
          import {Dir as Dir2} from './dir2';

          @NgModule({
            declarations: [Dir, Dir2],
            exports: [Dir, Dir2],
          })
          export class Module {}
        "#,
    );

    let diag = env.drive_diagnostics();
    assert_eq!(diag.len(), 1, "{diag:#?}");
    assert_eq!(diag[0].code, ng_error_code(ErrorCode::NgModuleReexportNameCollision));
}

#[test]
fn aliasing_reexports_should_not_error_when_one_is_exported_from_file_directly() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
             import {Directive} from '@angular/core';
             @Directive({ selector: 'dir', standalone: false })
             export class Dir {}
           "#,
    );
    env.write(
        "dir2.ts",
        r#"
             import {Directive} from '@angular/core';
             @Directive({ selector: 'dir', standalone: false })
             export class Dir {}
           "#,
    );
    env.write(
        "module.ts",
        r#"
             import {NgModule} from '@angular/core';
             import {Dir} from './dir';
             import {Dir as Dir2} from './dir2';

             @NgModule({
               declarations: [Dir, Dir2],
               exports: [Dir, Dir2],
             })
             export class Module {}

             export {Dir} from './dir2';
           "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("module.js")
        .contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#));
}

#[test]
fn aliasing_reexports_should_choose_reexported_symbol_if_present() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "node_modules/external/dir.d.ts",
        r#"
          import {ɵɵDirectiveDeclaration} from '@angular/core';
          export declare class ExternalDir {
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
          }
          "#,
    );
    env.write(
        "node_modules/external/module.d.ts",
        r#"
          import {ɵɵNgModuleDeclaration} from '@angular/core';
          import {ExternalDir} from './dir';

          export declare class ExternalModule {
            static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }

          export {ExternalDir as ɵngExportɵExternalModuleɵExternalDir};
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {ExternalModule} from 'external/module';

          @Component({
            selector: 'test-cmp',
            template: '<div test></div>',
            standalone: false,
          })
          class Cmp {}

          @NgModule({
            declarations: [Cmp],
            imports: [ExternalModule],
          })
          class Module {}
        "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i1 from "external/module";"#));
    assert!(js.contains("dependencies: [i1.ɵngExportɵExternalModuleɵExternalDir]"));
}

#[test]
fn aliasing_reexports_should_not_generate_reexports_when_disabled() {
    let mut env = setup_env();
    env.tsconfig_default();
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: 'dir', standalone: false })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    assert!(!env.get_contents("module.js").contains("ɵngExportɵModuleɵDir"));
    assert!(!env.get_contents("module.d.ts").contains("ɵngExportɵModuleɵDir"));
}

#[test]
fn should_execute_custom_transformers() {
    let mut env = setup_env();
    let before_count = Arc::new(AtomicUsize::new(0));
    let after_count = Arc::new(AtomicUsize::new(0));

    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';

      @NgModule({})
      class Module {}
    "#,
    );

    let bc = Arc::clone(&before_count);
    let ac = Arc::clone(&after_count);
    let before_fn: CustomTsTransformer = Arc::new(move |sf, _ctx| {
        bc.fetch_add(1, Ordering::SeqCst);
        sf
    });
    let after_fn: CustomTsTransformer = Arc::new(move |sf, _ctx| {
        ac.fetch_add(1, Ordering::SeqCst);
        sf
    });

    env.drive_main_with_transformers(NgCustomTransformers {
        before_ts: vec![before_fn],
        after_ts: vec![after_fn],
    });

    assert_eq!(before_count.load(Ordering::SeqCst), 1);
    assert_eq!(after_count.load(Ordering::SeqCst), 1);
}

#[test]
fn sanitization_should_generate_sanitizers_for_unsafe_attributes_in_host_bindings_in_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, HostBinding, NgModule, Input} from '@angular/core';

        @Directive({
          selector: '[unsafeAttrs]',
          standalone: false,
        })
        class UnsafeAttrsDirective {
          @HostBinding('attr.href')
          attrHref!: string;

          @HostBinding('attr.src')
          attrSrc!: string;

          @HostBinding('attr.action')
          attrAction!: string;

          @HostBinding('attr.profile')
          attrProfile!: string;

          @HostBinding('attr.innerHTML')
          attrInnerHTML!: string;

          @HostBinding('attr.title')
          attrSafeTitle!: string;

          @Input() unsafeAttrs: any;
        }

        @Component({
          selector: 'foo',
          template: '<a [unsafeAttrs]="ctxProp">Link Title</a>',
          standalone: false,
        })
        class FooCmp {
          ctxProp = '';
        }

        @NgModule({declarations: [FooCmp, UnsafeAttrsDirective]})
        export class Module {}
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 6,
        hostBindings: function UnsafeAttrsDirective_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵattribute("href", ctx.attrHref, i0.ɵɵsanitizeUrlOrResourceUrl)("src", ctx.attrSrc, i0.ɵɵsanitizeUrlOrResourceUrl)("action", ctx.attrAction, i0.ɵɵsanitizeUrlOrResourceUrl)("profile", ctx.attrProfile)("innerHTML", ctx.attrInnerHTML, i0.ɵɵsanitizeHtml)("title", ctx.attrSafeTitle);
          }
        }
      "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn sanitization_should_generate_sanitizers_for_unsafe_properties_in_host_bindings_in_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, HostBinding, Input} from '@angular/core';

        @Directive({
          selector: 'a[unsafeProps]',
        })
        class UnsafePropsDirective {
          @HostBinding('href')
          propHref!: string;

          @HostBinding('innerHTML')
          propInnerHTML!: string;

          @HostBinding('title')
          propSafeTitle!: string;

          @Input() unsafeProps: any;
        }

        @Component({
          selector: 'foo',
          template: '<a [unsafeProps]="ctxProp">Link Title</a>',
          imports: [UnsafePropsDirective]
        })
        class FooCmp {
          ctxProp = '';
        }
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 3,
        hostBindings: function UnsafePropsDirective_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵdomProperty("href", ctx.propHref, i0.ɵɵsanitizeUrlOrResourceUrl)("innerHTML", ctx.propInnerHTML, i0.ɵɵsanitizeHtml)("title", ctx.propSafeTitle);
          }
        }
      "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn sanitization_should_generate_concrete_host_url_sanitizers_in_host_bindings_in_component() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a[foo]',
          template: '<a href="example.com">Link Title</a>',
          host: {
            '[href]': 'hrefProp',
            '[title]': 'titleProp',
            '[attr.src]': 'srcAttr',
            '[attr.href]': 'hrefAttr',
            '[attr.title]': 'titleAttr',
          }
        })
        class FooCmp {
          hrefProp: any;
          titleProp: any;
          srcAttr: any;
          hrefAttr: any;
          titleAttr: any;
        }
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 5,
        hostBindings: function FooCmp_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵdomProperty("href", ctx.hrefProp, i0.ɵɵsanitizeUrlOrResourceUrl)("title", ctx.titleProp);
            i0.ɵɵattribute("src", ctx.srcAttr, i0.ɵɵsanitizeUrlOrResourceUrl)("href", ctx.hrefAttr, i0.ɵɵsanitizeUrlOrResourceUrl)("title", ctx.titleAttr);
          }
        }
        "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn sanitization_should_generate_sanitizers_for_pure_not_selector_host_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: ':not(iframe)',
          template: '',
          host: {
            '[attr.srcdoc]': 'srcdoc',
          }
        })
        class FooCmp {
          srcdoc: any;
        }
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 1,
        hostBindings: function FooCmp_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵattribute("srcdoc", ctx.srcdoc, i0.ɵɵsanitizeHtml);
          }
        }
      "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn ngmodule_export_aliasing_should_use_alias_when_use_host_for_import_and_alias_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportAndAliasGeneration": true }), None, None);
    env.write(
        "alpha.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class AlphaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    env.write(
        "beta.d.ts",
        r#"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        import {AlphaModule} from './alpha';

        export declare class BetaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, never, never, [typeof AlphaModule]>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {BetaModule} from './beta';

        @Component({
          selector: 'cmp',
          template: '<div test></div>',
          standalone: false,
        })
        export class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [BetaModule],
        })
        export class Module {}
      "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i1 from "root/beta";"#), "{js}");
    assert!(js.contains("dependencies: [i1.ɵng$root$alpha$$ExternalDir]"), "{js}");
}

#[test]
fn ngmodule_export_aliasing_should_directly_import_when_use_host_for_import_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportGeneration": true }), None, None);
    env.write(
        "alpha.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class AlphaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    env.write(
        "beta.d.ts",
        r#"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        import {AlphaModule} from './alpha';

        export declare class BetaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, never, never, [typeof AlphaModule]>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {BetaModule} from './beta';

        @Component({
          selector: 'cmp',
          template: '<div test></div>',
          standalone: false,
        })
        export class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [BetaModule],
        })
        export class Module {}
      "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i1 from "root/alpha";"#), "{js}");
    assert!(js.contains("dependencies: [i1.ExternalDir]"), "{js}");
}

#[test]
fn ngmodule_export_aliasing_should_write_alias_es2015_exports_when_use_host_for_import_and_alias_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportAndAliasGeneration": true }), None, None);
    env.write(
        "external.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';
        import {LibModule} from './lib';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir, typeof LibModule]>;
        }
      "#,
    );
    env.write(
        "lib.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class LibDir {
          static ɵdir: ɵɵDirectiveDeclaration<LibDir, '[lib]', never, never, never, never>;
        }

        export declare class LibModule {
          static ɵmod: ɵɵNgModuleDeclaration<LibModule, [typeof LibDir], never, [typeof LibDir]>;
        }
      "#,
    );
    env.write(
        "foo.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';
        import {ExternalModule} from './external';

        @Directive({
          selector: '[foo]',
          standalone: false,
        })
        export class FooDir {}

        @NgModule({
          declarations: [FooDir],
          exports: [FooDir, ExternalModule]
        })
        export class FooModule {}
      "#,
    );
    env.write(
        "index.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {FooModule} from './foo';

        @Component({
          selector: 'index',
          template: '<div foo test lib></div>',
          standalone: false,
        })
        export class IndexCmp {}

        @NgModule({
          declarations: [IndexCmp],
          exports: [FooModule],
        })
        export class IndexModule {}
      "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("index.js")
        .contains(r#"export { FooDir as ɵng$root$foo$$FooDir } from "root/foo";"#));
}

#[test]
fn ngmodule_export_aliasing_should_not_write_alias_es2015_exports_when_use_host_for_import_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportGeneration": true }), None, None);
    env.write(
        "external.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';
        import {LibModule} from './lib';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir, typeof LibModule]>;
        }
      "#,
    );
    env.write(
        "lib.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class LibDir {
          static ɵdir: ɵɵDirectiveDeclaration<LibDir, '[lib]', never, never, never, never>;
        }

        export declare class LibModule {
          static ɵmod: ɵɵNgModuleDeclaration<LibModule, [typeof LibDir], never, [typeof LibDir]>;
        }
      "#,
    );
    env.write(
        "foo.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';
        import {ExternalModule} from './external';

        @Directive({
          selector: '[foo]',
          standalone: false,
        })
        export class FooDir {}

        @NgModule({
          declarations: [FooDir],
          exports: [FooDir, ExternalModule]
        })
        export class FooModule {}
      "#,
    );
    env.write(
        "index.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {FooModule} from './foo';

        @Component({
          selector: 'index',
          template: '<div foo test lib></div>',
          standalone: false,
        })
        export class IndexCmp {}

        @NgModule({
          declarations: [IndexCmp],
          exports: [FooModule],
        })
        export class IndexModule {}
      "#,
    );

    env.drive_main();
    assert!(!env.get_contents("index.js").contains("ɵng$root$foo$$FooDir"));
}

#[test]
fn ngmodule_export_aliasing_should_escape_unusual_characters_in_aliased_filenames() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportAndAliasGeneration": true }), None, None);
    env.write(
        "other._$test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        export class TestDir {}

        @NgModule({
          declarations: [TestDir],
          exports: [TestDir],
        })
        export class OtherModule {}
      "#,
    );
    env.write(
        "index.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {OtherModule} from './other._$test';

        @NgModule({
          exports: [OtherModule],
        })
        export class IndexModule {}
      "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("index.js")
        .contains(r#"export { TestDir as ɵng$root$other___test$$TestDir } from "root/other._$test";"#));
}

#[test]
fn disable_type_script_version_check_tests() {
    // 1. Produces an error when not supported and version check is enabled
    {
        set_type_script_version_for_testing("3.4.0");
        let mut env = setup_env();
        env.tsconfig(json!({ "disableTypeScriptVersionCheck": false }), None, None);
        env.write("empty.ts", "");
        let diags = env.drive_diagnostics();
        restore_type_script_version_for_testing();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0].flatten_message().contains("but 3.4.0 was found instead"));
    }
    // 2. Does not produce an error when supported and version check is enabled
    {
        restore_type_script_version_for_testing();
        let mut env = setup_env();
        env.tsconfig(json!({ "disableTypeScriptVersionCheck": false }), None, None);
        env.write("empty.ts", "");
        assert!(env.drive_diagnostics().is_empty());
    }
    // 3. Does not produce an error when not supported but version check is disabled
    {
        set_type_script_version_for_testing("3.4.0");
        let mut env = setup_env();
        env.tsconfig(json!({ "disableTypeScriptVersionCheck": true }), None, None);
        env.write("empty.ts", "");
        let diags = env.drive_diagnostics();
        restore_type_script_version_for_testing();
        assert!(diags.is_empty(), "{diags:#?}");
    }
    // 4. Produces an error when not supported using default configuration
    {
        set_type_script_version_for_testing("3.4.0");
        let mut env = setup_env();
        env.write("empty.ts", "");
        let diags = env.drive_diagnostics();
        restore_type_script_version_for_testing();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0].flatten_message().contains("but 3.4.0 was found instead"));
    }
}

fn setup_inherited_directives_env() -> NgtscTestEnvironment {
    let mut env = setup_env();
    env.write(
        "local.ts",
        r#"
          import {Component, Directive, ElementRef} from '@angular/core';

          export class BasePlain {}

          export class BasePlainWithBlankConstructor {
            constructor() {}
          }

          export class BasePlainWithConstructorParameters {
            constructor(elementRef: ElementRef) {}
          }

          @Component({
            selector: 'base-cmp',
            template: 'BaseCmp',
          })
          export class BaseCmp {}

          @Directive({
            selector: '[base]',
          })
          export class BaseDir {}
        "#,
    );
    env.write(
        "lib.d.ts",
        r#"
          import {ɵɵComponentDeclaration, ɵɵDirectiveDeclaration, ElementRef} from '@angular/core';

          export declare class BasePlain {}

          export declare class BasePlainWithBlankConstructor {
            constructor() {}
          }

          export declare class BasePlainWithConstructorParameters {
            constructor(elementRef: ElementRef) {}
          }

          export declare class BaseCmp {
            static ɵcmp: ɵɵComponentDeclaration<BaseCmp, "base-cmp", never, {}, {}, never>
          }

          export declare class BaseDir {
            static ɵdir: ɵɵDirectiveDeclaration<BaseDir, '[base]', never, never, never, never>;
          }
        "#,
    );
    env
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_from_decorated_directive_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BaseDir, BaseCmp} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BaseDir {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BaseCmp {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_constructor_without_parameters() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlainWithBlankConstructor} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BasePlainWithBlankConstructor {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BasePlainWithBlankConstructor {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_from_class_without_constructor() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlain} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BasePlain {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BasePlain {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_error_when_inheriting_constructor_from_undecorated_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlainWithConstructorParameters} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BasePlainWithConstructorParameters {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BasePlainWithConstructorParameters {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[0].flatten_message().contains("BasePlainWithConstructorParameters"));
    assert!(diags[1].flatten_message().contains("Cmp"));
    assert!(diags[1].flatten_message().contains("BasePlainWithConstructorParameters"));
}

#[test]
fn inherited_directives_should_error_when_inheriting_constructor_from_undecorated_grand_super_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlainWithConstructorParameters} from './local';

          class Parent extends BasePlainWithConstructorParameters {}

          @Directive({ selector: '[dir]' })
          export class Dir extends Parent {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends Parent {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[0].flatten_message().contains("BasePlainWithConstructorParameters"));
    assert!(diags[1].flatten_message().contains("Cmp"));
    assert!(diags[1].flatten_message().contains("BasePlainWithConstructorParameters"));
}

#[test]
fn inherited_directives_should_error_when_inheriting_constructor_from_undecorated_grand_grand_super_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
              import {Directive, Component} from '@angular/core';
              import {BasePlainWithConstructorParameters} from './local';

              class GrandParent extends BasePlainWithConstructorParameters {}

              class Parent extends GrandParent {}

              @Directive({ selector: '[dir]' })
              export class Dir extends Parent {}

              @Component({ selector: 'test-cmp', template: 'TestCmp' })
              export class Cmp extends Parent {}
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[1].flatten_message().contains("Cmp"));
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_from_decorated_classes_in_dts() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
              import {Component, Directive} from '@angular/core';
              import {BaseDir, BaseCmp} from './lib';

              @Directive({ selector: '[dir]' })
              export class Dir extends BaseDir {}

              @Component({ selector: 'test-cmp', template: 'TestCmp' })
              export class Cmp extends BaseCmp {}
           "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_error_when_inheriting_from_undecorated_class_in_dts() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
              import {Directive} from '@angular/core';
              import {BasePlainWithConstructorParameters} from './lib';

              @Directive({ selector: '[dir]' })
              export class Dir extends BasePlainWithConstructorParameters {}
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[0].flatten_message().contains("Base"));
}

#[test]
fn inherited_directives_should_produce_diagnostic_if_inherited_required_input_is_not_bound() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component, Input} from '@angular/core';

          @Directive()
          export class BaseDir {
            @Input({required: true}) input: any;
          }

          @Directive({selector: '[dir]'})
          export class Dir extends BaseDir {}

          @Component({
            selector: 'test-cmp',
            template: '<div dir></div>',
            imports: [Dir]
          })
          export class Cmp {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(
        diags[0].flatten_message(),
        "Required input 'input' from directive Dir must be specified."
    );
}

#[test]
fn inherited_directives_should_not_produce_diagnostic_if_inherited_required_input_is_bound() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component, Input} from '@angular/core';

          @Directive()
          export class BaseDir {
            @Input({required: true}) input: any;
          }

          @Directive({selector: '[dir]'})
          export class Dir extends BaseDir {}

          @Component({
            selector: 'test-cmp',
            template: '<div dir [input]="value"></div>',
            imports: [Dir]
          })
          export class Cmp {
            value = 123;
          }
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}
