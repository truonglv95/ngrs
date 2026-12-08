#!/usr/bin/env node

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, readdir, readFile, stat, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse as parseJsonc } from 'jsonc-parser';
import { formatLintReportAsSarif } from '@ngrs/compiler/shared/sarif.mjs';
import { generateAngularArtifact } from '../src/generate.mjs';
import { createNewAngularWorkspace } from '../src/new-workspace.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const localRequire = createRequire(import.meta.url);
const pkgJson = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'));

const BUILD_DELEGATE_COMMANDS = new Set([
  'init',
  'build',
  'b',
  'serve',
  's',
  'dev',
  'test',
  't',
  'extract-i18n',
]);

const HELP_TEXT = `\
ngrs v${pkgJson.version} — Native Rust Angular Compiler, Language Server, Linter, Codemod & Application Builder CLI

USAGE:
  ngrs new <project-name> [--bun] [--ssr] [--zoneless] [--style css|scss] [--skip-install]
  ngrs init [project] [--dry-run]
  ngrs build [project] [--analyze] [options]
  ngrs serve [project] [options]
  ngrs test [project] [options]
  ngrs generate|g <component|service|pipe|directive|guard|interceptor> <name> [options]
  ngrs lint [project] [-p <tsconfig.json>] [--fix] [--quiet] [--format stylish|json|sarif] [--max-warnings <n>]
  ngrs migrate <signal-inputs|signal-outputs|signal-queries|inject|control-flow|self-closing-tags|standalone|unit-test|all> [--dry-run] [--runner vitest|bun]
  ngrs fmt [files-or-dirs...] [--check] [--write] [--print-width <n>] [--tab-width <n>]
  ngrs lsp [--stdio]
  ngrs cache <info|clean|compact> [--namespace <ns>] [--json]
  ngrs compile [-p <tsconfig.json>]
  ngrs xi18n [-p <tsconfig.json>] [--i18nFormat xlf|xlf2|xmb] [--outFile messages.xlf]
  ngrs link <input-file-or-dir> [-o <output-file-or-dir>] [--source-map]
`;

function delegateToNgrsBuild(argv) {
  const scriptPath = path.join(__dirname, 'ngrs-build.mjs');
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [scriptPath, ...argv], {
      stdio: 'inherit',
    });
    child.on('exit', (code) => resolve(code ?? 0));
    child.on('error', (err) => {
      console.error(err.message);
      resolve(1);
    });
  });
}

function formatByteSize(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KiB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MiB`;
}

function runCacheCommand(argv) {
  const napi = localRequire('@ngrs/compiler');
  let action = 'info';
  let namespace;
  let asJson = false;

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    } else if (a === '--json') {
      asJson = true;
    } else if (a === '--format' && i + 1 < argv.length) {
      asJson = argv[++i] === 'json';
    } else if ((a === '-n' || a === '--namespace') && i + 1 < argv.length) {
      namespace = argv[++i];
    } else if (!a.startsWith('-')) {
      action = a;
    }
  }

  const workspaceRoot = process.cwd();

  if (action === 'clean' || action === 'clear') {
    const removedEntries =
      typeof napi.diskCacheClear === 'function'
        ? napi.diskCacheClear(workspaceRoot, namespace || undefined)
        : 0;
    const removedScratch = [];
    if (!namespace) {
      for (const relParent of ['node_modules/.vite', 'node_modules/.cache']) {
        const parentAbs = path.join(workspaceRoot, relParent);
        if (!fs.existsSync(parentAbs)) continue;
        try {
          for (const ent of fs.readdirSync(parentAbs)) {
            if (ent.startsWith('ngrs-')) {
              const target = path.join(parentAbs, ent);
              fs.rmSync(target, { recursive: true, force: true });
              removedScratch.push(path.relative(workspaceRoot, target));
            }
          }
        } catch {}
      }
    }
    if (asJson) {
      process.stdout.write(
        `${JSON.stringify({ action: 'clean', namespace: namespace || null, removedEntries, removedScratch }, null, 2)}\n`,
      );
    } else {
      const scopeLabel = namespace ? `namespace "${namespace}"` : 'all namespaces';
      process.stdout.write(
        `Cleared ${removedEntries} cache entr${removedEntries === 1 ? 'y' : 'ies'} (${scopeLabel}).\n`,
      );
      for (const s of removedScratch) {
        process.stdout.write(`Removed scratch cache ${s}\n`);
      }
    }
    return 0;
  }

  if (action === 'compact') {
    const stats =
      typeof napi.diskCacheCompact === 'function'
        ? napi.diskCacheCompact(workspaceRoot)
        : napi.diskCacheStats(workspaceRoot);
    if (asJson) {
      process.stdout.write(`${JSON.stringify(stats, null, 2)}\n`);
    } else {
      process.stdout.write(
        `Compacted ${stats.filePath}: ${stats.entryCount} entries, ${formatByteSize(stats.fileSizeBytes)} on disk.\n`,
      );
    }
    return 0;
  }

  if (action !== 'info' && action !== 'stats' && action !== 'status') {
    console.error(`error: Unknown cache subcommand "${action}". Expected info, clean, or compact.`);
    return 1;
  }

  const stats = napi.diskCacheStats(workspaceRoot);
  if (asJson) {
    process.stdout.write(`${JSON.stringify(stats, null, 2)}\n`);
    return 0;
  }

  const lines = [
    `Cache file:  ${stats.filePath}`,
    `Entries:     ${stats.entryCount}`,
    `Disk size:   ${formatByteSize(stats.fileSizeBytes)}`,
  ];
  if (typeof stats.liveBytes === 'number') {
    lines.push(`Live bytes:  ${formatByteSize(stats.liveBytes)}`);
    lines.push(`Dead bytes:  ${formatByteSize(stats.deadBytes || 0)}`);
  }
  if (typeof stats.maxBytes === 'number' && stats.maxBytes > 0) {
    lines.push(`Max budget:  ${formatByteSize(stats.maxBytes)}`);
  }
  if (Array.isArray(stats.namespaces) && stats.namespaces.length > 0) {
    lines.push('Namespaces:');
    for (const ns of stats.namespaces) {
      lines.push(
        `  ${String(ns.namespace).padEnd(14)} ${String(ns.entryCount).padStart(6)} entries  (${formatByteSize(ns.liveBytes)})`,
      );
    }
  }
  process.stdout.write(`${lines.join('\n')}\n`);
  return 0;
}

function runLspCommand() {
  const napi = localRequire('@ngrs/compiler');
  if (typeof napi.runLspStdio !== 'function') {
    console.error('error: @ngrs/compiler does not expose runLspStdio(). Rebuild or update @ngrs/compiler.');
    return 1;
  }
  return napi.runLspStdio();
}

function resolveLintWorkspaceTarget(workspaceRoot, requestedProject) {
  for (const cfgName of ['angular.json', 'workspace.json']) {
    const cfgPath = path.join(workspaceRoot, cfgName);
    if (!fs.existsSync(cfgPath)) continue;
    try {
      const parsed = parseJsonc(fs.readFileSync(cfgPath, 'utf8'), [], { allowTrailingComma: true });
      const projects = parsed?.projects || {};
      const names = Object.keys(projects);
      const chosenName =
        requestedProject && projects[requestedProject]
          ? requestedProject
          : !requestedProject && names.length > 0
            ? parsed.defaultProject && projects[parsed.defaultProject]
              ? parsed.defaultProject
              : names[0]
            : null;
      if (!chosenName) continue;
      const proj = projects[chosenName];
      const lintOpts = proj?.architect?.lint?.options || proj?.targets?.lint?.options || {};
      let tsConfig = lintOpts.tsConfig || lintOpts.project;
      if (!tsConfig && typeof proj?.root === 'string') {
        for (const cand of ['tsconfig.app.json', 'tsconfig.lib.json', 'tsconfig.json']) {
          const rel = proj.root ? path.posix.join(proj.root, cand) : cand;
          if (fs.existsSync(path.resolve(workspaceRoot, rel))) {
            tsConfig = rel;
            break;
          }
        }
      }
      return { tsConfig, lintOpts };
    } catch {}
  }
  return null;
}

function formatCliSarif(report) {
  return formatLintReportAsSarif(report, pkgJson.version);
}

function runLintCommand(argv) {
  const napi = localRequire('@ngrs/compiler');
  if (typeof napi.lintProject !== 'function') {
    console.error('error: @ngrs/compiler does not expose lintProject(). Rebuild or update @ngrs/compiler.');
    return 1;
  }
  const workspaceRoot = process.cwd();
  const opts = {
    workspaceRoot,
    project: undefined,
    fix: false,
    maxWarnings: undefined,
    rules: {},
  };
  let positionalProject = '';
  let quiet = false;
  let outputFile = '';
  let format = 'stylish';

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    } else if (a === '--fix') {
      opts.fix = true;
    } else if (a === '--no-cache') {
      opts.cache = false;
    } else if (a === '--cache') {
      opts.cache = true;
    } else if (a === '--quiet') {
      quiet = true;
    } else if ((a === '-p' || a === '--project') && i + 1 < argv.length) {
      opts.project = argv[++i];
    } else if (a === '--format' && i + 1 < argv.length) {
      format = argv[++i];
    } else if ((a === '-o' || a === '--output-file') && i + 1 < argv.length) {
      outputFile = argv[++i];
    } else if (a === '--max-warnings' && i + 1 < argv.length) {
      opts.maxWarnings = Number(argv[++i]);
    } else if (a === '--rule' && i + 1 < argv.length) {
      const raw = argv[++i];
      const eq = raw.indexOf('=');
      if (eq !== -1) {
        opts.rules[raw.slice(0, eq).trim()] = raw.slice(eq + 1).trim();
      }
    } else if (!a.startsWith('-') && !positionalProject) {
      positionalProject = a;
    }
  }

  if (!opts.project) {
    if (
      positionalProject &&
      (positionalProject.endsWith('.json') || fs.existsSync(path.resolve(workspaceRoot, positionalProject, 'tsconfig.json')))
    ) {
      opts.project = positionalProject;
    } else {
      const wsLint = resolveLintWorkspaceTarget(workspaceRoot, positionalProject || undefined);
      if (wsLint) {
        if (wsLint.tsConfig) opts.project = wsLint.tsConfig;
        if (opts.maxWarnings === undefined && typeof wsLint.lintOpts?.maxWarnings === 'number') {
          opts.maxWarnings = wsLint.lintOpts.maxWarnings;
        }
        if (wsLint.lintOpts?.rules && typeof wsLint.lintOpts.rules === 'object') {
          opts.rules = { ...wsLint.lintOpts.rules, ...opts.rules };
        }
        if (!quiet && wsLint.lintOpts?.quiet) quiet = true;
        if (!outputFile && wsLint.lintOpts?.outputFile) outputFile = wsLint.lintOpts.outputFile;
        if (format === 'stylish' && wsLint.lintOpts?.format) format = wsLint.lintOpts.format;
      }
    }
  }

  let report = napi.lintProject(opts);
  if (quiet) {
    report = {
      ...report,
      diagnostics: (report.diagnostics || []).filter(
        (d) => String(d.severity).toLowerCase() === 'error',
      ),
      warningCount: 0,
    };
  }

  let outText = '';
  if (format === 'json') {
    outText = JSON.stringify(report, null, 2);
  } else if (format === 'sarif') {
    outText = formatCliSarif(report);
  } else {
    const lines = [];
    let curFile = '';
    for (const d of report.diagnostics || []) {
      if (d.file !== curFile) {
        if (curFile) lines.push('');
        lines.push(d.file);
        curFile = d.file;
      }
      lines.push(`  ${d.line}:${d.column}  ${String(d.severity).padEnd(7)}  ${d.message}  ${d.rule}`);
    }
    if (report.fixedFiles?.length) {
      lines.push(`\nFixed ${report.fixedFiles.length} file(s) automatically.`);
    }
    lines.push(
      `\nChecked ${report.checkedFiles} file(s): ${report.errorCount} error(s), ${report.warningCount} warning(s).`,
    );
    outText = lines.join('\n');
  }

  if (outputFile) {
    const absOut = path.resolve(workspaceRoot, outputFile);
    fs.mkdirSync(path.dirname(absOut), { recursive: true });
    fs.writeFileSync(absOut, `${outText}\n`, 'utf8');
  }
  process.stdout.write(`${outText}\n`);
  if (report.errorCount > 0) return 1;
  if (typeof opts.maxWarnings === 'number' && report.warningCount > opts.maxWarnings) return 1;
  return 0;
}

function runMigrateCommand(argv) {
  const napi = localRequire('@ngrs/compiler');
  if (typeof napi.migrateProject !== 'function') {
    console.error('error: @ngrs/compiler does not expose migrateProject(). Rebuild or update @ngrs/compiler.');
    return 1;
  }
  let schematic = '';
  let project;
  let dryRun = false;
  let force = false;
  let format = 'text';
  let runner;

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    } else if (a === '-d' || a === '--dry-run') {
      dryRun = true;
    } else if (a === '--force') {
      force = true;
    } else if ((a === '-p' || a === '--project') && i + 1 < argv.length) {
      project = argv[++i];
    } else if (a === '--runner' && i + 1 < argv.length) {
      runner = argv[++i];
    } else if (a.startsWith('--runner=')) {
      runner = a.slice('--runner='.length);
    } else if (a === '--format' && i + 1 < argv.length) {
      format = argv[++i];
    } else if (!a.startsWith('-') && !schematic) {
      schematic = a;
    }
  }

  if (!schematic) {
    console.error(
      'error: Missing schematic name. Available: signal-inputs, signal-outputs, signal-queries, inject, control-flow, self-closing-tags, standalone, unit-test, all.',
    );
    return 1;
  }

  const report = napi.migrateProject({
    schematic,
    workspaceRoot: process.cwd(),
    project,
    dryRun,
    force,
    runner,
  });

  if (format === 'json') {
    process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
  } else {
    for (const f of report.modifiedFiles || []) {
      process.stdout.write(
        `${report.dryRun ? 'WOULD UPDATE' : 'UPDATE'} ${f.file} (${f.editsApplied} edit(s))\n`,
      );
    }
    process.stdout.write(
      `\nMigration '${report.schematic}'${report.dryRun ? ' (dry-run)' : ''} complete: ${report.modifiedFiles.length} file(s), ${report.totalEdits} total edit(s).\n`,
    );
  }
  return 0;
}

function runFmtCommand(argv) {
  const napi = localRequire('@ngrs/compiler');
  if (typeof napi.formatWorkspace !== 'function') {
    console.error(
      'error: @ngrs/compiler does not expose formatWorkspace(). Rebuild or update @ngrs/compiler.',
    );
    return 1;
  }
  let checkOnly = false;
  let printWidth;
  let tabWidth;
  let useTabs = false;
  let singleAttributePerLine = false;
  const targets = [];

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(
        `ngrs fmt — Native Rust Angular HTML & Control-Flow Template Formatter\n\nUsage:\n  ngrs fmt [files-or-dirs...] [--check] [--write] [--print-width <n>] [--tab-width <n>] [--use-tabs] [--single-attribute-per-line]\n`,
      );
      return 0;
    } else if (a === '--check' || a === '-c') {
      checkOnly = true;
    } else if (a === '--write' || a === '-w') {
      checkOnly = false;
    } else if (a === '--use-tabs') {
      useTabs = true;
    } else if (a === '--single-attribute-per-line') {
      singleAttributePerLine = true;
    } else if (a === '--print-width' && i + 1 < argv.length) {
      printWidth = Number(argv[++i]) || 100;
    } else if (a.startsWith('--print-width=')) {
      printWidth = Number(a.slice('--print-width='.length)) || 100;
    } else if (a === '--tab-width' && i + 1 < argv.length) {
      tabWidth = Number(argv[++i]) || 2;
    } else if (a.startsWith('--tab-width=')) {
      tabWidth = Number(a.slice('--tab-width='.length)) || 2;
    } else if (!a.startsWith('-')) {
      targets.push(a);
    }
  }

  const report = napi.formatWorkspace({
    targets,
    checkOnly,
    printWidth,
    tabWidth,
    useTabs,
    singleAttributePerLine,
  });

  if (checkOnly) {
    if ((report.changedFiles || []).length === 0) {
      process.stdout.write(
        `All ${report.checkedFiles} Angular template file(s) are properly formatted.\n`,
      );
      return 0;
    }
    for (const f of report.changedFiles) {
      process.stderr.write(`[warn] ${f}\n`);
    }
    process.stderr.write(
      `Found ${report.changedFiles.length} unformatted file(s) out of ${report.checkedFiles} checked. Run \`ngrs fmt\` to fix.\n`,
    );
    return 1;
  }

  process.stdout.write(
    `Formatted ${(report.changedFiles || []).length} file(s) (${report.checkedFiles} checked).\n`,
  );
  return 0;
}

async function runGenerateCommand(argv) {
  let schematic = '';
  let name = '';
  let project;
  let prefix;
  let style;
  let inlineTemplate = false;
  let inlineStyle = false;
  let skipTests = false;
  let flat = false;
  let changeDetection = 'OnPush';
  let dryRun = false;

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    } else if (a === '-d' || a === '--dry-run') {
      dryRun = true;
    } else if (a === '--inline-template' || a === '-t') {
      inlineTemplate = true;
    } else if (a === '--inline-style' || a === '-s') {
      inlineStyle = true;
    } else if (a === '--skip-tests') {
      skipTests = true;
    } else if (a === '--flat') {
      flat = true;
    } else if (a === '--project' && i + 1 < argv.length) {
      project = argv[++i];
    } else if (a === '--prefix' && i + 1 < argv.length) {
      prefix = argv[++i];
    } else if (a === '--style' && i + 1 < argv.length) {
      style = argv[++i];
    } else if ((a === '--change-detection' || a === '-c') && i + 1 < argv.length) {
      changeDetection = argv[++i];
    } else if (!a.startsWith('-')) {
      if (!schematic) schematic = a;
      else if (!name) name = a;
    }
  }

  const res = await generateAngularArtifact({
    schematic,
    name,
    workspaceRoot: process.cwd(),
    project,
    prefix,
    style,
    inlineTemplate,
    inlineStyle,
    skipTests,
    flat,
    changeDetection,
    dryRun,
    rawArgs: argv,
  });

  if (!res.delegated) {
    for (const f of res.files) {
      const rel = path.relative(process.cwd(), f);
      process.stdout.write(`${res.dryRun ? 'WOULD CREATE' : 'CREATE'} ${rel}\n`);
    }
  }
  return res.exitCode;
}

async function runLinkCommand(argv) {
  const napi = localRequire('@ngrs/compiler');
  let inputTarget = null;
  let outputTarget = null;
  let sourceMapping = false;

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '-h' || arg === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    }
    if (arg === '--source-map' || arg === '--sourceMap') {
      sourceMapping = true;
    } else if (arg === '-o' || arg === '--output') {
      outputTarget = argv[++i];
    } else if (!arg.startsWith('-') && !inputTarget) {
      inputTarget = arg;
    }
  }

  if (!inputTarget) {
    console.error('error: Missing input file or directory for `ngrs link`.');
    return 1;
  }

  const absIn = path.resolve(process.cwd(), inputTarget);
  const absOut = outputTarget ? path.resolve(process.cwd(), outputTarget) : absIn;
  const st = await stat(absIn);

  async function processSingleFile(srcFile, dstFile) {
    const code = await readFile(srcFile, 'utf8');
    if (!napi.needsLinking(srcFile, code) && !code.includes('\\u0275')) {
      if (srcFile !== dstFile) {
        await mkdir(path.dirname(dstFile), { recursive: true });
        await writeFile(dstFile, code, 'utf8');
      }
      return false;
    }
    const res = napi.linkFile(srcFile, code, { sourceMapping });
    await mkdir(path.dirname(dstFile), { recursive: true });
    await writeFile(dstFile, res.code, 'utf8');
    if (sourceMapping && res.sourceMap) {
      await writeFile(`${dstFile}.map`, res.sourceMap, 'utf8');
    }
    return res.linked;
  }

  if (st.isFile()) {
    await processSingleFile(absIn, absOut);
    return 0;
  }

  async function walkDir(currIn, currOut) {
    const entries = await readdir(currIn, { withFileTypes: true });
    for (const ent of entries) {
      const nextIn = path.join(currIn, ent.name);
      const nextOut = path.join(currOut, ent.name);
      if (ent.isDirectory()) {
        await walkDir(nextIn, nextOut);
      } else if (ent.isFile() && /\.[cm]?js$/.test(ent.name)) {
        await processSingleFile(nextIn, nextOut);
      }
    }
  }
  await walkDir(absIn, absOut);
  return 0;
}

async function runCompileOrXi18n(mode, argv) {
  const napi = localRequire('@ngrs/compiler');
  let project = 'tsconfig.json';
  let format = 'xlf';
  let locale;
  let outFile;
  let outputPath;

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '-p' || arg === '--project') {
      project = argv[++i];
    } else if (arg === '--i18nFormat' || arg === '--format') {
      format = argv[++i];
    } else if (arg === '--locale') {
      locale = argv[++i];
    } else if (arg === '--outFile' || arg === '--out-file') {
      outFile = argv[++i];
    } else if (arg === '--outputPath' || arg === '--output-path') {
      outputPath = argv[++i];
    } else if (!arg.startsWith('-') && project === 'tsconfig.json') {
      project = arg;
    }
  }

  const absProject = path.resolve(process.cwd(), project);
  const resolvedTsconfig =
    fs.existsSync(absProject) && fs.statSync(absProject).isDirectory()
      ? path.join(absProject, 'tsconfig.json')
      : absProject;

  if (mode === 'xi18n') {
    const res = napi.extractI18nForProject(resolvedTsconfig, {
      format,
      locale,
      outputPath,
      outFile,
    });
    for (const d of res.diagnostics || []) {
      console.error(`${d.category}: ${d.message}`);
    }
    return res.exitCode ?? 0;
  }

  const res = napi.compileProjectOnDisk(resolvedTsconfig);
  for (const d of res.diagnostics || []) {
    console.error(`${d.file ? `${d.file}:${d.line || 1}:${d.column || 1} - ` : ''}${d.category}: ${d.message}`);
  }
  return res.exitCode ?? 0;
}

async function main() {
  const argv = process.argv.slice(2);
  const first = argv[0];

  if (!first || first === '-h' || first === '--help' || first === 'help') {
    process.stdout.write(HELP_TEXT);
    return 0;
  }
  if (first === '-v' || first === '-V' || first === '--version' || first === 'version') {
    process.stdout.write(`ngrs ${pkgJson.version}\n`);
    return 0;
  }
  if (BUILD_DELEGATE_COMMANDS.has(first)) {
    return delegateToNgrsBuild(argv);
  }
  if (first === 'new' || first === 'n') {
    let name = '';
    let directory;
    let style = 'css';
    let prefix = 'app';
    let ssr = false;
    let zoneless = false;
    let bun = false;
    let skipInstall = false;
    let skipGit = false;
    let dryRun = false;
    const rest = argv.slice(1);
    for (let i = 0; i < rest.length; i++) {
      const a = rest[i];
      if (a === '-h' || a === '--help') {
        process.stdout.write(HELP_TEXT);
        return 0;
      } else if (a === '--ssr') ssr = true;
      else if (a === '--bun') bun = true;
      else if (a === '--zoneless' || a === '--experimental-zoneless') zoneless = true;
      else if (a === '--skip-install') skipInstall = true;
      else if (a === '--skip-git' || a === '-g') skipGit = true;
      else if (a === '-d' || a === '--dry-run') dryRun = true;
      else if (a === '--directory' && i + 1 < rest.length) directory = rest[++i];
      else if (a === '--style' && i + 1 < rest.length) style = rest[++i];
      else if (a === '--prefix' && i + 1 < rest.length) prefix = rest[++i];
      else if (!a.startsWith('-') && !name) name = a;
    }
    const res = await createNewAngularWorkspace({
      name,
      cwd: process.cwd(),
      directory,
      style,
      prefix,
      ssr,
      zoneless,
      bun,
      skipInstall,
      skipGit,
      dryRun,
    });
    for (const f of res.files) {
      process.stdout.write(
        `${res.dryRun ? 'WOULD CREATE' : 'CREATE'} ${path.relative(process.cwd(), f)}\n`,
      );
    }
    return 0;
  }
  if (first === 'lsp') {
    return runLspCommand();
  }
  if (first === 'cache') {
    return runCacheCommand(argv.slice(1));
  }
  if (first === 'lint') {
    return runLintCommand(argv.slice(1));
  }
  if (first === 'migrate') {
    return runMigrateCommand(argv.slice(1));
  }
  if (first === 'fmt' || first === 'format') {
    return runFmtCommand(argv.slice(1));
  }
  if (first === 'generate' || first === 'g') {
    return runGenerateCommand(argv.slice(1));
  }
  if (first === 'link') {
    return runLinkCommand(argv.slice(1));
  }
  if (first === 'xi18n') {
    return runCompileOrXi18n('xi18n', argv.slice(1));
  }
  if (first === 'compile') {
    return runCompileOrXi18n('compile', argv.slice(1));
  }
  return runCompileOrXi18n('compile', argv);
}

main()
  .then((code) => {
    process.exitCode = code;
  })
  .catch((err) => {
    console.error(err instanceof Error ? err.message : String(err));
    process.exitCode = 1;
  });
