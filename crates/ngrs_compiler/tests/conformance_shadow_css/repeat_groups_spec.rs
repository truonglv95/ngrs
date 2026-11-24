//! 1:1 port of `@angular/compiler/test/shadow_css/repeat_groups_spec.ts`

use ngrs_compiler::shadow_css::repeat_groups;

mod shadow_css_repeat_groups {
    use super::*;

    #[test]
    fn should_do_nothing_if_multiples_is_0() {
        let mut groups = vec![
            vec!["a1".to_string(), "b1".to_string(), "c1".to_string()],
            vec!["a2".to_string(), "b2".to_string(), "c2".to_string()],
        ];
        repeat_groups(&mut groups, 0);
        assert_eq!(
            groups,
            vec![
                vec!["a1".to_string(), "b1".to_string(), "c1".to_string()],
                vec!["a2".to_string(), "b2".to_string(), "c2".to_string()],
            ]
        );
    }

    #[test]
    fn should_do_nothing_if_multiples_is_1() {
        let mut groups = vec![
            vec!["a1".to_string(), "b1".to_string(), "c1".to_string()],
            vec!["a2".to_string(), "b2".to_string(), "c2".to_string()],
        ];
        repeat_groups(&mut groups, 1);
        assert_eq!(
            groups,
            vec![
                vec!["a1".to_string(), "b1".to_string(), "c1".to_string()],
                vec!["a2".to_string(), "b2".to_string(), "c2".to_string()],
            ]
        );
    }

    #[test]
    fn should_add_clones_of_the_original_groups_if_multiples_is_greater_than_1() {
        let group1 = vec!["a1".to_string(), "b1".to_string(), "c1".to_string()];
        let group2 = vec!["a2".to_string(), "b2".to_string(), "c2".to_string()];
        let g1_buf_ptr = group1.as_ptr();
        let g2_buf_ptr = group2.as_ptr();
        let mut groups = vec![group1.clone(), group2.clone()];
        // Ensure `groups[0]` and `groups[1]` retain their original heap buffers
        groups[0] = group1;
        groups[1] = group2;

        repeat_groups(&mut groups, 3);

        let expected1 = vec!["a1".to_string(), "b1".to_string(), "c1".to_string()];
        let expected2 = vec!["a2".to_string(), "b2".to_string(), "c2".to_string()];
        assert_eq!(
            groups,
            vec![
                expected1.clone(),
                expected2.clone(),
                expected1.clone(),
                expected2.clone(),
                expected1,
                expected2,
            ]
        );
        assert_eq!(groups[0].as_ptr(), g1_buf_ptr);
        assert_eq!(groups[1].as_ptr(), g2_buf_ptr);
        assert_ne!(groups[2].as_ptr(), groups[0].as_ptr());
        assert_ne!(groups[3].as_ptr(), groups[1].as_ptr());
        assert_ne!(groups[4].as_ptr(), groups[0].as_ptr());
        assert_ne!(groups[5].as_ptr(), groups[1].as_ptr());
    }
}
