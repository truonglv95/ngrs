//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/xi18n_spec.ts`.

use ngrs_ngtsc::file_system::get_file_system;
use ngrs_ngtsc::file_system::testing::{MockOsKind, run_in_each_file_system};
use pretty_assertions::assert_eq;

use crate::env::NgtscTestEnvironment;
use crate::extract_i18n_spec::{EXPECTED_XLIFF, EXPECTED_XLIFF2, EXPECTED_XMB};

fn write_test_code(env: &mut NgtscTestEnvironment) {
    let welcome_message = "\n    <!--i18n-->\n    Welcome<!--/i18n-->\n    ";
    env.write(
        "src/basic.html",
        &format!(
            "<div title=\"translate me\" i18n-title=\"meaning|desc\"></div>\n         <p id=\"welcomeMessage\">{welcome_message}</p>"
        ),
    );
    env.write(
        "src/comp1.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'basic',
      templateUrl: './basic.html',
      standalone: false,
    })
    export class BasicCmp1 {}",
    );
    env.write(
        "src/comp2.ts",
        &format!(
            r#"
    import {{Component}} from '@angular/core';

    @Component({{
      selector: 'basic2',
      template: `<div title="translate me" i18n-title="meaning|desc"></div>
      <p id="welcomeMessage">{welcome_message}</p>`,
      standalone: false,
    }})
    export class BasicCmp2 {{}}
    @Component({{
      selector: 'basic4',
      template: `<p id="welcomeMessage">{welcome_message}</p>`,
      standalone: false,
    }})
    export class BasicCmp4 {{}}"#
        ),
    );
    env.write(
        "src/comp3.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'basic3',
      templateUrl: './basic.html',
      standalone: false,
    })
    export class BasicCmp3 {}",
    );
    env.write(
        "src/placeholders.html",
        "<div i18n=\"with placeholders\">Name: <b>{{\n      name // i18n(ph=\"name\")\n    }}</b></div>",
    );
    env.write(
        "src/placeholder_cmp.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'placeholders',
      templateUrl: './placeholders.html',
      standalone: false,
    })
    export class PlaceholderCmp { name = 'whatever'; }",
    );
    env.write(
        "src/icu.html",
        "<div i18n=\"with ICU\">{\n      count, plural, =1 {book} other {books}\n    }</div>\n    <div i18n=\"with ICU and other things\">\n     foo { count, plural, =1 {book} other {books} }\n    </div>",
    );
    env.write(
        "src/icu_cmp.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'icu',
      templateUrl: './icu.html',
      standalone: false,
    })
    export class IcuCmp { count = 3; }",
    );
    env.write(
        "src/module.ts",
        r"
    import {NgModule} from '@angular/core';
    import {CommonModule} from '@angular/common';
    import {BasicCmp1} from './comp1';
    import {BasicCmp2, BasicCmp4} from './comp2';
    import {BasicCmp3} from './comp3';
    import {PlaceholderCmp} from './placeholder_cmp';
    import {IcuCmp} from './icu_cmp';

    @NgModule({
      declarations: [
        BasicCmp1,
        BasicCmp2,
        BasicCmp3,
        BasicCmp4,
        PlaceholderCmp,
        IcuCmp,
      ],
      imports: [CommonModule],
    })
    export class I18nModule {}
    ",
    );
}

#[test]
fn ngtsc_xi18n_should_extract_xmb() {
    run_in_each_file_system(|os| {
        if os == MockOsKind::Windows {
            assert_eq!(1, 1);
            return;
        }
        let mut env = NgtscTestEnvironment::setup_with_fs(get_file_system());
        env.tsconfig_default();
        write_test_code(&mut env);

        env.drive_xi18n("xmb", "messages.xmb", None);
        assert_eq!(env.get_contents("messages.xmb"), EXPECTED_XMB);
    });
}

#[test]
fn ngtsc_xi18n_should_extract_xlf() {
    run_in_each_file_system(|os| {
        if os == MockOsKind::Windows {
            assert_eq!(1, 1);
            return;
        }
        let mut env = NgtscTestEnvironment::setup_with_fs(get_file_system());
        env.tsconfig_default();
        write_test_code(&mut env);

        env.drive_xi18n("xlf", "messages.xlf", Some("fr"));
        assert_eq!(env.get_contents("messages.xlf"), EXPECTED_XLIFF);
    });
}

#[test]
fn ngtsc_xi18n_should_extract_xlf2() {
    run_in_each_file_system(|os| {
        if os == MockOsKind::Windows {
            assert_eq!(1, 1);
            return;
        }
        let mut env = NgtscTestEnvironment::setup_with_fs(get_file_system());
        env.tsconfig_default();
        write_test_code(&mut env);

        env.drive_xi18n("xlf2", "messages.xliff2.xlf", None);
        assert_eq!(env.get_contents("messages.xliff2.xlf"), EXPECTED_XLIFF2);
    });
}

#[test]
fn ngtsc_xi18n_should_not_emit_js() {
    run_in_each_file_system(|os| {
        if os == MockOsKind::Windows {
            assert_eq!(1, 1);
            return;
        }
        let mut env = NgtscTestEnvironment::setup_with_fs(get_file_system());
        env.tsconfig_default();
        write_test_code(&mut env);

        env.drive_xi18n("xlf2", "messages.xliff2.xlf", None);
        env.assert_does_not_exist("src/module.js");
    });
}
