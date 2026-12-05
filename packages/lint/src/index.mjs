import { createRequire } from 'node:module';
import path from 'node:path';

const require = createRequire(import.meta.url);

/**
 * Runs the native Rust Angular Component & Template Linter via `@ngrs/compiler`.
 *
 * @param {{
 *   workspaceRoot?: string,
 *   project?: string,
 *   tsConfig?: string,
 *   fix?: boolean,
 *   maxWarnings?: number,
 *   rules?: Record<string, 'off' | 'warn' | 'error'>
 * }} [options]
 */
export function lintAngularProject(options = {}) {
  const compiler = require('@ngrs/compiler');
  if (typeof compiler.lintProject !== 'function') {
    throw new Error(
      '[@ngrs/lint] @ngrs/compiler native binding does not expose lintProject(). Rebuild or update @ngrs/compiler.',
    );
  }
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const project = options.project || options.tsConfig || undefined;
  return compiler.lintProject({
    workspaceRoot,
    project,
    fix: Boolean(options.fix),
    maxWarnings:
      typeof options.maxWarnings === 'number' && options.maxWarnings >= 0
        ? options.maxWarnings
        : undefined,
    rules: options.rules || undefined,
  });
}

/**
 * Formats a `NapiLintReport` as `'stylish'` or `'json'`.
 */
export function formatLintReport(report, format = 'stylish') {
  if (format === 'json') {
    return JSON.stringify(report, null, 2);
  }
  const lines = [];
  let currentFile = '';
  for (const d of report.diagnostics || []) {
    if (d.file !== currentFile) {
      if (currentFile) lines.push('');
      lines.push(d.file);
      currentFile = d.file;
    }
    lines.push(
      `  ${d.line}:${d.column}  ${String(d.severity).padEnd(7)}  ${d.message}  ${d.rule}`,
    );
  }
  if (report.fixedFiles?.length) {
    lines.push(`\nFixed ${report.fixedFiles.length} file(s) automatically.`);
  }
  lines.push(
    `\nChecked ${report.checkedFiles} file(s): ${report.errorCount} error(s), ${report.warningCount} warning(s).`,
  );
  return lines.join('\n');
}

export async function runLintTarget(options = {}, context = {}) {
  const workspaceRoot = context.workspaceRoot || context.root || process.cwd();
  let tsConfig = options.tsConfig || options.project;

  // In Nx executors, auto-discover the project's tsconfig if not explicitly provided
  if (!tsConfig && context.projectName && context.projectsConfigurations?.projects) {
    const projCfg = context.projectsConfigurations.projects[context.projectName];
    if (projCfg?.root) {
      for (const cand of ['tsconfig.app.json', 'tsconfig.lib.json', 'tsconfig.json']) {
        const rel = path.posix.join(projCfg.root, cand);
        try {
          const fs = await import('node:fs');
          if (fs.existsSync(path.resolve(workspaceRoot, rel))) {
            tsConfig = rel;
            break;
          }
        } catch {
          // Ignore
        }
      }
    }
  }

  const report = lintAngularProject({
    workspaceRoot,
    project: tsConfig,
    fix: options.fix,
    maxWarnings: options.maxWarnings,
    rules: options.rules,
  });

  const formatted = formatLintReport(report, options.format || 'stylish');
  if (context.logger?.info) {
    context.logger.info(formatted);
  } else {
    console.log(formatted);
  }

  const exceededWarnings =
    typeof options.maxWarnings === 'number' && report.warningCount > options.maxWarnings;
  return {
    success: report.errorCount === 0 && !exceededWarnings,
    report,
  };
}
