use crate::vfs::{MemoryVfs, VfsBackend};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellExecResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    pub cwd: String,
    pub fs_changed: bool,
    pub action: Option<String>,
    pub action_arg: Option<String>,
}

fn split_args(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in line.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '\'' || ch == '"' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

fn ok(cwd: &str, stdout: impl Into<String>) -> ShellExecResult {
    ShellExecResult {
        stdout: stdout.into(),
        stderr: String::new(),
        exit_code: 0,
        cwd: cwd.to_string(),
        fs_changed: false,
        action: None,
        action_arg: None,
    }
}

fn err(cwd: &str, stderr: impl Into<String>, exit_code: i32) -> ShellExecResult {
    ShellExecResult {
        stdout: String::new(),
        stderr: stderr.into(),
        exit_code,
        cwd: cwd.to_string(),
        fs_changed: false,
        action: None,
        action_arg: None,
    }
}

const HELP_TEXT: &str = "\
ngrs WASM Sandbox Shell (v0.3.31)
Built-in commands:
  help                  Show this command list
  pwd                   Print working directory
  cd <dir>              Change directory
  ls [path]             List files and directories
  cat <file>            Print file contents
  mkdir <dir>           Create directory
  touch <file>          Create empty file
  rm <path>             Remove file or directory
  clear                 Clear terminal output
  ngrs --version        Print ngrs version
  ngrs build            Compile workspace with ngrs_wasm
  ngrs serve            Rebuild and refresh preview
  npm install <pkg>     Fetch & unpack npm tarball into /node_modules via Rust
  npm uninstall <pkg>   Remove package from package.json & /node_modules
  npm list              Show dependencies in package.json";

/// Executes a shell command against an extensible `MemoryVfs`.
/// Async browser operations (npm tarball fetch, preview refresh) return an `action` hint
/// for the browser host while POSIX/VFS commands complete synchronously in Rust.
pub fn exec_shell_command(vfs: &mut MemoryVfs, cwd: &str, raw_line: &str) -> ShellExecResult {
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return ok(cwd, "");
    }
    let args = split_args(trimmed);
    let cmd = args[0].as_str();
    let mut next_cwd = MemoryVfs::normalize(cwd);

    match cmd {
        "help" => ok(&next_cwd, HELP_TEXT),
        "pwd" => ok(&next_cwd, &next_cwd),
        "clear" => {
            let mut res = ok(&next_cwd, "");
            res.action = Some("clear".to_string());
            res
        }
        "echo" => ok(&next_cwd, args[1..].join(" ")),
        "cd" => {
            let target = args.get(1).map(String::as_str).unwrap_or("/");
            let resolved = MemoryVfs::resolve(&next_cwd, target);
            if vfs.is_dir(&resolved) {
                next_cwd = resolved;
                ok(&next_cwd, "")
            } else {
                err(&next_cwd, format!("cd: no such directory: {target}"), 1)
            }
        }
        "ls" => {
            let target = args.get(1).map(String::as_str).unwrap_or(".");
            let resolved = if target == "." {
                next_cwd.clone()
            } else {
                MemoryVfs::resolve(&next_cwd, target)
            };
            if vfs.read_file(&resolved).is_some() {
                return ok(&next_cwd, resolved);
            }
            if !vfs.is_dir(&resolved) {
                return err(&next_cwd, format!("ls: cannot access '{target}': No such file or directory"), 1);
            }
            let entries = vfs.list_dir(&resolved);
            let lines: Vec<String> = entries
                .into_iter()
                .map(|e| {
                    if e.is_dir {
                        format!("{}/", e.name)
                    } else {
                        format!("{}  ({} B)", e.name, e.size)
                    }
                })
                .collect();
            ok(&next_cwd, lines.join("\n"))
        }
        "cat" => {
            let Some(target) = args.get(1) else {
                return err(&next_cwd, "cat: missing file operand", 1);
            };
            let resolved = MemoryVfs::resolve(&next_cwd, target);
            match vfs.read_file(&resolved) {
                Some(content) => ok(&next_cwd, content),
                None => err(&next_cwd, format!("cat: {target}: No such file"), 1),
            }
        }
        "mkdir" => {
            let targets: Vec<&str> = args[1..].iter().filter(|a| !a.starts_with('-')).map(String::as_str).collect();
            if targets.is_empty() {
                return err(&next_cwd, "mkdir: missing operand", 1);
            }
            for t in targets {
                let resolved = MemoryVfs::resolve(&next_cwd, t);
                vfs.mkdir_p(&resolved);
            }
            let mut res = ok(&next_cwd, "");
            res.fs_changed = true;
            res
        }
        "touch" => {
            let Some(target) = args.get(1) else {
                return err(&next_cwd, "touch: missing file operand", 1);
            };
            let resolved = MemoryVfs::resolve(&next_cwd, target);
            if !vfs.exists(&resolved) {
                vfs.write_file(&resolved, String::new());
            }
            let mut res = ok(&next_cwd, "");
            res.fs_changed = true;
            res
        }
        "rm" => {
            let targets: Vec<&str> = args[1..].iter().filter(|a| !a.starts_with('-')).map(String::as_str).collect();
            if targets.is_empty() {
                return err(&next_cwd, "rm: missing operand", 1);
            }
            let mut total_removed = 0;
            for t in targets {
                let resolved = MemoryVfs::resolve(&next_cwd, t);
                let removed = vfs.remove(&resolved);
                if removed == 0 {
                    return err(&next_cwd, format!("rm: cannot remove '{t}': No such file or directory"), 1);
                }
                total_removed += removed;
            }
            let mut res = ok(&next_cwd, format!("removed {total_removed} item(s)"));
            res.fs_changed = true;
            res
        }
        "ngrs" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("--help");
            match sub {
                "--version" | "-v" => ok(&next_cwd, format!("ngrs {}", env!("CARGO_PKG_VERSION"))),
                "build" => {
                    let mut res = ok(&next_cwd, "Running ngrs build (Pure-AOT WASM)...");
                    res.action = Some("ngrs_build".to_string());
                    res
                }
                "serve" | "dev" => {
                    let mut res = ok(&next_cwd, "Running ngrs serve (HMR + Preview)...");
                    res.action = Some("ngrs_serve".to_string());
                    res
                }
                _ => ok(&next_cwd, "Usage: ngrs <build|serve|--version>"),
            }
        }
        "npm" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("help");
            match sub {
                "i" | "install" => {
                    let Some(pkg) = args.get(2) else {
                        return err(&next_cwd, "Usage: npm install <package[@version]>", 1);
                    };
                    let mut res = ok(&next_cwd, format!("Resolving {pkg} from registry.npmjs.org..."));
                    res.action = Some("npm_install".to_string());
                    res.action_arg = Some(pkg.clone());
                    res
                }
                "un" | "uninstall" | "rm" => {
                    let Some(pkg) = args.get(2) else {
                        return err(&next_cwd, "Usage: npm uninstall <package>", 1);
                    };
                    let mut res = ok(&next_cwd, format!("Removing {pkg}..."));
                    res.action = Some("npm_uninstall".to_string());
                    res.action_arg = Some(pkg.clone());
                    res
                }
                "ls" | "list" => {
                    let raw = vfs.read_file("/package.json").unwrap_or("{}");
                    match serde_json::from_str::<serde_json::Value>(raw) {
                        Ok(json) => {
                            let deps = json
                                .get("dependencies")
                                .and_then(|d| d.as_object())
                                .map(|m| {
                                    m.iter()
                                        .map(|(k, v)| format!("├── {k}@{}", v.as_str().unwrap_or("*")))
                                        .collect::<Vec<_>>()
                                        .join("\n")
                                })
                                .unwrap_or_default();
                            ok(&next_cwd, if deps.is_empty() { "(empty)".to_string() } else { deps })
                        }
                        Err(e) => err(&next_cwd, format!("Invalid /package.json: {e}"), 1),
                    }
                }
                _ => ok(&next_cwd, "Usage: npm <install|uninstall|list> [pkg]"),
            }
        }
        _ => err(
            &next_cwd,
            format!("{cmd}: command not found (run 'help' for supported sandbox commands)"),
            127,
        ),
    }
}
