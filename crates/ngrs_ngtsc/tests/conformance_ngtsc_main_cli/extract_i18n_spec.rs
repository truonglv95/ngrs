//! 1:1 Conformance tests for `@angular/compiler-cli/test/extract_i18n_spec.ts`.

use std::sync::Arc;

use ngrs_ngtsc::extract_i18n::main_xi18n;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, set_file_system};
use pretty_assertions::assert_eq;

use crate::env::seed_standard_test_files;

pub const EXPECTED_XMB: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE messagebundle [
<!ELEMENT messagebundle (msg)*>
<!ATTLIST messagebundle class CDATA #IMPLIED>

<!ELEMENT msg (#PCDATA|ph|source)*>
<!ATTLIST msg id CDATA #IMPLIED>
<!ATTLIST msg seq CDATA #IMPLIED>
<!ATTLIST msg name CDATA #IMPLIED>
<!ATTLIST msg desc CDATA #IMPLIED>
<!ATTLIST msg meaning CDATA #IMPLIED>
<!ATTLIST msg obsolete (obsolete) #IMPLIED>
<!ATTLIST msg xml:space (default|preserve) "default">
<!ATTLIST msg is_hidden CDATA #IMPLIED>

<!ELEMENT source (#PCDATA)>

<!ELEMENT ph (#PCDATA|ex)*>
<!ATTLIST ph name CDATA #REQUIRED>

<!ELEMENT ex (#PCDATA)>
]>
<messagebundle handler="angular">
  <msg id="8136548302122759730" desc="desc" meaning="meaning"><source>src/basic.html:1</source><source>src/comp2.ts:1</source><source>src/basic.html:1</source>translate me</msg>
  <msg id="9038505069473852515"><source>src/basic.html:3,4</source><source>src/comp2.ts:3,4</source><source>src/comp2.ts:2,3</source><source>src/basic.html:3,4</source>
    Welcome</msg>
  <msg id="5611534349548281834" desc="with ICU"><source>src/icu.html:1,3</source><source>src/icu.html:5</source>{VAR_PLURAL, plural, =1 {book} other {books} }</msg>
  <msg id="5811701742971715242" desc="with ICU and other things"><source>src/icu.html:4,6</source>
     foo <ph name="ICU"><ex>{ count, plural, =1 {...} other {...}}</ex>{ count, plural, =1 {...} other {...}}</ph>
    </msg>
  <msg id="7254052530614200029" desc="with placeholders"><source>src/placeholders.html:1,3</source>Name: <ph name="START_BOLD_TEXT"><ex>&lt;b&gt;</ex>&lt;b&gt;</ph><ph name="NAME"><ex>{{
      name // i18n(ph=&quot;name&quot;)
    }}</ex>{{
      name // i18n(ph=&quot;name&quot;)
    }}</ph><ph name="CLOSE_BOLD_TEXT"><ex>&lt;/b&gt;</ex>&lt;/b&gt;</ph></msg>
</messagebundle>
"#;

pub const EXPECTED_XLIFF: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="fr" datatype="plaintext" original="ng2.template">
    <body>
      <trans-unit id="76e1eccb1b772fa9f294ef9c146ea6d0efa8a2d4" datatype="html">
        <source>translate me</source>
        <context-group purpose="location">
          <context context-type="sourcefile">src/basic.html</context>
          <context context-type="linenumber">1</context>
        </context-group>
        <context-group purpose="location">
          <context context-type="sourcefile">src/comp2.ts</context>
          <context context-type="linenumber">1</context>
        </context-group>
        <context-group purpose="location">
          <context context-type="sourcefile">src/basic.html</context>
          <context context-type="linenumber">1</context>
        </context-group>
        <note priority="1" from="description">desc</note>
        <note priority="1" from="meaning">meaning</note>
      </trans-unit>
      <trans-unit id="085a5ecc40cc87451d216725b2befd50866de18a" datatype="html">
        <source>
    Welcome</source>
        <context-group purpose="location">
          <context context-type="sourcefile">src/basic.html</context>
          <context context-type="linenumber">3</context>
        </context-group>
        <context-group purpose="location">
          <context context-type="sourcefile">src/comp2.ts</context>
          <context context-type="linenumber">3</context>
        </context-group>
        <context-group purpose="location">
          <context context-type="sourcefile">src/comp2.ts</context>
          <context context-type="linenumber">2</context>
        </context-group>
        <context-group purpose="location">
          <context context-type="sourcefile">src/basic.html</context>
          <context context-type="linenumber">3</context>
        </context-group>
      </trans-unit>
      <trans-unit id="83937c05b1216e7f4c02a85454260e28fd72d1e3" datatype="html">
        <source>{VAR_PLURAL, plural, =1 {book} other {books} }</source>
        <context-group purpose="location">
          <context context-type="sourcefile">src/icu.html</context>
          <context context-type="linenumber">1</context>
        </context-group>
        <note priority="1" from="description">with ICU</note>
      </trans-unit>
      <trans-unit id="540c5f481129419ef21017f396b6c2d0869ca4d2" datatype="html">
        <source>
     foo <x id="ICU" equiv-text="{ count, plural, =1 {...} other {...}}"/>
    </source>
        <context-group purpose="location">
          <context context-type="sourcefile">src/icu.html</context>
          <context context-type="linenumber">4</context>
        </context-group>
        <note priority="1" from="description">with ICU and other things</note>
      </trans-unit>
      <trans-unit id="ca7678090fddd04441d63b1218177af65f23342d" datatype="html">
        <source>{VAR_PLURAL, plural, =1 {book} other {books} }</source>
        <context-group purpose="location">
          <context context-type="sourcefile">src/icu.html</context>
          <context context-type="linenumber">5</context>
        </context-group>
      </trans-unit>
      <trans-unit id="9311399c1ca7c75f771d77acb129e50581c6ec1f" datatype="html">
        <source>Name: <x id="START_BOLD_TEXT" ctype="x-b" equiv-text="&lt;b&gt;"/><x id="NAME" equiv-text="{{
      name // i18n(ph=&quot;name&quot;)
    }}"/><x id="CLOSE_BOLD_TEXT" ctype="x-b" equiv-text="&lt;/b&gt;"/></source>
        <context-group purpose="location">
          <context context-type="sourcefile">src/placeholders.html</context>
          <context context-type="linenumber">1</context>
        </context-group>
        <note priority="1" from="description">with placeholders</note>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

pub const EXPECTED_XLIFF2: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="2.0" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en">
  <file original="ng.template" id="ngi18n">
    <unit id="8136548302122759730">
      <notes>
        <note category="description">desc</note>
        <note category="meaning">meaning</note>
        <note category="location">src/basic.html:1</note>
        <note category="location">src/comp2.ts:1</note>
        <note category="location">src/basic.html:1</note>
      </notes>
      <segment>
        <source>translate me</source>
      </segment>
    </unit>
    <unit id="9038505069473852515">
      <notes>
        <note category="location">src/basic.html:3,4</note>
        <note category="location">src/comp2.ts:3,4</note>
        <note category="location">src/comp2.ts:2,3</note>
        <note category="location">src/basic.html:3,4</note>
      </notes>
      <segment>
        <source>
    Welcome</source>
      </segment>
    </unit>
    <unit id="5611534349548281834">
      <notes>
        <note category="description">with ICU</note>
        <note category="location">src/icu.html:1,3</note>
        <note category="location">src/icu.html:5</note>
      </notes>
      <segment>
        <source>{VAR_PLURAL, plural, =1 {book} other {books} }</source>
      </segment>
    </unit>
    <unit id="5811701742971715242">
      <notes>
        <note category="description">with ICU and other things</note>
        <note category="location">src/icu.html:4,6</note>
      </notes>
      <segment>
        <source>
     foo <ph id="0" equiv="ICU" disp="{ count, plural, =1 {...} other {...}}"/>
    </source>
      </segment>
    </unit>
    <unit id="7254052530614200029">
      <notes>
        <note category="description">with placeholders</note>
        <note category="location">src/placeholders.html:1,3</note>
      </notes>
      <segment>
        <source>Name: <pc id="0" equivStart="START_BOLD_TEXT" equivEnd="CLOSE_BOLD_TEXT" type="fmt" dispStart="&lt;b&gt;" dispEnd="&lt;/b&gt;"><ph id="1" equiv="NAME" disp="{{
      name // i18n(ph=&quot;name&quot;)
    }}"/></pc></source>
      </segment>
    </unit>
  </file>
</xliff>
"#;

struct ExtractI18nEnv {
    fs: Arc<dyn FileSystem>,
    base_path: String,
    out_dir: String,
}

impl ExtractI18nEnv {
    fn setup() -> Self {
        let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        set_file_system(Arc::clone(&fs));
        let base_path = fs.resolve(&["/project"]);
        let out_dir = fs.resolve(&["/project/built"]);
        let _ = fs.ensure_dir(&base_path);
        fs.chdir(&base_path);
        seed_standard_test_files(&fs, base_path.as_str());

        let env = Self {
            fs,
            base_path: base_path.into_string(),
            out_dir: out_dir.into_string(),
        };
        env.write(
            "tsconfig-base.json",
            r#"{
      "compilerOptions": {
        "experimentalDecorators": true,
        "skipLibCheck": true,
        "noImplicitAny": true,
        "noLib": true,
        "outDir": "built",
        "rootDir": ".",
        "declaration": true,
        "target": "es2015",
        "module": "es2015",
        "moduleResolution": "bundler"
      }
    }"#,
        );
        env.write("tsconfig.json", r#"{"extends": "./tsconfig-base.json"}"#);
        env.write_sources();
        env
    }

    fn write(&self, rel: &str, content: &str) {
        let abs = self.fs.resolve(&[&self.base_path, rel]);
        let parent = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs.as_str()));
        let _ = self.fs.ensure_dir(&parent);
        let _ = self.fs.write_file(&abs, content.as_bytes(), false);
    }

    fn write_sources(&self) {
        let welcome_message = "\n    <!--i18n-->\n    Welcome<!--/i18n-->\n    ";
        self.write(
            "src/basic.html",
            &format!(
                "<div title=\"translate me\" i18n-title=\"meaning|desc\"></div>\n         <p id=\"welcomeMessage\">{welcome_message}</p>"
            ),
        );
        self.write(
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
        self.write(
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
        self.write(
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
        self.write(
            "src/placeholders.html",
            "<div i18n=\"with placeholders\">Name: <b>{{\n      name // i18n(ph=\"name\")\n    }}</b></div>",
        );
        self.write(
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
        self.write(
            "src/icu.html",
            "<div i18n=\"with ICU\">{\n      count, plural, =1 {book} other {books}\n    }</div>\n    <div i18n=\"with ICU and other things\">\n     foo { count, plural, =1 {book} other {books} }\n    </div>",
        );
        self.write(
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
        self.write(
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
}

#[test]
fn extract_i18n_cli_should_extract_xmb() {
    let env = ExtractI18nEnv::setup();
    let args = vec![
        "-p".to_owned(),
        env.base_path.clone(),
        "--i18nFormat=xmb".to_owned(),
        "--outFile=custom_file.xmb".to_owned(),
    ];
    let mut stderr = Vec::new();
    let exit_code = main_xi18n(&args, &mut stderr);
    assert!(
        stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(exit_code, 0);

    let xmb_output = env.fs.resolve(&[&env.out_dir, "custom_file.xmb"]);
    assert!(env.fs.exists(&xmb_output));
    let xmb = env.fs.read_file(&xmb_output).unwrap();
    assert_eq!(xmb, EXPECTED_XMB);
}

#[test]
fn extract_i18n_cli_should_extract_xlf() {
    let env = ExtractI18nEnv::setup();
    let args = vec![
        "-p".to_owned(),
        env.base_path.clone(),
        "--i18nFormat=xlf".to_owned(),
        "--locale=fr".to_owned(),
    ];
    let mut stderr = Vec::new();
    let exit_code = main_xi18n(&args, &mut stderr);
    assert!(
        stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(exit_code, 0);

    let xlf_output = env.fs.resolve(&[&env.out_dir, "messages.xlf"]);
    assert!(env.fs.exists(&xlf_output));
    let xlf = env.fs.read_file(&xlf_output).unwrap();
    assert_eq!(xlf, EXPECTED_XLIFF);
}

#[test]
fn extract_i18n_cli_should_extract_xlf2() {
    let env = ExtractI18nEnv::setup();
    let args = vec![
        "-p".to_owned(),
        env.base_path.clone(),
        "--i18nFormat=xlf2".to_owned(),
        "--outFile=messages.xliff2.xlf".to_owned(),
    ];
    let mut stderr = Vec::new();
    let exit_code = main_xi18n(&args, &mut stderr);
    assert!(
        stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(exit_code, 0);

    let xlf_output = env.fs.resolve(&[&env.out_dir, "messages.xliff2.xlf"]);
    assert!(env.fs.exists(&xlf_output));
    let xlf = env.fs.read_file(&xlf_output).unwrap();
    assert_eq!(xlf, EXPECTED_XLIFF2);
}

#[test]
fn extract_i18n_cli_should_not_emit_js() {
    let env = ExtractI18nEnv::setup();
    let args = vec![
        "-p".to_owned(),
        env.base_path.clone(),
        "--i18nFormat=xlf2".to_owned(),
        "--outFile=messages.xliff2.xlf".to_owned(),
    ];
    let mut stderr = Vec::new();
    let exit_code = main_xi18n(&args, &mut stderr);
    assert!(
        stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(exit_code, 0);

    let module_output = env.fs.resolve(&[&env.out_dir, "src/module.js"]);
    assert!(!env.fs.exists(&module_output));
}
