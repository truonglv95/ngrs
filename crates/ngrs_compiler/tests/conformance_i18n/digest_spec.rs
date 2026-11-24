//! Port of `_submodules/angular/packages/compiler/test/i18n/digest_spec.ts`.

use indexmap::IndexMap;
use ngrs_compiler::i18n::{Message, compute_msg_id, digest, sha1};

mod digest_fn {
    use super::*;

    #[test]
    fn must_return_the_id_if_its_explicit() {
        let msg = Message {
            id: "i".to_string(),
            legacy_ids: Vec::new(),
            nodes: Vec::new(),
            placeholders: IndexMap::new(),
            placeholder_to_message: IndexMap::new(),
            meaning: String::new(),
            description: String::new(),
            sources: Vec::new(),
            custom_id: "i".to_string(),
            message_string: String::new(),
        };
        assert_eq!(digest(&msg), "i");
    }
}

mod sha1_specs {
    use super::*;

    #[test]
    fn should_work_on_empty_strings() {
        assert_eq!(sha1(""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    }

    #[test]
    fn should_returns_the_sha1_of_hello_world() {
        assert_eq!(sha1("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn should_returns_the_sha1_of_unicode_strings() {
        assert_eq!(sha1("你好，世界"), "3becb03b015ed48050611c8d7afe4b88f70d5a20");
    }

    #[test]
    fn should_support_arbitrary_string_size() {
        let prefix = "你好，世界";
        let prefix_len = prefix.chars().count();
        let mut result = sha1(prefix);
        let mut size = prefix_len;
        while size < 5000 {
            result = format!("{prefix}{}", sha1(&result));
            while result.chars().count() < size {
                let cloned = result.clone();
                result.push_str(&cloned);
            }
            let char_count = result.chars().count();
            result = result.chars().skip(char_count - size).collect();
            size += 101;
        }
        assert_eq!(sha1(&result), "24c2dae5c1ac6f604dbe670a60290d7ce6320b45");
    }
}

mod decimal_fingerprint {
    use super::*;

    #[test]
    fn should_work_on_well_known_inputs_without_meaning() {
        let fixtures = [
            ("  Spaced  Out  ", "3976450302996657536"),
            ("Last Name", "4407559560004943843"),
            ("First Name", "6028371114637047813"),
            ("View", "2509141182388535183"),
            (
                "START_BOLDNUMEND_BOLD of START_BOLDmillionsEND_BOLD",
                "29997634073898638",
            ),
            (
                "The customer's credit card was authorized for AMOUNT and passed all risk checks.",
                "6836487644149622036",
            ),
            ("Hello world!", "3022994926184248873"),
            ("Jalape\u{00f1}o", "8054366208386598941"),
            ("The set of SET_NAME is {XXX, ...}.", "135956960462609535"),
            ("NAME took a trip to DESTINATION.", "768490705511913603"),
            ("by AUTHOR (YEAR)", "7036633296476174078"),
            ("", "4416290763660062288"),
        ];

        for (msg, expected) in fixtures {
            assert_eq!(compute_msg_id(msg, ""), expected);
        }
    }

    #[test]
    fn should_work_on_well_known_inputs_with_meaning() {
        let fixtures = [
            ("7790835225175622807", ("Last Name", "Gmail UI")),
            ("1809086297585054940", ("First Name", "Gmail UI")),
            ("3993998469942805487", ("View", "Gmail UI")),
        ];

        for (id, (msg, meaning)) in fixtures {
            assert_eq!(compute_msg_id(msg, meaning), id);
        }
    }

    #[test]
    fn should_support_arbitrary_string_size() {
        let prefix = "你好，世界";
        let prefix_len = prefix.chars().count();
        let mut result = compute_msg_id(prefix, "");
        let mut size = prefix_len;
        while size < 5000 {
            result = format!("{prefix}{}", compute_msg_id(&result, ""));
            while result.chars().count() < size {
                let cloned = result.clone();
                result.push_str(&cloned);
            }
            let char_count = result.chars().count();
            result = result.chars().skip(char_count - size).collect();
            size += 101;
        }
        assert_eq!(compute_msg_id(&result, ""), "2122606631351252558");
    }
}
