//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/entry_point/test/entry_point_spec.ts`.

use ngrs_ngtsc::entry_point::find_flat_index_entry_point;
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use pretty_assertions::assert_eq;

#[test]
fn find_flat_index_entry_point_should_use_the_only_source_file_if_only_a_single_one_is_specified() {
    run_in_each_file_system(|_os| {
        assert_eq!(
            find_flat_index_entry_point(&[absolute_from("/src/index.ts")]),
            Some(absolute_from("/src/index.ts"))
        );
    });
}

#[test]
fn find_flat_index_entry_point_should_use_the_shortest_source_file_ending_with_index_ts_for_multiple_files()
 {
    run_in_each_file_system(|_os| {
        assert_eq!(
            find_flat_index_entry_point(&[
                absolute_from("/src/deep/index.ts"),
                absolute_from("/src/index.ts"),
                absolute_from("/index.ts"),
            ]),
            Some(absolute_from("/index.ts"))
        );
    });
}
