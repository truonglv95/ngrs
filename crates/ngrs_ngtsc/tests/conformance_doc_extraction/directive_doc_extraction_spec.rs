//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/directive_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::{EntryType, MemberTags};

use crate::test_support::DocExtractionEnv;

mod ngtsc_directive_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_standalone_directive_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Directive} from '@angular/core';
        @Directive({
          selector: 'user-profile',
          exportAs: 'userProfile',
        })
        export class UserProfile { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Directive);

        let directive_entry = docs[0].as_directive().unwrap();
        assert!(directive_entry.is_standalone);
        assert_eq!(directive_entry.selector, "user-profile");
        assert_eq!(directive_entry.export_as, vec!["userProfile"]);
    }

    #[test]
    fn should_extract_standalone_component_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'user-profile',
          exportAs: 'userProfile',
          template: '',
        })
        export class UserProfile { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Component);

        let component_entry = docs[0].as_directive().unwrap();
        assert!(component_entry.is_standalone);
        assert_eq!(component_entry.selector, "user-profile");
        assert_eq!(component_entry.export_as, vec!["userProfile"]);
    }

    #[test]
    fn should_extract_ng_module_directive_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Directive, NgModule} from '@angular/core';

        @NgModule({declarations: [UserProfile]})
        export class ProfileModule { }

        @Directive({
          standalone: false,
          selector: 'user-profile',
          exportAs: 'userProfile',
        })
        export class UserProfile { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 2);
        assert_eq!(docs[1].entry_type(), EntryType::Directive);

        let directive_entry = docs[1].as_directive().unwrap();
        assert!(!directive_entry.is_standalone);
        assert_eq!(directive_entry.selector, "user-profile");
        assert_eq!(directive_entry.export_as, vec!["userProfile"]);
    }

    #[test]
    fn should_extract_ng_module_component_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Component, NgModule} from '@angular/core';

        @NgModule({declarations: [UserProfile]})
        export class ProfileModule { }

        @Component({
          standalone: false,
          selector: 'user-profile',
          exportAs: 'userProfile',
          template: '',
        })
        export class UserProfile { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 2);
        assert_eq!(docs[1].entry_type(), EntryType::Component);

        let component_entry = docs[1].as_directive().unwrap();
        assert!(!component_entry.is_standalone);
        assert_eq!(component_entry.selector, "user-profile");
        assert_eq!(component_entry.export_as, vec!["userProfile"]);
    }

    #[test]
    fn should_extract_input_and_output_info_for_a_directive() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Directive, EventEmitter, Input, Output} from '@angular/core';
        @Directive({
          selector: 'user-profile',
          exportAs: 'userProfile',
        })
        export class UserProfile {
          @Input() name: string = '';
          @Input('first') firstName = '';
          @Input({required: true}) middleName = '';
          @Output() saved = new EventEmitter();
          @Output('onReset') reset = new EventEmitter();
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Directive);

        let directive_entry = docs[0].as_directive().unwrap();
        assert_eq!(directive_entry.members.len(), 5);

        let name_entry = directive_entry.members[0].as_property().unwrap();
        let first_name_entry = directive_entry.members[1].as_property().unwrap();
        let middle_name_entry = directive_entry.members[2].as_property().unwrap();
        let saved_entry = directive_entry.members[3].as_property().unwrap();
        let reset_entry = directive_entry.members[4].as_property().unwrap();

        assert_eq!(name_entry.member_tags, vec![MemberTags::Input]);
        assert_eq!(name_entry.input_alias.as_deref(), Some("name"));
        assert_eq!(name_entry.is_required_input, Some(false));
        assert_eq!(name_entry.output_alias, None);

        assert_eq!(first_name_entry.member_tags, vec![MemberTags::Input]);
        assert_eq!(first_name_entry.input_alias.as_deref(), Some("first"));
        assert_eq!(first_name_entry.is_required_input, Some(false));
        assert_eq!(first_name_entry.output_alias, None);

        assert_eq!(middle_name_entry.member_tags, vec![MemberTags::Input]);
        assert_eq!(middle_name_entry.input_alias.as_deref(), Some("middleName"));
        assert_eq!(middle_name_entry.is_required_input, Some(true));
        assert_eq!(middle_name_entry.output_alias, None);

        assert_eq!(saved_entry.member_tags, vec![MemberTags::Output]);
        assert_eq!(saved_entry.output_alias.as_deref(), Some("saved"));
        assert!(!saved_entry.is_required_input.unwrap_or(false));
        assert_eq!(saved_entry.input_alias, None);

        assert_eq!(reset_entry.member_tags, vec![MemberTags::Output]);
        assert_eq!(reset_entry.output_alias.as_deref(), Some("onReset"));
        assert!(!reset_entry.is_required_input.unwrap_or(false));
        assert_eq!(reset_entry.input_alias, None);
    }

    #[test]
    fn should_extract_input_and_output_info_for_a_component() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Component, EventEmitter, Input, Output} from '@angular/core';
        @Component({
          selector: 'user-profile',
          exportAs: 'userProfile',
          template: '',
        })
        export class UserProfile {
          @Input() name: string = '';
          @Input('first') firstName = '';
          @Output() saved = new EventEmitter();
          @Output('onReset') reset = new EventEmitter();
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Component);

        let component_entry = docs[0].as_directive().unwrap();
        assert_eq!(component_entry.members.len(), 4);

        let name_entry = component_entry.members[0].as_property().unwrap();
        let first_name_entry = component_entry.members[1].as_property().unwrap();
        let saved_entry = component_entry.members[2].as_property().unwrap();
        let reset_entry = component_entry.members[3].as_property().unwrap();

        assert_eq!(name_entry.member_tags, vec![MemberTags::Input]);
        assert_eq!(name_entry.input_alias.as_deref(), Some("name"));
        assert_eq!(name_entry.output_alias, None);

        assert_eq!(first_name_entry.member_tags, vec![MemberTags::Input]);
        assert_eq!(first_name_entry.input_alias.as_deref(), Some("first"));
        assert_eq!(first_name_entry.output_alias, None);

        assert_eq!(saved_entry.member_tags, vec![MemberTags::Output]);
        assert_eq!(saved_entry.output_alias.as_deref(), Some("saved"));
        assert_eq!(saved_entry.input_alias, None);

        assert_eq!(reset_entry.member_tags, vec![MemberTags::Output]);
        assert_eq!(reset_entry.output_alias.as_deref(), Some("onReset"));
        assert_eq!(reset_entry.input_alias, None);
    }

    #[test]
    fn should_extract_getters_and_setters_as_inputs() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Component, EventEmitter, Input, Output} from '@angular/core';
        @Component({
          selector: 'user-profile',
          exportAs: 'userProfile',
          template: '',
        })
        export class UserProfile {
          @Input()
          get userId(): number { return 123; }

          @Input()
          get userName(): string { return 'Morgan'; }
          set userName(value: string) { }

          @Input()
          set isAdmin(value: boolean) { }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs[0].entry_type(), EntryType::Component);
        let class_entry = docs[0].as_directive().unwrap();

        assert_eq!(class_entry.members.len(), 4);

        let user_id_getter = &class_entry.members[0];
        let user_name_getter = &class_entry.members[1];
        let user_name_setter = &class_entry.members[2];
        let is_admin_setter = &class_entry.members[3];

        assert_eq!(user_id_getter.name(), "userId");
        assert!(user_id_getter.member_tags().contains(&MemberTags::Input));
        assert_eq!(user_name_getter.name(), "userName");
        assert!(user_name_getter.member_tags().contains(&MemberTags::Input));
        assert_eq!(user_name_setter.name(), "userName");
        assert!(user_name_setter.member_tags().contains(&MemberTags::Input));
        assert_eq!(is_admin_setter.name(), "isAdmin");
        assert!(is_admin_setter.member_tags().contains(&MemberTags::Input));
    }

    mod selector_alias_extraction {
        use super::*;

        #[test]
        fn should_extract_alias_from_simple_attribute_selector() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Directive} from '@angular/core';
          @Directive({
            selector: '[ngTabs]',
          })
          export class NgTabs { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0].aliases(), Some(&["ngTabs".to_owned()][..]));
        }

        #[test]
        fn should_extract_alias_from_element_with_attribute_selector() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Directive} from '@angular/core';
          @Directive({
            selector: 'input[ngComboboxInput]',
          })
          export class NgComboboxInput { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0].aliases(), Some(&["ngComboboxInput".to_owned()][..]));
        }

        #[test]
        fn should_extract_alias_from_ng_template_with_attribute_selector() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Directive} from '@angular/core';
          @Directive({
            selector: 'ng-template[ngComboboxPopupContainer]',
          })
          export class NgComboboxPopupContainer { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(
                docs[0].aliases(),
                Some(&["ngComboboxPopupContainer".to_owned()][..])
            );
        }

        #[test]
        fn should_extract_multiple_aliases_from_multiple_attribute_selectors() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Directive} from '@angular/core';
          @Directive({
            selector: '[attr1],[attr2]',
          })
          export class MultiAttr { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(
                docs[0].aliases(),
                Some(&["attr1".to_owned(), "attr2".to_owned()][..])
            );
        }

        #[test]
        fn should_extract_aliases_from_complex_selector_with_element_and_multiple_attributes() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Directive} from '@angular/core';
          @Directive({
            selector: 'button[cdkButton]',
          })
          export class CdkButton { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0].aliases(), Some(&["cdkButton".to_owned()][..]));
        }

        #[test]
        fn should_not_extract_aliases_from_element_only_selector() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Component} from '@angular/core';
          @Component({
            selector: 'app-root',
            template: '',
          })
          export class AppRoot { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0].aliases(), None);
        }

        #[test]
        fn should_not_extract_aliases_from_class_selector() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Component} from '@angular/core';
          @Component({
            selector: '.my-class',
            template: '',
          })
          export class MyClass { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0].aliases(), None);
        }

        #[test]
        fn should_handle_empty_selector() {
            let mut env = DocExtractionEnv::setup();
            env.write(
                "index.ts",
                r#"
          import {Directive} from '@angular/core';
          @Directive({
            selector: '',
          })
          export class EmptySelector { }
        "#,
            );

            let docs = env.drive_docs_extraction("index.ts");
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0].aliases(), None);
        }
    }
}
