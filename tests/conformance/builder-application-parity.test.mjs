import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  withAngularWorkspace,
} from '../integration/_harness.mjs';

test('conformance/application [define, conditions, externalDependencies, loader, typescript-resolve-json]: compile-time constants, custom package conditions, externals, custom asset loaders & JSON imports', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'libs/cond-pkg/package.json': {
        name: '@acme/cond-pkg',
        version: '1.0.0',
        type: 'module',
        exports: {
          '.': {
            'custom-flag': './flag.mjs',
            default: './default.mjs',
          },
        },
      },
      'libs/cond-pkg/index.d.ts': 'export declare const ACTIVE_VARIANT: string;\n',
      'libs/cond-pkg/flag.mjs': 'export const ACTIVE_VARIANT = "CUSTOM_CONDITION_HIT";\n',
      'libs/cond-pkg/default.mjs': 'export const ACTIVE_VARIANT = "DEFAULT_VARIANT";\n',
      'tsconfig.json': {
        compilerOptions: {
          baseUrl: '.',
          paths: {
            '@acme/cond-pkg': ['libs/cond-pkg/index.d.ts'],
          },
          resolveJsonModule: true,
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
      },
      'src/custom-loaders.d.ts': `
        declare module '*.txt' { const v: string; export default v; }
        declare module '*.bin' { const v: Uint8Array; export default v; }
        declare module '*.inline' { const v: string; export default v; }
        declare module '*.ignored' { const v: Record<string, never>; export default v; }
        declare const __APP_RELEASE__: string;
      `,
      'src/app/meta.json': { releaseChannel: 'enterprise' },
      'src/app/banner.txt': 'LOADED_AS_TEXT',
      'src/app/bytes.bin': Buffer.from([0x4e, 0x47, 0x52, 0x53]),
      'src/app/tiny.inline': 'INLINE_DATA_PAYLOAD',
      'src/app/skip.ignored': 'MUST_BE_EMPTY',
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import meta from './meta.json';
        import bannerTxt from './banner.txt';
        import rawBytes from './bytes.bin';
        import dataUrlVal from './tiny.inline';
        import ignoredMod from './skip.ignored';

        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<div id="out">{{ summary }}</div>',
        })
        export class AppComponent {
          summary = [
            __APP_RELEASE__,
            meta.releaseChannel,
            bannerTxt.trim(),
            rawBytes.length,
            dataUrlVal.startsWith('data:'),
            Object.keys(ignoredMod || {}).length,
          ].join('|');
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws, {
        define: {
          __APP_RELEASE__: '"v21.9.0"',
        },
        loader: {
          '.txt': 'text',
          '.bin': 'binary',
          '.inline': 'dataurl',
          '.ignored': 'empty',
        },
      });
      assert.equal(result?.success, true, `Build failed: ${JSON.stringify(result)}`);

      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /v21\.9\.0\|enterprise\|LOADED_AS_TEXT\|4\|true\|0/);

      // External dependencies check (`externalDependencies: ['rxjs']` keeps bare `from "rxjs"` in output)
      await ws.writeText(
        'src/app/app.component.ts',
        `
        import { Component } from '@angular/core';
        import { of } from 'rxjs';
        @Component({ selector: 'app-root', standalone: true, template: 'ext' })
        export class AppComponent { s = of(1); }
      `,
      );
      const extBuild = await runBuild(ws, { externalDependencies: ['rxjs'], optimization: false });
      assert.equal(extBuild.result?.success, true);
      const extMain = await fs.readFile(path.join(extBuild.browserDir, 'main.js'), 'utf8');
      assert.match(extMain, /from\s+["']rxjs["']/);
    },
  );
});

test('conformance/application [index, crossOrigin, subresourceIntegrity, deployUrl, baseHref, preloadInitial]: index.html generation, SRI sha384, crossorigin, deployUrl & index:false', async (t) => {
  if (!hasRealAngular('@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/router not installed');
  }

  await withAngularWorkspace(
    {
      'src/custom-index.html':
        '<!doctype html><html><head><meta charset="utf-8"><title>CustomIdx</title></head><body><app-root></app-root></body></html>',
      'src/app/lazy.component.ts': `
        import { Component } from '@angular/core';
        @Component({ selector: 'app-lazy', standalone: true, template: 'lazy' })
        export class LazyComponent {}
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({ selector: 'app-root', standalone: true, template: '<p>Index Parity</p>' })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, {
          providers: [
            provideZonelessChangeDetection(),
            provideRouter([{ path: 'lazy', loadComponent: () => import('./app/lazy.component').then((m) => m.LazyComponent) }]),
          ],
        });
      `,
    },
    async (ws) => {
      // 1. Custom index object `{ input, output, preloadInitial: true }` + `subresourceIntegrity` + `crossOrigin` + `deployUrl` + `baseHref`
      const sriRes = await runBuild(ws, {
        index: {
          input: 'src/custom-index.html',
          output: 'home.html',
          preloadInitial: true,
        },
        baseHref: '/portal/',
        deployUrl: 'https://static.example.com/assets/',
        crossOrigin: 'use-credentials',
        subresourceIntegrity: true,
        namedChunks: true,
      });
      assert.equal(sriRes.result?.success, true);

      const html = await fs.readFile(path.join(sriRes.browserDir, 'home.html'), 'utf8');
      assert.match(html, /<base href="\/portal\/">/);
      assert.match(html, /https:\/\/static\.example\.com\/assets\/main\.js/);
      assert.match(html, /https:\/\/static\.example\.com\/assets\/styles\.css/);
      assert.match(html, /crossorigin="use-credentials"/);
      assert.match(html, /integrity="sha384-[A-Za-z0-9+/=]+"/);

      const browserFiles = await ws.listFiles('dist/app/browser');
      assert.ok(
        browserFiles.some((f) => f.includes('lazy.component')),
        `Expected named lazy chunk in ${JSON.stringify(browserFiles)}`,
      );

      // 2. `index: false` + `deleteOutputPath: false` preserves existing files and skips index emission
      await ws.writeText('dist/app/keep-sentinel.txt', 'KEEP_ME');
      const noIdx = await runBuild(ws, {
        index: false,
        deleteOutputPath: false,
        outputPath: { base: 'dist/no-index', browser: '' },
      });
      assert.equal(noIdx.result?.success, true);
      assert.ok(ws.exists('dist/no-index/main.js'));
      assert.ok(!ws.exists('dist/no-index/index.html'), 'index:false must not emit index.html');
    },
  );
});

test('conformance/application [optimization.fonts.inline, optimization.styles.inlineCritical, optimization.styles.removeSpecialComments, inlineStyleLanguage, stylePreprocessorOptions.sass]: granular optimization & Sass callbacks', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/styles.css': `/*! preserved-or-removed-license */\nbody { background: #102030; color: #ffffff; }`,
      'src/index.html': `<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400&display=swap">
</head>
<body><app-root></app-root></body>
</html>`,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          styles: ['$chip: #ff4081; .chip { color: $chip; }'],
          template: '<span class="chip">Inline SCSS + Fonts</span>',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      const { loadWorkspace, normalizeApplicationOptions, executeApplicationBuild } = await import(
        '../../packages/build/src/index.mjs'
      );
      const { createCapturingLogger } = await import('../integration/_harness.mjs');
      const loaded = await loadWorkspace(ws.dir);
      const logger = createCapturingLogger();
      const norm = normalizeApplicationOptions(
        {
          outputPath: 'dist/app',
          index: 'src/index.html',
          browser: 'src/main.ts',
          tsConfig: 'tsconfig.app.json',
          styles: ['src/styles.css'],
          inlineStyleLanguage: 'scss',
          optimization: {
            scripts: true,
            styles: {
              minify: true,
              inlineCritical: true,
              removeSpecialComments: true,
            },
            fonts: {
              inline: true,
            },
          },
        },
        loaded.workspace.projects.app,
        ws.dir,
        'app',
      );

      // Provide deterministic offline mock `fontFetchImpl` to test `optimization.fonts.inline`
      const out = await executeApplicationBuild(norm, logger, {
        fontFetchImpl: async () => ({
          ok: true,
          status: 200,
          text: async () => `@font-face { font-family: 'Inter'; src: url(https://fonts.gstatic.com/inter.woff2) format('woff2'); }`,
        }),
      });
      assert.equal(out.success, true);

      const finalHtml = await ws.readText('dist/app/browser/index.html');
      assert.match(finalHtml, /@font-face\{font-family:'Inter'/, 'Expected Google Font stylesheet to be inlined & minified');
      assert.match(finalHtml, /#102030/, 'Expected critical body CSS to be inlined into <head>');

      const stylesCss = await ws.readText('dist/app/browser/styles.css');
      assert.ok(
        !stylesCss.includes('preserved-or-removed-license'),
        'Expected /*! ... */ special comment removed when removeSpecialComments: true',
      );
    },
  );
});

test('conformance/application [outputHashing modes, polyfills string vs array, fileReplacements missing file error]: validates all outputHashing variants & error diagnostics', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/custom-polyfill.ts': '(globalThis as any).__POLY_LOADED = true;\n',
      'src/assets/dot.svg': '<svg xmlns="http://www.w3.org/2000/svg"></svg>',
      'src/styles.css': `.bg { background: url('./assets/dot.svg'); }`,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({ selector: 'app-root', standalone: true, template: 'ok' })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      // 1. `outputHashing: 'bundles'` hashes JS/CSS bundles but keeps media unhashed (`media/dot.svg`)
      const bundlesOnly = await runBuild(ws, {
        polyfills: 'src/custom-polyfill.ts',
        outputHashing: 'bundles',
      });
      assert.equal(bundlesOnly.result?.success, true);
      const bFiles = await ws.listFiles('dist/app/browser');
      assert.ok(bFiles.some((f) => /^main-[A-Za-z0-9_-]+\.js$/.test(f)));
      assert.ok(bFiles.some((f) => /^polyfills-[A-Za-z0-9_-]+\.js$/.test(f)));
      assert.ok(bFiles.includes('media/dot.svg'), `Expected unhashed media/dot.svg in ${bFiles}`);

      // 2. `outputHashing: 'media'` hashes media (`media/dot-<hash>.svg`) while keeping `main.js` & `styles.css` unhashed
      const mediaOnly = await runBuild(ws, {
        polyfills: ['src/custom-polyfill.ts'],
        outputHashing: 'media',
      });
      assert.equal(mediaOnly.result?.success, true);
      const mFiles = await ws.listFiles('dist/app/browser');
      assert.ok(mFiles.includes('main.js'));
      assert.ok(mFiles.includes('styles.css'));
      assert.ok(mFiles.some((f) => /^media\/dot-[A-Za-z0-9_-]+\.svg$/.test(f)));

      // 3. Non-existent `fileReplacements.with` throws informative error matching `@angular/build`
      await assert.rejects(
        () =>
          runBuild(ws, {
            fileReplacements: [{ replace: 'src/main.ts', with: 'src/does-not-exist.ts' }],
          }),
        /file replacements does not exist/i,
      );
    },
  );
});
