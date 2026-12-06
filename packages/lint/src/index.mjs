import fs from 'node:fs';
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
 *   quiet?: boolean,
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
  let normalizedRules;
  if (options.rules && typeof options.rules === 'object') {
    normalizedRules = {};
    for (const [key, val] of Object.entries(options.rules)) {
      normalizedRules[key] = val;
      const short = key.startsWith('@angular-eslint/')
        ? key.slice('@angular-eslint/'.length)
        : key;
      normalizedRules[short] = val;
      normalizedRules[`@angular-eslint/${short}`] = val;
    }
  }
  const rawReport = compiler.lintProject({
    workspaceRoot,
    project,
    fix: Boolean(options.fix),
    maxWarnings:
      typeof options.maxWarnings === 'number' && options.maxWarnings >= 0
        ? options.maxWarnings
        : undefined,
    rules: normalizedRules,
  });

  if (options.quiet) {
    return {
      ...rawReport,
      diagnostics: (rawReport.diagnostics || []).filter(
        (d) => String(d.severity).toLowerCase() === 'error',
      ),
      warningCount: 0,
    };
  }
  return rawReport;
}

function formatAsSarif(report) {
  const pkg = require('../package.json');
  const seenRules = new Map();
  for (const d of report.diagnostics || []) {
    if (d.rule && !seenRules.has(d.rule)) {
      seenRules.set(d.rule, {
        id: d.rule,
        shortDescription: { text: d.rule },
      });
    }
  }

  const sarif = {
    $schema: 'https://json.schemastore.org/sarif-2.1.0.json',
    version: '2.1.0',
    runs: [
      {
        tool: {
          driver: {
            name: '@ngrs/lint',
            version: pkg.version,
            informationUri: 'https://github.com/truonglv95/ngrs',
            rules: [...seenRules.values()],
          },
        },
        results: (report.diagnostics || []).map((d) => ({
          ruleId: d.rule || 'ngrs/lint',
          level: String(d.severity).toLowerCase() === 'error' ? 'error' : 'warning',
          message: { text: d.message || '' },
          locations: [
            {
              physicalLocation: {
                artifactLocation: {
                  uri: String(d.file || '').replace(/\\/g, '/'),
                },
                region: {
                  startLine: Math.max(1, Number(d.line || 1)),
                  startColumn: Math.max(1, Number(d.column || 1)),
                },
              },
            },
          ],
        })),
      },
    ],
  };
  return JSON.stringify(sarif, null, 2);
}

/**
 * Formats a `NapiLintReport` as `'stylish'` / `'stylistic'`, `'json'`, or `'sarif'` (SARIF 2.1.0).
 */
export function formatLintReport(report, format = 'stylish') {
  if (format === 'json') {
    return JSON.stringify(report, null, 2);
  }
  if (format === 'sarif') {
    return formatAsSarif(report);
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

function inferTsConfigFromLintPatterns(workspaceRoot, lintFilePatterns) {
  if (!Array.isArray(lintFilePatterns) || lintFilePatterns.length === 0) return undefined;
  for (const pat of lintFilePatterns) {
    if (typeof pat !== 'string') continue;
    const clean = pat.replace(/\\/g, '/').split('*')[0].replace(/\/+$/, '');
    let dir = path.resolve(workspaceRoot, clean || '.');
    if (fs.existsSync(dir) && fs.statSync(dir).isFile()) {
      dir = path.dirname(dir);
    }
    for (let depth = 0; depth < 3 && dir; depth++) {
      for (const cand of ['tsconfig.app.json', 'tsconfig.lib.json', 'tsconfig.json']) {
        const candidatePath = path.join(dir, cand);
        if (fs.existsSync(candidatePath)) {
          return path.relative(workspaceRoot, candidatePath) || cand;
        }
      }
      if (dir === path.resolve(workspaceRoot)) break;
      const parent = path.dirname(dir);
      if (!parent || parent === dir) break;
      dir = parent;
    }
  }
  return undefined;
}

export async function runLintTarget(options = {}, context = {}) {
  const workspaceRoot = context.workspaceRoot || context.root || process.cwd();
  let tsConfig = options.tsConfig || options.project;

  // Auto-discover tsconfig from `lintFilePatterns` (migrated from `@angular-eslint` / `@nx/eslint`)
  if (!tsConfig && Array.isArray(options.lintFilePatterns)) {
    tsConfig = inferTsConfigFromLintPatterns(workspaceRoot, options.lintFilePatterns);
  }

  // In Nx / Architect contexts, auto-discover the project's tsconfig if not explicitly provided
  const projectName = context.projectName || context.target?.project;
  if (!tsConfig && projectName) {
    const projCfg =
      context.projectsConfigurations?.projects?.[projectName] ||
      (typeof context.getProjectMetadata === 'function'
        ? await context.getProjectMetadata(projectName).catch(() => null)
        : null);
    const projRoot = projCfg?.root ?? '';
    if (typeof projRoot === 'string') {
      for (const cand of ['tsconfig.app.json', 'tsconfig.lib.json', 'tsconfig.json']) {
        const rel = projRoot ? path.posix.join(projRoot, cand) : cand;
        if (fs.existsSync(path.resolve(workspaceRoot, rel))) {
          tsConfig = rel;
          break;
        }
      }
    }
  }

  const report = lintAngularProject({
    workspaceRoot,
    project: tsConfig,
    fix: options.fix,
    quiet: options.quiet,
    maxWarnings: options.maxWarnings,
    rules: options.rules,
  });

  const formatted = formatLintReport(report, options.format || 'stylish');

  if (options.outputFile) {
    const outPath = path.resolve(workspaceRoot, options.outputFile);
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    fs.writeFileSync(outPath, `${formatted}\n`, 'utf8');
  }

  if (!options.silent) {
    if (context.logger?.info) {
      context.logger.info(formatted);
    } else {
      console.log(formatted);
    }
  }

  if (options.force) {
    return { success: true, report };
  }

  const exceededWarnings =
    typeof options.maxWarnings === 'number' && report.warningCount > options.maxWarnings;
  return {
    success: report.errorCount === 0 && !exceededWarnings,
    report,
  };
}
