import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { linkAngularPackageFile } from '../src/index.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');

function resolveBunBinary() {
  if (typeof globalThis.Bun !== 'undefined') {
    return process.execPath;
  }
  const homeBun = path.join(os.homedir(), '.bun', 'bin', 'bun');
  if (fsSync.existsSync(homeBun)) return homeBun;
  const check = spawnSync('bun', ['--version'], { encoding: 'utf8' });
  return check.status === 0 ? 'bun' : null;
}

test('linkAngularPackageFile links Partial-Ivy declarations and caches linked JS on disk', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-linker-'));
  try {
    const cacheDir = path.join(tmpDir, 'cache');
    const partialCode = `
import * as i0 from '@angular/core';
export class BadgeDirective {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: BadgeDirective, deps: [], target: i0.ɵɵFactoryTarget.Directive });
  static ɵdir = i0.ɵɵngDeclareDirective({ minVersion: "14.0.0", version: "21.0.0", type: BadgeDirective, isStandalone: true, selector: "[appBadge]", ngImport: i0 });
}
`;
    const linked1 = await linkAngularPackageFile('/node_modules/ui/fesm2022/ui.mjs', partialCode, {
      cacheDir,
      optimizeForBundling: true,
    });
    assert.equal(linked1.includes('ɵɵdefineDirective'), true);
    assert.equal(linked1.includes('ɵɵngDeclareDirective'), false);

    const cacheFiles = await fs.readdir(cacheDir);
    assert.equal(cacheFiles.length, 1);

    const linked2 = await linkAngularPackageFile('/node_modules/ui/fesm2022/ui.mjs', partialCode, {
      cacheDir,
      optimizeForBundling: true,
    });
    assert.equal(linked2, linked1);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun: buildAngularWithBun, @ngrs/build bundler:"bun", runner:"bun", and Bun.serve SSR work end-to-end', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-e2e-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        main: './index.mjs',
        module: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(m: any): ClassDecorator;
export declare function signal<T>(v: T): () => T;
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export function signal(v) { return () => v; }
export const ɵɵdefineComponent = (d) => d;
export const ɵɵdefineFactory = (d) => d;
export const ɵɵdomElementStart = () => ɵɵdomElementStart;
export const ɵɵdomElementEnd = () => ɵɵdomElementEnd;
export const ɵɵelementStart = () => ɵɵelementStart;
export const ɵɵelementEnd = () => ɵɵelementEnd;
export const ɵɵtext = () => {};
export const ɵɵtextInterpolate1 = () => {};
export const ɵɵadvance = () => {};
export const ɵsetClassMetadata = () => {};
export const ɵsetClassDebugInfo = () => {};
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>`,
      'utf8',
    );
    await fs.writeFile(path.join(tmpDir, 'src/styles.scss'), `$c: #0f172a;\nbody { color: $c; }\n`, 'utf8');
    await fs.writeFile(
      path.join(tmpDir, 'src/app/lazy.component.ts'),
      `import { Component } from '@angular/core';\n@Component({ selector: 'app-lazy', standalone: true, template: '<p>Lazy</p>' })\nexport class LazyComponent {}\n`,
      'utf8',
    );
    await fs.writeFile(path.join(tmpDir, 'src/app/app.component.html'), `<h1>{{ title() }}</h1>\n`, 'utf8');
    await fs.writeFile(path.join(tmpDir, 'src/app/app.component.scss'), `$accent: #2563eb;\nh1 { color: $accent; }\n`, 'utf8');
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.ts'),
      `import { Component, signal } from '@angular/core';
@Component({
  selector: 'app-root',
  standalone: true,
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  readonly title = signal('BunAngular');
  loadLazy() { return import('./lazy.component'); }
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.spec.ts'),
      `import { describe, expect, test } from 'bun:test';
import { AppComponent } from './app.component';

describe('AppComponent on @ngrs/bun/preload', () => {
  test('compiles external templateUrl + .scss styleUrl and evaluates signal()', () => {
    const cmp = new AppComponent();
    expect(cmp.title()).toBe('BunAngular');
    expect((AppComponent as any).ɵcmp).toBeDefined();
  });
});
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { AppComponent } from './app/app.component';\nconsole.log(AppComponent);\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
        },
        angularCompilerOptions: { strictTemplates: true },
        include: ['src/**/*.ts'],
        exclude: ['src/**/*.spec.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          demo: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  bundler: 'bun',
                  outputPath: 'dist/demo',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  polyfills: [],
                  tsConfig: 'tsconfig.json',
                  styles: ['src/styles.scss'],
                  outputHashing: 'all',
                },
              },
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  tsConfig: 'tsconfig.json',
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    // 1. Verify `@ngrs/build:application` with `"bundler": "bun"` running under Bun!
    const buildAppIndex = path.join(REPO_ROOT, 'packages/build/src/index.mjs');
    const bunSsrPath = path.join(REPO_ROOT, 'packages/bun/src/ssr.mjs');
    const runnerScript = path.join(tmpDir, 'run-e2e.mjs');
    await fs.writeFile(
      runnerScript,
      `import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { buildApplication, executeUnitTestBuilder } from ${JSON.stringify(buildAppIndex)};
import { serveAngularSsrWithBun } from ${JSON.stringify(bunSsrPath)};

const buildGen = buildApplication({ workspaceRoot: ${JSON.stringify(tmpDir)}, project: 'demo' });
const buildRes = (await buildGen.next()).value;
assert.equal(buildRes.success, true, JSON.stringify(buildRes.errors));

const browserFiles = await fs.readdir(path.join(${JSON.stringify(tmpDir)}, 'dist/demo/browser'));
const mainHashed = browserFiles.find((f) => f.startsWith('main-') && f.endsWith('.js'));
const lazyChunk = browserFiles.find((f) => f.startsWith('chunk-') && f.endsWith('.js'));
assert.ok(mainHashed, 'expected hashed main-*.js from Bun.build');
assert.ok(lazyChunk, 'expected lazy route chunk-*.js from Bun.build');

// 2. Verify @ngrs/build:unit-test with "runner": "bun"
const testGen = executeUnitTestBuilder({ workspaceRoot: ${JSON.stringify(tmpDir)}, project: 'demo', runner: 'bun' });
const testStep = await testGen.next();
assert.equal(testStep.value?.success, true);

// 3. Verify serveAngularSsrWithBun (Bun.serve + Bun.file + AngularAppEngine)
await fs.mkdir(path.join(${JSON.stringify(tmpDir)}, 'dist/demo/server'), { recursive: true });
await fs.writeFile(
  path.join(${JSON.stringify(tmpDir)}, 'dist/demo/server/server.mjs'),
  \`export const angularAppEngine = {
    async handle(req) {
      const u = new URL(req.url);
      return new Response('<html><body>BunSSR:' + u.pathname + '</body></html>', {
        headers: { 'content-type': 'text/html' }
      });
    }
  };\`,
  'utf8',
);

const srv = await serveAngularSsrWithBun({
  distDir: path.join(${JSON.stringify(tmpDir)}, 'dist/demo'),
  port: 0,
  hostname: '127.0.0.1',
});
try {
  const ssrRes = await fetch(\`http://127.0.0.1:\${srv.port}/dashboard\`);
  assert.equal(await ssrRes.text(), '<html><body>BunSSR:/dashboard</body></html>');

  const staticRes = await fetch(\`http://127.0.0.1:\${srv.port}/\${mainHashed}\`);
  assert.equal(staticRes.status, 200);
  assert.equal(staticRes.headers.get('cache-control')?.includes('immutable'), true);
} finally {
  srv.stop(true);
}
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [runnerScript], {
      cwd: tmpDir,
      encoding: 'utf8',
      env: { ...process.env, BUN_BIN: bunBin },
    });
    assert.equal(run.status, 0, `Bun E2E failed:\n${run.stderr}\n${run.stdout}`);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/preload + runner:"bun" (--parallel --isolate) isolates window, document, localStorage, and globalThis across parallel spec files', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-dom-isolation-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.symlink(path.join(REPO_ROOT, 'node_modules'), path.join(tmpDir, 'node_modules'), 'dir');
    await fs.writeFile(path.join(tmpDir, 'package.json'), JSON.stringify({ name: 'iso-app' }), 'utf8');
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({ compilerOptions: { target: 'ES2022', module: 'ES2022' }, include: ['src/**/*.ts'] }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          iso: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              test: {
                builder: '@ngrs/build:unit-test',
                options: { runner: 'bun', isolate: true, tsConfig: 'tsconfig.json' },
              },
            },
          },
        },
      }),
      'utf8',
    );

    for (let i = 0; i < 6; i++) {
      await fs.writeFile(
        path.join(tmpDir, `src/dom-leak-${i}.spec.ts`),
        `import { describe, expect, test } from 'bun:test';

const topClean = (globalThis as any).__LEAK_GLOBAL__ === undefined;
(globalThis as any).__LEAK_GLOBAL__ = 'file-${i}';

describe('DOM & Global Isolation ${i}', () => {
  test('first test sees clean globals and mutates window/document/localStorage', () => {
    expect(topClean).toBe(true);
    expect((window as any).__CUSTOM_PROP__).toBeUndefined();
    expect(document.body.innerHTML).toBe('');
    expect(localStorage.getItem('auth')).toBeNull();
    expect(window.location.pathname).toBe('/');

    (window as any).__CUSTOM_PROP__ = 'polluted-${i}';
    document.body.innerHTML = '<div class="modal">Leaked ${i}</div>';
    localStorage.setItem('auth', 'token-${i}');
    window.history.pushState({}, '', '/dirty-${i}');
  });

  test('second test in same file also sees sanitized DOM, storage, location, and window', () => {
    expect((window as any).__CUSTOM_PROP__).toBeUndefined();
    expect(document.body.innerHTML).toBe('');
    expect(localStorage.getItem('auth')).toBeNull();
    expect(window.location.pathname).toBe('/');
  });
});
`,
        'utf8',
      );
    }

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const gen = executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'iso' });
      const res = (await gen.next()).value;
      assert.equal(res?.success, true);
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun resolves inherited tsconfig.paths, stylePreprocessorOptions.includePaths, and zero-import Jasmine/Vitest globals', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-paths-globals-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src/styles'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'libs/shared/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.symlink(
      path.join(REPO_ROOT, 'node_modules/happy-dom'),
      path.join(tmpDir, 'node_modules/happy-dom'),
      'dir',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        main: './index.mjs',
        module: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(m: any): ClassDecorator;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export const ɵɵdefineComponent = (d) => d;
export const ɵɵdefineFactory = (d) => d;
export const ɵɵdomElementStart = () => ɵɵdomElementStart;
export const ɵɵdomElementEnd = () => ɵɵdomElementEnd;
export const ɵɵelementStart = () => ɵɵelementStart;
export const ɵɵelementEnd = () => ɵɵelementEnd;
export const ɵɵtext = () => {};
export const ɵɵtextInterpolate1 = () => {};
export const ɵɵadvance = () => {};
export const ɵsetClassMetadata = () => {};
export const ɵsetClassDebugInfo = () => {};
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'paths-globals-demo', private: true }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.base.json'),
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          paths: {
            '@acme/shared': ['libs/shared/src/index.ts'],
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        extends: './tsconfig.base.json',
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
        },
        include: ['src/**/*.ts', 'libs/**/*.ts'],
        exclude: ['**/*.spec.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  bundler: 'bun',
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  polyfills: [],
                  tsConfig: 'tsconfig.json',
                  stylePreprocessorOptions: {
                    includePaths: ['src/styles'],
                  },
                },
              },
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  isolate: true,
                  tsConfig: 'tsconfig.json',
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/styles/_tokens.scss'),
      '$accent: #10b981;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'libs/shared/src/index.ts'),
      `export const SHARED_BADGE = 'ACME-SHARED-OK';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><body><app-widget></app-widget></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/widget.component.scss'),
      `@use 'tokens' as t;\n.badge { color: t.$accent; }\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/widget.component.ts'),
      `import { Component } from '@angular/core';
import { SHARED_BADGE } from '@acme/shared';

@Component({
  selector: 'app-widget',
  standalone: true,
  template: '<span class="badge">{{ badge }}</span>',
  styleUrl: './widget.component.scss',
})
export class WidgetComponent {
  badge = SHARED_BADGE;
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { WidgetComponent } from './app/widget.component';
console.log(WidgetComponent);
`,
      'utf8',
    );

    // Zero imports from 'bun:test' or 'vitest' — uses legacy Jasmine/Karma globals directly!
    await fs.writeFile(
      path.join(tmpDir, 'src/app/widget.component.spec.ts'),
      `import { WidgetComponent } from './widget.component';

declare const describe: any;
declare const it: any;
declare const expect: any;
declare const jasmine: any;
declare const vi: any;

describe('Zero-Import Jasmine/Vitest Globals + tsconfig.paths + SCSS includePaths', () => {
  it('compiles WidgetComponent using @acme/shared alias, SCSS tokens, jasmine.createSpyObj, and vi.fn', () => {
    const apiSpy = jasmine.createSpyObj('ApiService', ['fetchBadge']);
    apiSpy.fetchBadge.and.returnValue('SPY-OK');
    expect(apiSpy.fetchBadge()).toBe('SPY-OK');

    const fn = vi.fn(() => 42);
    expect(fn()).toBe(42);

    const cmp = new WidgetComponent();
    expect(cmp.badge).toBe('ACME-SHARED-OK');
    const stylesText = JSON.stringify((WidgetComponent as any).ɵcmp?.styles || []);
    expect(stylesText.includes('#10b981')).toBe(true);
  });
});
`,
      'utf8',
    );

    const buildAppIndex = path.join(REPO_ROOT, 'packages/build/src/index.mjs');
    const scriptPath = path.join(tmpDir, 'verify.mjs');
    await fs.writeFile(
      scriptPath,
      `import assert from 'node:assert/strict';
import { buildApplication, executeUnitTestBuilder } from ${JSON.stringify(buildAppIndex)};

const buildRes = (await buildApplication({ workspaceRoot: ${JSON.stringify(tmpDir)}, project: 'app' }).next()).value;
assert.equal(buildRes.success, true, JSON.stringify(buildRes.errors));

const testRes = (await executeUnitTestBuilder({ workspaceRoot: ${JSON.stringify(tmpDir)}, project: 'app' }).next()).value;
assert.equal(testRes.success, true);
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [scriptPath], {
      cwd: tmpDir,
      encoding: 'utf8',
      env: { ...process.env, BUN_BIN: bunBin },
    });
    assert.equal(run.status, 0, `Paths + Globals E2E failed:\n${run.stderr}\n${run.stdout}`);

    // Verify single-file `.angular/cache/ngrs-cache.bin` persistent store was populated (zero loose `.js` cache dirs)!
    const angularCacheDir = path.join(tmpDir, '.angular', 'cache');
    const cacheEntries = await fs.readdir(angularCacheDir);
    assert.deepEqual(
      cacheEntries,
      ['ngrs-cache.bin'],
      `expected .angular/cache to contain only ngrs-cache.bin, got: ${cacheEntries.join(', ')}`,
    );
    const { diskCacheStats } = await import('@ngrs/compiler');
    const stats = diskCacheStats(tmpDir);
    assert.equal(stats.entryCount > 0, true, 'expected ngrs-cache.bin entryCount > 0');
    assert.equal(stats.fileSizeBytes > 16, true, 'expected ngrs-cache.bin fileSizeBytes > 16');
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/dev-server (serveAngularWithBun) serves in-memory bundles, SCSS styles, static assets, and live WebSocket Component HMR', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-devserver-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'public'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });

    await fs.writeFile(path.join(tmpDir, 'public/robots.txt'), 'User-agent: *\n', 'utf8');
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        main: './index.mjs',
        module: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(m: any): ClassDecorator;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export const ɵɵdefineComponent = (d) => d;
export const ɵɵdefineFactory = (d) => d;
export const ɵɵdomElementStart = () => ɵɵdomElementStart;
export const ɵɵdomElementEnd = () => ɵɵdomElementEnd;
export const ɵɵelementStart = () => ɵɵelementStart;
export const ɵɵelementEnd = () => ɵɵelementEnd;
export const ɵɵtext = () => {};
export const ɵɵgetReplaceMetadataURL = (id, t) => '/@ng/component?c=' + id + '&t=' + t;
export const ɵɵreplaceMetadata = () => {};
export const ɵsetClassMetadata = () => {};
export const ɵsetClassDebugInfo = () => {};
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/styles.scss'),
      '$bg: #1e293b;\nbody { background: $bg; }\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.html'),
      '<h1>Initial-Bun-Dev</h1>\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.scss'),
      '$fg: #38bdf8;\nh1 { color: $fg; }\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-root',
  standalone: true,
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { AppComponent } from './app/app.component';\nconsole.log(AppComponent);\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
        },
        include: ['src/**/*.ts'],
      }),
      'utf8',
    );

    const devServerMod = path.join(REPO_ROOT, 'packages/bun/src/dev-server.mjs');
    const runnerPath = path.join(tmpDir, 'verify-dev.mjs');
    await fs.writeFile(
      runnerPath,
      `import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { serveAngularWithBun } from ${JSON.stringify(devServerMod)};

const started = await serveAngularWithBun({
  workspaceRoot: ${JSON.stringify(tmpDir)},
  projectRoot: ${JSON.stringify(tmpDir)},
  tsconfig: 'tsconfig.app.json',
  browser: 'src/main.ts',
  index: 'src/index.html',
  styles: ['src/styles.scss'],
  assets: ['public'],
  port: 0,
  host: '127.0.0.1',
  watch: false,
});

try {
  assert.equal(started.success, true, JSON.stringify(started.errors));

  // 1. SPA HTML + injected scripts/styles + pre-bundled vendor importmap
  const html = await (await fetch(\`http://127.0.0.1:\${started.port}/orders/42\`)).text();
  assert.equal(html.includes('/@ngrs/hmr-client.js'), true);
  assert.equal(html.includes('/styles.css'), true);
  assert.equal(html.includes('/@ngrs/main.js'), true);
  assert.equal(html.includes('type="importmap"'), true);
  assert.equal(html.includes('/@ngrs-vendor/angular-core.js'), true);

  // 1b. Immutable pre-bundled vendor chunk & pure .angular/cache (no .tmp-bun-dev-* directories)
  const vendorRes = await fetch(\`http://127.0.0.1:\${started.port}/@ngrs-vendor/angular-core.js\`);
  assert.equal(vendorRes.status, 200);
  assert.equal((vendorRes.headers.get('cache-control') || '').includes('immutable'), true);
  const vendorJs = await vendorRes.text();
  assert.equal(vendorJs.includes('ɵɵdefineComponent'), true);

  const angularCachePath = path.join(${JSON.stringify(tmpDir)}, '.angular/cache');
  const cacheItems = await fs.readdir(angularCachePath).catch(() => []);
  assert.equal(cacheItems.some((n) => n.startsWith('.tmp-bun-dev')), false);

  // 2. In-memory JS bundle + HMR hook + externalized pre-bundled vendor URL
  const mainJs = await (await fetch(\`http://127.0.0.1:\${started.port}/@ngrs/main.js\`)).text();
  assert.equal(mainJs.includes('Initial-Bun-Dev'), true);
  assert.equal(mainJs.includes('__ngrsBunHot'), true);
  assert.equal(mainJs.includes('/@ngrs-vendor/angular-core.js'), true);

  // 3. Global SCSS bundle & static asset
  const css1 = await (await fetch(\`http://127.0.0.1:\${started.port}/styles.css\`)).text();
  assert.equal(css1.includes('#1e293b'), true);
  const robots = await (await fetch(\`http://127.0.0.1:\${started.port}/robots.txt\`)).text();
  assert.equal(robots.trim(), 'User-agent: *');

  // 4. Connect WebSocket & verify True Component HMR (\`angular:component-update\`) + \`/@ng/component\`
  const events = [];
  const ws = new WebSocket(\`ws://127.0.0.1:\${started.port}/@ngrs/hmr-ws\`);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  ws.onmessage = (ev) => events.push(JSON.parse(ev.data));

  const tplPath = path.join(${JSON.stringify(tmpDir)}, 'src/app/app.component.html');
  await fs.writeFile(tplPath, '<h1>Updated-Via-Bun-HMR</h1>\\n', 'utf8');
  await started.triggerFileUpdate(tplPath);

  await new Promise((r) => setTimeout(r, 25));
  const compEvt = events.find((e) => e.type === 'custom' && e.event === 'angular:component-update');
  assert.ok(compEvt, 'expected angular:component-update WS event, got: ' + JSON.stringify(events));
  assert.equal(events.some((e) => e.type === 'full-reload'), false, 'template HMR must NOT trigger full-reload');

  const hmrMod = await (
    await fetch(\`http://127.0.0.1:\${started.port}/@ng/component?c=\${compEvt.data.id}&t=\${compEvt.data.timestamp}\`)
  ).text();
  assert.equal(hmrMod.includes('Updated-Via-Bun-HMR'), true);

  // 5. Global SCSS hot-swap (\`css-update\`)
  const stylesPath = path.join(${JSON.stringify(tmpDir)}, 'src/styles.scss');
  await fs.writeFile(stylesPath, '$bg: #10b981;\\nbody { background: $bg; }\\n', 'utf8');
  await started.triggerFileUpdate(stylesPath);
  await new Promise((r) => setTimeout(r, 25));

  assert.equal(events.some((e) => e.type === 'css-update' && e.bundleName === 'styles.css'), true);
  const css2 = await (await fetch(\`http://127.0.0.1:\${started.port}/styles.css\`)).text();
  assert.equal(css2.includes('#10b981'), true);

  ws.close();
} finally {
  await started.close();
}
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [runnerPath], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(run.status, 0, `Bun dev-server E2E failed:\n${run.stderr}\n${run.stdout}`);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Pure-Bun ng-packagr APF library, file:// Partial-Ivy & CJS packages, SSR server build, global scripts, SCSS @use partials, and inline .component.ts HMR', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const outerDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-full-parity-'));
  const extIvyDir = path.join(outerDir, 'ext-ivy-lib');
  const wsDir = path.join(outerDir, 'workspace');

  try {
    // 1. External `file:../ext-ivy-lib` Partial-Ivy package OUTSIDE workspace/node_modules
    await fs.mkdir(path.join(extIvyDir, 'fesm2022'), { recursive: true });
    await fs.writeFile(
      path.join(extIvyDir, 'package.json'),
      JSON.stringify({
        name: 'ext-ivy-lib',
        version: '1.0.0',
        module: './fesm2022/ext-ivy-lib.mjs',
        exports: { '.': { default: './fesm2022/ext-ivy-lib.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(extIvyDir, 'index.d.ts'),
      `import * as i0 from '@angular/core';
export declare class ExtBannerComponent {
  static ɵfac: i0.ɵɵFactoryDeclaration<ExtBannerComponent, never>;
  static ɵcmp: i0.ɵɵComponentDeclaration<ExtBannerComponent, 'ext-banner', never, {}, {}, never, never, true, never>;
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(extIvyDir, 'fesm2022/ext-ivy-lib.mjs'),
      `import * as i0 from '@angular/core';
export class ExtBannerComponent {}
ExtBannerComponent.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: ExtBannerComponent, deps: [], target: i0.ɵɵFactoryTarget.Component });
ExtBannerComponent.ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: "14.0.0", version: "21.0.0", type: ExtBannerComponent, isStandalone: true, selector: "ext-banner", ngImport: i0, template: "<p>EXT-FILE-IVY-OK</p>", isInline: true });
`,
      'utf8',
    );

    // 2. Workspace with `@acme/ui` library (primary + secondary `@acme/ui/badge`), `packages/legacy-cjs`, and `app`
    await fs.mkdir(path.join(wsDir, 'projects/ui/src/lib'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'projects/ui/badge/src'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'packages/legacy-cjs'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'src/styles'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'src/scripts'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'node_modules/@angular/core'), { recursive: true });

    // Symlink `file:../ext-ivy-lib` & `file:packages/legacy-cjs` into `node_modules`
    await fs.symlink(extIvyDir, path.join(wsDir, 'node_modules/ext-ivy-lib'), 'dir');
    await fs.writeFile(
      path.join(wsDir, 'packages/legacy-cjs/package.json'),
      JSON.stringify({ name: 'legacy-cjs', version: '1.0.0', main: 'index.js', types: 'index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'packages/legacy-cjs/index.d.ts'),
      `declare const cjs: { getCjsTag(): string };\nexport default cjs;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'packages/legacy-cjs/index.js'),
      `module.exports = { getCjsTag: function () { return 'CJS-FILE-OK'; } };\n`,
      'utf8',
    );
    await fs.symlink(
      path.join(wsDir, 'packages/legacy-cjs'),
      path.join(wsDir, 'node_modules/legacy-cjs'),
      'dir',
    );

    // Minimal `@angular/core` stub
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        module: './fesm2022/core.mjs',
        typings: './index.d.ts',
        exports: { '.': { types: './index.d.ts', default: './fesm2022/core.mjs' } },
      }),
      'utf8',
    );
    await fs.mkdir(path.join(wsDir, 'node_modules/@angular/core/fesm2022'), { recursive: true });
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(meta: any): any;
export declare class EnvironmentInjector {}
export type Type<T> = new (...args: any[]) => T;
export declare namespace ɵɵFactoryTarget { const Component = 1; }
export type ɵɵFactoryDeclaration<T, C> = any;
export type ɵɵComponentDeclaration<T, S, E, I, O, Q, V, St, H> = any;
export declare function ɵɵdefineComponent(def: any): any;
export declare function ɵɵelementStart(index: number, name: string, attrs?: number, localRefs?: number): any;
export declare function ɵɵelementEnd(): any;
export declare function ɵɵtext(index: number, value?: string): any;
export declare function ɵɵtextInterpolate(v0: any): any;
export declare function ɵɵreplaceMetadata(type: any, applyMetadata: any, namespaces: any[], resources: any[]): void;
export declare function ɵsetClassDebugInfo(type: any, info: any): void;
export declare function ɵsetClassMetadata(type: any, decorators: any, ctorParameters: any, propDecorators: any): void;
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/fesm2022/core.mjs'),
      `export function Component() { return (t) => t; }
export const ɵɵFactoryTarget = { Component: 1 };
export function ɵɵdefineComponent(d) { return d; }
export function ɵɵelementStart() {}
export function ɵɵelementEnd() {}
export function ɵɵtext() {}
export function ɵɵtextInterpolate(v) { return v; }
export function ɵɵreplaceMetadata() {}
export function ɵsetClassDebugInfo() {}
export function ɵsetClassMetadata() {}
`,
      'utf8',
    );

    // `@acme/ui` library files
    await fs.writeFile(
      path.join(wsDir, 'projects/ui/package.json'),
      JSON.stringify({ name: '@acme/ui', version: '0.1.0' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'projects/ui/ng-package.json'),
      JSON.stringify({ dest: '../../dist/ui', lib: { entryFile: 'src/public-api.ts' } }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'projects/ui/src/public-api.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'acme-card', standalone: true, template: '<div>ACME-UI-PRIMARY</div>' })
export class AcmeCardComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'projects/ui/badge/ng-package.json'),
      JSON.stringify({ lib: { entryFile: 'src/public-api.ts' } }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'projects/ui/badge/src/public-api.ts'),
      `import { Component } from '@angular/core';
import { AcmeCardComponent } from '@acme/ui';
@Component({ selector: 'acme-badge', standalone: true, imports: [AcmeCardComponent], template: '<span>ACME-UI-SECONDARY</span>' })
export class AcmeBadgeComponent {}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(wsDir, 'package.json'),
      JSON.stringify({ name: 'bun-parity-ws', private: true }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          paths: {
            '@acme/ui': ['dist/ui'],
            '@acme/ui/*': ['dist/ui/*'],
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'projects/ui/tsconfig.lib.json'),
      JSON.stringify({
        extends: '../../tsconfig.json',
        compilerOptions: { declaration: true },
        include: ['**/*.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'tsconfig.app.json'),
      JSON.stringify({
        extends: './tsconfig.json',
        files: ['src/main.ts'],
      }),
      'utf8',
    );

    // App files: consumes `@acme/ui`, `@acme/ui/badge`, `ext-ivy-lib`, `legacy-cjs`, global scripts, SCSS `@use` partial, and SSR `server.ts`
    await fs.writeFile(path.join(wsDir, 'src/styles/_vars.scss'), '$brand: #ec4899;\n', 'utf8');
    await fs.writeFile(
      path.join(wsDir, 'src/styles.scss'),
      `@use 'styles/vars' as v;\nbody { color: v.$brand; }\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'src/scripts/global-init.js'),
      `window.__GLOBAL_INJECTED__ = true;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'src/scripts/lazy-chart.js'),
      `window.__LAZY_CHART__ = true;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'src/index.html'),
      '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'src/app/app.component.ts'),
      `import { Component } from '@angular/core';
import { AcmeCardComponent } from '@acme/ui';
import { AcmeBadgeComponent } from '@acme/ui/badge';
import { ExtBannerComponent } from 'ext-ivy-lib';
import cjsPkg from 'legacy-cjs';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [AcmeCardComponent, AcmeBadgeComponent, ExtBannerComponent],
  template: '<h2>Inline-Initial {{ tag }}</h2><acme-card></acme-card><acme-badge></acme-badge><ext-banner></ext-banner>',
})
export class AppComponent {
  tag = cjsPkg.getCjsTag();
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'src/main.ts'),
      `import { AppComponent } from './app/app.component';\nconsole.log(AppComponent);\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'src/server.ts'),
      `import { AppComponent } from './app/app.component';\nexport const ssrRoot = AppComponent;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          ui: {
            projectType: 'library',
            root: 'projects/ui',
            sourceRoot: 'projects/ui/src',
            architect: {
              build: {
                builder: '@ngrs/build:ng-packagr',
                options: {
                  bundler: 'bun',
                  project: 'projects/ui/ng-package.json',
                  tsConfig: 'projects/ui/tsconfig.lib.json',
                },
              },
            },
          },
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  bundler: 'bun',
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  server: 'src/server.ts',
                  ssr: { entry: 'src/server.ts' },
                  polyfills: [],
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.scss'],
                  scripts: [
                    'src/scripts/global-init.js',
                    { input: 'src/scripts/lazy-chart.js', bundleName: 'lazy-chart', inject: false },
                  ],
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    const buildIndexPath = path.join(REPO_ROOT, 'packages/build/src/index.mjs');
    const devServerPath = path.join(REPO_ROOT, 'packages/bun/src/dev-server.mjs');
    const runnerPath = path.join(wsDir, 'run-parity.mjs');
    await fs.writeFile(
      runnerPath,
      `import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { executeNgPackagrBuild, buildApplication } from ${JSON.stringify(buildIndexPath)};
import { serveAngularWithBun } from ${JSON.stringify(devServerPath)};

// A. Build @acme/ui APF library natively with Bun (zero Vite)
const libRes = await executeNgPackagrBuild({
  workspaceRoot: ${JSON.stringify(wsDir)},
  bundler: 'bun',
  project: 'projects/ui/ng-package.json',
  tsConfig: 'projects/ui/tsconfig.lib.json',
});
assert.equal(libRes.success, true);
const primaryFesm = await fs.readFile(path.join(${JSON.stringify(wsDir)}, 'dist/ui/fesm2022/acme-ui.mjs'), 'utf8');
const secondaryFesm = await fs.readFile(path.join(${JSON.stringify(wsDir)}, 'dist/ui/fesm2022/acme-ui-badge.mjs'), 'utf8');
assert.equal(primaryFesm.includes('ACME-UI-PRIMARY'), true);
assert.equal(secondaryFesm.includes('ACME-UI-SECONDARY'), true);

// B. Build App + SSR Server natively with Bun consuming dist/ui, file:../ext-ivy-lib, and CJS legacy-cjs
const appRes = (await buildApplication({ workspaceRoot: ${JSON.stringify(wsDir)}, project: 'app' }).next()).value;
assert.equal(appRes.success, true, JSON.stringify(appRes.errors));
const mainBrowserJs = await fs.readFile(path.join(${JSON.stringify(wsDir)}, 'dist/app/browser/main.js'), 'utf8');
assert.equal(mainBrowserJs.includes('ACME-UI-PRIMARY'), true);
assert.equal(mainBrowserJs.includes('ACME-UI-SECONDARY'), true);
assert.equal(mainBrowserJs.includes('EXT-FILE-IVY-OK'), true);
assert.equal(mainBrowserJs.includes('CJS-FILE-OK'), true);
assert.equal(mainBrowserJs.includes('ɵɵngDeclare'), false, 'all Partial-Ivy declarations must be linked');

const srvJs = await fs.readFile(path.join(${JSON.stringify(wsDir)}, 'dist/app/server/server.mjs'), 'utf8');
assert.equal(srvJs.includes('EXT-FILE-IVY-OK'), true);

// C. Serve with Bun Dev-Server: verify global scripts, SCSS @use partial hot-swap, and inline .component.ts HMR
const dev = await serveAngularWithBun({
  workspaceRoot: ${JSON.stringify(wsDir)},
  projectRoot: ${JSON.stringify(wsDir)},
  tsconfig: 'tsconfig.app.json',
  browser: 'src/main.ts',
  index: 'src/index.html',
  styles: ['src/styles.scss'],
  scripts: [
    'src/scripts/global-init.js',
    { input: 'src/scripts/lazy-chart.js', bundleName: 'lazy-chart', inject: false },
  ],
  host: '127.0.0.1',
  port: 0,
  watch: false,
});

try {
  const html = await (await fetch(\`http://127.0.0.1:\${dev.port}/\`)).text();
  assert.equal(html.includes('/scripts.js'), true, 'inject:true global script must be in index.html');
  assert.equal(html.includes('lazy-chart.js'), false, 'inject:false script must NOT be injected into index.html');

  const lazyScript = await (await fetch(\`http://127.0.0.1:\${dev.port}/lazy-chart.js\`)).text();
  assert.equal(lazyScript.includes('__LAZY_CHART__'), true);

  const devMain = await (await fetch(\`http://127.0.0.1:\${dev.port}/@ngrs/main.js\`)).text();
  assert.equal(devMain.includes('EXT-FILE-IVY-OK'), true);
  assert.equal(devMain.includes('ACME-UI-SECONDARY'), true);
  assert.equal(devMain.includes('ɵɵngDeclare'), false);

  const events = [];
  const ws = new WebSocket(\`ws://127.0.0.1:\${dev.port}/@ngrs/hmr-ws\`);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  ws.onmessage = (ev) => events.push(JSON.parse(ev.data));

  // Edit imported SCSS @use partial (\`src/styles/_vars.scss\`) -> expect \`css-update\`
  const varsFile = path.join(${JSON.stringify(wsDir)}, 'src/styles/_vars.scss');
  await fs.writeFile(varsFile, '$brand: #06b6d4;\\n', 'utf8');
  await dev.triggerFileUpdate(varsFile);
  await new Promise((r) => setTimeout(r, 25));
  assert.equal(events.some((e) => e.type === 'css-update' && e.bundleName === 'styles.css'), true);
  const updatedCss = await (await fetch(\`http://127.0.0.1:\${dev.port}/styles.css\`)).text();
  assert.equal(updatedCss.includes('#06b6d4'), true);

  // Edit inline template inside \`src/app/app.component.ts\` -> expect \`angular:component-update\` with ZERO \`full-reload\`!
  events.length = 0;
  const appCompTs = path.join(${JSON.stringify(wsDir)}, 'src/app/app.component.ts');
  const prevCompSrc = await fs.readFile(appCompTs, 'utf8');
  await fs.writeFile(appCompTs, prevCompSrc.replace('Inline-Initial', 'Inline-Updated-Via-HMR'), 'utf8');
  await dev.triggerFileUpdate(appCompTs);
  await new Promise((r) => setTimeout(r, 25));

  const inlineHmrEvt = events.find((e) => e.type === 'custom' && e.event === 'angular:component-update');
  assert.ok(inlineHmrEvt, 'expected inline .component.ts template edit to emit angular:component-update, got: ' + JSON.stringify(events));
  assert.equal(events.some((e) => e.type === 'full-reload'), false);

  const inlineHmrMod = await (
    await fetch(\`http://127.0.0.1:\${dev.port}/@ng/component?c=\${inlineHmrEvt.data.id}&t=\${inlineHmrEvt.data.timestamp}\`)
  ).text();
  assert.equal(inlineHmrMod.includes('Inline-Updated-Via-HMR'), true);

  ws.close();
} finally {
  await dev.close();
}
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [runnerPath], {
      cwd: wsDir,
      encoding: 'utf8',
    });
    assert.equal(run.status, 0, `Full Bun parity E2E failed:\n${run.stderr}\n${run.stdout}`);
  } finally {
    await fs.rm(outerDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Pure-Bun Native Federation MFE (buildFederation & serveFederation with bundler:"bun")', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-mfe-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core/fesm2022'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        module: './fesm2022/core.mjs',
        typings: './index.d.ts',
        exports: { '.': { types: './index.d.ts', default: './fesm2022/core.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(meta: any): any;
export declare class EnvironmentInjector {}
export type Type<T> = new (...args: any[]) => T;
export declare function ɵɵdefineComponent(def: any): any;
export declare function ɵɵelementStart(index: number, name: string, attrs?: number, localRefs?: number): any;
export declare function ɵɵelementEnd(): any;
export declare function ɵɵtext(index: number, value?: string): any;
export declare function ɵɵreplaceMetadata(type: any, applyMetadata: any, namespaces: any[], resources: any[]): void;
export declare function ɵsetClassDebugInfo(type: any, info: any): void;
export declare function ɵsetClassMetadata(type: any, decorators: any, ctorParameters: any, propDecorators: any): void;
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/fesm2022/core.mjs'),
      `export function Component() { return (t) => t; }
export function ɵɵdefineComponent(d) { return d; }
export function ɵɵelementStart() {}
export function ɵɵelementEnd() {}
export function ɵɵtext() {}
export function ɵɵreplaceMetadata() {}
export function ɵsetClassDebugInfo() {}
export function ɵsetClassMetadata() {}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({
        name: 'mfe-orders',
        version: '1.0.0',
        dependencies: { '@angular/core': '21.0.0' },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        include: ['src/**/*.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'federation.config.mjs'),
      `export default {
  name: 'mfe-orders',
  exposes: {
    './OrderWidget': './src/app/order-widget.component.ts',
  },
  shared: {
    '@angular/core': { singleton: true, strictVersion: false },
  },
};
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><body><app-order-widget></app-order-widget></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/order-widget.component.html'),
      '<section>MFE-BUN-ORDER-V1</section>\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/order-widget.component.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-order-widget',
  standalone: true,
  templateUrl: './order-widget.component.html',
})
export class OrderWidgetComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { OrderWidgetComponent } from './app/order-widget.component';\nconsole.log(OrderWidgetComponent);\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          'mfe-orders': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  bundler: 'bun',
                  outputPath: 'dist/mfe-orders',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  polyfills: [],
                  tsConfig: 'tsconfig.app.json',
                },
              },
              serve: {
                builder: '@ngrs/module-federation:dev-server',
                options: {
                  bundler: 'bun',
                  buildTarget: 'mfe-orders:build',
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    const mfIndexPath = path.join(REPO_ROOT, 'packages/module-federation/src/index.mjs');
    const runnerPath = path.join(tmpDir, 'run-mfe-bun.mjs');
    await fs.writeFile(
      runnerPath,
      `import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { buildFederation, serveFederation } from ${JSON.stringify(mfIndexPath)};

// 1. Production MFE build on pure Bun
const prodRes = await buildFederation({
  workspaceRoot: ${JSON.stringify(tmpDir)},
  project: 'mfe-orders',
  bundler: 'bun',
});
assert.equal(prodRes.success, true);
assert.equal(prodRes.remoteEntry.name, 'mfe-orders');
assert.equal(prodRes.remoteEntry.exposes.length, 1);
assert.equal(prodRes.remoteEntry.shared.some((s) => s.packageName === '@angular/core'), true);

const exposedProdCode = await fs.readFile(
  path.join(prodRes.outputPath, prodRes.remoteEntry.exposes[0].outFileName),
  'utf8',
);
assert.equal(exposedProdCode.includes('MFE-BUN-ORDER-V1'), true);
assert.equal(exposedProdCode.includes('@angular/core'), true, '@angular/core must stay external in exposed chunk');

// 2. Live MFE Dev-Server on pure Bun (\`Bun.serve\` + SSE \`/@ngrs/mf-hmr\` + \`/@ng/component\`)
const iter = serveFederation({
  workspaceRoot: ${JSON.stringify(tmpDir)},
  project: 'mfe-orders',
  bundler: 'bun',
  host: '127.0.0.1',
  port: 0,
});
const first = (await iter.next()).value;
assert.equal(first.success, true);

try {
  // CORS preflight
  const optRes = await fetch(\`http://127.0.0.1:\${first.port}/remoteEntry.json\`, { method: 'OPTIONS' });
  assert.equal(optRes.status, 204);
  assert.equal(optRes.headers.get('access-control-allow-origin'), '*');

  const manifest = await (await fetch(\`http://127.0.0.1:\${first.port}/remoteEntry.json\`)).json();
  assert.equal(manifest.name, 'mfe-orders');
  assert.equal(manifest.devHmr, '@ngrs/mf-hmr');

  const sharedUrl = \`http://127.0.0.1:\${first.port}/\${manifest.shared[0].outFileName}\`;
  const sharedJs = await (await fetch(sharedUrl)).text();
  assert.equal(sharedJs.includes('ɵɵdefineComponent'), true);

  const exposedUrl = \`http://127.0.0.1:\${first.port}/\${manifest.exposes[0].outFileName}\`;
  const exposedDevJs = await (await fetch(exposedUrl)).text();
  assert.equal(exposedDevJs.includes('MFE-BUN-ORDER-V1'), true);

  // Open SSE stream \`/@ngrs/mf-hmr\` and edit exposed .html template -> verify \`event: mfe-hmr\`!
  const abortCtrl = new AbortController();
  const sseRes = await fetch(\`http://127.0.0.1:\${first.port}/@ngrs/mf-hmr\`, { signal: abortCtrl.signal });
  const reader = sseRes.body.getReader();
  const decoder = new TextDecoder();
  let sseBuffer = '';
  const readLoop = (async () => {
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        sseBuffer += decoder.decode(value, { stream: true });
      }
    } catch {}
  })();

  await new Promise((r) => setTimeout(r, 40));
  await fs.writeFile(
    path.join(${JSON.stringify(tmpDir)}, 'src/app/order-widget.component.html'),
    '<section>MFE-BUN-ORDER-V2-HMR</section>\\n',
    'utf8',
  );

  // Wait for fs.watch + incremental MFE HMR SSE broadcast
  const deadline = Date.now() + 3000;
  while (!sseBuffer.includes('event: mfe-hmr') && Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 40));
  }
  abortCtrl.abort();
  await readLoop;

  assert.equal(sseBuffer.includes('event: mfe-hmr'), true, 'expected mfe-hmr SSE event, got: ' + sseBuffer);
  const dataLine = sseBuffer.split('\\n').find((l) => l.startsWith('data: '));
  const payload = JSON.parse(dataLine.slice(6));
  const hmrId = payload.updates[0].id;
  const hmrCode = await (
    await fetch(\`http://127.0.0.1:\${first.port}/@ng/component?c=\${encodeURIComponent(hmrId)}\`)
  ).text();
  assert.equal(hmrCode.includes('MFE-BUN-ORDER-V2-HMR'), true);
} finally {
  await first.close();
}
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [runnerPath], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(run.status, 0, `Bun MFE E2E failed:\n${run.stderr}\n${run.stdout}`);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
