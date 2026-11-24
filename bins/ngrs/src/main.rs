use std::io::{self, Write};
use std::sync::Arc;

use ngrs_ngtsc::cli::run_cli;
use ngrs_ngtsc::file_system::{OsFileSystem, set_global_file_system};

fn main() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();

    let exit_code = run_cli(&args, &mut stdout, &mut stderr);
    let _ = stdout.flush();
    let _ = stderr.flush();
    std::process::exit(exit_code);
}
