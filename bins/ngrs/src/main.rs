use std::io::{self, Write};
use std::sync::Arc;

use ngrs_ngtsc::cli::{enable_fast_cli_mode, run_cli_for_process, try_exec_ngrs_build};
use ngrs_ngtsc::file_system::{OsFileSystem, set_global_file_system};
use ngrs_ngtsc::fmt::run_fmt_cli;
use ngrs_ngtsc::lint::run_lint_cli;
use ngrs_ngtsc::lsp::run_lsp_stdio;
use ngrs_ngtsc::migrate::run_migrate_cli;

#[cfg(not(any(feature = "system-alloc", miri)))]
#[global_allocator]
static GLOBAL: mimalloc_safe::MiMalloc = mimalloc_safe::MiMalloc;

fn main() {
    #[cfg(all(target_os = "linux", not(any(feature = "system-alloc", miri))))]
    tsrs_core::allocator::init_mimalloc();

    enable_fast_cli_mode(true);
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lsp") => std::process::exit(run_lsp_stdio()),
        Some("lint") => {
            let mut stdout = io::stdout();
            let mut stderr = io::stderr();
            let code = run_lint_cli(&args[1..], &mut stdout, &mut stderr);
            let _ = stdout.flush();
            let _ = stderr.flush();
            std::process::exit(code);
        }
        Some("migrate") => {
            let mut stdout = io::stdout();
            let mut stderr = io::stderr();
            let code = run_migrate_cli(&args[1..], &mut stdout, &mut stderr);
            let _ = stdout.flush();
            let _ = stderr.flush();
            std::process::exit(code);
        }
        Some("fmt" | "format") => {
            let mut stdout = io::stdout();
            let mut stderr = io::stderr();
            let code = run_fmt_cli(&args[1..], &mut stdout, &mut stderr);
            let _ = stdout.flush();
            let _ = stderr.flush();
            std::process::exit(code);
        }
        _ => {}
    }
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
