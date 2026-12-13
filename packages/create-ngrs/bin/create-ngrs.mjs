#!/usr/bin/env node

import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline/promises';
import { fileURLToPath } from 'node:url';
import { detectPackageManager, scaffoldNgrsApp } from '../src/index.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PKG = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'));

const HELP_TEXT = `\
create-ngrs v${PKG.version} — Scaffold a Rust-powered Angular 21+ workspace

USAGE:
  npm create ngrs@latest [project-name] [options]
  bun create ngrs [project-name] [options]
  pnpm create ngrs [project-name] [options]

OPTIONS:
      --ssr               Include Angular SSR & SSG prerendering setup
      --zoneless          Use zoneless Signals change detection (default: true)
      --zone              Include zone.js change detection instead of zoneless
      --bun               Configure native Bun bundler & test runner (@ngrs/bun)
      --style <scss|css>  Stylesheet format (default: "scss")
      --prefix <prefix>   Component selector prefix (default: "app")
      --directory <dir>   Target directory path
      --skip-install      Do not install dependencies automatically
  -g, --skip-git          Do not initialize a git repository
  -d, --dry-run           Preview files that would be created without writing to disk
  -h, --help              Display this help message
  -v, --version           Print version
`;

async function main() {
  const argv = process.argv.slice(2);
  let name = '';
  let directory;
  let style = 'scss';
  let prefix = 'app';
  let ssr = false;
  let zoneless = true;
  let bun = false;
  let skipInstall = false;
  let skipGit = false;
  let dryRun = false;

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      process.stdout.write(HELP_TEXT);
      return 0;
    }
    if (a === '-v' || a === '-V' || a === '--version') {
      process.stdout.write(`${PKG.version}\n`);
      return 0;
    }
    if (a === '--ssr') ssr = true;
    else if (a === '--bun') bun = true;
    else if (a === '--zoneless') zoneless = true;
    else if (a === '--zone') zoneless = false;
    else if (a === '--skip-install') skipInstall = true;
    else if (a === '-g' || a === '--skip-git') skipGit = true;
    else if (a === '-d' || a === '--dry-run') dryRun = true;
    else if (a === '--directory' && i + 1 < argv.length) directory = argv[++i];
    else if (a === '--style' && i + 1 < argv.length) style = argv[++i];
    else if (a === '--prefix' && i + 1 < argv.length) prefix = argv[++i];
    else if (!a.startsWith('-') && !name) name = a;
  }

  if (!name && process.stdin.isTTY && process.stdout.isTTY) {
    const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
    try {
      const ans = await rl.question('✔ Project name (ngrs-app): ');
      name = ans.trim() || 'ngrs-app';
    } finally {
      rl.close();
    }
  }

  const pm = bun ? 'bun' : detectPackageManager();
  const res = await scaffoldNgrsApp({
    name,
    cwd: process.cwd(),
    directory,
    style,
    prefix,
    ssr,
    zoneless,
    bun: bun || pm === 'bun',
    packageManager: pm,
    skipInstall,
    skipGit,
    dryRun,
  });

  for (const f of res.files) {
    process.stdout.write(
      `${res.dryRun ? 'WOULD CREATE' : 'CREATE'} ${path.relative(process.cwd(), f)}\n`,
    );
  }

  if (!res.dryRun) {
    const relDir = path.relative(process.cwd(), res.targetDir) || '.';
    const runCmd = pm === 'npm' ? 'npm run start' : `${pm} start`;
    process.stdout.write(
      `\n✔ Ready! Next steps:\n` +
        (relDir !== '.' ? `  cd ${relDir}\n` : '') +
        (skipInstall ? `  ${pm} install\n` : '') +
        `  ${runCmd}\n`,
    );
  }
  return 0;
}

main().then(
  (code) => {
    process.exitCode = code;
  },
  (err) => {
    console.error(`Error: ${err instanceof Error ? err.message : String(err)}`);
    process.exitCode = 1;
  },
);
