import assert from 'node:assert/strict';
import fs from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import {
  buildApplication,
  executeNgPackagrBuild,
  migrateWorkspaceJsoncText,
} from '@ngrs/build';

async function installMinimalAngularCore(tmpDir) {
  const coreDir = path.join(tmpDir, 'node_modules', '@angular', 'core');
  await mkdir(coreDir, { recursive: true });
  await writeFile(
    path.join(coreDir, 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.1.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
  );
  await writeFile(
    path.join(coreDir, 'index.d.ts'),
    `export interface Component { selector?: string; standalone?: boolean; template?: string; }
export declare function Component(m: Component): ClassDecorator;
export declare function ɵɵdefineComponent(d: any): any;
export declare function ɵɵdefineFactory(d: any): any;
`,
  );
  await writeFile(
    path.join(coreDir, 'index.mjs'),
    `export function Component() { return (c) => c; }
export function ɵɵdefineComponent(d) { return d; }
export function ɵɵdefineFactory(d) { return d.factory; }
export function ɵɵdomElementStart(...a) { return a; }
export function ɵɵdomElementEnd(...a) { return a; }
export function ɵɵtext(...a) { return a; }
export function ɵsetClassMetadata(...a) { return a; }
export function ɵsetClassDebugInfo(...a) { return a; }
export function ɵɵngDeclareComponent(d) { return d; }
export function ɵɵngDeclareFactory(d) { return d; }
`,
  );
}

test('@ngrs/build:ng-packagr builds Angular CLI library + secondary entry point into APF & ng add migrates ng-packagr', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-ng-packagr-'));
  try {
    await installMinimalAngularCore(tmpDir);

    const ngJsonRaw = `{
  "version": 1,
  "projects": {
    "my-ui": {
      "projectType": "library",
      "root": "projects/my-ui",
      "sourceRoot": "projects/my-ui/src",
      "architect": {
        "build": {
          "builder": "@angular/build:ng-packagr",
          "options": {
            "project": "projects/my-ui/ng-package.json",
            "tsConfig": "projects/my-ui/tsconfig.lib.json"
          }
        }
      }
    }
  }
}
`;
    const migrated = migrateWorkspaceJsoncText(ngJsonRaw);
    assert.equal(migrated.changed, true);
    assert.match(migrated.updatedText, /@ngrs\/build:ng-packagr/);

    await writeFile(path.join(tmpDir, 'angular.json'), migrated.updatedText);

    const libDir = path.join(tmpDir, 'projects', 'my-ui');
    await mkdir(path.join(libDir, 'src'), { recursive: true });
    await mkdir(path.join(libDir, 'button', 'src'), { recursive: true });

    await writeFile(
      path.join(libDir, 'package.json'),
      JSON.stringify({ name: '@acme/my-ui', version: '1.2.3' }, null, 2),
    );
    await writeFile(
      path.join(libDir, 'ng-package.json'),
      JSON.stringify({ dest: '../../dist/my-ui', lib: { entryFile: 'src/public-api.ts' } }, null, 2),
    );
    await writeFile(
      path.join(libDir, 'tsconfig.lib.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          declaration: true,
          experimentalDecorators: true,
        },
        files: ['src/public-api.ts'],
      }),
    );
    await writeFile(
      path.join(libDir, 'src', 'public-api.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'acme-card', standalone: true, template: '<div class="card">Card</div>' })
export class AcmeCardComponent {}
`,
    );

    // Secondary entry point: @acme/my-ui/button
    await writeFile(
      path.join(libDir, 'button', 'ng-package.json'),
      JSON.stringify({ lib: { entryFile: 'src/index.ts' } }, null, 2),
    );
    await writeFile(
      path.join(libDir, 'button', 'src', 'index.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'acme-btn', standalone: true, template: '<button>Click</button>' })
export class AcmeButtonComponent {}
`,
    );

    const res = await executeNgPackagrBuild(
      { workspaceRoot: tmpDir, projectName: 'my-ui' },
      { workspaceRoot: tmpDir, target: { project: 'my-ui', target: 'build' } },
    );

    assert.equal(res.success, true, 'ng-packagr build should succeed');
    const outPkg = JSON.parse(await readFile(path.join(res.outputPath, 'package.json'), 'utf8'));
    assert.equal(outPkg.name, '@acme/my-ui');
    assert.ok(outPkg.exports['.'], 'should export primary entry point');
    assert.ok(outPkg.exports['./button'], 'should export secondary entry point ./button');

    const primaryFesm = await readFile(
      path.join(res.outputPath, 'fesm2022', 'acme-my-ui.mjs'),
      'utf8',
    );
    assert.match(primaryFesm, /ɵɵngDeclareComponent/);

    const secondaryFesm = await readFile(
      path.join(res.outputPath, 'fesm2022', 'acme-my-ui-button.mjs'),
      'utf8',
    );
    assert.match(secondaryFesm, /AcmeButtonComponent/);
    assert.ok(
      fs.existsSync(path.join(res.outputPath, 'public-api.d.ts')),
      'primary .d.ts should be emitted',
    );
    assert.ok(
      fs.existsSync(path.join(res.outputPath, 'button', 'index.d.ts')),
      'secondary .d.ts should be emitted',
    );
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/build:application generates PWA ngsw.json + copies ngsw-worker.js when serviceWorker is enabled', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-pwa-'));
  try {
    await installMinimalAngularCore(tmpDir);

    // Mock @angular/service-worker runtime script
    const swPkgDir = path.join(tmpDir, 'node_modules', '@angular', 'service-worker');
    await mkdir(swPkgDir, { recursive: true });
    await writeFile(path.join(swPkgDir, 'ngsw-worker.js'), `// mock ngsw-worker.js\n`);

    await mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await writeFile(
      path.join(tmpDir, 'ngsw-config.json'),
      JSON.stringify(
        {
          index: '/index.html',
          assetGroups: [
            {
              name: 'app',
              installMode: 'prefetch',
              resources: {
                files: ['/index.html', '/*.js', '/*.css'],
              },
            },
          ],
        },
        null,
        2,
      ),
    );
    await writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          'pwa-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/pwa-app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  serviceWorker: 'ngsw-config.json',
                },
              },
            },
          },
        },
      }),
    );
    await writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: { target: 'ES2022', module: 'ES2022', moduleResolution: 'bundler', experimentalDecorators: true },
        files: ['src/main.ts'],
      }),
    );
    await writeFile(
      path.join(tmpDir, 'src', 'index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-root', standalone: true, template: '<h1>PWA Ready</h1>' })
export class AppComponent {}
console.log(AppComponent);
`,
    );

    const gen = buildApplication({ workspaceRoot: tmpDir, project: 'pwa-app', progress: false });
    const { value: res } = await gen.next();
    await gen.return();

    assert.equal(res.success, true);
    const browserDir = path.join(tmpDir, 'dist', 'pwa-app', 'browser');
    const ngswJson = JSON.parse(await readFile(path.join(browserDir, 'ngsw.json'), 'utf8'));
    assert.equal(ngswJson.configVersion, 1);
    assert.equal(ngswJson.index, '/index.html');
    assert.ok(ngswJson.assetGroups[0].urls.includes('/main.js'));
    assert.ok(ngswJson.hashTable['/main.js'], 'hashTable should contain SHA-1 hash for /main.js');
    assert.ok(fs.existsSync(path.join(browserDir, 'ngsw-worker.js')), 'ngsw-worker.js should be copied');
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/build:application builds multi-locale i18n bundles (XLIFF 1.2 + JSON) when localize is enabled', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-i18n-loc-'));
  try {
    await installMinimalAngularCore(tmpDir);
    await mkdir(path.join(tmpDir, 'src', 'locale'), { recursive: true });

    await writeFile(
      path.join(tmpDir, 'src', 'locale', 'messages.vi.xlf'),
      `<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en-US" target-language="vi">
    <body>
      <trans-unit id="welcomeTitle">
        <source>Welcome <x id="INTERPOLATION" equiv-text="{$INTERPOLATION}"/>!</source>
        <target>Xin chào {$INTERPOLATION}!</target>
      </trans-unit>
    </body>
  </file>
</xliff>
`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'locale', 'messages.fr.json'),
      JSON.stringify({
        locale: 'fr',
        translations: {
          welcomeTitle: 'Bonjour {$INTERPOLATION}!',
        },
      }),
    );

    await writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          'i18n-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            i18n: {
              sourceLocale: 'en-US',
              locales: {
                vi: 'src/locale/messages.vi.xlf',
                fr: 'src/locale/messages.fr.json',
              },
            },
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/i18n-app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  localize: true,
                },
              },
            },
          },
        },
      }),
    );
    await writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: { target: 'ES2022', module: 'ES2022', moduleResolution: 'bundler', experimentalDecorators: true },
        files: ['src/main.ts'],
      }),
    );
    await writeFile(
      path.join(tmpDir, 'src', 'index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'main.ts'),
      `declare const $localize: any;
const user = 'Angular';
export const greeting = $localize\`:@@welcomeTitle:Welcome \${user}:INTERPOLATION:!\`;
console.log(greeting);
`,
    );

    const gen = buildApplication({ workspaceRoot: tmpDir, project: 'i18n-app', progress: false });
    const { value: res } = await gen.next();
    await gen.return();

    assert.equal(res.success, true);
    const browserDir = path.join(tmpDir, 'dist', 'i18n-app', 'browser');

    const enMain = await readFile(path.join(browserDir, 'en-US', 'main.js'), 'utf8');
    const viMain = await readFile(path.join(browserDir, 'vi', 'main.js'), 'utf8');
    const frMain = await readFile(path.join(browserDir, 'fr', 'main.js'), 'utf8');

    assert.match(enMain, /Welcome /);
    assert.match(viMain, /Xin chào /);
    assert.match(frMain, /Bonjour /);

    const viHtml = await readFile(path.join(browserDir, 'vi', 'index.html'), 'utf8');
    assert.match(viHtml, /<html lang="vi"/);
    assert.match(viHtml, /<base href="\/vi\/"/);
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/build:application builds SSR server bundle and prerenders static routes (SSG)', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-ssg-'));
  try {
    await installMinimalAngularCore(tmpDir);
    await mkdir(path.join(tmpDir, 'src'), { recursive: true });

    await writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          'ssg-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/ssg-app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  server: 'src/server.ts',
                  tsConfig: 'tsconfig.app.json',
                  ssr: true,
                  prerender: {
                    routes: ['/', '/about'],
                  },
                },
              },
            },
          },
        },
      }),
    );
    await writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: { target: 'ES2022', module: 'ES2022', moduleResolution: 'bundler', experimentalDecorators: true },
        files: ['src/main.ts', 'src/server.ts'],
      }),
    );
    await writeFile(
      path.join(tmpDir, 'src', 'index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-root', standalone: true, template: '<h1>SSG App</h1>' })
export class AppComponent {}
console.log(AppComponent);
`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'server.ts'),
      `export async function renderRoute(url: string, indexHtml: string): Promise<string> {
  return indexHtml.replace('<app-root></app-root>', '<app-root>Prerendered route: ' + url + '</app-root>');
}
`,
    );

    const gen = buildApplication({ workspaceRoot: tmpDir, project: 'ssg-app', progress: false });
    const { value: res } = await gen.next();
    await gen.return();

    assert.equal(res.success, true);
    const serverMjs = path.join(tmpDir, 'dist', 'ssg-app', 'server', 'server.mjs');
    assert.ok(fs.existsSync(serverMjs), 'server/server.mjs should be emitted');

    const rootHtml = await readFile(path.join(tmpDir, 'dist', 'ssg-app', 'browser', 'index.html'), 'utf8');
    assert.match(rootHtml, /Prerendered route: \//);

    const aboutHtml = await readFile(
      path.join(tmpDir, 'dist', 'ssg-app', 'browser', 'about', 'index.html'),
      'utf8',
    );
    assert.match(aboutHtml, /Prerendered route: \/about/);
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/build:application compiles and bundles Angular Web Workers (webWorkerTsConfig)', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-worker-'));
  try {
    await installMinimalAngularCore(tmpDir);
    await mkdir(path.join(tmpDir, 'src'), { recursive: true });

    await writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          'worker-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/worker-app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  webWorkerTsConfig: 'tsconfig.worker.json',
                },
              },
            },
          },
        },
      }),
    );
    await writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: { target: 'ES2022', module: 'ES2022', moduleResolution: 'bundler', experimentalDecorators: true },
        files: ['src/main.ts'],
      }),
    );
    await writeFile(
      path.join(tmpDir, 'tsconfig.worker.json'),
      JSON.stringify({
        compilerOptions: { target: 'ES2022', module: 'ES2022', lib: ['es2022', 'webworker'] },
        files: ['src/app.worker.ts'],
      }),
    );
    await writeFile(
      path.join(tmpDir, 'src', 'index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'app.worker.ts'),
      `addEventListener('message', ({ data }: { data: string }) => {
  postMessage('worker-pong:' + data);
});
`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'main.ts'),
      `const w = new Worker(new URL('./app.worker', import.meta.url), { type: 'module' });
console.log(w);
`,
    );

    const gen = buildApplication({ workspaceRoot: tmpDir, project: 'worker-app', progress: false });
    const { value: res } = await gen.next();
    await gen.return();

    assert.equal(res.success, true);
    const browserDir = path.join(tmpDir, 'dist', 'worker-app', 'browser');
    const workerOut = path.join(browserDir, 'app.worker.js');
    assert.ok(fs.existsSync(workerOut), 'app.worker.js should be emitted in browser output');
    const workerCode = await readFile(workerOut, 'utf8');
    assert.match(workerCode, /worker-pong:/);

    const mainCode = await readFile(path.join(browserDir, 'main.js'), 'utf8');
    assert.match(mainCode, /\.\/app\.worker\.js/);
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
