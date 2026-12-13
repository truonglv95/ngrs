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
  let otp = process.env.NPM_CONFIG_OTP || '';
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
    else if (a === '--otp' && argv[i + 1]) otp = argv[++i];
    else if (a.startsWith('--otp=')) otp = a.slice('--otp='.length);
  }
  return { dryRun, tag, otp, provenance, allowPartialTargets };
}

async function isVersionAlreadyPublished(pkgName, version) {
  try {
    const res = await fetch(
      `https://registry.npmjs.org/${encodeURIComponent(pkgName)}/${encodeURIComponent(version)}`,
      { headers: { Accept: 'application/json' } },
    );
    return res.status === 200;
  } catch {
    return false;
  }
}

async function publishPackageDir(pkgDir, { dryRun, tag, otp, provenance }) {
  const pkgJson = JSON.parse(fs.readFileSync(path.join(pkgDir, 'package.json'), 'utf8'));

  if (!dryRun && (await isVersionAlreadyPublished(pkgJson.name, pkgJson.version))) {
    console.log(`\n[skip] ${pkgJson.name}@${pkgJson.version} is already live on registry.npmjs.org`);
    return 'skipped';
  }

  const args = ['publish', '--access', 'public', '--tag', tag];
  if (dryRun) {
    args.push('--dry-run');
  } else {
    if (provenance) args.push('--provenance');
    if (otp) args.push(`--otp=${otp}`);
  }

  console.log(`\n=== Publishing ${pkgJson.name}@${pkgJson.version} (${dryRun ? 'dry-run' : 'live'}) ===`);
  const runNpmPublish = (publishArgs) => {
    const res = spawnSync(IS_WIN ? 'npm.cmd' : 'npm', publishArgs, {
      cwd: pkgDir,
      encoding: 'utf8',
      shell: IS_WIN,
    });
    if (res.stdout) process.stdout.write(res.stdout);
    if (res.stderr) process.stderr.write(res.stderr);
    return res;
  };

  let res = runNpmPublish(args);
  if (res.status !== 0 && !dryRun) {
    if (await isVersionAlreadyPublished(pkgJson.name, pkgJson.version)) {
      console.log(`\n[skip] ${pkgJson.name}@${pkgJson.version} became live concurrently on registry.npmjs.org`);
      return 'skipped';
    }
    const combined = `${res.stdout || ''}\n${res.stderr || ''}`;
    if (provenance && /TLOG_CREATE_ENTRY_ERROR|already exists in the transparency log/i.test(combined)) {
      console.warn(`\n[retry] Sigstore Rekor returned 409 for ${pkgJson.name}@${pkgJson.version}; retrying publish without --provenance...`);
      const fallbackArgs = args.filter((a) => a !== '--provenance');
      res = runNpmPublish(fallbackArgs);
    }
  }
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }
  return 'published';
}

async function main() {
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

  let publishedCount = 0;
  let skippedCount = 0;

  // 2. Publish in strict topological order:
  //    Step A: Platform binary packages (`@ngrs/darwin-arm64`, `@ngrs/linux-x64-gnu`, `@ngrs/win32-x64`, ...)
  for (const t of readyTargets) {
    const status = await publishPackageDir(path.join(REPO_ROOT, 'npm', t.npmDir), opts);
    if (status === 'skipped') skippedCount++;
    else publishedCount++;
  }

  //    Step B: Core JS/Compiler packages in dependency order
  for (const relDir of [
    'napi',
    'packages/language-server',
    'packages/lint',
    'packages/bun',
    'packages/vite',
    'packages/build',
    'packages/create-ngrs',
    'packages/nx',
    'packages/module-federation',
  ]) {
    const status = await publishPackageDir(path.join(REPO_ROOT, relDir), opts);
    if (status === 'skipped') skippedCount++;
    else publishedCount++;
  }

  console.log(
    `\nSuccessfully ${opts.dryRun ? 'validated (dry-run)' : 'completed'} @ngrs/* release: ${publishedCount} published, ${skippedCount} already live!`,
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
