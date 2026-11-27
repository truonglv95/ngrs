#!/usr/bin/env node

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, readdir, readFile, stat, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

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
ngrs v${pkgJson.version} — Native Rust Angular Compiler, Ivy Linker & Application Builder CLI

USAGE:
  ngrs init [project] [--dry-run]
  ngrs build [project] [options]
  ngrs serve [project] [options]
  ngrs test [project] [options]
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
