//! Extract translatable i18n messages from Angular templates (`extract_i18n` / `xi18n`).
//!
//! 1:1 port of `@angular/compiler-cli/src/extract_i18n.ts` and
//! `@angular/compiler-cli/src/transformers/i18n.ts`.

use std::io::Write;

use ngrs_compiler::i18n::{MessageBundle, Serializer, Xliff, Xliff2, Xmb};
use tsrs_core::CompilerOptions;

use crate::cli::{main_with_config, read_command_line_and_configuration};
use crate::core::NgCompilerOptions;
use crate::file_system::{AbsoluteFsPath, FileSystem};
use crate::perform_compile::{EmitFlags, ParsedConfiguration};

/// Returns the default file extension (`"xlf"` or `"xmb"`) for `format_name`.
///
/// Mirrors `i18nGetExtension` in `@angular/compiler-cli/src/transformers/i18n.ts`.
pub fn i18n_get_extension(format_name: &str) -> Result<&'static str, String> {
    match format_name.trim().to_ascii_lowercase().as_str() {
        "xmb" => Ok("xmb"),
        "xlf" | "xlif" | "xliff" | "xlf2" | "xliff2" => Ok("xlf"),
        _ => Err(format!("Unsupported format \"{format_name}\"")),
    }
}

/// Serializes `bundle` using the requested i18n serializer (`xlf`/`xliff` -> [`Xliff`],
/// `xlf2`/`xliff2` -> [`Xliff2`], `xmb` -> [`Xmb`]), normalizing template source paths relative to
/// `base_path`.
///
/// Mirrors `i18nSerialize` in `@angular/compiler-cli/src/transformers/i18n.ts`.
pub fn i18n_serialize(
    bundle: &MessageBundle,
    format_name: &str,
    base_path: Option<&str>,
    fs: &dyn FileSystem,
) -> Result<String, String> {
    let format_lower = format_name.trim().to_ascii_lowercase();
    let serializer: &dyn Serializer = match format_lower.as_str() {
        "xmb" => &Xmb,
        "xlf2" | "xliff2" => &Xliff2,
        "xlf" | "xlif" | "xliff" => &Xliff,
        _ => return Err(format!("Unsupported format \"{format_name}\"")),
    };

    let normalizer = |source_path: &str| -> String {
        let normalized = if let Some(base) = base_path.filter(|b| !b.is_empty()) {
            let abs_src = fs.resolve(&[source_path]);
            fs.relative_str(base, abs_src.as_str()).into_string()
        } else {
            source_path.to_owned()
        };
        normalized.replace('\\', "/")
    };

    bundle.write(serializer, Some(&normalizer))
}

/// Extracts and writes `bundle` to `out_file` (defaulting to `messages.<ext>` inside `outDir` or
/// `base_path`) on `fs`, returning the written file paths.
///
/// Mirrors `i18nExtract` in `@angular/compiler-cli/src/transformers/i18n.ts`.
pub fn i18n_extract(
    format_name: Option<&str>,
    out_file: Option<&str>,
    fs: &dyn FileSystem,
    ts_options: &CompilerOptions,
    _ng_options: &NgCompilerOptions,
    base_path: &str,
    bundle: &MessageBundle,
) -> Result<Vec<String>, String> {
    let fmt = format_name.filter(|s| !s.is_empty()).unwrap_or("xlf");
    let ext = i18n_get_extension(fmt)?;
    let content = i18n_serialize(bundle, fmt, Some(base_path), fs)?;

    let dst_file = out_file
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("messages.{ext}"), str::to_owned);
    let target_dir = if !ts_options.out_dir.is_empty() {
        ts_options.out_dir.as_str()
    } else {
        base_path
    };

    let dst_abs = fs.resolve(&[target_dir, &dst_file]);
    let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(dst_abs.as_str()));
    fs.ensure_dir(&parent).map_err(|e| e.to_string())?;
    fs.write_file(&dst_abs, content.as_bytes(), false)
        .map_err(|e| e.to_string())?;

    Ok(vec![dst_abs.into_string()])
}

/// Parses `ng-xi18n` / `ngrs xi18n` CLI flags (`--i18nFormat` / `--i18n-format`, `--outFile` /
/// `--out-file`, `--locale`, `-p` / `--project`, `--outDir`, etc.) and returns a
/// [`ParsedConfiguration`] with `emit_flags = EmitFlags::I18nBundle`.
///
/// Mirrors `readXi18nCommandLineAndConfiguration` in
/// `@angular/compiler-cli/src/extract_i18n.ts`.
pub fn read_xi18n_command_line_and_configuration(args: &[String]) -> ParsedConfiguration {
    let mut ng_overrides = NgCompilerOptions::default();
    let mut filtered_args = Vec::with_capacity(args.len());

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if let Some((flag, inline_val)) = split_long_flag(arg) {
            match flag {
                "--i18nFormat" | "--i18n-format" => {
                    if let Some(val) = inline_val.map(str::to_owned).or_else(|| {
                        let next = args.get(i + 1)?.clone();
                        i += 1;
                        Some(next)
                    }) {
                        ng_overrides.i18n_out_format = Some(val);
                    }
                    i += 1;
                    continue;
                }
                "--outFile" | "--out-file" => {
                    if let Some(val) = inline_val.map(str::to_owned).or_else(|| {
                        let next = args.get(i + 1)?.clone();
                        i += 1;
                        Some(next)
                    }) {
                        ng_overrides.i18n_out_file = Some(val);
                    }
                    i += 1;
                    continue;
                }
                "--locale" => {
                    if let Some(val) = inline_val.map(str::to_owned).or_else(|| {
                        let next = args.get(i + 1)?.clone();
                        i += 1;
                        Some(next)
                    }) {
                        ng_overrides.i18n_out_locale = Some(val);
                    }
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }
        filtered_args.push(args[i].clone());
        i += 1;
    }

    let mut config = read_command_line_and_configuration(
        &filtered_args,
        None,
        Some(&ng_overrides),
        &[
            "outFile",
            "out-file",
            "i18nFormat",
            "i18n-format",
            "locale",
        ],
    );
    // Only emit the i18nBundle and nothing else (1:1 with `extract_i18n.ts` line 45).
    config.emit_flags = EmitFlags::I18nBundle;
    config
}

/// Top-level `ng-xi18n` CLI entrypoint returning process exit code (`0`, `1`, or `2`).
///
/// Mirrors `mainXi18n` in `@angular/compiler-cli/src/extract_i18n.ts`.
pub fn main_xi18n(args: &[String], stderr: &mut dyn Write) -> i32 {
    let config = read_xi18n_command_line_and_configuration(args);
    main_with_config(&config, false, stderr)
}

fn split_long_flag(arg: &str) -> Option<(&str, Option<&str>)> {
    if !arg.starts_with("--") {
        return None;
    }
    match arg.split_once('=') {
        Some((flag, val)) => Some((flag, Some(val))),
        None => Some((arg, None)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::DEFAULT_ANGULAR_CORE_DTS;
    use crate::file_system::testing::MockFileSystemPosix;
    use crate::file_system::{AbsoluteFsPath, with_file_system};

    fn setup_i18n_project() -> Arc<dyn FileSystem> {
        let mock = MockFileSystemPosix::with_files(
            true,
            [
                (
                    "/project/node_modules/@angular/core/index.d.ts",
                    DEFAULT_ANGULAR_CORE_DTS,
                ),
                (
                    "/project/tsconfig.json",
                    r#"{
                        "compilerOptions": {
                            "target": "es2022",
                            "module": "esnext",
                            "moduleResolution": "bundler",
                            "experimentalDecorators": true,
                            "noLib": true,
                            "outDir": "./dist",
                            "rootDir": "./src"
                        },
                        "files": ["src/greeter.component.ts"]
                    }"#,
                ),
                (
                    "/project/src/greeter.html",
                    r#"<h1 i18n="site header|Welcome title@@welcomeHeader">Welcome, {{ user }}!</h1>
<img src="/logo.png" title="Company logo" i18n-title="logo|Logo tooltip" />"#,
                ),
                (
                    "/project/src/greeter.component.ts",
                    r#"
                    import { Component } from '@angular/core';

                    @Component({
                        selector: 'app-greeter',
                        templateUrl: './greeter.html',
                    })
                    export class GreeterComponent {
                        user = 'Alice';
                    }

                    @Component({
                        selector: 'app-footer',
                        template: '<footer i18n="footer note">Copyright 2026</footer>',
                    })
                    export class FooterComponent {}
                    "#,
                ),
            ],
        )
        .unwrap();
        let fs: Arc<dyn FileSystem> = Arc::new(mock);
        fs.chdir(&AbsoluteFsPath::new_unchecked("/project"));
        fs
    }

    #[test]
    fn extracts_xlf_xlf2_and_xmb_bundles_without_emitting_js() {
        let fs = setup_i18n_project();

        with_file_system(Arc::clone(&fs), || {
            // 1. XLIFF 1.2 (`xlf`) with `--locale fr` -> writes `/project/dist/messages.xlf`
            let mut stderr = Vec::new();
            let args_xlf = vec![
                "-p".to_owned(),
                "/project".to_owned(),
                "--i18nFormat".to_owned(),
                "xlf".to_owned(),
                "--locale".to_owned(),
                "fr".to_owned(),
            ];
            let code_xlf = main_xi18n(&args_xlf, &mut stderr);
            assert_eq!(
                code_xlf,
                0,
                "stderr: {}",
                String::from_utf8_lossy(&stderr)
            );
            assert!(stderr.is_empty());

            let xlf_path = fs.resolve(&["/project/dist/messages.xlf"]);
            assert!(fs.exists(&xlf_path));
            let xlf_text = fs.read_file(&xlf_path).unwrap();
            assert!(xlf_text.contains("<xliff version=\"1.2\""));
            assert!(xlf_text.contains("source-language=\"fr\""));
            assert!(xlf_text.contains("id=\"welcomeHeader\""));
            assert!(xlf_text.contains("Welcome, <x id=\"INTERPOLATION\""));
            assert!(xlf_text.contains("Company logo"));
            assert!(xlf_text.contains("Copyright 2026"));
            assert!(xlf_text.contains("src/greeter.html"));
            // Must NOT emit `.js` files in `xi18n` mode!
            assert!(!fs.exists(&fs.resolve(&["/project/dist/greeter.component.js"])));

            // 2. XLIFF 2.0 (`xlf2`) with `--out-file custom.xlf2`
            let args_xlf2 = vec![
                "-p".to_owned(),
                "/project".to_owned(),
                "--i18n-format=xlf2".to_owned(),
                "--out-file=custom.xlf2".to_owned(),
            ];
            let code_xlf2 = main_xi18n(&args_xlf2, &mut stderr);
            assert_eq!(code_xlf2, 0);
            let xlf2_text = fs
                .read_file(&fs.resolve(&["/project/dist/custom.xlf2"]))
                .unwrap();
            assert!(xlf2_text.contains("<xliff version=\"2.0\""));
            assert!(xlf2_text.contains("<unit id=\"welcomeHeader\">"));

            // 3. XMB (`xmb`) with `--outFile messages.xmb`
            let args_xmb = vec![
                "-p".to_owned(),
                "/project".to_owned(),
                "--i18nFormat=xmb".to_owned(),
                "--outFile=messages.xmb".to_owned(),
            ];
            let code_xmb = main_xi18n(&args_xmb, &mut stderr);
            assert_eq!(code_xmb, 0);
            let xmb_text = fs
                .read_file(&fs.resolve(&["/project/dist/messages.xmb"]))
                .unwrap();
            assert!(xmb_text.contains("<messagebundle handler=\"angular\">"));
            assert!(xmb_text.contains("id=\"welcomeHeader\""));
            assert!(xmb_text.contains("Company logo"));
        });
    }
}
