//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/class_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::{EntryType, MemberTags, MemberType};

use crate::test_support::DocExtractionEnv;

mod ngtsc_class_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_classes() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {}

        export class CustomSlider {}
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 2);

        let user_profile_entry = docs[0].as_class().unwrap();
        let custom_slider_entry = docs[1].as_class().unwrap();

        assert_eq!(user_profile_entry.name, "UserProfile");
        assert!(!user_profile_entry.is_abstract);
        assert_eq!(docs[0].entry_type(), EntryType::UndecoratedClass);

        assert_eq!(custom_slider_entry.name, "CustomSlider");
        assert!(!custom_slider_entry.is_abstract);
        assert_eq!(docs[1].entry_type(), EntryType::UndecoratedClass);
    }

    #[test]
    fn should_extract_class_constructor() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          constructor(foo: number) {}
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 1);

        assert_eq!(class_entry.members[0].member_type(), MemberType::Method);
        let method_entry = class_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "constructor");
        assert_eq!(method_entry.implementation.params.len(), 1);
        assert_eq!(method_entry.implementation.params[0].name, "foo");
        assert_eq!(method_entry.implementation.params[0].r#type, "number");
    }

    #[test]
    fn should_extract_class_constructor_with_overloads() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
            constructor(value: boolean);
            constructor(value: number);
            constructor(value: number | boolean | string) { }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 1);

        let constructor_entry = class_entry.members[0].as_method().unwrap();
        assert_eq!(constructor_entry.signatures.len(), 2);

        let boolean_overload_entry = &constructor_entry.signatures[0];
        let number_overload_entry = &constructor_entry.signatures[1];

        assert_eq!(boolean_overload_entry.name, "constructor");
        assert_eq!(boolean_overload_entry.params.len(), 1);
        assert_eq!(boolean_overload_entry.params[0].r#type, "boolean");
        assert_eq!(boolean_overload_entry.return_type, "UserProfile");

        assert_eq!(number_overload_entry.name, "constructor");
        assert_eq!(number_overload_entry.params.len(), 1);
        assert_eq!(number_overload_entry.params[0].r#type, "number");
        assert_eq!(number_overload_entry.return_type, "UserProfile");
    }

    #[test]
    fn should_extract_class_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          firstName(): string { return 'Morgan'; }
          age: number = 25;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 2);

        assert_eq!(class_entry.members[0].member_type(), MemberType::Method);
        let method_entry = class_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "firstName");
        assert_eq!(method_entry.implementation.return_type, "string");
        assert_eq!(method_entry.signatures[0].return_type, "string");

        assert_eq!(class_entry.members[1].member_type(), MemberType::Property);
        let property_entry = class_entry.members[1].as_property().unwrap();
        assert_eq!(property_entry.name, "age");
        assert_eq!(property_entry.r#type, "number");
    }

    #[test]
    fn should_extract_methods_with_overloads() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          ident(value: boolean): boolean
          ident(value: number): number
          ident(value: number|boolean|string): number|boolean {
            return 0;
          }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 1);

        let sigs = &class_entry.members[0].as_method().unwrap().signatures;
        let boolean_overload_entry = &sigs[0];
        let number_overload_entry = &sigs[1];

        assert_eq!(boolean_overload_entry.name, "ident");
        assert_eq!(boolean_overload_entry.params.len(), 1);
        assert_eq!(boolean_overload_entry.params[0].r#type, "boolean");
        assert_eq!(boolean_overload_entry.return_type, "boolean");

        assert_eq!(number_overload_entry.name, "ident");
        assert_eq!(number_overload_entry.params.len(), 1);
        assert_eq!(number_overload_entry.params[0].r#type, "number");
        assert_eq!(number_overload_entry.return_type, "number");
    }

    #[test]
    fn should_not_extract_angular_internal_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          ɵfirstName(): string { return 'Morgan'; }
          _age: number = 25;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 0);
    }

    #[test]
    fn should_extract_a_method_with_a_rest_parameter() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          getNames(prefix: string, ...ids: string[]): string[] {
            return [];
          }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        let method_entry = class_entry.members[0].as_method().unwrap();
        let prefix_param_entry = &method_entry.implementation.params[0];
        let ids_param_entry = &method_entry.implementation.params[1];

        assert_eq!(prefix_param_entry.name, "prefix");
        assert_eq!(prefix_param_entry.r#type, "string");
        assert!(!prefix_param_entry.is_rest_param);

        assert_eq!(ids_param_entry.name, "ids");
        assert_eq!(ids_param_entry.r#type, "string[]");
        assert!(ids_param_entry.is_rest_param);
    }

    #[test]
    fn should_extract_class_method_params() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          setPhone(num: string, intl: number = 1, area?: string): void {}
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 1);

        assert_eq!(class_entry.members[0].member_type(), MemberType::Method);
        let method_entry = class_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "setPhone");
        assert_eq!(method_entry.implementation.params.len(), 3);

        let num_param = &method_entry.implementation.params[0];
        let intl_param = &method_entry.implementation.params[1];
        let area_param = &method_entry.implementation.params[2];

        assert_eq!(num_param.name, "num");
        assert!(!num_param.is_optional);
        assert_eq!(num_param.r#type, "string");

        assert_eq!(intl_param.name, "intl");
        assert!(intl_param.is_optional);
        assert_eq!(intl_param.r#type, "number");

        assert_eq!(area_param.name, "area");
        assert!(area_param.is_optional);
        assert_eq!(area_param.r#type, "string | undefined");
    }

    #[test]
    fn should_not_extract_private_class_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
            private ssn: string;
            private getSsn(): string { return ''; }
            private static printSsn(): void { }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 0);
    }

    #[test]
    fn should_extract_member_tags() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
            eyeColor = 'brown';
            protected name: string;
            readonly age = 25;
            address?: string;
            static country = 'USA';
            protected readonly birthday = '1/1/2000';

            getEyeColor(): string { return 'brown'; }
            protected getName(): string { return 'Morgan'; }
            getAge?(): number { return 25; }
            static getCountry(): string { return 'USA'; }
            protected getBirthday?(): string { return '1/1/2000'; }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 11);

        let eye_color_member = &class_entry.members[0];
        let name_member = &class_entry.members[1];
        let age_member = &class_entry.members[2];
        let address_member = &class_entry.members[3];
        let birthday_member = &class_entry.members[4];
        let get_eye_color_member = &class_entry.members[5];
        let get_name_member = &class_entry.members[6];
        let get_age_member = &class_entry.members[7];
        let get_birthday_member = &class_entry.members[8];
        let country_member = &class_entry.members[9];
        let get_country_member = &class_entry.members[10];

        // Properties
        assert_eq!(eye_color_member.member_tags().len(), 0);
        assert_eq!(name_member.member_tags(), &[MemberTags::Protected]);
        assert_eq!(age_member.member_tags(), &[MemberTags::Readonly]);
        assert_eq!(address_member.member_tags(), &[MemberTags::Optional]);
        assert_eq!(country_member.member_tags(), &[MemberTags::Static]);
        assert!(birthday_member.member_tags().contains(&MemberTags::Protected));
        assert!(birthday_member.member_tags().contains(&MemberTags::Readonly));

        // Methods
        assert_eq!(get_eye_color_member.member_tags().len(), 0);
        assert_eq!(get_name_member.member_tags(), &[MemberTags::Protected]);
        assert_eq!(get_age_member.member_tags(), &[MemberTags::Optional]);
        assert_eq!(get_country_member.member_tags(), &[MemberTags::Static]);
        assert!(get_birthday_member
            .member_tags()
            .contains(&MemberTags::Protected));
        assert!(get_birthday_member
            .member_tags()
            .contains(&MemberTags::Optional));
    }

    #[test]
    fn should_not_extract_internal_member_tags() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
            eyeColor = 'brown';

            /** @internal */
            uuid: string;

            // @internal
            foreignId: string;

            /** @internal */
            _doSomething() {}

            // @internal
            _doSomethingElse() {}
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 1);

        let eye_color_member = &class_entry.members[0];
        assert_eq!(eye_color_member.member_tags().len(), 0);
    }

    #[test]
    fn should_extract_getters_and_setters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          get userId(): number { return 123; }

          get userName(): string { return 'Morgan'; }
          set userName(value: string) { }

          set isAdmin(value: boolean) { }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs[0].entry_type(), EntryType::UndecoratedClass);
        let class_entry = docs[0].as_class().unwrap();

        assert_eq!(class_entry.members.len(), 4);

        let user_id_getter = &class_entry.members[0];
        let user_name_getter = &class_entry.members[1];
        let user_name_setter = &class_entry.members[2];
        let is_admin_setter = &class_entry.members[3];

        assert_eq!(user_id_getter.name(), "userId");
        assert_eq!(user_id_getter.member_type(), MemberType::Getter);
        assert_eq!(user_name_getter.name(), "userName");
        assert_eq!(user_name_getter.member_type(), MemberType::Getter);
        assert_eq!(user_name_setter.name(), "userName");
        assert_eq!(user_name_setter.member_type(), MemberType::Setter);
        assert_eq!(is_admin_setter.name(), "isAdmin");
        assert_eq!(is_admin_setter.member_type(), MemberType::Setter);
    }

    #[test]
    fn should_extract_abstract_classes() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export abstract class UserProfile {
          firstName: string;
          abstract lastName: string;

          save(): void { }
          abstract reset(): void;
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        assert!(class_entry.is_abstract);
        assert_eq!(class_entry.members.len(), 4);

        let first_name_entry = &class_entry.members[0];
        let last_name_entry = &class_entry.members[1];
        let save_entry = &class_entry.members[2];
        let reset_entry = &class_entry.members[3];

        assert_eq!(first_name_entry.name(), "firstName");
        assert!(!first_name_entry.member_tags().contains(&MemberTags::Abstract));

        assert_eq!(last_name_entry.name(), "lastName");
        assert!(last_name_entry.member_tags().contains(&MemberTags::Abstract));

        assert_eq!(save_entry.name(), "save");
        assert!(!save_entry.member_tags().contains(&MemberTags::Abstract));

        assert_eq!(reset_entry.name(), "reset");
        assert!(reset_entry.member_tags().contains(&MemberTags::Abstract));
    }

    #[test]
    fn should_extract_only_once_when_discovering_abstract_methods_with_overloads() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export abstract class UserProfile {
          firstName: string;

          abstract get(key: string): string;
          abstract get(key: string|undefined): string|undefined;
          abstract get(key: undefined): undefined;

          save(): void { }
          abstract reset(): void;
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        assert!(class_entry.is_abstract);
        assert_eq!(class_entry.members.len(), 4);

        let first_name_entry = &class_entry.members[0];
        let get_entry = &class_entry.members[1];
        let save_entry = &class_entry.members[2];
        let reset_entry = &class_entry.members[3];

        assert_eq!(first_name_entry.name(), "firstName");
        assert!(!first_name_entry.member_tags().contains(&MemberTags::Abstract));

        assert_eq!(get_entry.name(), "get");
        assert!(get_entry.member_tags().contains(&MemberTags::Abstract));

        assert_eq!(save_entry.name(), "save");
        assert!(!save_entry.member_tags().contains(&MemberTags::Abstract));

        assert_eq!(reset_entry.name(), "reset");
        assert!(reset_entry.member_tags().contains(&MemberTags::Abstract));
    }

    #[test]
    fn should_extract_class_generic_parameters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile<T> {
          constructor(public name: T) { }
        }

        export class TwinProfile<U, V> {
          constructor(public name: U, age: V) { }
        }

        export class AdminProfile<X extends String> {
          constructor(public name: X) { }
        }

        export class BotProfile<Q = string> {
          constructor(public name: Q) { }
        }

        export class ExecProfile<W extends String = string> {
          constructor(public name: W) { }
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 5);

        let user_profile_entry = docs[0].as_class().unwrap();
        let twin_profile_entry = docs[1].as_class().unwrap();
        let admin_profile_entry = docs[2].as_class().unwrap();
        let bot_profile_entry = docs[3].as_class().unwrap();
        let exec_profile_entry = docs[4].as_class().unwrap();

        assert_eq!(user_profile_entry.generics.len(), 1);
        assert_eq!(twin_profile_entry.generics.len(), 2);
        assert_eq!(admin_profile_entry.generics.len(), 1);
        assert_eq!(bot_profile_entry.generics.len(), 1);
        assert_eq!(exec_profile_entry.generics.len(), 1);

        let user_profile_generic_entry = &user_profile_entry.generics[0];
        assert_eq!(user_profile_generic_entry.name, "T");
        assert_eq!(user_profile_generic_entry.constraint, None);
        assert_eq!(user_profile_generic_entry.default, None);

        let name_generic_entry = &twin_profile_entry.generics[0];
        let age_generic_entry = &twin_profile_entry.generics[1];
        assert_eq!(name_generic_entry.name, "U");
        assert_eq!(name_generic_entry.constraint, None);
        assert_eq!(name_generic_entry.default, None);
        assert_eq!(age_generic_entry.name, "V");
        assert_eq!(age_generic_entry.constraint, None);
        assert_eq!(age_generic_entry.default, None);

        let admin_profile_generic_entry = &admin_profile_entry.generics[0];
        assert_eq!(admin_profile_generic_entry.name, "X");
        assert_eq!(admin_profile_generic_entry.constraint.as_deref(), Some("String"));
        assert_eq!(admin_profile_generic_entry.default, None);

        let bot_profile_generic_entry = &bot_profile_entry.generics[0];
        assert_eq!(bot_profile_generic_entry.name, "Q");
        assert_eq!(bot_profile_generic_entry.constraint, None);
        assert_eq!(bot_profile_generic_entry.default.as_deref(), Some("string"));

        let exec_profile_generic_entry = &exec_profile_entry.generics[0];
        assert_eq!(exec_profile_generic_entry.name, "W");
        assert_eq!(exec_profile_generic_entry.constraint.as_deref(), Some("String"));
        assert_eq!(exec_profile_generic_entry.default.as_deref(), Some("string"));
    }

    #[test]
    fn should_extract_method_generic_parameters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          save<T>(data: T): void { }
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        let generic_entry = &class_entry.members[0]
            .as_method()
            .unwrap()
            .implementation
            .generics[0];

        assert_eq!(generic_entry.name, "T");
        assert_eq!(generic_entry.constraint, None);
        assert_eq!(generic_entry.default, None);
    }

    #[test]
    fn should_extract_inheritence_interface_conformance() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
          interface Foo {}
          interface Bar {}

          class Parent extends Ancestor {}

          export class Child extends Parent implements Foo, Bar {}
        "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.extends.as_deref(), Some("Parent"));
        assert_eq!(class_entry.implements, vec!["Foo", "Bar"]);
    }

    #[test]
    fn should_extract_inherited_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        class Ancestor {
          id: string;
          value: string|number;

          save(value: string|number): string|number { return 0; }
        }

        class Parent extends Ancestor {
          name: string;
        }

        export class Child extends Parent {
          age: number;
          value: number;

          save(value: number): number;
          save(value: string|number): string|number { return 0; }
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 5);

        let age_entry = &class_entry.members[0];
        let value_entry = &class_entry.members[1];
        let child_save_entry = &class_entry.members[2];
        let name_entry = &class_entry.members[3];
        let id_entry = &class_entry.members[4];

        assert_eq!(age_entry.name(), "age");
        assert_eq!(age_entry.member_type(), MemberType::Property);
        assert_eq!(age_entry.as_property().unwrap().r#type, "number");
        assert!(!age_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(value_entry.name(), "value");
        assert_eq!(value_entry.member_type(), MemberType::Property);
        assert_eq!(value_entry.as_property().unwrap().r#type, "number");
        assert!(!value_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(child_save_entry.name(), "save");
        assert_eq!(child_save_entry.member_type(), MemberType::Method);
        assert_eq!(
            child_save_entry.as_method().unwrap().implementation.return_type,
            "string | number"
        );
        assert!(!child_save_entry
            .member_tags()
            .contains(&MemberTags::Inherited));

        assert_eq!(name_entry.name(), "name");
        assert_eq!(name_entry.member_type(), MemberType::Property);
        assert_eq!(name_entry.as_property().unwrap().r#type, "string");
        assert!(name_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(id_entry.name(), "id");
        assert_eq!(id_entry.member_type(), MemberType::Property);
        assert_eq!(id_entry.as_property().unwrap().r#type, "string");
        assert!(id_entry.member_tags().contains(&MemberTags::Inherited));
    }

    #[test]
    fn should_extract_inherited_getters_setters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        class Ancestor {
          get name(): string { return ''; }
          set name(v: string) { }

          get id(): string { return ''; }
          set id(v: string) { }

          get age(): number { return 0; }
          set age(v: number) { }
        }

        class Parent extends Ancestor {
          name: string;
        }

        export class Child extends Parent {
          get id(): string { return ''; }
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 4);

        let id_entry = &class_entry.members[0];
        let name_entry = &class_entry.members[1];
        let age_getter_entry = &class_entry.members[2];
        let age_setter_entry = &class_entry.members[3];

        assert_eq!(id_entry.name(), "id");
        assert_eq!(id_entry.member_type(), MemberType::Getter);
        assert_eq!(id_entry.as_property().unwrap().r#type, "string");
        assert!(!id_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(name_entry.name(), "name");
        assert_eq!(name_entry.member_type(), MemberType::Property);
        assert_eq!(name_entry.as_property().unwrap().r#type, "string");
        assert!(name_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(age_getter_entry.name(), "age");
        assert_eq!(age_getter_entry.member_type(), MemberType::Getter);
        assert_eq!(age_getter_entry.as_property().unwrap().r#type, "number");
        assert!(age_getter_entry
            .member_tags()
            .contains(&MemberTags::Inherited));

        assert_eq!(age_setter_entry.name(), "age");
        assert_eq!(age_setter_entry.member_type(), MemberType::Setter);
        assert_eq!(age_setter_entry.as_property().unwrap().r#type, "number");
        assert!(age_setter_entry
            .member_tags()
            .contains(&MemberTags::Inherited));
    }

    #[test]
    fn should_extract_public_constructor_parameters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class MyClass {
          myProp: string;

          constructor(public foo: string, private: bar: string, protected: baz: string) {}
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();

        // constructor, myProp, foo (others are non-public)
        assert_eq!(class_entry.members.len(), 3);

        let constructor_entry = &class_entry.members[0];
        let my_prop_entry = &class_entry.members[1];
        let foo_entry = &class_entry.members[2];

        assert_eq!(constructor_entry.name(), "constructor");
        assert_eq!(constructor_entry.member_type(), MemberType::Method);

        assert_eq!(my_prop_entry.name(), "myProp");
        assert_eq!(my_prop_entry.member_type(), MemberType::Property);
        assert_eq!(my_prop_entry.as_property().unwrap().r#type, "string");

        assert_eq!(foo_entry.name(), "foo");
        assert_eq!(foo_entry.member_type(), MemberType::Property);
        assert_eq!(foo_entry.as_property().unwrap().r#type, "string");
        assert!(!foo_entry.member_tags().contains(&MemberTags::Inherited));
    }

    #[test]
    fn should_only_mark_constructor_parameter_properties_from_a_parent_as_inherited() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        class Parent {
          constructor(public name: string) {}
        }

        export class Child extends Parent {
          constructor(public age: number) { super(''); }
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();

        let age_entry = class_entry
            .members
            .iter()
            .find(|member| member.name() == "age")
            .unwrap();
        assert_eq!(age_entry.member_type(), MemberType::Property);
        assert!(!age_entry.member_tags().contains(&MemberTags::Inherited));

        let name_entry = class_entry
            .members
            .iter()
            .find(|member| member.name() == "name")
            .unwrap();
        assert_eq!(name_entry.member_type(), MemberType::Property);
        assert!(name_entry.member_tags().contains(&MemberTags::Inherited));
    }

    #[test]
    fn should_not_extract_a_constructor_without_parameters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class MyClass {
          constructor() {}

          foo: string;
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);
        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 1); // only foo, no constructor
        assert_eq!(class_entry.members[0].name(), "foo");
    }

    #[test]
    fn should_extract_members_of_a_class_from_d_ts() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.d.ts",
            r#"
        export declare class UserProfile {
          firstName: string;
          save(): void;
        }"#,
        );

        let docs = env.drive_docs_extraction("index.d.ts");
        assert_eq!(docs.len(), 1);

        let class_entry = docs[0].as_class().unwrap();
        assert_eq!(class_entry.members.len(), 2);

        let first_name_entry = &class_entry.members[0];
        let save_entry = &class_entry.members[1];

        assert_eq!(first_name_entry.name(), "firstName");
        assert_eq!(save_entry.name(), "save");
    }
}
