#!/usr/bin/env node
/**
 * Builds or serves the `docs/` Angular 21 SSG site using `@ngrs/build`.
 * Usage:
 *   node docs/scripts/build.mjs          # build + prerender static HTML into docs/dist/docs/browser
 *   node docs/scripts/build.mjs --serve  # start live dev-server with HMR
 */
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DOCS_DIR = path.resolve(__dirname, '..');
const REPO_ROOT = path.resolve(DOCS_DIR, '..');
const BENCH_NM = path.join(REPO_ROOT, 'benchmarks/node_modules');
const DOCS_NM = path.join(DOCS_DIR, 'node_modules');

async function ensureAngularDeps() {
  if (fsSync.existsSync(path.join(DOCS_NM, '@angular/core'))) return;
  if (!fsSync.existsSync(path.join(BENCH_NM, '@angular/core'))) {
    throw new Error(
      'Missing Angular dependencies in benchmarks/node_modules. Run: npm install --prefix benchmarks --no-audit --no-fund --legacy-peer-deps',
    );
  }
  await fs.symlink(
    BENCH_NM,
    DOCS_NM,
    process.platform === 'win32' ? 'junction' : 'dir',
  );
}

async function main() {
  execFileSync(process.execPath, [path.join(__dirname, 'build-docs.mjs')], {
    stdio: 'inherit',
  });
  await ensureAngularDeps();

  const { buildApplication, serveApplication } = await import('../../packages/build/src/index.mjs');
  const isServe = process.argv.includes('--serve');

  if (isServe) {
    for await (const res of serveApplication({
      workspaceRoot: DOCS_DIR,
      project: 'docs',
      port: 4321,
      hmr: true,
    })) {
      if (!res?.success) {
        process.exitCode = 1;
      }
    }
    return;
  }

  const res = (
    await buildApplication({
      workspaceRoot: DOCS_DIR,
      project: 'docs',
      optimization: true,
    }).next()
  ).value;

  if (!res?.success) {
    throw new Error(`Docs build failed: ${JSON.stringify(res)}`);
  }
  console.log('[docs] Cloudflare Pages SSG output ready at: docs/dist/docs/browser');
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
