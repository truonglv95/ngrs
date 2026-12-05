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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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

    // Verify `.angular/cache/ngrs-bun-test` persistent transform cache was populated on disk!
    const bunTransformCacheDir = path.join(tmpDir, '.angular', 'cache', 'ngrs-bun-test');
    const cachedTransformFiles = await fs.readdir(bunTransformCacheDir);
    assert.equal(
      cachedTransformFiles.some((f) => f.endsWith('.js')),
      true,
      'expected @ngrs/bun/testing to persist transformed Angular .js files in .angular/cache/ngrs-bun-test',
    );
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true });
  }
});
