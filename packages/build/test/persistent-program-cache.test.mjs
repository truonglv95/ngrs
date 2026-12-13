import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { inlineExternalFontsInHtml } from '../src/index-html.mjs';

const require = createRequire(import.meta.url);
const {
  NgrsProgram,
  diskCacheGet,
  diskCacheSet,
  diskCacheSetBatch,
  diskCacheStats,
} = require('@ngrs/compiler');

async function createTempAngularProject() {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-persistent-cache-'));
  await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });

  await fs.writeFile(
    path.join(tmpDir, 'package.json'),
    JSON.stringify({ name: 'cache-fixture', private: true }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/package.json'),
    JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: './index.d.ts' }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
    `
export declare function Component(opts: {
  selector?: string;
  standalone?: boolean;
  template?: string;
  templateUrl?: string;
  styleUrl?: string;
  styleUrls?: string[];
  styles?: string[];
  imports?: any[];
}): ClassDecorator;
export declare function signal<T>(initial: T): () => T;
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'tsconfig.app.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        strict: true,
        experimentalDecorators: true,
        skipLibCheck: true,
      },
      include: ['src/**/*.ts'],
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/app/_tokens.scss'),
    `$brand: #0ea5e9;\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/app/app.scss'),
    `@use './tokens' as t;\n.hero { color: t.$brand; }\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/app/app.html'),
    `<section class="hero"><h1>Hello {{ title }}</h1></section>\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/app/app.ts'),
    `import { Component } from '@angular/core';

@Component({
  selector: 'app-root',
  standalone: true,
  templateUrl: './app.html',
  styleUrl: './app.scss',
})
export class AppComponent {
  title = 'WarmCacheV1';
}
`,
    'utf8',
  );

  return tmpDir;
}

test('single-file ngrs-cache.bin consolidates namespaces and persists NgrsProgram across restarts with mtime healing, resource/partial invalidation, and live HMR hydration', async () => {
  const tmpDir = await createTempAngularProject();
  try {
    const tsconfig = path.join(tmpDir, 'tsconfig.app.json');
    const appTs = path.join(tmpDir, 'src/app/app.ts');
    const appHtml = path.join(tmpDir, 'src/app/app.html');
    const partialScss = path.join(tmpDir, 'src/app/_tokens.scss');
    const appScss = path.join(tmpDir, 'src/app/app.scss');
    const opts = {
      workspaceRoot: tmpDir,
      hmr: true,
      sourceMap: true,
      deferTypecheck: true,
      inlineStyleLanguage: 'scss',
    };

    // 1. Cold open -> compiles and persists program + sass into `.angular/cache/ngrs-cache.bin`
    const cold = await NgrsProgram.openAsync(tsconfig, opts);
    assert.equal(cold.isRestoredFromDiskCache(), false);
    cold.startDeferredTypecheck();
    const coldDiags = await cold.finishDeferredTypecheckAsync();
    assert.deepEqual(coldDiags, []);

    const coldJs = cold.getEmittedJs(appTs);
    assert.equal(typeof coldJs, 'string');
    assert.equal(coldJs.includes('WarmCacheV1'), true);
    assert.equal(coldJs.includes('#0ea5e9'), true);
    const coldResources = cold.getAllResources();
    const coldHmrIds = cold.getHmrIdsForFile(appTs);
    assert.equal(coldHmrIds.length, 1);
    const coldCss = cold.getCompiledStyleCss(appScss);
    assert.equal(coldCss?.includes('#0ea5e9'), true);
    const coldPartials = cold.getSassPartialsForStyle(appScss);
    assert.equal(coldPartials.length, 1);

    // Also write linker & font entries to verify everything shares ONE `ngrs-cache.bin` file
    diskCacheSetBatch(path.join(tmpDir, '.angular/cache/ngrs-linker'), 'linker', [
      { key: 'a.js', value: 'export const a = 1;' },
      { key: 'b.js', value: 'export const b = 2;' },
    ]);
    await inlineExternalFontsInHtml(
      `<!doctype html><html><head><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Roboto"></head><body></body></html>`,
      {
        cacheDir: path.join(tmpDir, '.angular/cache/ngrs-fonts'),
        minify: true,
        fetchImpl: async () => ({
          ok: true,
          status: 200,
          async text() {
            return `@font-face { font-family: 'Roboto'; src: url(https://fonts.gstatic.com/r.woff2) format('woff2'); }`;
          },
        }),
      },
    );

    const cacheDirEntries = await fs.readdir(path.join(tmpDir, '.angular/cache'));
    assert.deepEqual(
      cacheDirEntries,
      ['ngrs-cache.bin'],
      `expected strictly 1 file in .angular/cache, got: ${cacheDirEntries.join(', ')}`,
    );
    assert.equal(diskCacheGet(tmpDir, 'linker', 'a.js'), 'export const a = 1;');
    assert.equal(diskCacheStats(tmpDir).entryCount >= 4, true);

    // 2. Warm restart -> hits `.angular/cache/ngrs-cache.bin` directly!
    const warm = await NgrsProgram.openAsync(tsconfig, opts);
    assert.equal(warm.isRestoredFromDiskCache(), true);
    warm.startDeferredTypecheck();
    const warmDiags = await warm.finishDeferredTypecheckAsync();
    assert.deepEqual(warmDiags, []);
    assert.equal(warm.getEmittedJs(appTs), coldJs);
    assert.deepEqual(warm.getAllResources(), coldResources);
    assert.deepEqual(warm.getHmrIdsForFile(appTs), coldHmrIds);
    assert.equal(warm.getCompiledStyleCss(appScss), coldCss);
    assert.deepEqual(warm.getSassPartialsForStyle(appScss), coldPartials);
    assert.equal(warm.getOwnersForResource(appHtml).length, 1);

    // 3. Touch `app.ts` & `app.html` (`mtime` changes, content identical) -> heals via 128-bit hash!
    const future = new Date(Date.now() + 10_000);
    await fs.utimes(appTs, future, future);
    await fs.utimes(appHtml, future, future);
    const healed = NgrsProgram.open(tsconfig, opts);
    assert.equal(healed.isRestoredFromDiskCache(), true);
    assert.equal(healed.getEmittedJs(appTs), coldJs);

    // 4. Live `rebuild()` + `getHmrUpdateModule()` on a warm-restored program hydrates seamlessly!
    await fs.writeFile(
      appHtml,
      `<section class="hero"><h1>Hello Updated {{ title }}</h1></section>\n`,
      'utf8',
    );
    const rebuildRes = warm.rebuild([appHtml]);
    assert.equal(rebuildRes.exitCode, 0);
    const hmrMod = warm.getHmrUpdateModule(coldHmrIds[0]);
    assert.equal(typeof hmrMod, 'string');
    assert.equal(hmrMod.includes('Hello Updated'), true);

    // 5. Modifying an imported Sass partial (`_tokens.scss`) while stopped invalidates snapshot!
    await fs.writeFile(partialScss, `$brand: #ef4444;\n`, 'utf8');
    const afterPartialEdit = await NgrsProgram.openAsync(tsconfig, opts);
    assert.equal(afterPartialEdit.isRestoredFromDiskCache(), false);
    afterPartialEdit.startDeferredTypecheck();
    await afterPartialEdit.finishDeferredTypecheckAsync();
    assert.equal(afterPartialEdit.getEmittedJs(appTs)?.includes('#ef4444'), true);

    // Still strictly 1 file in `.angular/cache`!
    const finalEntries = await fs.readdir(path.join(tmpDir, '.angular/cache'));
    assert.deepEqual(finalEntries, ['ngrs-cache.bin']);
    diskCacheSet(tmpDir, 'custom', 'ping', 'pong');
    assert.equal(diskCacheGet(tmpDir, 'custom', 'ping'), 'pong');
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('programs with template/TS errors are never cached as clean, and oneShot warm restarts work across separate OS processes', async () => {
  const tmpDir = await createTempAngularProject();
  try {
    const tsconfig = path.join(tmpDir, 'tsconfig.app.json');
    const appHtml = path.join(tmpDir, 'src/app/app.html');

    // Introduce a template type error (`nonExistentProp` does not exist on `AppComponent`)
    await fs.writeFile(
      appHtml,
      `<section class="hero"><h1>{{ nonExistentProp }}</h1></section>\n`,
      'utf8',
    );

    const broken1 = await NgrsProgram.openAsync(tsconfig, {
      workspaceRoot: tmpDir,
      oneShot: true,
      deferTypecheck: true,
      inlineStyleLanguage: 'scss',
    });
    assert.equal(broken1.isRestoredFromDiskCache(), false);
    broken1.startDeferredTypecheck();
    const diags1 = await broken1.finishDeferredTypecheckAsync();
    assert.equal(diags1.some((d) => d.category === 'error'), true);

    // Second open with the broken template MUST NOT hit cache or suppress the error!
    const broken2 = await NgrsProgram.openAsync(tsconfig, {
      workspaceRoot: tmpDir,
      oneShot: true,
      deferTypecheck: true,
      inlineStyleLanguage: 'scss',
    });
    assert.equal(broken2.isRestoredFromDiskCache(), false);
    broken2.startDeferredTypecheck();
    const diags2 = await broken2.finishDeferredTypecheckAsync();
    assert.equal(diags2.some((d) => d.category === 'error'), true);

    // Fix the template -> compiles cleanly and persists snapshot
    await fs.writeFile(
      appHtml,
      `<section class="hero"><h1>{{ title }}</h1></section>\n`,
      'utf8',
    );
    const fixed1 = await NgrsProgram.openAsync(tsconfig, {
      workspaceRoot: tmpDir,
      oneShot: true,
      deferTypecheck: true,
      inlineStyleLanguage: 'scss',
    });
    assert.equal(fixed1.isRestoredFromDiskCache(), false);
    fixed1.startDeferredTypecheck();
    const fixedDiags1 = await fixed1.finishDeferredTypecheckAsync();
    assert.deepEqual(fixedDiags1, []);

    // Spawn a fresh child Node process to simulate closing & reopening the terminal!
    const { execFileSync } = await import('node:child_process');
    const compilerEntry = require.resolve('@ngrs/compiler');
    const childOut = execFileSync(
      process.execPath,
      [
        '-e',
        `
        const { NgrsProgram } = require(${JSON.stringify(compilerEntry)});
        (async () => {
          const t0 = performance.now();
          const prog = await NgrsProgram.openAsync(${JSON.stringify(tsconfig)}, {
            workspaceRoot: ${JSON.stringify(tmpDir)},
            oneShot: true,
            deferTypecheck: true,
            inlineStyleLanguage: 'scss',
          });
          prog.startDeferredTypecheck();
          const diags = await prog.finishDeferredTypecheckAsync();
          const dt = performance.now() - t0;
          console.log(JSON.stringify({
            restored: prog.isRestoredFromDiskCache(),
            diagCount: diags.length,
            hasJs: Boolean(prog.getEmittedCode(${JSON.stringify(path.join(tmpDir, 'src/app/app.ts'))})),
            ms: Number(dt.toFixed(2)),
          }));
        })();
        `,
      ],
      { encoding: 'utf8' },
    );
    const parsed = JSON.parse(childOut.trim());
    assert.equal(parsed.restored, true);
    assert.equal(parsed.diagCount, 0);
    assert.equal(parsed.hasJs, true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
