#!/usr/bin/env node

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { PLATFORM_TARGETS } from './platform-targets.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const IS_WIN = process.platform === 'win32';

function parseArgs(argv) {
  let dryRun = false;
  let tag = 'latest';
  let provenance = Boolean(process.env.GITHUB_ACTIONS);
  let allowPartialTargets = false;

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--dry-run') dryRun = true;
    else if (a === '--allow-partial-targets') allowPartialTargets = true;
    else if (a === '--provenance') provenance = true;
    else if (a === '--no-provenance') provenance = false;
    else if (a === '--tag' && argv[i + 1]) tag = argv[++i];
    else if (a.startsWith('--tag=')) tag = a.slice('--tag='.length);
  }
  return { dryRun, tag, provenance, allowPartialTargets };
}

function publishPackageDir(pkgDir, { dryRun, tag, provenance }) {
  const pkgJson = JSON.parse(fs.readFileSync(path.join(pkgDir, 'package.json'), 'utf8'));
  const args = ['publish', '--access', 'public', '--tag', tag];
  if (dryRun) {
    args.push('--dry-run');
  } else if (provenance) {
    args.push('--provenance');
  }

  console.log(`\n=== Publishing ${pkgJson.name}@${pkgJson.version} (${dryRun ? 'dry-run' : 'live'}) ===`);
  const res = spawnSync(IS_WIN ? 'npm.cmd' : 'npm', args, {
    cwd: pkgDir,
    stdio: 'inherit',
    shell: IS_WIN,
  });
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }
}

function main() {
  const opts = parseArgs(process.argv.slice(2));

  // 1. Verify all 8 platform `.node` binaries are staged (unless `--allow-partial-targets` is set)
  const readyTargets = [];
  const missingTargets = [];
  for (const t of PLATFORM_TARGETS) {
    const nodePath = path.join(REPO_ROOT, 'npm', t.npmDir, t.nodeFile);
    if (fs.existsSync(nodePath)) {
      readyTargets.push(t);
    } else {
      missingTargets.push(t);
    }
  }

  if (missingTargets.length > 0 && !opts.allowPartialTargets) {
    console.error(
      `error: Missing prebuilt .node binaries for [${missingTargets.map((t) => t.pkgName).join(', ')}].\n` +
        `Publish via GitHub Actions (.github/workflows/release.yml) to build all 8 OS/CPU targets, ` +
        `or pass --allow-partial-targets for local testing.`,
    );
    process.exit(1);
  }

  // 2. Publish in strict topological order:
  //    Step A: Platform binary packages (`@ngrs/darwin-arm64`, `@ngrs/linux-x64-gnu`, `@ngrs/win32-x64`, ...)
  for (const t of readyTargets) {
    publishPackageDir(path.join(REPO_ROOT, 'npm', t.npmDir), opts);
  }

  //    Step B: Core JS/N-API packages in dependency order
  for (const relDir of ['napi', 'packages/vite', 'packages/build', 'packages/nx']) {
    publishPackageDir(path.join(REPO_ROOT, relDir), opts);
  }

  console.log(
    `\nSuccessfully ${opts.dryRun ? 'validated (dry-run)' : 'published'} ${readyTargets.length + 4} @ngrs/* packages!`,
  );
}

main();
