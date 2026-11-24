//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/interface_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::{EntryType, MemberTags, MemberType};

use crate::test_support::DocExtractionEnv;

mod ngtsc_interface_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_interfaces() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {}

        export interface CustomSlider {}
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].name(), "UserProfile");
        assert_eq!(docs[0].entry_type(), EntryType::Interface);
        assert_eq!(docs[1].name(), "CustomSlider");
        assert_eq!(docs[1].entry_type(), EntryType::Interface);
    }

    #[test]
    fn should_extract_interface_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
          firstName(): string;
          age: number;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 2);

        assert_eq!(interface_entry.members[0].member_type(), MemberType::Method);
        let method_entry = interface_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "firstName");
        assert_eq!(method_entry.implementation.return_type, "string");

        assert_eq!(
            interface_entry.members[1].member_type(),
            MemberType::Property
        );
        let property_entry = interface_entry.members[1].as_property().unwrap();
        assert_eq!(property_entry.name, "age");
        assert_eq!(property_entry.r#type, "number");
    }

    #[test]
    fn should_extract_call_signatures() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
          (name: string): string;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 1);

        assert_eq!(interface_entry.members[0].member_type(), MemberType::Method);
        let method_entry = interface_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "");
        assert_eq!(method_entry.implementation.return_type, "string");
    }

    #[test]
    fn should_extract_a_method_with_a_rest_parameter() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
          getNames(prefix: string, ...ids: string[]): string[];
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        let method_entry = interface_entry.members[0].as_method().unwrap();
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
    fn should_extract_interface_method_params() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
          setPhone(num: string, area?: string): void;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 1);

        assert_eq!(interface_entry.members[0].member_type(), MemberType::Method);
        let method_entry = interface_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "setPhone");
        assert_eq!(method_entry.implementation.params.len(), 2);

        let num_param = &method_entry.implementation.params[0];
        let area_param = &method_entry.implementation.params[1];

        assert_eq!(num_param.name, "num");
        assert!(!num_param.is_optional);
        assert_eq!(num_param.r#type, "string");

        assert_eq!(area_param.name, "area");
        assert!(area_param.is_optional);
        assert_eq!(area_param.r#type, "string | undefined");
    }

    #[test]
    fn should_not_extract_private_interface_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
            private ssn: string;
            private getSsn(): string;
            private static printSsn(): void;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 0);
    }

    #[test]
    fn should_extract_member_tags() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
            eyeColor: string;
            protected name: string;
            readonly age: number;
            address?: string;
            static country: string;
            protected readonly birthday: string;

            getEyeColor(): string;
            protected getName(): string;
            getAge?(): number;
            static getCountry(): string;
            protected getBirthday?(): string;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 11);

        let eye_color_member = &interface_entry.members[0];
        let name_member = &interface_entry.members[1];
        let age_member = &interface_entry.members[2];
        let address_member = &interface_entry.members[3];
        let country_member = &interface_entry.members[4];
        let birthday_member = &interface_entry.members[5];
        let get_eye_color_member = &interface_entry.members[6];
        let get_name_member = &interface_entry.members[7];
        let get_age_member = &interface_entry.members[8];
        let get_country_member = &interface_entry.members[9];
        let get_birthday_member = &interface_entry.members[10];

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
    fn should_extract_getters_and_setters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface UserProfile {
          get userId(): number;

          get userName(): string;
          set userName(value: string);

          set isAdmin(value: boolean);
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs[0].entry_type(), EntryType::Interface);
        let interface_entry = docs[0].as_interface().unwrap();

        assert_eq!(interface_entry.members.len(), 4);

        let user_id_getter = &interface_entry.members[0];
        let user_name_getter = &interface_entry.members[1];
        let user_name_setter = &interface_entry.members[2];
        let is_admin_setter = &interface_entry.members[3];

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
    fn should_extract_inherited_members() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        interface Ancestor {
          id: string;
          value: string|number;

          save(value: string|number): string|number;
        }

        interface Parent extends Ancestor {
          name: string;
        }

        export interface Child extends Parent {
          age: number;
          value: number;

          save(value: number): number;
          save(value: string|number): string|number;
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 6);

        let age_entry = &interface_entry.members[0];
        let value_entry = &interface_entry.members[1];
        let number_save_entry = &interface_entry.members[2];
        let union_save_entry = &interface_entry.members[3];
        let name_entry = &interface_entry.members[4];
        let id_entry = &interface_entry.members[5];

        assert_eq!(age_entry.name(), "age");
        assert_eq!(age_entry.member_type(), MemberType::Property);
        assert_eq!(age_entry.as_property().unwrap().r#type, "number");
        assert!(!age_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(value_entry.name(), "value");
        assert_eq!(value_entry.member_type(), MemberType::Property);
        assert_eq!(value_entry.as_property().unwrap().r#type, "number");
        assert!(!value_entry.member_tags().contains(&MemberTags::Inherited));

        assert_eq!(number_save_entry.name(), "save");
        assert_eq!(number_save_entry.member_type(), MemberType::Method);
        assert_eq!(
            number_save_entry.as_method().unwrap().implementation.return_type,
            "number"
        );
        assert!(!number_save_entry
            .member_tags()
            .contains(&MemberTags::Inherited));

        assert_eq!(union_save_entry.name(), "save");
        assert_eq!(union_save_entry.member_type(), MemberType::Method);
        assert_eq!(
            union_save_entry.as_method().unwrap().implementation.return_type,
            "string | number"
        );
        assert!(!union_save_entry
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
        interface Ancestor {
          get name(): string;
          set name(v: string);

          get id(): string;
          set id(v: string);

          get age(): number;
          set age(v: number);
        }

        interface Parent extends Ancestor {
          name: string;
        }

        export interface Child extends Parent {
          get id(): string;
        }"#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 4);

        let id_entry = &interface_entry.members[0];
        let name_entry = &interface_entry.members[1];
        let age_getter_entry = &interface_entry.members[2];
        let age_setter_entry = &interface_entry.members[3];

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
    fn should_extract_return_type_for_call_signature() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
          export interface AsyncValidatorFn {
            (
              control: AbstractControl,
            ): Promise<ValidationErrors | null> | Observable<ValidationErrors | null>;
          }
        "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let interface_entry = docs[0].as_interface().unwrap();
        assert_eq!(interface_entry.members.len(), 1);

        assert_eq!(interface_entry.members[0].member_type(), MemberType::Method);
        let method_entry = interface_entry.members[0].as_method().unwrap();
        assert_eq!(method_entry.name, "");
        assert_eq!(
            method_entry.implementation.return_type,
            "Promise<ValidationErrors | null> | Observable<ValidationErrors | null>"
        );
    }
}
