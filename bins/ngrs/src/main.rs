use std::io::{self, Write};
use std::sync::Arc;

use ngrs_ngtsc::cli::{enable_fast_cli_mode, run_cli_for_process, try_exec_ngrs_build};
use ngrs_ngtsc::file_system::{OsFileSystem, set_global_file_system};

fn main() {
    enable_fast_cli_mode(true);
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stderr = io::stderr();
    if let Some(code) = try_exec_ngrs_build(&args, &mut stderr) {
        let _ = stderr.flush();
        std::process::exit(code);
    }

    let mut stdout = io::stdout();
    let exit_code = run_cli_for_process(&args, &mut stdout, &mut stderr);
    let _ = stdout.flush();
    let _ = stderr.flush();
    std::process::exit(exit_code);
}
