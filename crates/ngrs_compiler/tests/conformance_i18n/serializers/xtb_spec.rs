//! Port of `_submodules/angular/packages/compiler/test/i18n/serializers/xtb_spec.ts`.

use indexmap::IndexMap;
use ngrs_compiler::i18n::{Serializer, Xtb, serialize_nodes};

fn load_as_map(xtb: &str) -> Result<IndexMap<String, String>, String> {
    let serializer = Xtb::new();
    let loaded = serializer.load(xtb, "url")?;
    let mut msg_map = IndexMap::new();
    for id in loaded.i18n_nodes_by_msg_id.keys() {
        let nodes = loaded
            .i18n_nodes_by_msg_id
            .try_get(id)
            .unwrap()
            .map_err(ToString::to_string)?;
        msg_map.insert(id.clone(), serialize_nodes(nodes).join(""));
    }
    Ok(msg_map)
}

fn expected_map(pairs: &[(&str, &str)]) -> IndexMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

mod load {
    use super::*;

    #[test]
    fn should_load_xtb_files_with_a_doctype() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE translationbundle [<!ELEMENT translationbundle (translation)*>
<!ATTLIST translationbundle lang CDATA #REQUIRED>

<!ELEMENT translation (#PCDATA|ph)*>
<!ATTLIST translation id CDATA #REQUIRED>

<!ELEMENT ph EMPTY>
<!ATTLIST ph name CDATA #REQUIRED>
]>
<translationbundle>
  <translation id="8841459487341224498">rab</translation>
</translationbundle>"#;

        assert_eq!(
            load_as_map(xtb).unwrap(),
            expected_map(&[("8841459487341224498", "rab")])
        );
    }

    #[test]
    fn should_load_xtb_files_without_placeholders() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8"?>
<translationbundle>
  <translation id="8841459487341224498">rab</translation>
</translationbundle>"#;

        assert_eq!(
            load_as_map(xtb).unwrap(),
            expected_map(&[("8841459487341224498", "rab")])
        );
    }

    #[test]
    fn should_return_the_target_locale() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8"?>
<translationbundle lang='fr'>
  <translation id="8841459487341224498">rab</translation>
</translationbundle>"#;

        let serializer = Xtb::new();
        assert_eq!(
            serializer.load(xtb, "url").unwrap().locale.as_deref(),
            Some("fr")
        );
    }

    #[test]
    fn should_load_xtb_files_with_placeholders() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8"?>
<translationbundle>
  <translation id="8877975308926375834"><ph name="START_PARAGRAPH"/>rab<ph name="CLOSE_PARAGRAPH"/></translation>
</translationbundle>"#;

        assert_eq!(
            load_as_map(xtb).unwrap(),
            expected_map(&[(
                "8877975308926375834",
                r#"<ph name="START_PARAGRAPH"/>rab<ph name="CLOSE_PARAGRAPH"/>"#
            )])
        );
    }

    #[test]
    fn should_replace_icu_placeholders_with_their_translations() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8" ?>
<translationbundle>
  <translation id="7717087045075616176">*<ph name="ICU"/>*</translation>
  <translation id="5115002811911870583">{VAR_PLURAL, plural, =1 {<ph name="START_PARAGRAPH"/>rab<ph name="CLOSE_PARAGRAPH"/>}}</translation>
</translationbundle>"#;

        assert_eq!(
            load_as_map(xtb).unwrap(),
            expected_map(&[
                ("7717087045075616176", r#"*<ph name="ICU"/>*"#),
                (
                    "5115002811911870583",
                    r#"{VAR_PLURAL, plural, =1 {[<ph name="START_PARAGRAPH"/>, rab, <ph name="CLOSE_PARAGRAPH"/>]}}"#
                ),
            ])
        );
    }

    #[test]
    fn should_load_complex_xtb_files() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8" ?>
<translationbundle>
  <translation id="8281795707202401639"><ph name="INTERPOLATION"/><ph name="START_BOLD_TEXT"/>rab<ph name="CLOSE_BOLD_TEXT"/> oof</translation>
  <translation id="5115002811911870583">{VAR_PLURAL, plural, =1 {<ph name="START_PARAGRAPH"/>rab<ph name="CLOSE_PARAGRAPH"/>}}</translation>
  <translation id="130772889486467622">oof</translation>
  <translation id="4739316421648347533">{VAR_PLURAL, plural, =1 {{VAR_GENDER, gender, male {<ph name="START_PARAGRAPH"/>rab<ph name="CLOSE_PARAGRAPH"/>}} }}</translation>
</translationbundle>"#;

        assert_eq!(
            load_as_map(xtb).unwrap(),
            expected_map(&[
                (
                    "8281795707202401639",
                    r#"<ph name="INTERPOLATION"/><ph name="START_BOLD_TEXT"/>rab<ph name="CLOSE_BOLD_TEXT"/> oof"#
                ),
                (
                    "5115002811911870583",
                    r#"{VAR_PLURAL, plural, =1 {[<ph name="START_PARAGRAPH"/>, rab, <ph name="CLOSE_PARAGRAPH"/>]}}"#
                ),
                ("130772889486467622", "oof"),
                (
                    "4739316421648347533",
                    r#"{VAR_PLURAL, plural, =1 {[{VAR_GENDER, gender, male {[<ph name="START_PARAGRAPH"/>, rab, <ph name="CLOSE_PARAGRAPH"/>]}},  ]}}"#
                ),
            ])
        );
    }
}

mod errors {
    use super::*;

    #[test]
    fn should_be_able_to_parse_non_angular_xtb_files_without_error() {
        let xtb = r#"<?xml version="1.0" encoding="UTF-8" ?>
<translationbundle>
  <translation id="angular">is great</translation>
  <translation id="non angular">is <invalid>less</invalid> {count, plural, =0 {{GREAT}}}</translation>
</translationbundle>"#;

        let serializer = Xtb::new();
        let loaded = serializer.load(xtb, "url").unwrap();
        let i18n_nodes_by_msg_id = &loaded.i18n_nodes_by_msg_id;

        assert_eq!(i18n_nodes_by_msg_id.len(), 2);
        assert_eq!(
            serialize_nodes(&i18n_nodes_by_msg_id["angular"]).join(""),
            "is great"
        );
        // Messages that contain unsupported features throw / return error on access
        let non_angular_err = i18n_nodes_by_msg_id
            .try_get("non angular")
            .unwrap()
            .unwrap_err();
        assert!(
            non_angular_err.contains("xtb parse errors"),
            "got: {non_angular_err}"
        );
        let panic_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = &i18n_nodes_by_msg_id["non angular"];
        }));
        assert!(panic_res.is_err());
    }

    #[test]
    fn should_throw_on_nested_translationbundle() {
        let xtb = "<translationbundle><translationbundle></translationbundle></translationbundle>";
        let err = load_as_map(xtb).unwrap_err();
        assert!(
            err.contains("<translationbundle> elements can not be nested"),
            "got: {err}"
        );
    }

    #[test]
    fn should_throw_when_a_translation_has_no_id_attribute() {
        let xtb = "<translationbundle>\n  <translation></translation>\n</translationbundle>";
        let err = load_as_map(xtb).unwrap_err();
        assert!(
            err.contains(r#"<translation> misses the "id" attribute"#),
            "got: {err}"
        );
    }

    #[test]
    fn should_throw_when_a_placeholder_has_no_name_attribute() {
        let xtb = r#"<translationbundle>
  <translation id="1186013544048295927"><ph /></translation>
</translationbundle>"#;
        let err = load_as_map(xtb).unwrap_err();
        assert!(
            err.contains(r#"<ph> misses the "name" attribute"#),
            "got: {err}"
        );
    }

    #[test]
    fn should_throw_on_unknown_xtb_tags() {
        let xtb = "<what></what>";
        let err = load_as_map(xtb).unwrap_err();
        assert!(
            err.contains(r#"Unexpected tag ("[ERROR ->]<what></what>")"#),
            "got: {err}"
        );
    }

    #[test]
    fn should_throw_on_unknown_message_tags() {
        let xtb = r#"<translationbundle>
  <translation id="1186013544048295927"><b>msg should contain only ph tags</b></translation>
</translationbundle>"#;
        let err = load_as_map(xtb).unwrap_err();
        assert!(
            err.contains("[ERROR ->]<b>msg should contain only ph tags</b>"),
            "got: {err}"
        );
    }

    #[test]
    fn should_throw_on_duplicate_message_id() {
        let xtb = r#"<translationbundle>
  <translation id="1186013544048295927">msg1</translation>
  <translation id="1186013544048295927">msg2</translation>
</translationbundle>"#;
        let err = load_as_map(xtb).unwrap_err();
        assert!(
            err.contains("Duplicated translations for msg 1186013544048295927"),
            "got: {err}"
        );
    }

    #[test]
    fn should_throw_when_trying_to_save_an_xtb_file() {
        let serializer = Xtb::new();
        let err = serializer.write(&[], None).unwrap_err();
        assert!(err.contains("Unsupported"), "got: {err}");
    }
}
