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

async function ensurePrelinkedAngularVendor() {
  const outDir = path.join(DOCS_DIR, 'public/vendor/angular');
  const stampPath = path.join(outDir, '.stamp.json');
  const corePkg = JSON.parse(
    await fs.readFile(path.join(DOCS_NM, '@angular/core/package.json'), 'utf8'),
  );
  const wantStamp = { angularVersion: corePkg.version, format: 'full-aot-v3' };
  try {
    const cur = JSON.parse(await fs.readFile(stampPath, 'utf8'));
    if (cur.angularVersion === wantStamp.angularVersion && cur.format === wantStamp.format) {
      return;
    }
  } catch {}

  const { rolldown } = await import('rolldown');
  const { createRolldownLinkerPlugin } = await import('../../packages/vite/src/index.mjs');

  const entries = {
    core: '@angular/core',
    common: '@angular/common',
    'common-http': '@angular/common/http',
    'platform-browser': '@angular/platform-browser',
    router: '@angular/router',
    forms: '@angular/forms',
    rxjs: 'rxjs',
    'rxjs-operators': 'rxjs/operators',
    tslib: 'tslib',
  };

  await fs.rm(outDir, { recursive: true, force: true });
  await fs.mkdir(outDir, { recursive: true });

  const linkerPlugin = createRolldownLinkerPlugin({
    sourceMapping: false,
    linkerJitMode: false,
    unknownDeclarationVersionHandling: 'ignore',
  });

  for (const [name, pkgSpec] of Object.entries(entries)) {
    const isCore = name === 'core';
    const isRxjs = name === 'rxjs';
    const bundle = await rolldown({
      input: pkgSpec,
      cwd: DOCS_DIR,
      resolve: {
        conditionNames: ['esm2022', 'es2022', 'import', 'module', 'browser', 'default'],
        mainFields: ['esm2022', 'fesm2022', 'module', 'main'],
      },
      external: (id) => {
        if (id === pkgSpec || id.startsWith('.') || path.isAbsolute(id)) return false;
        if (isCore && id.startsWith('@angular/core/primitives/')) return false;
        if (isRxjs && id.startsWith('rxjs/') && id !== 'rxjs/operators') return false;
        return id.startsWith('@angular/') || id === 'rxjs' || id.startsWith('rxjs/') || id === 'tslib';
      },
      plugins: [linkerPlugin],
    });
    await bundle.write({
      file: path.join(outDir, `${name}.mjs`),
      format: 'esm',
      minify: true,
    });
    await bundle.close();
  }

  await fs.writeFile(stampPath, JSON.stringify(wantStamp, null, 2), 'utf8');
  console.log(`[docs] Pre-linked Angular ${corePkg.version} Full-AOT vendor ESM -> docs/public/vendor/angular/`);
}

async function main() {
  execFileSync(process.execPath, [path.join(__dirname, 'build-docs.mjs')], {
    stdio: 'inherit',
  });
  await ensureAngularDeps();
  await ensurePrelinkedAngularVendor();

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
