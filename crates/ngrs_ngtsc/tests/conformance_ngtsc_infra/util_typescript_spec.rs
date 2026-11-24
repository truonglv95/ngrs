//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/util/test/typescript_spec.ts`.

use ngrs_ngtsc::file_system::get_file_system;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::util::{RootDirsHost, get_root_dirs};
use pretty_assertions::assert_eq;
use tsrs_core::CompilerOptions;

struct MockCompilerHost;

impl RootDirsHost for MockCompilerHost {
    fn get_canonical_file_name(&self, val: &str) -> String {
        val.to_owned()
    }

    fn get_current_directory(&self) -> String {
        "/fs-root/projects".to_owned()
    }
}

#[test]
fn should_allow_relative_root_directories() {
    run_in_each_file_system(|_os| {
        let fs = get_file_system();
        let mock_compiler_host = MockCompilerHost;
        let options = CompilerOptions {
            root_dir: "./test-project-root".to_owned(),
            ..CompilerOptions::default()
        };
        let result = get_root_dirs(&mock_compiler_host, &options);
        assert_eq!(
            result,
            vec![fs.resolve(&["/fs-root/projects/test-project-root"])]
        );
    });
}
