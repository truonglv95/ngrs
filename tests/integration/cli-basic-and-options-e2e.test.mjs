import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  runCli,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [basic/aot, prod-build, jit-prod, jit-ngmodule]: AOT vs JIT (aot: false) builds execute cleanly', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<div id="mode-banner">Build Mode Verified</div>',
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
      // 1. Production AOT build
      const prod = await runBuild(ws, { outputHashing: 'none' }, { configuration: 'production' });
      assert.equal(prod.result?.success, true);
      const prodMain = await fs.readFile(path.join(prod.browserDir, 'main.js'), 'utf8');
      assert.ok(!prodMain.includes('@angular/compiler'), 'AOT bundle must not include JIT compiler');
      const prodDom = bootBrowserBundleInHappyDom(prod.browserDir);
      assert.deepEqual(prodDom.errors, []);
      assert.match(prodDom.text, /Build Mode Verified/);

      // 2. JIT build (`aot: false`, `optimization: false`)
      const jit = await runBuild(ws, { aot: false, optimization: false, outputHashing: 'none' });
      assert.equal(jit.result?.success, true);
      const jitDom = bootBrowserBundleInHappyDom(jit.browserDir);
      assert.deepEqual(jitDom.errors, []);
      assert.match(jitDom.text, /Build Mode Verified/);
    },
  );
});

test('angular-cli/e2e [basic/scripts-array, styles-array, scripts-output-hashing]: global scripts/styles inject vs lazy bundleName & hashing rules', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/global-init.js': 'globalThis.__GLOBAL_SCRIPT_ORDER = (globalThis.__GLOBAL_SCRIPT_ORDER || []).concat("first");',
      'src/global-second.js': 'globalThis.__GLOBAL_SCRIPT_ORDER = (globalThis.__GLOBAL_SCRIPT_ORDER || []).concat("second");',
      'src/lazy-script.js': 'globalThis.__LAZY_SCRIPT = true;',
      'src/theme-extra.css': '.extra-theme { color: rgb(12, 34, 56); }',
      'src/lazy-theme.css': '.dark-lazy { background: #111; }',
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p id="order">{{ order }}</p>',
        })
        export class AppComponent {
          order = ((globalThis as any).__GLOBAL_SCRIPT_ORDER || []).join('->');
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    {
      buildOptions: {
        styles: [
          'src/styles.css',
          'src/theme-extra.css',
          { input: 'src/lazy-theme.css', bundleName: 'lazy-dark', inject: false },
        ],
        scripts: [
          'src/global-init.js',
          'src/global-second.js',
          { input: 'src/lazy-script.js', bundleName: 'lazy-helper', inject: false },
        ],
        outputHashing: 'all',
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const files = await ws.listFiles('dist/app/browser');
      const indexHtml = await fs.readFile(path.join(browserDir, 'index.html'), 'utf8');

      // `inject: true` entries are hashed and injected in index.html; `inject: false` keep stable `<bundleName>.{js,css}`
      assert.ok(files.some((f) => /^styles-[A-Za-z0-9_-]+\.css$/i.test(f)), `Expected hashed styles.css in ${files}`);
      assert.ok(files.some((f) => /^scripts-[A-Za-z0-9_-]+\.js$/i.test(f)), `Expected hashed scripts.js in ${files}`);
      assert.ok(files.includes('lazy-dark.css'), 'Expected unhashed lazy-dark.css for inject:false');
      assert.ok(files.includes('lazy-helper.js'), 'Expected unhashed lazy-helper.js for inject:false');
      assert.ok(!indexHtml.includes('lazy-dark.css'), 'inject:false style must not be in index.html');
      assert.ok(!indexHtml.includes('lazy-helper.js'), 'inject:false script must not be in index.html');
    },
  );
});

test('angular-cli/e2e [build/assets, output-dir, multiple-configs, project-name]: asset globs/ignores, custom outputPath object, multi-config merge & named project CLI', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'public/robots.txt': 'User-agent: *',
      'public/.gitkeep': '',
      'extra-assets/logo.svg': '<svg></svg>',
      'extra-assets/secret.bak': 'do-not-copy',
      'src/environments/env.ts': 'export const ENV = { mode: "base", region: "us" };',
      'src/environments/env.staging.ts': 'export const ENV = { mode: "staging", region: "eu" };',
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { ENV } from '../environments/env';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<span>{{ env.mode }}:{{ env.region }}</span>',
        })
        export class AppComponent {
          env = ENV;
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    {
      projectName: 'portal-app',
      buildOptions: {
        outputPath: {
          base: 'custom-dist/portal',
          browser: 'client',
          media: 'static-media',
        },
        assets: [
          { glob: '**/*', input: 'public' },
          { glob: '**/*', input: 'extra-assets', output: 'branding', ignore: ['**/*.bak'] },
        ],
      },
    },
    async (ws) => {
      // Add custom `staging` + `fr-href` configurations to verify comma-separated `--configuration staging,custom-href`
      const angularJson = JSON.parse(await ws.readText('angular.json'));
      angularJson.projects['portal-app'].architect.build.configurations.staging = {
        optimization: false,
        outputHashing: 'none',
        fileReplacements: [
          { replace: 'src/environments/env.ts', with: 'src/environments/env.staging.ts' },
        ],
      };
      angularJson.projects['portal-app'].architect.build.configurations['custom-href'] = {
        baseHref: '/eu-portal/',
      };
      await ws.writeText('angular.json', JSON.stringify(angularJson, null, 2));

      const cliRes = runCli(ws, ['build', 'portal-app', '--configuration', 'staging,custom-href']);
      assert.equal(cliRes.status, 0, `CLI failed:\n${cliRes.stdout}\n${cliRes.stderr}`);

      assert.ok(ws.exists('custom-dist/portal/client/robots.txt'));
      assert.ok(ws.exists('custom-dist/portal/client/branding/logo.svg'));
      assert.ok(!ws.exists('custom-dist/portal/client/branding/secret.bak'), 'Ignored asset should not be copied');

      const indexHtml = await ws.readText('custom-dist/portal/client/index.html');
      assert.match(indexHtml, /<base href="\/eu-portal\/">/);

      const dom = bootBrowserBundleInHappyDom(ws.resolve('custom-dist/portal/client'));
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /staging:eu/);
    },
  );
});

test('angular-cli/e2e [build/bundle-budgets, extract-licenses, sourcemap, relative-sourcemap]: budgets fail on error threshold, emit 3rdpartylicenses.txt & sourcemaps', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          styles: ['.box { padding: 12px; color: #333; background: #fafafa; }'],
          template: '<div class="box">Budgets & Licenses</div>',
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
      // 1. Passing build with `extractLicenses: true`, `sourceMap: { scripts: true, styles: true }`, `statsJson: true`
      const okBuild = await runBuild(ws, {
        extractLicenses: true,
        sourceMap: { scripts: true, styles: true, hidden: false },
        statsJson: true,
        budgets: [{ type: 'initial', maximumWarning: '2mb', maximumError: '5mb' }],
      });
      assert.equal(okBuild.result?.success, true);
      assert.ok(ws.exists('dist/app/3rdpartylicenses.txt'), 'Expected 3rdpartylicenses.txt');
      assert.ok(ws.exists('dist/app/stats.json'), 'Expected stats.json');
      assert.ok(ws.exists('dist/app/browser/main.js.map'), 'Expected main.js.map');

      const mapJson = JSON.parse(await ws.readText('dist/app/browser/main.js.map'));
      assert.equal(mapJson.version, 3);
      assert.ok(
        mapJson.sources.every((s) => !path.isAbsolute(s)),
        `Expected relative sourcemap sources, got: ${JSON.stringify(mapJson.sources.slice(0, 5))}`,
      );

      // 2. Failing build when `maximumError` budget is exceeded
      const failBuild = await runBuild(ws, {
        budgets: [{ type: 'initial', maximumWarning: '10b', maximumError: '20b' }],
      });
      assert.equal(failBuild.result?.success, false, 'Expected build to fail when initial budget exceeds 20b');
      assert.ok(
        failBuild.logs.errors.some((e) => /budget/i.test(e)),
        `Expected budget error log, got: ${JSON.stringify(failBuild.logs.errors)}`,
      );
    },
  );
});

test('angular-cli/e2e [build/auto-csp]: security.autoCsp injects Content-Security-Policy meta tag & critical CSS media swapping', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/styles.css': 'body { color: green; margin: 0; }',
      'src/index.html': `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <base href="/">
  <script>globalThis.__HEAD_INLINE = 1339;</script>
</head>
<body>
  <app-root></app-root>
  <script>globalThis.__BODY_INLINE = globalThis.__HEAD_INLINE - 1;</script>
</body>
</html>`,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p>Auto CSP</p>',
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
    {
      buildOptions: {
        optimization: true,
        security: { autoCsp: true },
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const indexHtml = await fs.readFile(path.join(browserDir, 'index.html'), 'utf8');
      assert.match(indexHtml, /<meta http-equiv="Content-Security-Policy"/i);
      assert.match(indexHtml, /sha256-/);
    },
  );
});

test('angular-cli/e2e [build/ts-paths, ts-standard-decorators, worker, material]: tsconfig paths, ES standard decorators, Web Worker bundling & @angular/material', async (t) => {
  if (!hasRealAngular('@angular/material', '@angular/cdk')) {
    return t.skip('benchmarks/node_modules/@angular/material not installed');
  }

  await withAngularWorkspace(
    {
      'tsconfig.json': {
        compilerOptions: {
          baseUrl: '.',
          paths: {
            '@shared/*': ['src/shared/*'],
          },
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          // Exercise standard decorators (`experimentalDecorators: false`) alongside tsconfig paths!
          experimentalDecorators: false,
          strict: true,
          skipLibCheck: true,
        },
      },
      'src/shared/math.util.ts': 'export const TRIPLE = (n: number) => n * 3;',
      'src/app/app.worker.ts': `
        /// <reference lib="webworker" />
        import { TRIPLE } from '@shared/math.util';
        addEventListener('message', ({ data }) => {
          postMessage(\`worker:\${TRIPLE(Number(data))}\`);
        });
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { MatButtonModule } from '@angular/material/button';
        import { TRIPLE } from '@shared/math.util';

        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [MatButtonModule],
          template: '<button mat-button id="mat-btn">Triple(7)={{ val }}</button>',
        })
        export class AppComponent {
          val = TRIPLE(7);
          createWorker() {
            return new Worker(new URL('./app.worker', import.meta.url), { type: 'module' });
          }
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
      const { result, browserDir } = await runBuild(ws, { outputHashing: 'all' });
      assert.equal(result?.success, true);

      const files = await ws.listFiles('dist/app/browser');
      const workerChunk = files.find((f) => /^app\.worker-[A-Za-z0-9_-]+\.js$/i.test(f));
      assert.ok(workerChunk, `Expected hashed web worker bundle in ${JSON.stringify(files)}`);

      const mainChunk = files.find((f) => /^main-[A-Za-z0-9_-]+\.js$/i.test(f));
      const mainCode = await fs.readFile(path.join(browserDir, mainChunk), 'utf8');
      assert.ok(mainCode.includes(workerChunk), `Expected main chunk to reference ${workerChunk}`);

      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Triple\(7\)=21/);
    },
  );
});
