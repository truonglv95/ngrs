#!/usr/bin/env node

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, readdir, readFile, stat, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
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
  ngrs new <project-name> [--ssr] [--zoneless] [--style css|scss] [--skip-install]
  ngrs init [project] [--dry-run]
  ngrs build [project] [options]
  ngrs serve [project] [options]
  ngrs test [project] [options]
  ngrs generate|g <component|service|pipe|directive|guard|interceptor> <name> [options]
  ngrs lint [-p <tsconfig.json>] [--fix] [--format stylish|json] [--max-warnings <n>]
  ngrs migrate <signal-inputs|signal-queries|inject|control-flow|self-closing-tags|all> [--dry-run]
  ngrs lsp [--stdio]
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

function runLspCommand() {
  const napi = localRequire('@ngrs/compiler');
  if (typeof napi.runLspStdio !== 'function') {
    console.error('error: @ngrs/compiler does not expose runLspStdio(). Rebuild or update @ngrs/compiler.');
    return 1;
  }
  return napi.runLspStdio();
}

function runLintCommand(argv) {
  const napi = localRequire('@ngrs/compiler');
  if (typeof napi.lintProject !== 'function') {
    console.error('error: @ngrs/compiler does not expose lintProject(). Rebuild or update @ngrs/compiler.');
    return 1;
  }
  const opts = {
    workspaceRoot: process.cwd(),
    project: undefined,
    fix: false,
    maxWarnings: undefined,
    rules: {},
  };
  let format = 'stylish';
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    } else if (a === '--fix') {
      opts.fix = true;
    } else if ((a === '-p' || a === '--project') && i + 1 < argv.length) {
      opts.project = argv[++i];
    } else if (a === '--format' && i + 1 < argv.length) {
      format = argv[++i];
    } else if (a === '--max-warnings' && i + 1 < argv.length) {
      opts.maxWarnings = Number(argv[++i]);
    } else if (a === '--rule' && i + 1 < argv.length) {
      const raw = argv[++i];
      const eq = raw.indexOf('=');
      if (eq !== -1) {
        opts.rules[raw.slice(0, eq).trim()] = raw.slice(eq + 1).trim();
      }
    }
  }
  const report = napi.lintProject(opts);
  if (format === 'json') {
    process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
  } else {
    let curFile = '';
    for (const d of report.diagnostics || []) {
      if (d.file !== curFile) {
        if (curFile) process.stdout.write('\n');
        process.stdout.write(`${d.file}\n`);
        curFile = d.file;
      }
      process.stdout.write(
        `  ${d.line}:${d.column}  ${String(d.severity).padEnd(7)}  ${d.message}  ${d.rule}\n`,
      );
    }
    if (report.fixedFiles?.length) {
      process.stdout.write(`\nFixed ${report.fixedFiles.length} file(s) automatically.\n`);
    }
    process.stdout.write(
      `\nChecked ${report.checkedFiles} file(s): ${report.errorCount} error(s), ${report.warningCount} warning(s).\n`,
    );
  }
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
    } else if (a === '--format' && i + 1 < argv.length) {
      format = argv[++i];
    } else if (!a.startsWith('-') && !schematic) {
      schematic = a;
    }
  }

  if (!schematic) {
    console.error(
      'error: Missing schematic name. Available: signal-inputs, signal-queries, inject, control-flow, self-closing-tags, all.',
    );
    return 1;
  }

  const report = napi.migrateProject({
    schematic,
    workspaceRoot: process.cwd(),
    project,
    dryRun,
    force,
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
  if (first === 'lint') {
    return runLintCommand(argv.slice(1));
  }
  if (first === 'migrate') {
    return runMigrateCommand(argv.slice(1));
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
