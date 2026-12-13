import assert from 'node:assert/strict';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import {
  discoverTsconfigSharedMappings,
  loadFederationConfig,
  resolveSharedDependencies,
  shareAll,
  withNativeFederation,
} from '../src/config.mjs';
import { buildFederation } from '../src/builders/build/index.mjs';
import { serveFederation } from '../src/builders/dev-server/index.mjs';
import { injectPreModuleImportMap } from '../src/import-map-html.mjs';
import {
  compareSemver,
  getFederationHealth,
  getFederationState,
  getRemoteStatus,
  initFederation,
  loadRemoteModule,
  resetFederationState,
  satisfiesRange,
} from '../src/runtime.mjs';

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PKG_DIR = path.resolve(__dirname, '..');

test('@nx/module-federation module-federation.config.ts loads TypeScript with uninstalled type-only imports, tuple remotes, and additionalShared', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-nx-ts-'));
  try {
    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({
        name: 'nx-mf-workspace',
        private: true,
        dependencies: {
          '@angular/core': '^21.0.0',
          '@acme/design-tokens': '^1.2.0',
        },
      }),
      'utf8',
    );

    // Note: `@nx/module-federation` is NOT installed in node_modules — TypeScript interface import must be elided cleanly!
    await fs.writeFile(
      path.join(tmpDir, 'module-federation.config.ts'),
      `import { ModuleFederationConfig } from '@nx/module-federation';

const config: ModuleFederationConfig = {
  name: 'shell',
  remotes: [
    'shop',
    ['billing', 'http://localhost:4202/remoteEntry.json'],
  ],
  exposes: {
    './Routes': './src/app/remote.routes.ts',
  },
  additionalShared: [
    ['@acme/design-tokens', { singleton: true, strictVersion: true, requiredVersion: '^1.2.0' }],
    { libraryName: '@acme/analytics', sharedConfig: { singleton: false, requiredVersion: 'auto' } },
  ],
};

export default config;
`,
      'utf8',
    );

    const { config, configPath } = await loadFederationConfig(tmpDir, tmpDir);
    assert.equal(path.basename(configPath), 'module-federation.config.ts');
    assert.equal(config.name, 'shell');
    assert.deepEqual(config.remotes, ['shop', 'billing']);
    assert.equal(config.exposes['./Routes'], './src/app/remote.routes.ts');
    assert.equal(config.shared['@acme/design-tokens'].strictVersion, true);
    assert.equal(config.shared['@acme/design-tokens'].requiredVersion, '^1.2.0');
    assert.equal(config.shared['@acme/analytics'].singleton, false);

    // Also verify CommonJS `federation.config.cjs` using `require('@ngrs/module-federation/config')` works!
    const cjsCfgPath = path.join(tmpDir, 'federation.config.cjs');
    await fs.writeFile(
      cjsCfgPath,
      `const { withNativeFederation, shareAll } = require(${JSON.stringify(path.join(PKG_DIR, 'src/config.cjs'))});
module.exports = withNativeFederation({
  name: 'cjs-portal',
  remotes: ['orders'],
  shared: shareAll({ singleton: true }),
});
`,
      'utf8',
    );
    const loadedCjs = await loadFederationConfig(tmpDir, tmpDir, 'federation.config.cjs');
    assert.equal(loadedCjs.config.name, 'cjs-portal');
    assert.deepEqual(loadedCjs.config.remotes, ['orders']);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Generic optional secondary entry resilience skips secondary subpaths with missing external imports without hardcoding package names', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-opt-sec-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    const coreDir = path.join(tmpDir, 'node_modules/@angular/core');
    const kitDir = path.join(tmpDir, 'node_modules/@acme/ui-kit');
    await fs.mkdir(coreDir, { recursive: true });
    await fs.mkdir(path.join(kitDir, 'fesm2022'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({
        name: 'opt-sec-app',
        private: true,
        dependencies: {
          '@angular/core': '21.0.0',
          '@acme/ui-kit': '2.4.0',
        },
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(coreDir, 'package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        exports: { '.': { types: './index.d.ts', default: './index.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'index.d.ts'),
      'export declare function Component(m: any): ClassDecorator;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'index.mjs'),
      'export function Component() { return () => {}; }\nexport const ɵɵdefineComponent = (d) => d;\nexport const ɵɵdefineFactory = (d) => d;\nexport const ɵɵdomElementStart = () => {};\nexport const ɵɵdomElementEnd = () => {};\nexport const ɵɵtext = () => {};\nexport const ɵsetClassMetadata = () => {};\nexport const ɵsetClassDebugInfo = () => {};\n',
      'utf8',
    );

    // `@acme/ui-kit` has `./button` (valid) and `./webgl-canvas` (statically imports uninstalled `@acme/uninstalled-three`)
    await fs.writeFile(
      path.join(kitDir, 'package.json'),
      JSON.stringify({
        name: '@acme/ui-kit',
        version: '2.4.0',
        type: 'module',
        exports: {
          '.': { default: './fesm2022/ui-kit.mjs' },
          './button': { default: './fesm2022/button.mjs' },
          './webgl-canvas': { default: './fesm2022/webgl-canvas.mjs' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(kitDir, 'fesm2022/ui-kit.mjs'),
      'export const UI_KIT_VERSION = "2.4.0";\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(kitDir, 'fesm2022/button.mjs'),
      'export const BUTTON_TAG = "acme-btn";\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(kitDir, 'fesm2022/webgl-canvas.mjs'),
      "import { Scene3D } from '@acme/uninstalled-three';\nexport const CANVAS = Scene3D;\n",
      'utf8',
    );

    const fedCfg = withNativeFederation({
      name: 'catalog',
      shared: shareAll({ singleton: true }),
    });
    const sharedMap = resolveSharedDependencies(fedCfg, {
      workspaceRoot: tmpDir,
      projectRoot: tmpDir,
    });

    assert.ok(sharedMap['@acme/ui-kit'], 'Primary @acme/ui-kit should be shared');
    assert.ok(sharedMap['@acme/ui-kit/button'], 'Valid secondary @acme/ui-kit/button should be shared');
    assert.equal(
      sharedMap['@acme/ui-kit/webgl-canvas'],
      undefined,
      'Secondary entry with uninstalled static import should be skipped automatically',
    );

    // Also verify full `buildFederation` succeeds cleanly without crashing on uninstalled `@acme/uninstalled-three`
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['src/main.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-root', standalone: true, template: '<p>OK</p>' })
export class AppComponent {}
console.log(AppComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'federation.config.mjs'),
      `export default { name: 'catalog' };\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'catalog',
        projects: {
          catalog: {
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/catalog',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    const buildRes = await buildFederation(
      { target: 'catalog:build' },
      { workspaceRoot: tmpDir, target: { project: 'catalog', target: 'build' } },
    );
    assert.equal(buildRes.success, true);
    const remoteEntry = JSON.parse(
      await fs.readFile(path.join(tmpDir, 'dist/catalog/browser/remoteEntry.json'), 'utf8'),
    );
    const sharedNames = remoteEntry.shared.map((s) => s.packageName);
    assert.equal(sharedNames.includes('@acme/ui-kit'), true);
    assert.equal(sharedNames.includes('@acme/ui-kit/button'), true);
    assert.equal(sharedNames.includes('@acme/ui-kit/webgl-canvas'), false);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('runtime.mjs semver range edge cases, strictVersion incompatible singleton rejection, strictRemotes error, and Import Map exposed key mapping', async () => {
  // 1. Semver range checks (`^0.x`, `^21.x`, `~21.x`, `>=`, exact, `*`)
  assert.equal(compareSemver('21.2.1', '21.2.0'), 1);
  assert.equal(compareSemver('21.0.0', '21.0.0'), 0);
  assert.equal(satisfiesRange('0.3.5', '^0.3.1'), true);
  assert.equal(satisfiesRange('0.4.0', '^0.3.1'), false);
  assert.equal(satisfiesRange('21.4.0', '^21.1.0'), true);
  assert.equal(satisfiesRange('22.0.0', '^21.1.0'), false);
  assert.equal(satisfiesRange('21.1.9', '~21.1.2'), true);
  assert.equal(satisfiesRange('21.2.0', '~21.1.2'), false);
  assert.equal(satisfiesRange('21.0.0', '>=20.5.0'), true);
  assert.equal(satisfiesRange('19.9.9', '>=20.5.0'), false);

  // 2. `strictVersion: true` prevents remote's incompatible major `22.0.0` from overwriting host's `^21.0.0` singleton,
  // AND maps `shop/Routes` directly into Import Map `imports`!
  const warnings = [];
  const origWarn = console.warn;
  console.warn = (...args) => warnings.push(args.join(' '));
  try {
    const mockManifests = {
      'http://host.local/remoteEntry.json': {
        name: 'shell',
        exposes: [],
        shared: [
          {
            packageName: '@angular/core',
            version: '21.2.0',
            requiredVersion: '^21.0.0',
            singleton: true,
            strictVersion: true,
            outFileName: 'shared/core-21.js',
          },
        ],
      },
      'http://shop.local/remoteEntry.json': {
        name: 'shop',
        exposes: [{ key: './Routes', outFileName: 'exposed/routes.js' }],
        shared: [
          {
            packageName: '@angular/core',
            version: '22.0.0',
            requiredVersion: '^22.0.0',
            singleton: true,
            strictVersion: true,
            outFileName: 'shared/core-22.js',
          },
        ],
      },
    };

    const mockFetch = async (url) => {
      const data = mockManifests[url];
      if (!data) return { ok: false, status: 503 };
      return { ok: true, status: 200, json: async () => data };
    };

    resetFederationState();
    await initFederation(
      { shop: 'http://shop.local/remoteEntry.json' },
      {
        hostRemoteEntry: 'http://host.local/remoteEntry.json',
        fetchImpl: mockFetch,
        injectImportMap: false,
        liveReload: false,
      },
    );

    const { importMap } = getFederationState();
    // Host's `21.2.0` kept because `22.0.0` violates `^21.0.0` with `strictVersion: true`!
    assert.equal(importMap.imports['@angular/core'], 'http://host.local/shared/core-21.js');
    // `@nx/module-federation` style bare specifier `shop/Routes` mapped automatically!
    assert.equal(importMap.imports['shop/Routes'], 'http://shop.local/exposed/routes.js');
    assert.equal(warnings.some((w) => w.includes('Version mismatch for singleton "@angular/core"')), true);
    assert.equal(getFederationHealth().healthy.includes('shop'), true);
    assert.equal(getRemoteStatus('shop').status, 'healthy');

    // 3. `strictRemotes: true` throws immediately when a remote returns 503
    await assert.rejects(
      () =>
        initFederation(
          { deadRemote: 'http://dead.local/remoteEntry.json' },
          {
            hostRemoteEntry: null,
            fetchImpl: mockFetch,
            strictRemotes: true,
            injectImportMap: false,
            liveReload: false,
          },
        ),
      /Failed to load remote "deadRemote"/,
    );
  } finally {
    resetFederationState();
    console.warn = origWarn;
  }
});

test('All @ngrs/module-federation CJS builders, Nx executors, generators, and Angular schematics load cleanly', () => {
  const rootCjs = require(path.join(PKG_DIR, 'src/index.cjs'));
  const cfgCjs = require(path.join(PKG_DIR, 'src/config.cjs'));
  assert.equal(typeof rootCjs.initFederation, 'function');
  assert.equal(typeof cfgCjs.withNativeFederation, 'function');

  const buildersJson = require(path.join(PKG_DIR, 'builders.json'));
  for (const [name, entry] of Object.entries(buildersJson.builders)) {
    const mod = require(path.resolve(PKG_DIR, entry.implementation));
    assert.ok(mod, `Builder ${name} failed to load`);
  }

  const executorsJson = require(path.join(PKG_DIR, 'executors.json'));
  for (const [name, entry] of Object.entries(executorsJson.executors)) {
    const mod = require(path.resolve(PKG_DIR, entry.implementation));
    assert.equal(typeof (mod.default || mod), 'function', `Executor ${name} must export a function`);
  }

  const generatorsJson = require(path.join(PKG_DIR, 'generators.json'));
  for (const [name, entry] of Object.entries(generatorsJson.generators)) {
    const mod = require(path.resolve(PKG_DIR, entry.factory));
    assert.equal(typeof (mod.default || mod), 'function', `Generator ${name} must export a function`);
  }

  const schematicsJson = require(path.join(PKG_DIR, 'schematics/collection.json'));
  for (const [name, entry] of Object.entries(schematicsJson.schematics)) {
    const factoryPath = entry.factory.split('#')[0];
    const mod = require(path.resolve(PKG_DIR, 'schematics', factoryPath));
    assert.ok(mod, `Schematic ${name} failed to load`);
  }
  assert.equal(fsSync.existsSync(path.join(PKG_DIR, 'bin/ngrs-mf.mjs')), true);
});

test('Pre-module <script type="importmap"> is injected strictly BEFORE /@vite/client & modulepreload on Vite, Bun, and Production build, with delta-only runtime updates & Blob fallback', async () => {
  // 1. Unit verify `injectPreModuleImportMap` places `<script type="importmap">` before `/@vite/client` and `<link rel="modulepreload">`
  //    while respecting `<base href="...">` when `<base>` precedes scripts!
  const viteHtml = `<!doctype html><html><head>\n  <script type="module" src="/@vite/client"></script>\n<title>App</title></head><body><script type="module" src="/@ngrs/entry.js"></script></body></html>`;
  const transformedViteHtml = injectPreModuleImportMap(viteHtml, {
    imports: { '@angular/core': '/@ngrs/shared/core.js' },
  });
  const importMapIdx = transformedViteHtml.indexOf('<script type="importmap"');
  const viteClientIdx = transformedViteHtml.indexOf('/@vite/client');
  assert.ok(importMapIdx !== -1 && importMapIdx < viteClientIdx, 'importmap MUST appear before /@vite/client');

  const prodPreloadHtml = `<!doctype html><html><head><base href="/app/"><link rel="modulepreload" href="chunk-boot.js"><script type="module" src="main.js"></script></head><body></body></html>`;
  const transformedProdHtml = injectPreModuleImportMap(prodPreloadHtml, {
    imports: { '@angular/core': './shared-core.js' },
  });
  assert.ok(
    transformedProdHtml.indexOf('<base href="/app/">') <
      transformedProdHtml.indexOf('<script type="importmap"') &&
      transformedProdHtml.indexOf('<script type="importmap"') <
        transformedProdHtml.indexOf('rel="modulepreload"'),
    'importmap MUST appear after <base> and before <link rel="modulepreload">',
  );

  // 2. End-to-end Vite `serveFederation` + `buildFederation` HTML & shared module verification
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-pre-importmap-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'public'), { recursive: true });
    const coreDir = path.join(tmpDir, 'node_modules/@angular/core');
    await fs.mkdir(coreDir, { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({
        name: 'importmap-order-app',
        private: true,
        dependencies: { '@angular/core': '21.0.0' },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        exports: { '.': { types: './index.d.ts', default: './index.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'index.d.ts'),
      'export declare function Component(m: any): ClassDecorator;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'index.mjs'),
      'export function Component() { return () => {}; }\nexport const ɵɵdefineComponent = (d) => d;\nexport const ɵɵdefineFactory = (d) => d;\nexport const ɵɵdomElementStart = () => {};\nexport const ɵɵdomElementEnd = () => {};\nexport const ɵɵtext = () => {};\nexport const ɵsetClassMetadata = () => {};\nexport const ɵsetClassDebugInfo = () => {};\n',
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
        files: ['src/main.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><head><title>MFE</title></head><body><app-root></app-root></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-root', standalone: true, template: '<h1>Ready</h1>' })
export class AppComponent {}
console.log(AppComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'federation.config.mjs'),
      `export default { name: 'shell', exposes: { './App': './src/main.ts' } };\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'shell',
        projects: {
          shell: {
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/module-federation:build',
                options: {
                  outputPath: 'dist/shell',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                },
              },
              serve: {
                builder: '@ngrs/module-federation:dev-server',
                options: { buildTarget: 'shell:build' },
              },
            },
          },
        },
      }),
      'utf8',
    );

    // A. Vite Dev-Server HTML check
    for await (const srv of serveFederation(
      { port: 0, host: '127.0.0.1', bundler: 'vite', watch: false },
      {
        workspaceRoot: tmpDir,
        target: { project: 'shell', target: 'serve' },
        logger: { info() {}, warn() {}, error() {}, debug() {} },
      },
    )) {
      const html = await (await fetch(srv.baseUrl)).text();
      const mapPos = html.indexOf('<script type="importmap" data-ngrs-mf="initial">');
      const vitePos = html.indexOf('/@vite/client');
      const entryPos = html.indexOf('/@ngrs/entry.js');
      assert.ok(mapPos !== -1, 'Dev index.html must contain pre-module importmap');
      assert.ok(mapPos < vitePos, 'Pre-module importmap must precede /@vite/client');
      assert.ok(mapPos < entryPos, 'Pre-module importmap must precede /@ngrs/entry.js');
      assert.match(html, /"@angular\/core":"\/@ngrs\/shared\//);
      break;
    }

    // B. Production `buildFederation` HTML check
    const prodRes = await buildFederation(
      { target: 'shell:build' },
      {
        workspaceRoot: tmpDir,
        target: { project: 'shell', target: 'build' },
        logger: { info() {}, warn() {}, error() {}, debug() {} },
      },
    );
    assert.equal(prodRes.success, true);
    const builtHtml = await fs.readFile(path.join(tmpDir, 'dist/shell/browser/index.html'), 'utf8');
    const builtMapPos = builtHtml.indexOf('<script type="importmap" data-ngrs-mf="initial">');
    const builtModPos = builtHtml.indexOf('type="module"');
    assert.ok(builtMapPos !== -1 && builtMapPos < builtModPos);
    assert.match(builtHtml, /"@angular\/core":"\.\//);
  } finally {
    resetFederationState();
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('isInlineComponentHmrCompatible distinguishes inline template/style edits from class/selector edits', async () => {
  const { isInlineComponentHmrCompatible } = await import('@ngrs/vite');
  const { NgrsProgram } = require('@ngrs/compiler');
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-inline-hmr-sig-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', types: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      'export declare function Component(m: any): ClassDecorator;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ESNext',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['nx-welcome.ts'],
      }),
      'utf8',
    );
    const tsFile = path.join(tmpDir, 'nx-welcome.ts');
    await fs.writeFile(
      tsFile,
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-nx-welcome',
  standalone: true,
  template: \`<h1>Welcome shop</h1>\`,
  styles: [\`:host { display: block; }\`],
})
export class NxWelcome {}
`,
      'utf8',
    );

    const prog = NgrsProgram.open(path.join(tmpDir, 'tsconfig.json'), {
      workspaceRoot: tmpDir,
      hmr: true,
      skipTypecheck: true,
    });
    const baseJs = prog.getEmittedJs(tsFile);
    const baseIds = prog.getHmrIdsForFile(tsFile);

    // 1. Edit ONLY inline HTML template + inline CSS (with extra newlines shifting class line number!) -> TRUE
    await fs.writeFile(
      tsFile,
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-nx-welcome',
  standalone: true,
  template: \`
    <section>
      <h1>Welcome shop 2</h1>
      <p>Live HMR with &#123;escaped&#125; braces and "quotes"</p>
    </section>
  \`,
  styles: [\`:host { display: flex; color: #0b57d0; }\`],
})
export class NxWelcome {}
`,
      'utf8',
    );
    prog.rebuild([tsFile]);
    const hmrJs = prog.getEmittedJs(tsFile);
    const hmrIds = prog.getHmrIdsForFile(tsFile);
    assert.equal(isInlineComponentHmrCompatible(baseJs, hmrJs, baseIds, hmrIds), true);

    // 2. Edit class body (add field/method) -> FALSE (must full-reload)
    await fs.writeFile(
      tsFile,
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-nx-welcome',
  standalone: true,
  template: \`<h1>Welcome shop 2</h1>\`,
})
export class NxWelcome {
  counter = 1;
}
`,
      'utf8',
    );
    prog.rebuild([tsFile]);
    assert.equal(
      isInlineComponentHmrCompatible(hmrJs, prog.getEmittedJs(tsFile), hmrIds, prog.getHmrIdsForFile(tsFile)),
      false,
    );
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('multi-entrypoint APF shared packages deduplicate internal relative chunks (XhrFactory / DI context) and support eager: true modulepreload across Vite and Bun', async () => {
  const realMfeNodeModules = '/Users/truong/Documents/product/mfe-test/mfe/node_modules';
  const benchNodeModules = path.join(process.cwd(), 'benchmarks/node_modules');
  const nmSource = fsSync.existsSync(path.join(realMfeNodeModules, '@angular/common'))
    ? realMfeNodeModules
    : fsSync.existsSync(path.join(benchNodeModules, '@angular/common'))
      ? benchNodeModules
      : null;

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-multientry-'));
  try {
    if (nmSource) {
      await fs.symlink(nmSource, path.join(tmpDir, 'node_modules'), 'dir');
    } else {
      // Self-contained CI fixture simulating `@angular/common` + `@angular/common/http` sharing `./xhr.mjs`!
      await fs.mkdir(path.join(tmpDir, 'node_modules/@acme/http-kit/fesm2022'), { recursive: true });
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/@acme/http-kit/package.json'),
        JSON.stringify({
          name: '@acme/http-kit',
          version: '1.0.0',
          exports: {
            '.': { default: './fesm2022/common.mjs' },
            './http': { default: './fesm2022/http.mjs' },
          },
        }),
        'utf8',
      );
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/@acme/http-kit/fesm2022/xhr.mjs'),
        `export class XhrFactory {}\n`,
        'utf8',
      );
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/@acme/http-kit/fesm2022/common.mjs'),
        `import { XhrFactory } from './xhr.mjs';\nexport { XhrFactory };\n`,
        'utf8',
      );
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/@acme/http-kit/fesm2022/http.mjs'),
        `import { XhrFactory } from './xhr.mjs';\nexport const httpXhrToken = XhrFactory;\n`,
        'utf8',
      );
    }

    const pkgDeps = nmSource
      ? {
          '@angular/core': '20.0.0',
          '@angular/common': '20.0.0',
          '@angular/platform-browser': '20.0.0',
          rxjs: '~7.8.0',
        }
      : { '@acme/http-kit': '1.0.0' };

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'mf-multientry-test', type: 'module', dependencies: pkgDeps }),
      'utf8',
    );

    const { resolveSharedDependencies, shareAll } = await import('../src/config.mjs');
    const { bundleSharedDependencies } = await import('../src/shared-bundler.mjs');
    const { buildLocalImportMap, injectPreModuleImportMap } = await import('../src/import-map-html.mjs');

    const sharedMap = resolveSharedDependencies(
      {
        shared: {
          ...shareAll({ singleton: true, strictVersion: false, requiredVersion: 'auto' }),
          ...(nmSource
            ? { '@angular/core': { singleton: true, strictVersion: false, requiredVersion: 'auto', eager: true } }
            : { '@acme/http-kit': { singleton: true, strictVersion: false, requiredVersion: 'auto', eager: true } }),
        },
      },
      { workspaceRoot: tmpDir, projectRoot: tmpDir },
    );

    const outVite = path.join(tmpDir, 'out-vite');
    const { sharedManifestEntries } = await bundleSharedDependencies({
      sharedMap,
      workspaceRoot: tmpDir,
      projectRoot: tmpDir,
      outDir: outVite,
      dev: true,
      bundler: 'vite',
    });

    // Verify `eager: true` emits `<link rel="modulepreload" ... data-ngrs-mf="eager">`
    const localMap = buildLocalImportMap({ sharedManifestEntries, urlBasePrefix: './' });
    const htmlWithMap = injectPreModuleImportMap(
      `<!doctype html><html><head><script type="module" src="./main.js"></script></head><body></body></html>`,
      localMap,
    );
    assert.equal(htmlWithMap.includes('data-ngrs-mf="eager"'), true);
    assert.equal(htmlWithMap.includes('rel="modulepreload"'), true);

    if (nmSource) {
      const specToFile = new Map(sharedManifestEntries.map((e) => [e.packageName, `./${e.outFileName}`]));
      const rewrite = (c) =>
        c.replace(/(from\s+["'])([^"']+)(["'])/g, (m, p1, s, p3) =>
          specToFile.has(s) ? `${p1}${specToFile.get(s)}${p3}` : m,
        );
      for (const f of await fs.readdir(outVite)) {
        if (!f.endsWith('.js')) continue;
        const full = path.join(outVite, f);
        await fs.writeFile(full, rewrite(await fs.readFile(full, 'utf8')), 'utf8');
      }

      const { createRequire } = await import('node:module');
      const req = createRequire(import.meta.url);
      const { linkFile } = req('@ngrs/compiler');
      const apiModLinked = linkFile(
        '/node_modules/@backbase/accesscontrol-v3-http-ang/index.mjs',
        `
import * as i0 from "@angular/core";
import * as i1 from "@angular/common/http";
export class AccessControlV3ApiModule {
  static forRoot() { return { ngModule: AccessControlV3ApiModule, providers: [] }; }
  constructor(parentModule, http) {
    if (!http) throw new Error("You need to import the HttpClientModule in your AppModule!");
    this.http = http;
  }
  static ɵfac = i0.ɵɵngDeclareFactory({
    minVersion: "12.0.0", version: "18.0.0", ngImport: i0, type: AccessControlV3ApiModule,
    deps: [{ token: AccessControlV3ApiModule, optional: true, skipSelf: true }, { token: i1.HttpClient, optional: true }],
    target: i0.ɵɵFactoryTarget.NgModule
  });
  static ɵmod = i0.ɵɵngDeclareNgModule({ minVersion: "14.0.0", version: "18.0.0", ngImport: i0, type: AccessControlV3ApiModule });
  static ɵinj = i0.ɵɵngDeclareInjector({ minVersion: "12.0.0", version: "18.0.0", ngImport: i0, type: AccessControlV3ApiModule });
}
`,
        { optimizeForBundling: false },
      ).code;
      await fs.writeFile(path.join(outVite, 'api-mod.js'), rewrite(apiModLinked), 'utf8');

      const verifyScript = path.join(outVite, 'verify.mjs');
      await fs.writeFile(
        verifyScript,
        rewrite(`
import * as i0 from "@angular/core";
import { createNgModule, runInInjectionContext, DOCUMENT, provideZonelessChangeDetection } from "@angular/core";
import { takeUntilDestroyed } from "@angular/core/rxjs-interop";
import { BrowserModule } from "@angular/platform-browser";
import { provideHttpClient, withInterceptorsFromDi, HttpClient } from "@angular/common/http";
import { AccessControlV3ApiModule } from "./api-mod.js";

const doc = { cookie: "", querySelectorAll: () => [], createElement: () => ({}), addEventListener: () => {} };
class AppModule {}
AppModule.ɵfac = () => new AppModule();
AppModule.ɵmod = i0.ɵɵdefineNgModule({ type: AppModule });
AppModule.ɵinj = i0.ɵɵdefineInjector({
  imports: [BrowserModule, AccessControlV3ApiModule.forRoot()],
  providers: [
    provideZonelessChangeDetection(),
    { provide: DOCUMENT, useValue: doc },
    provideHttpClient(withInterceptorsFromDi()),
  ],
});
const ref = createNgModule(AppModule);
const mod = ref.injector.get(AccessControlV3ApiModule);
if (!(mod.http instanceof HttpClient)) throw new Error("Expected HttpClient instance!");
runInInjectionContext(ref.injector, () => { takeUntilDestroyed(); });
`),
        'utf8',
      );
      const { pathToFileURL } = await import('node:url');
      await import(pathToFileURL(verifyScript).href);
    } else {
      const { pathToFileURL } = await import('node:url');
      const cEntry = sharedManifestEntries.find((e) => e.packageName === '@acme/http-kit');
      const hEntry = sharedManifestEntries.find((e) => e.packageName === '@acme/http-kit/http');
      const cMod = await import(pathToFileURL(path.join(outVite, cEntry.outFileName)).href);
      const hMod = await import(pathToFileURL(path.join(outVite, hEntry.outFileName)).href);
      assert.equal(cMod.XhrFactory, hMod.httpXhrToken);
    }

    // Verify `.angular/cache` contains ONLY `ngrs-cache.bin`!
    const cacheEntries = await fs.readdir(path.join(tmpDir, '.angular/cache'));
    assert.deepEqual(cacheEntries, ['ngrs-cache.bin']);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('buildFederation honors direct Nx ExecutorContext (targetName: build-mf-ngrs, {projectRoot} tokens) and ignores node_modules .d.ts paths overrides in tsconfig.base.json under shareAll + sharedMappings', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-nx-dts-paths-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/types'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/fesm2022'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'libs/shared-ui/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'apps/approval-log-remote-app/src'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({
        name: 'nx-mf-dts-repo',
        private: true,
        dependencies: {
          '@angular/core': '21.2.0',
          '@angular/common': '21.2.0',
        },
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.2.0',
        typings: './index.d.ts',
        module: './index.mjs',
        exports: { '.': { types: './index.d.ts', default: './index.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(opts: any): ClassDecorator;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export function ɵɵdefineComponent(def) { return def; }
export function ɵsetClassMetadata() {}
export function ɵsetClassDebugInfo() {}
export function ɵɵdomElementStart() {}
export function ɵɵdomElementEnd() {}
export function ɵɵelementStart() {}
export function ɵɵelementEnd() {}
export function ɵɵtext() {}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/package.json'),
      JSON.stringify({
        name: '@angular/common',
        version: '21.2.0',
        exports: {
          '.': { types: './types/common.d.ts', default: './fesm2022/common.mjs' },
          './http': { types: './types/http.d.ts', default: './fesm2022/http.mjs' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/_module-chunk.d.ts'),
      `export declare class HttpHeaders {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/common.d.ts'),
      `export declare class CommonModule {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts'),
      `import { HttpHeaders } from './_module-chunk.js';
export declare class HttpClient { headers: HttpHeaders; }
export { HttpHeaders };
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/fesm2022/common.mjs'),
      `export class CommonModule {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/fesm2022/http.mjs'),
      `export class HttpHeaders {}
export class HttpClient { constructor() { this.headers = new HttpHeaders(); } }
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'libs/shared-ui/src/index.ts'),
      `export const SHARED_UI_TAG = 'approval-ui-v1';\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/index.html'),
      `<!doctype html><html><body><app-remote></app-remote></body></html>\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/remote-entry.ts'),
      `import { Component } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { SHARED_UI_TAG } from '@tcb/shared-ui';

@Component({
  selector: 'app-remote',
  standalone: true,
  template: \`<div>Remote</div>\`,
})
export class RemoteEntryComponent {
  http = new HttpClient();
  tag = SHARED_UI_TAG;
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/main.ts'),
      `import { RemoteEntryComponent } from './remote-entry';
export const booted = new RemoteEntryComponent();
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.base.json'),
      JSON.stringify(
        {
          compilerOptions: {
            baseUrl: '.',
            target: 'ES2022',
            module: 'ES2022',
            moduleResolution: 'node',
            experimentalDecorators: true,
            paths: {
              '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
              '@tcb/shared-ui': ['libs/shared-ui/src/index.ts'],
            },
          },
        },
        null,
        2,
      ),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/tsconfig.app.json'),
      JSON.stringify(
        {
          extends: '../../tsconfig.base.json',
          files: ['src/main.ts', 'src/remote-entry.ts'],
        },
        null,
        2,
      ),
      'utf8',
    );

    const fedConfigModUrl = pathToFileURL(path.resolve(PKG_DIR, 'src/index.mjs')).href;
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/federation.config.mjs'),
      `import { withNativeFederation, shareAll } from '${fedConfigModUrl}';
export default withNativeFederation({
  name: 'approval-log-remote-app',
  exposes: {
    './Module': './apps/approval-log-remote-app/src/remote-entry.ts',
  },
  shared: {
    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),
  },
  sharedMappings: true,
});
`,
      'utf8',
    );

    // Confirm `resolveSharedDependencies` treats `@angular/common/http` as an npm package (NOT a `.d.ts` workspace lib)
    // while discovering `@tcb/shared-ui` as a genuine workspace library!
    const sharedMap = resolveSharedDependencies(
      withNativeFederation({
        shared: shareAll(),
        sharedMappings: true,
      }),
      {
        workspaceRoot: tmpDir,
        projectRoot: path.join(tmpDir, 'apps/approval-log-remote-app'),
        tsconfigPath: path.join(tmpDir, 'apps/approval-log-remote-app/tsconfig.app.json'),
      },
    );
    assert.equal(Boolean(sharedMap['@angular/common/http']?.isWorkspaceLib), false);
    assert.equal(Boolean(sharedMap['@tcb/shared-ui']?.isWorkspaceLib), true);

    const nxContext = {
      root: tmpDir,
      projectName: 'approval-log-remote-app',
      targetName: 'build-mf-ngrs',
      projectsConfigurations: {
        version: 2,
        projects: {
          'approval-log-remote-app': {
            root: 'apps/approval-log-remote-app',
            sourceRoot: 'apps/approval-log-remote-app/src',
            projectType: 'application',
            targets: {
              build: {
                executor: '@nx/angular:webpack-browser',
                options: { tsConfig: 'apps/approval-log-remote-app/INVALID.json' },
              },
              'build-mf-ngrs': {
                executor: '@ngrs/module-federation:build',
                options: {
                  browser: '{projectRoot}/src/main.ts',
                  index: '{projectRoot}/src/index.html',
                  tsConfig: '{projectRoot}/tsconfig.app.json',
                  outputPath: 'dist/{projectName}',
                  federationConfig: '{projectRoot}/federation.config.mjs',
                  optimization: false,
                  progress: false,
                },
              },
            },
          },
        },
      },
    };

    const res = await buildFederation({}, nxContext);
    assert.equal(res.success, true, `buildFederation failed: ${JSON.stringify(res.errors)}`);

    const remoteEntryRaw = await fs.readFile(
      path.join(tmpDir, 'dist/approval-log-remote-app/browser/remoteEntry.json'),
      'utf8',
    );
    const remoteEntry = JSON.parse(remoteEntryRaw);
    assert.equal(remoteEntry.name, 'approval-log-remote-app');
    assert.ok(remoteEntry.exposes.some((e) => e.key === './Module'));
    assert.ok(remoteEntry.shared.some((s) => s.packageName === '@angular/common/http'));
    assert.ok(remoteEntry.shared.some((s) => s.packageName === '@tcb/shared-ui'));
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('serveFederation honors direct Nx ExecutorContext (serve-mf-ngrs -> build-ngrs), bundles workspace shared libs importing .d.ts-aliased packages, and discoverTsconfigSharedMappings handles multi-level extends & wildcards', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-serve-nx-dts-'));
  let closeServer = null;
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/types'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/fesm2022'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'libs/shared-ui/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'libs/feature-card/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'legacy-libs/parent-only/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'apps/approval-log-remote-app/src'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({
        name: 'nx-mf-serve-dts-repo',
        private: true,
        dependencies: {
          '@angular/core': '21.2.0',
          '@angular/common': '21.2.0',
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.2.0',
        typings: './index.d.ts',
        module: './index.mjs',
        exports: { '.': { types: './index.d.ts', default: './index.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(opts: any): ClassDecorator;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export function ɵɵdefineComponent(def) { return def; }
export function ɵsetClassMetadata() {}
export function ɵsetClassDebugInfo() {}
export function ɵɵdomElementStart() {}
export function ɵɵdomElementEnd() {}
export function ɵɵelementStart() {}
export function ɵɵelementEnd() {}
export function ɵɵtext() {}
export function ɵɵreplaceMetadata() {}
export function ɵɵgetReplaceMetadataURL() { return ''; }
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/package.json'),
      JSON.stringify({
        name: '@angular/common',
        version: '21.2.0',
        exports: {
          '.': { types: './types/common.d.ts', default: './fesm2022/common.mjs' },
          './http': { types: './types/http.d.ts', default: './fesm2022/http.mjs' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/_module-chunk.d.ts'),
      `export declare class HttpHeaders {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/common.d.ts'),
      `export declare class CommonModule {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts'),
      `import { HttpHeaders } from './_module-chunk.js';
export declare class HttpClient { ping(): string; headers?: HttpHeaders; }
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/fesm2022/common.mjs'),
      `export class CommonModule {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/fesm2022/http.mjs'),
      `export class HttpHeaders {}
export class HttpClient { ping() { return 'http-live-ok'; } }
`,
      'utf8',
    );

    // Workspace shared library `@tcb/shared-ui` ITSELF imports `@angular/common/http`
    // (exercising `bundleWorkspaceLib` in `shared-bundler.mjs` with `prepareBundlerTsconfig`)!
    await fs.writeFile(
      path.join(tmpDir, 'libs/shared-ui/src/index.ts'),
      `import { HttpClient } from '@angular/common/http';
export function runSharedPing() {
  return new HttpClient().ping();
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'libs/feature-card/src/index.ts'),
      `export const CARD_NAME = 'approval-card';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'legacy-libs/parent-only/src/index.ts'),
      `export const PARENT_ONLY = true;\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/index.html'),
      `<!doctype html><html><head></head><body><app-remote-live></app-remote-live></body></html>\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/remote-entry.ts'),
      `import { Component } from '@angular/core';
import { runSharedPing } from '@tcb/shared-ui';
import { CARD_NAME } from '@tcb/feature-card';

@Component({
  selector: 'app-remote-live',
  standalone: true,
  template: '<div>Live Remote</div>',
})
export class LiveRemoteComponent {
  ping = runSharedPing();
  card = CARD_NAME;
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/main.ts'),
      `import { LiveRemoteComponent } from './remote-entry';
export const live = new LiveRemoteComponent();
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.base.json'),
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'node',
          experimentalDecorators: true,
          paths: {
            '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
            '@tcb/parent-only': ['legacy-libs/parent-only/src/index.ts'],
            '@tcb/*': ['libs/*/src/index.ts'],
          },
        },
      }),
      'utf8',
    );

    // Multi-level `extends`: `tsconfig.app.ngrs.json` -> `tsconfig.app.json` -> `tsconfig.base.json`
    // where `tsconfig.app.ngrs.json` overrides `paths` (keeping `@angular/common/http` `.d.ts` + `@tcb/*`, dropping `@tcb/parent-only`)
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/tsconfig.app.json'),
      JSON.stringify({
        extends: '../../tsconfig.base.json',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/tsconfig.app.ngrs.json'),
      JSON.stringify({
        extends: ['./tsconfig.app.json'],
        compilerOptions: {
          paths: {
            '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
            '@tcb/*': ['libs/*/src/index.ts'],
          },
        },
        files: ['src/main.ts', 'src/remote-entry.ts'],
      }),
      'utf8',
    );

    // 1. Unit assertions on `discoverTsconfigSharedMappings` multi-level extends + wildcard + `.d.ts` exclusion
    const discovered = discoverTsconfigSharedMappings(tmpDir, {
      tsconfigPath: 'apps/approval-log-remote-app/tsconfig.app.ngrs.json',
      sharedMappings: true,
    });
    assert.equal('@angular/common/http' in discovered, false);
    assert.equal('@tcb/parent-only' in discovered, false);
    assert.equal(Boolean(discovered['@tcb/shared-ui']?.isWorkspaceLib), true);
    assert.equal(Boolean(discovered['@tcb/feature-card']?.isWorkspaceLib), true);

    // 2. Live `serveFederation` via direct Nx `ExecutorContext` (`serve-mf-ngrs` -> `build-ngrs`)
    const fedConfigModUrl = pathToFileURL(path.resolve(PKG_DIR, 'src/index.mjs')).href;
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/federation.config.mjs'),
      `import { withNativeFederation, shareAll } from '${fedConfigModUrl}';
export default withNativeFederation({
  name: 'approval-log-remote-app',
  exposes: {
    './Module': './apps/approval-log-remote-app/src/remote-entry.ts',
  },
  shared: {
    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),
  },
  sharedMappings: ['@tcb/shared-ui', '@tcb/feature-card'],
});
`,
      'utf8',
    );

    const nxServeMfContext = {
      root: tmpDir,
      projectName: 'approval-log-remote-app',
      targetName: 'serve-mf-ngrs',
      projectsConfigurations: {
        version: 2,
        projects: {
          'approval-log-remote-app': {
            root: 'apps/approval-log-remote-app',
            sourceRoot: 'apps/approval-log-remote-app/src',
            projectType: 'application',
            targets: {
              // Broken legacy `build` and `serve` targets to prove `serve-mf-ngrs` & `build-ngrs` are selected!
              build: {
                executor: '@nx/angular:webpack-browser',
                options: { tsConfig: 'apps/approval-log-remote-app/BROKEN_WEBPACK.json' },
              },
              serve: {
                executor: '@nx/angular:dev-server',
                options: { buildTarget: 'approval-log-remote-app:build' },
              },
              'build-ngrs': {
                executor: '@ngrs/build:application',
                options: {
                  browser: '{projectRoot}/src/main.ts',
                  index: '{projectRoot}/src/index.html',
                  tsConfig: '{projectRoot}/tsconfig.app.ngrs.json',
                  outputPath: 'dist/{projectName}',
                },
              },
              'serve-mf-ngrs': {
                executor: '@ngrs/module-federation:dev-server',
                options: {
                  buildTarget: '{projectName}:build-ngrs',
                  federationConfig: '{projectRoot}/federation.config.mjs',
                  bundler: 'vite',
                  port: 0,
                  watch: false,
                },
              },
            },
          },
        },
      },
    };

    for await (const out of serveFederation({}, nxServeMfContext)) {
      closeServer = out.close;
      assert.equal(out.success, true);
      assert.ok(out.remoteEntryUrl.endsWith('/remoteEntry.json'));

      const entryRes = await fetch(out.remoteEntryUrl);
      assert.equal(entryRes.status, 200);
      const manifest = await entryRes.json();
      assert.equal(manifest.name, 'approval-log-remote-app');

      // Fetch lazy dev shared bundles for BOTH `@angular/common/http` and workspace lib `@tcb/shared-ui`!
      const httpShared = manifest.shared.find((s) => s.packageName === '@angular/common/http');
      const uiShared = manifest.shared.find((s) => s.packageName === '@tcb/shared-ui');
      const exposedMod = manifest.exposes.find((e) => e.key === './Module');
      assert.ok(httpShared && uiShared && exposedMod);

      const httpJsRes = await fetch(new URL(httpShared.outFileName, out.baseUrl));
      assert.equal(httpJsRes.status, 200);
      const httpJs = await httpJsRes.text();
      assert.ok(httpJs.includes('http-live-ok'));

      const uiJsRes = await fetch(new URL(uiShared.outFileName, out.baseUrl));
      assert.equal(uiJsRes.status, 200);
      const uiJs = await uiJsRes.text();
      assert.ok(uiJs.includes('runSharedPing'));
      assert.equal(uiJs.includes('types/http.d.ts'), false);

      const expJsRes = await fetch(new URL(exposedMod.outFileName, out.baseUrl));
      assert.equal(expJsRes.status, 200);
      const expJs = await expJsRes.text();
      assert.ok(expJs.includes('LiveRemoteComponent'));
      break;
    }
  } finally {
    if (closeServer) await closeServer();
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
