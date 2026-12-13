import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, symlink, utimes, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  buildFederation,
  compareSemver,
  discoverSecondaryEntryPoints,
  getFederationState,
  initFederation,
  loadRemoteModule,
  resetFederationState,
  resolveSharedDependencies,
  satisfiesRange,
  serveFederation,
  shareAll,
  withNativeFederation,
} from '@ngrs/module-federation';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const MF_PKG_DIR = path.resolve(__dirname, '..');
const NGRS_MF_BIN = path.resolve(MF_PKG_DIR, 'bin', 'ngrs-mf.mjs');

async function createMinimalAngularRemoteWorkspace(tmpDir) {
  const nm = path.join(tmpDir, 'node_modules');

  // Symlink @ngrs/module-federation into tmpDir/node_modules so federation.config.mjs can import it
  await mkdir(path.join(nm, '@ngrs'), { recursive: true });
  await symlink(
    MF_PKG_DIR,
    path.join(nm, '@ngrs', 'module-federation'),
    process.platform === 'win32' ? 'junction' : 'dir',
  );

  // Minimal @angular/core + @angular/common with secondary entry point (@angular/common/http)
  await mkdir(path.join(nm, '@angular', 'core'), { recursive: true });
  await writeFile(
    path.join(nm, '@angular', 'core', 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.1.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
      exports: {
        '.': { default: './index.mjs', types: './index.d.ts' },
      },
    }),
  );
  await writeFile(
    path.join(nm, '@angular', 'core', 'index.d.ts'),
    `export interface Component { selector?: string; standalone?: boolean; template?: string; templateUrl?: string; }
export declare function Component(m: Component): ClassDecorator;
export declare function ɵɵdefineComponent(d: any): any;
export declare function ɵɵdefineFactory(d: any): any;
`,
  );
  await writeFile(
    path.join(nm, '@angular', 'core', 'index.mjs'),
    `export const VERSION = '21.1.0';
export function Component() { return (c) => c; }
export function ɵɵdefineComponent(d) { globalThis.__ngDef = d; return d; }
export function ɵɵdefineFactory(d) { return d.factory; }
export function ɵɵdomElementStart(...a) { return a; }
export function ɵɵdomElementEnd(...a) { return a; }
export function ɵɵtext(...a) { return a; }
export function ɵsetClassMetadata(...a) { return a; }
export function ɵsetClassDebugInfo(...a) { return a; }
`,
  );

  await mkdir(path.join(nm, '@angular', 'common', 'http'), { recursive: true });
  await writeFile(
    path.join(nm, '@angular', 'common', 'package.json'),
    JSON.stringify({
      name: '@angular/common',
      version: '21.1.0',
      type: 'module',
      exports: {
        '.': { default: './index.mjs' },
        './http': { default: './http/index.mjs' },
        './testing': { default: './testing/index.mjs' },
      },
    }),
  );
  await writeFile(
    path.join(nm, '@angular', 'common', 'index.mjs'),
    `export const COMMON_FLAG = true;\n`,
  );
  await writeFile(
    path.join(nm, '@angular', 'common', 'http', 'index.mjs'),
    `export function provideHttpClient() { return { http: true }; }\n`,
  );

  // Project files
  await mkdir(path.join(tmpDir, 'src'), { recursive: true });
  await writeFile(
    path.join(tmpDir, 'package.json'),
    JSON.stringify(
      {
        name: 'mfe-orders',
        version: '1.0.0',
        dependencies: {
          '@angular/core': '^21.1.0',
          '@angular/common': '^21.1.0',
          'zone.js': '~0.15.0',
        },
        devDependencies: {
          '@ngrs/build': '^0.3.18',
          '@ngrs/module-federation': '^0.3.18',
        },
      },
      null,
      2,
    ),
  );

  await writeFile(
    path.join(tmpDir, 'angular.json'),
    JSON.stringify(
      {
        version: 1,
        projects: {
          'mfe-orders': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/module-federation:build',
                options: {
                  outputPath: 'dist/mfe-orders',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                },
                configurations: {
                  production: {
                    optimization: true,
                    outputHashing: 'none',
                  },
                  development: {
                    optimization: false,
                    sourceMap: true,
                    outputHashing: 'none',
                  },
                },
                defaultConfiguration: 'production',
              },
              serve: {
                builder: '@ngrs/module-federation:dev-server',
                options: {
                  buildTarget: 'mfe-orders:build:development',
                },
              },
            },
          },
        },
      },
      null,
      2,
    ),
  );

  await writeFile(
    path.join(tmpDir, 'tsconfig.app.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
      },
      files: ['src/main.ts', 'src/remote-widget.component.ts'],
    }),
  );

  await writeFile(
    path.join(tmpDir, 'src', 'index.html'),
    `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
  );

  await writeFile(
    path.join(tmpDir, 'src', 'remote-widget.component.ts'),
    `import { Component } from '@angular/core';

@Component({
  selector: 'mfe-orders-widget',
  standalone: true,
  template: '<section class="orders-widget">Orders Micro-Frontend Ready</section>',
})
export class RemoteWidgetComponent {
  readonly title = 'Orders Widget';
}
`,
  );

  await writeFile(
    path.join(tmpDir, 'src', 'main.ts'),
    `import { Component } from '@angular/core';
import { RemoteWidgetComponent } from './remote-widget.component';

@Component({
  selector: 'app-root',
  standalone: true,
  template: '<h1>Orders Remote Standalone</h1>',
})
export class AppComponent {}

console.log(AppComponent, RemoteWidgetComponent);
`,
  );

  await writeFile(
    path.join(tmpDir, 'federation.config.mjs'),
    `import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: 'mfe-orders',
  exposes: {
    './RemoteWidget': './src/remote-widget.component.ts',
  },
  shared: {
    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),
  },
});
`,
  );
}

test('config: shareAll + secondary entry point discovery + skip list', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-config-'));
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);

    const commonPkgDir = path.join(tmpDir, 'node_modules', '@angular', 'common');
    const secondaries = discoverSecondaryEntryPoints('@angular/common', commonPkgDir);
    assert.ok(secondaries.includes('@angular/common/http'), 'should discover @angular/common/http');
    assert.equal(
      secondaries.includes('@angular/common/testing'),
      false,
      'should skip /testing secondary entry point',
    );

    const config = withNativeFederation({
      name: 'mfe-orders',
      shared: {
        ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),
      },
    });
    const resolved = resolveSharedDependencies(config, {
      workspaceRoot: tmpDir,
      projectRoot: tmpDir,
    });

    assert.ok(resolved['@angular/core'], 'should include @angular/core');
    assert.equal(resolved['@angular/core'].version, '21.1.0');
    assert.equal(resolved['@angular/core'].singleton, true);
    assert.ok(resolved['@angular/common'], 'should include @angular/common');
    assert.ok(resolved['@angular/common/http'], 'should include secondary @angular/common/http');
    assert.equal(resolved['zone.js'], undefined, 'should skip zone.js by default');
    assert.equal(resolved['@ngrs/build'], undefined, 'should skip @ngrs/* by default');
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('runtime: semver negotiation, singleton resolution, non-singleton scopes & import map injection', async () => {
  assert.ok(compareSemver('21.2.0', '21.1.9') > 0);
  assert.equal(compareSemver('21.1.0', '21.1.0'), 0);
  assert.ok(compareSemver('20.9.0', '21.0.0') < 0);

  assert.equal(satisfiesRange('21.2.3', '^21.0.0'), true);
  assert.equal(satisfiesRange('22.0.0', '^21.0.0'), false);
  assert.equal(satisfiesRange('21.0.5', '~21.0.0'), true);
  assert.equal(satisfiesRange('21.1.0', '~21.0.0'), false);
  assert.equal(satisfiesRange('21.0.0', 'auto'), true);

  resetFederationState();

  const appendedScripts = [];
  const prevDocument = globalThis.document;
  const prevFetch = globalThis.fetch;
  const prevLocation = globalThis.location;

  try {
    globalThis.location = { href: 'http://localhost:4200/' };
    globalThis.document = {
      head: {
        appendChild(node) {
          appendedScripts.push(node);
          return node;
        },
      },
      createElement(tag) {
        return { tagName: tag.toUpperCase(), type: '', textContent: '', dataset: {} };
      },
    };

    const manifests = {
      'http://localhost:4200/remoteEntry.json': {
        name: 'shell',
        shared: [
          {
            packageName: '@angular/core',
            outFileName: 'angular_core-21.0.0.js',
            version: '21.0.0',
            requiredVersion: '^21.0.0',
            singleton: true,
            strictVersion: true,
          },
          {
            packageName: 'date-fns',
            outFileName: 'date_fns-3.0.0.js',
            version: '3.0.0',
            requiredVersion: '^3.0.0',
            singleton: false,
            strictVersion: false,
          },
        ],
        exposes: [],
      },
      'http://localhost:4201/remoteEntry.json': {
        name: 'mfe-orders',
        shared: [
          {
            packageName: '@angular/core',
            outFileName: 'angular_core-21.1.0.js',
            version: '21.1.0',
            requiredVersion: '^21.0.0',
            singleton: true,
            strictVersion: true,
          },
          {
            packageName: 'date-fns',
            outFileName: 'date_fns-4.1.0.js',
            version: '4.1.0',
            requiredVersion: '^4.0.0',
            singleton: false,
            strictVersion: false,
          },
        ],
        exposes: [{ key: './RemoteWidget', outFileName: 'exposed-RemoteWidget-abc12345.js' }],
      },
    };

    globalThis.fetch = async (url) => {
      const data = manifests[String(url)];
      if (!data) {
        return { ok: false, status: 404, async json() { return {}; } };
      }
      return { ok: true, status: 200, async json() { return data; } };
    };

    const state = await initFederation({
      'mfe-orders': 'http://localhost:4201/remoteEntry.json',
    });

    assert.equal(appendedScripts.length, 1, 'should inject one <script type="importmap">');
    assert.equal(appendedScripts[0].type, 'importmap');

    const importMap = JSON.parse(appendedScripts[0].textContent);
    // Singleton @angular/core should negotiate up to highest compatible version 21.1.0 from remote
    assert.equal(
      importMap.imports['@angular/core'],
      'http://localhost:4201/angular_core-21.1.0.js',
    );
    // Non-singleton date-fns: host keeps 3.0.0 in top-level imports, remote gets 4.1.0 in scopes!
    assert.equal(importMap.imports['date-fns'], 'http://localhost:4200/date_fns-3.0.0.js');
    assert.equal(
      importMap.scopes['http://localhost:4201/']['date-fns'],
      'http://localhost:4201/date_fns-4.1.0.js',
    );

    // Verify exposed module URL lookup
    const fedState = getFederationState();
    assert.equal(fedState.initialized, true);
    assert.equal(
      fedState.remotes.get('mfe-orders').exposes.get('./RemoteWidget'),
      'http://localhost:4201/exposed-RemoteWidget-abc12345.js',
    );

    // Calling loadRemoteModule with unknown remote throws descriptive error
    await assert.rejects(
      () => loadRemoteModule({ remoteName: 'missing-remote', exposedModule: './X' }),
      /Unknown remote "missing-remote"/,
    );
  } finally {
    globalThis.document = prevDocument;
    globalThis.fetch = prevFetch;
    globalThis.location = prevLocation;
    resetFederationState();
  }
});

test('buildFederation: builds real Angular 21 remote with remoteEntry.json, shared ESM & externalized exposed component', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-build-'));
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);

    const result = await buildFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-orders',
      configuration: 'production',
      progress: false,
    });

    assert.equal(result.success, true, 'federation build should succeed');
    assert.ok(result.remoteEntry, 'should return remoteEntry manifest');
    assert.equal(result.remoteEntry.name, 'mfe-orders');

    // 1. Check remoteEntry.json on disk
    assert.ok(fs.existsSync(result.remoteEntryPath), 'remoteEntry.json should exist on disk');
    const manifestOnDisk = JSON.parse(await readFile(result.remoteEntryPath, 'utf8'));
    assert.equal(manifestOnDisk.name, 'mfe-orders');

    const coreShared = manifestOnDisk.shared.find((s) => s.packageName === '@angular/core');
    assert.ok(coreShared, 'remoteEntry.json should list @angular/core in shared');
    assert.equal(coreShared.version, '21.1.0');
    assert.equal(coreShared.singleton, true);

    const commonHttpShared = manifestOnDisk.shared.find(
      (s) => s.packageName === '@angular/common/http',
    );
    assert.ok(commonHttpShared, 'remoteEntry.json should list @angular/common/http in shared');

    // 2. Check shared ESM file on disk
    const coreBundlePath = path.join(result.outputPath, coreShared.outFileName);
    assert.ok(fs.existsSync(coreBundlePath), 'shared @angular/core ESM file should exist');
    const coreBundleCode = await readFile(coreBundlePath, 'utf8');
    assert.match(coreBundleCode, /ɵɵdefineComponent/, 'shared @angular/core should export Ivy runtime');

    // 3. Check exposed module ESM file on disk
    const exposedEntry = manifestOnDisk.exposes.find((e) => e.key === './RemoteWidget');
    assert.ok(exposedEntry, 'remoteEntry.json should expose ./RemoteWidget');
    const exposedPath = path.join(result.outputPath, exposedEntry.outFileName);
    assert.ok(fs.existsSync(exposedPath), 'exposed ESM chunk should exist on disk');
    const exposedCode = await readFile(exposedPath, 'utf8');
    assert.match(
      exposedCode,
      /Orders Micro-Frontend Ready/,
      'exposed chunk should contain compiled template',
    );
    assert.match(
      exposedCode,
      /from\s*['"]@angular\/core['"]/,
      'exposed chunk MUST keep @angular/core external for browser Import Map sharing',
    );

    // 4. Check main app bundle also keeps @angular/core external
    const mainBundle = await readFile(path.join(result.outputPath, 'main.js'), 'utf8');
    assert.match(
      mainBundle,
      /from\s*['"]@angular\/core['"]/,
      'main bundle MUST keep @angular/core external for browser Import Map sharing',
    );
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('serveFederation: serves CORS-enabled /remoteEntry.json, /@ngrs/shared/* and /@ngrs/exposed/*', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-serve-'));
  let handle = null;
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);

    const gen = serveFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-orders',
      host: '127.0.0.1',
      port: 0,
      progress: false,
    });
    const first = await gen.next();
    handle = first.value;
    assert.equal(handle.success, true, 'serveFederation should start successfully');
    assert.ok(handle.baseUrl, 'should return baseUrl');

    // 1. OPTIONS preflight returns 204 + CORS headers
    const preflight = await fetch(`${handle.baseUrl}remoteEntry.json`, { method: 'OPTIONS' });
    assert.equal(preflight.status, 204);
    assert.equal(preflight.headers.get('access-control-allow-origin'), '*');

    // 2. GET /remoteEntry.json
    const reRes = await fetch(`${handle.baseUrl}remoteEntry.json`);
    assert.equal(reRes.status, 200);
    assert.equal(reRes.headers.get('access-control-allow-origin'), '*');
    const reJson = await reRes.json();
    assert.equal(reJson.name, 'mfe-orders');

    const coreShared = reJson.shared.find((s) => s.packageName === '@angular/core');
    assert.ok(coreShared, 'dev remoteEntry.json should include @angular/core');
    assert.match(coreShared.outFileName, /^@ngrs\/shared\//);

    const exposedWidget = reJson.exposes.find((e) => e.key === './RemoteWidget');
    assert.ok(exposedWidget, 'dev remoteEntry.json should include ./RemoteWidget');
    assert.match(exposedWidget.outFileName, /^@ngrs\/exposed\//);

    // 3. GET /@ngrs/shared/...
    const sharedRes = await fetch(`${handle.baseUrl}${coreShared.outFileName}`);
    assert.equal(sharedRes.status, 200);
    assert.equal(sharedRes.headers.get('access-control-allow-origin'), '*');
    assert.match(sharedRes.headers.get('content-type') || '', /javascript/);
    const sharedBody = await sharedRes.text();
    assert.match(sharedBody, /ɵɵdefineComponent/);

    // 4. GET /@ngrs/exposed/...
    const exposedRes = await fetch(`${handle.baseUrl}${exposedWidget.outFileName}`);
    assert.equal(exposedRes.status, 200);
    assert.equal(exposedRes.headers.get('access-control-allow-origin'), '*');
    const exposedBody = await exposedRes.text();
    assert.match(exposedBody, /Orders Micro-Frontend Ready/);
    assert.match(exposedBody, /from\s*['"]@angular\/core['"]/);

    await handle.close();
    handle = null;
    await gen.return();
  } finally {
    if (handle?.close) {
      await handle.close().catch(() => {});
    }
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('CLI: ngrs-mf init scaffolds federation.config.mjs, splits main.ts -> bootstrap.ts and updates angular.json', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-cli-'));
  try {
    await mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await writeFile(
      path.join(tmpDir, 'angular.json'),
      `{
  // Keep this JSONC comment intact!
  "version": 1,
  "projects": {
    "remote-demo": {
      "projectType": "application",
      "root": "",
      "sourceRoot": "src",
      "architect": {
        "build": {
          "builder": "@ngrs/build:application",
          "options": {
            "outputPath": "dist/remote-demo",
            "index": "src/index.html",
            "browser": "src/main.ts",
            "tsConfig": "tsconfig.app.json"
          }
        },
        "serve": {
          "builder": "@ngrs/build:dev-server",
          "options": {
            "buildTarget": "remote-demo:build:development"
          }
        }
      }
    }
  }
}
`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'main.ts'),
      `import { bootstrapApplication } from '@angular/platform-browser';\nconsole.log(bootstrapApplication);\n`,
    );

    const out = execFileSync(
      process.execPath,
      [NGRS_MF_BIN, 'init', '--type', 'remote', '--port', '4205'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.match(out, /Created federation\.config\.mjs/);
    assert.match(out, /Updated angular\.json for "remote-demo" \(remote, port 4205\)/);

    const fedConfig = await readFile(path.join(tmpDir, 'federation.config.mjs'), 'utf8');
    assert.match(fedConfig, /name:\s*['"]remote-demo['"]/);
    assert.match(fedConfig, /exposes:/);

    const bootstrapTs = await readFile(path.join(tmpDir, 'src', 'bootstrap.ts'), 'utf8');
    assert.match(bootstrapTs, /bootstrapApplication/);

    const mainTs = await readFile(path.join(tmpDir, 'src', 'main.ts'), 'utf8');
    assert.match(mainTs, /initFederation/);
    assert.match(mainTs, /import\('\.\/bootstrap'\)/);

    const angularJson = await readFile(path.join(tmpDir, 'angular.json'), 'utf8');
    assert.match(angularJson, /Keep this JSONC comment intact!/);
    assert.match(angularJson, /@ngrs\/module-federation:build/);
    assert.match(angularJson, /@ngrs\/module-federation:dev-server/);
    assert.match(angularJson, /"port":\s*4205/);
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

async function createMinimalNxMonorepoWorkspace(tmpDir) {
  const nm = path.join(tmpDir, 'node_modules');
  await mkdir(path.join(nm, '@ngrs'), { recursive: true });
  await symlink(
    MF_PKG_DIR,
    path.join(nm, '@ngrs', 'module-federation'),
    process.platform === 'win32' ? 'junction' : 'dir',
  );

  // Minimal @angular/core with Injectable + Component
  await mkdir(path.join(nm, '@angular', 'core'), { recursive: true });
  await writeFile(
    path.join(nm, '@angular', 'core', 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.1.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
      exports: { '.': { default: './index.mjs', types: './index.d.ts' } },
    }),
  );
  await writeFile(
    path.join(nm, '@angular', 'core', 'index.d.ts'),
    `export interface Component { selector?: string; standalone?: boolean; template?: string; templateUrl?: string; }
export interface Injectable { providedIn?: 'root' | 'platform' | 'any' | null; }
export declare function Component(m: Component): ClassDecorator;
export declare function Injectable(m?: Injectable): ClassDecorator;
export declare function ɵɵdefineComponent(d: any): any;
export declare function ɵɵdefineInjectable(d: any): any;
export declare function ɵɵdefineFactory(d: any): any;
`,
  );
  await writeFile(
    path.join(nm, '@angular', 'core', 'index.mjs'),
    `export const VERSION = '21.1.0';
export function Component() { return (c) => c; }
export function Injectable() { return (c) => c; }
export function ɵɵdefineComponent(d) { globalThis.__ngDef = d; return d; }
export function ɵɵdefineInjectable(d) { return d; }
export function ɵɵdefineFactory(d) { return d.factory; }
export function ɵɵdomElementStart(...a) { return a; }
export function ɵɵdomElementEnd(...a) { return a; }
export function ɵɵtext(...a) { return a; }
export function ɵsetClassMetadata(...a) { return a; }
export function ɵsetClassDebugInfo(...a) { return a; }
`,
  );

  // Root package.json + nx.json + tsconfig.base.json (ZERO angular.json!)
  await writeFile(
    path.join(tmpDir, 'package.json'),
    JSON.stringify(
      {
        name: 'nx-mfe-workspace',
        version: '1.0.0',
        dependencies: { '@angular/core': '^21.1.0' },
      },
      null,
      2,
    ),
  );
  await writeFile(
    path.join(tmpDir, 'nx.json'),
    JSON.stringify({ $schema: './node_modules/nx/schemas/nx-schema.json' }, null, 2),
  );
  await writeFile(
    path.join(tmpDir, 'tsconfig.base.json'),
    JSON.stringify(
      {
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          baseUrl: '.',
          paths: {
            '@myorg/auth': ['libs/auth/src/index.ts'],
            '@myorg/ui': ['libs/ui/src/index.ts'],
          },
        },
      },
      null,
      2,
    ),
  );

  // Nx internal library 1: @myorg/auth (singleton Injectable service)
  await mkdir(path.join(tmpDir, 'libs', 'auth', 'src'), { recursive: true });
  await writeFile(
    path.join(tmpDir, 'libs', 'auth', 'project.json'),
    JSON.stringify({ name: 'auth', projectType: 'library', sourceRoot: 'libs/auth/src' }, null, 2),
  );
  await writeFile(
    path.join(tmpDir, 'libs', 'auth', 'src', 'auth.service.ts'),
    `import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class AuthService {
  readonly token = 'AUTH_TOKEN_V1';
}
`,
  );
  await writeFile(
    path.join(tmpDir, 'libs', 'auth', 'src', 'index.ts'),
    `export { AuthService } from './auth.service';\n`,
  );

  // Nx internal library 2: @myorg/ui (imports @myorg/auth!)
  await mkdir(path.join(tmpDir, 'libs', 'ui', 'src'), { recursive: true });
  await writeFile(
    path.join(tmpDir, 'libs', 'ui', 'project.json'),
    JSON.stringify({ name: 'ui', projectType: 'library', sourceRoot: 'libs/ui/src' }, null, 2),
  );
  await writeFile(
    path.join(tmpDir, 'libs', 'ui', 'src', 'badge.component.ts'),
    `import { Component } from '@angular/core';
import { AuthService } from '@myorg/auth';

@Component({
  selector: 'myorg-badge',
  standalone: true,
  template: '<span class="badge">Shared UI Badge</span>',
})
export class BadgeComponent {
  readonly authRef = AuthService;
}
`,
  );
  await writeFile(
    path.join(tmpDir, 'libs', 'ui', 'src', 'index.ts'),
    `export { BadgeComponent } from './badge.component';\n`,
  );

  // Nx Remote App: apps/mfe-orders
  await mkdir(path.join(tmpDir, 'apps', 'mfe-orders', 'src'), { recursive: true });
  await writeFile(
    path.join(tmpDir, 'apps', 'mfe-orders', 'project.json'),
    JSON.stringify(
      {
        name: 'mfe-orders',
        projectType: 'application',
        sourceRoot: 'apps/mfe-orders/src',
        targets: {
          build: {
            executor: '@ngrs/module-federation:build',
            options: {
              outputPath: 'dist/apps/mfe-orders',
              index: 'apps/mfe-orders/src/index.html',
              browser: 'apps/mfe-orders/src/main.ts',
              tsConfig: 'apps/mfe-orders/tsconfig.app.json',
            },
            configurations: {
              production: { optimization: true, outputHashing: 'none' },
              development: { optimization: false, sourceMap: true, outputHashing: 'none' },
            },
            defaultConfiguration: 'production',
          },
          serve: {
            executor: '@ngrs/module-federation:dev-server',
            options: {
              buildTarget: 'mfe-orders:build:development',
            },
          },
        },
      },
      null,
      2,
    ),
  );
  await writeFile(
    path.join(tmpDir, 'apps', 'mfe-orders', 'tsconfig.app.json'),
    JSON.stringify({
      extends: '../../tsconfig.base.json',
      files: ['src/main.ts', 'src/remote-widget.component.ts'],
    }),
  );
  await writeFile(
    path.join(tmpDir, 'apps', 'mfe-orders', 'src', 'index.html'),
    `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
  );
  await writeFile(
    path.join(tmpDir, 'apps', 'mfe-orders', 'src', 'remote-widget.component.ts'),
    `import { Component } from '@angular/core';
import { AuthService } from '@myorg/auth';
import { BadgeComponent } from '@myorg/ui';

@Component({
  selector: 'mfe-orders-widget',
  standalone: true,
  template: '<div>Nx Orders Widget</div>',
})
export class RemoteWidgetComponent {
  readonly deps = [AuthService, BadgeComponent];
}
`,
  );
  await writeFile(
    path.join(tmpDir, 'apps', 'mfe-orders', 'src', 'main.ts'),
    `import { Component } from '@angular/core';
import { AuthService } from '@myorg/auth';
import { RemoteWidgetComponent } from './remote-widget.component';

@Component({
  selector: 'app-root',
  standalone: true,
  template: '<h1>Nx Remote Orders</h1>',
})
export class AppComponent {
  readonly auth = AuthService;
}
console.log(AppComponent, RemoteWidgetComponent);
`,
  );
  await writeFile(
    path.join(tmpDir, 'apps', 'mfe-orders', 'federation.config.mjs'),
    `import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: 'mfe-orders',
  exposes: {
    './RemoteWidget': './src/remote-widget.component.ts',
  },
  shared: {
    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),
  },
  sharedMappings: true,
});
`,
  );
}

test('Nx Monorepo: build executor shares tsconfig.base.json TS libs (@myorg/auth, @myorg/ui) as singletons with zero duplication', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-nx-build-'));
  try {
    await createMinimalNxMonorepoWorkspace(tmpDir);

    const localReq = createRequire(import.meta.url);
    const nxBuildExecutor = localReq(path.join(MF_PKG_DIR, 'src', 'executors', 'build', 'index.cjs'));

    const gen = nxBuildExecutor(
      { progress: false },
      { root: tmpDir, projectName: 'mfe-orders', targetName: 'build', configurationName: 'production' },
    );
    const { value: result } = await gen.next();
    await gen.return();

    assert.equal(result.success, true, 'Nx federation build executor should succeed');

    const manifest = JSON.parse(await readFile(result.remoteEntryPath, 'utf8'));
    const authShared = manifest.shared.find((s) => s.packageName === '@myorg/auth');
    const uiShared = manifest.shared.find((s) => s.packageName === '@myorg/ui');
    const coreShared = manifest.shared.find((s) => s.packageName === '@angular/core');

    assert.ok(coreShared, 'should share @angular/core');
    assert.ok(authShared, 'should share Nx workspace lib @myorg/auth');
    assert.equal(authShared.singleton, true);
    assert.ok(uiShared, 'should share Nx workspace lib @myorg/ui');
    assert.equal(uiShared.singleton, true);

    // @myorg/auth compiled by Rust Ivy & keeps @angular/core external
    const authCode = await readFile(path.join(result.outputPath, authShared.outFileName), 'utf8');
    assert.match(authCode, /AUTH_TOKEN_V1/);
    assert.match(authCode, /ɵɵdefineInjectable/);
    assert.match(authCode, /from\s*['"]@angular\/core['"]/);

    // @myorg/ui compiled by Rust Ivy & keeps BOTH @angular/core AND @myorg/auth external!
    const uiCode = await readFile(path.join(result.outputPath, uiShared.outFileName), 'utf8');
    assert.match(uiCode, /Shared UI Badge/);
    assert.match(uiCode, /from\s*['"]@angular\/core['"]/);
    assert.match(uiCode, /from\s*['"]@myorg\/auth['"]/);
    assert.doesNotMatch(uiCode, /AUTH_TOKEN_V1/, '@myorg/ui MUST NOT inline @myorg/auth');

    // Exposed RemoteWidget keeps @angular/core, @myorg/auth, and @myorg/ui external!
    const exposed = manifest.exposes.find((e) => e.key === './RemoteWidget');
    const exposedCode = await readFile(path.join(result.outputPath, exposed.outFileName), 'utf8');
    assert.match(exposedCode, /Nx Orders Widget/);
    assert.match(exposedCode, /from\s*['"]@angular\/core['"]/);
    assert.match(exposedCode, /from\s*['"]@myorg\/auth['"]/);
    assert.match(exposedCode, /from\s*['"]@myorg\/ui['"]/);
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Nx Monorepo: dev-server executor serves shared Nx TS libs and rebuilds them live on file edit', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-nx-serve-'));
  let handle = null;
  try {
    await createMinimalNxMonorepoWorkspace(tmpDir);

    const localReq = createRequire(import.meta.url);
    const nxServeExecutor = localReq(
      path.join(MF_PKG_DIR, 'src', 'executors', 'dev-server', 'index.cjs'),
    );

    const gen = nxServeExecutor(
      { host: '127.0.0.1', port: 0, progress: false },
      { root: tmpDir, projectName: 'mfe-orders', targetName: 'serve' },
    );
    const { value } = await gen.next();
    handle = value;
    assert.equal(handle.success, true);

    const reRes = await fetch(`${handle.baseUrl}remoteEntry.json`);
    const reJson = await reRes.json();
    const authShared = reJson.shared.find((s) => s.packageName === '@myorg/auth');
    assert.ok(authShared, 'dev remoteEntry.json should include @myorg/auth');

    // 1. Initial fetch returns V1
    const v1Res = await fetch(`${handle.baseUrl}${authShared.outFileName}`);
    assert.equal(v1Res.status, 200);
    const v1Code = await v1Res.text();
    assert.match(v1Code, /AUTH_TOKEN_V1/);

    // 2. Edit libs/auth/src/auth.service.ts on disk and bump mtime
    const authFile = path.join(tmpDir, 'libs', 'auth', 'src', 'auth.service.ts');
    await writeFile(
      authFile,
      `import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class AuthService {
  readonly token = 'AUTH_TOKEN_V2_LIVE';
}
`,
    );
    const future = new Date(Date.now() + 2000);
    await utimes(authFile, future, future);

    // 3. Re-fetching the same /@ngrs/shared/ URL automatically rebuilds and serves V2!
    const v2Res = await fetch(`${handle.baseUrl}${authShared.outFileName}`);
    assert.equal(v2Res.status, 200);
    const v2Code = await v2Res.text();
    assert.match(v2Code, /AUTH_TOKEN_V2_LIVE/);

    await handle.close();
    handle = null;
    await gen.return();
  } finally {
    if (handle?.close) {
      await handle.close().catch(() => {});
    }
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('CLI: ngrs-mf init supports pure Nx monorepo (nx.json + project.json + sharedMappings)', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-nx-cli-'));
  try {
    await writeFile(path.join(tmpDir, 'nx.json'), JSON.stringify({ version: 2 }, null, 2));
    await writeFile(path.join(tmpDir, 'tsconfig.base.json'), JSON.stringify({ compilerOptions: { paths: {} } }));
    await mkdir(path.join(tmpDir, 'apps', 'mfe-orders', 'src'), { recursive: true });
    await writeFile(
      path.join(tmpDir, 'apps', 'mfe-orders', 'project.json'),
      `{
  // Keep Nx JSONC comment!
  "name": "mfe-orders",
  "projectType": "application",
  "sourceRoot": "apps/mfe-orders/src",
  "targets": {
    "build": {
      "executor": "@ngrs/nx:application",
      "options": {}
    },
    "serve": {
      "executor": "@ngrs/nx:dev-server",
      "options": {}
    }
  }
}
`,
    );
    await writeFile(
      path.join(tmpDir, 'apps', 'mfe-orders', 'src', 'main.ts'),
      `console.log('nx bootstrap');\n`,
    );

    const out = execFileSync(
      process.execPath,
      [NGRS_MF_BIN, 'init', '--type', 'remote', '--project', 'mfe-orders', '--port', '4202'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.match(out, /apps\/mfe-orders\/federation\.config\.mjs/);
    assert.match(out, /apps\/mfe-orders\/project\.json/);

    const fedConfig = await readFile(
      path.join(tmpDir, 'apps', 'mfe-orders', 'federation.config.mjs'),
      'utf8',
    );
    assert.match(fedConfig, /'@myorg\/auth':\s*\{\s*singleton:\s*true\s*\}/);

    const projJson = await readFile(
      path.join(tmpDir, 'apps', 'mfe-orders', 'project.json'),
      'utf8',
    );
    assert.match(projJson, /Keep Nx JSONC comment!/);
    assert.match(projJson, /@ngrs\/module-federation:build/);
    assert.match(projJson, /@ngrs\/module-federation:dev-server/);
    assert.match(projJson, /"port":\s*4202/);
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('buildFederation: features.ignoreUnusedDeps skips unimported shared packages & CLI init --type shell creates federation.manifest.json', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-unused-'));
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);
    // Enable ignoreUnusedDeps: app only imports @angular/core, NOT @angular/common or @angular/common/http
    await writeFile(
      path.join(tmpDir, 'federation.config.mjs'),
      `import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: 'mfe-orders',
  exposes: { './RemoteWidget': './src/remote-widget.component.ts' },
  shared: { ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }) },
  features: { ignoreUnusedDeps: true },
});
`,
    );

    const res = await buildFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-orders',
      configuration: 'production',
      progress: false,
    });
    assert.equal(res.success, true);
    const sharedNames = res.remoteEntry.shared.map((s) => s.packageName);
    assert.ok(sharedNames.includes('@angular/core'), 'used @angular/core must be retained');
    assert.equal(
      sharedNames.includes('@angular/common'),
      false,
      'unused @angular/common should be skipped when ignoreUnusedDeps: true',
    );
    assert.equal(
      sharedNames.includes('@angular/common/http'),
      false,
      'unused @angular/common/http should be skipped when ignoreUnusedDeps: true',
    );

    // Test CLI init --type shell --remotes ...
    const shellDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-shell-cli-'));
    try {
      await mkdir(path.join(shellDir, 'src'), { recursive: true });
      await writeFile(
        path.join(shellDir, 'angular.json'),
        JSON.stringify({
          version: 1,
          projects: {
            shell: {
              projectType: 'application',
              root: '',
              sourceRoot: 'src',
              architect: { build: { builder: '@ngrs/build:application', options: {} }, serve: { builder: '@ngrs/build:dev-server', options: {} } },
            },
          },
        }),
      );
      await writeFile(path.join(shellDir, 'src', 'main.ts'), `console.log('shell');\n`);
      execFileSync(
        process.execPath,
        [
          NGRS_MF_BIN,
          'init',
          '--type',
          'shell',
          '--port',
          '4200',
          '--remotes',
          'mfe-orders=http://localhost:4201/remoteEntry.json',
        ],
        { cwd: shellDir, encoding: 'utf8' },
      );
      const manifest = JSON.parse(
        await readFile(path.join(shellDir, 'public', 'federation.manifest.json'), 'utf8'),
      );
      assert.equal(manifest['mfe-orders'], 'http://localhost:4201/remoteEntry.json');
    } finally {
      await rm(shellDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
    }
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('config: wildcard tsconfig.base.json paths only resolve Nx libs explicitly declared in shared', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-wildcard-'));
  try {
    await mkdir(path.join(tmpDir, 'libs', 'auth', 'src'), { recursive: true });
    await mkdir(path.join(tmpDir, 'libs', 'core', 'src'), { recursive: true });
    await mkdir(path.join(tmpDir, 'libs', 'heavy-feature', 'src'), { recursive: true });
    await writeFile(path.join(tmpDir, 'libs', 'auth', 'src', 'index.ts'), `export const AUTH = 1;\n`);
    await writeFile(path.join(tmpDir, 'libs', 'core', 'src', 'index.ts'), `export const CORE = 1;\n`);
    await writeFile(
      path.join(tmpDir, 'libs', 'heavy-feature', 'src', 'index.ts'),
      `export const HEAVY = 1;\n`,
    );
    await writeFile(
      path.join(tmpDir, 'tsconfig.base.json'),
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          paths: {
            '@myorg/*': ['libs/*/src/index.ts'],
          },
        },
      }),
    );
    await writeFile(path.join(tmpDir, 'package.json'), JSON.stringify({ name: 'ws', dependencies: {} }));

    // Declare ONLY @myorg/auth in `shared` alongside `...shareAll(...)`
    const cfg = withNativeFederation({
      name: 'shell',
      shared: {
        ...shareAll({ singleton: true }),
        '@myorg/auth': { singleton: true },
      },
    });
    const resolved = resolveSharedDependencies(cfg, { workspaceRoot: tmpDir, projectRoot: tmpDir });

    assert.ok(resolved['@myorg/auth'], '@myorg/auth should be resolved via wildcard tsconfig path');
    assert.equal(resolved['@myorg/auth'].singleton, true);
    assert.equal(resolved['@myorg/auth'].isWorkspaceLib, true);
    assert.equal(
      resolved['@myorg/core'],
      undefined,
      '@myorg/core MUST NOT be shared when not declared in shared',
    );
    assert.equal(
      resolved['@myorg/heavy-feature'],
      undefined,
      '@myorg/heavy-feature MUST NOT be shared when not declared in shared',
    );
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('serveFederation: editing MFE source rebuilds /@ngrs/exposed/* live and broadcasts SSE /@ngrs/mf-hmr', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-live-hmr-'));
  let handle = null;
  let sseController = null;
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);

    const gen = serveFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-orders',
      host: '127.0.0.1',
      port: 0,
      progress: false,
    });
    handle = (await gen.next()).value;
    assert.equal(handle.success, true);

    const reJson = await (await fetch(`${handle.baseUrl}remoteEntry.json`)).json();
    assert.equal(reJson.devHmr, '@ngrs/mf-hmr', 'dev remoteEntry.json should advertise devHmr SSE endpoint');
    const exposedUrl = `${handle.baseUrl}${reJson.exposes[0].outFileName}`;

    // Connect SSE stream
    sseController = new AbortController();
    const sseRes = await fetch(`${handle.baseUrl}@ngrs/mf-hmr`, { signal: sseController.signal });
    assert.equal(sseRes.status, 200);
    assert.equal(sseRes.headers.get('access-control-allow-origin'), '*');
    assert.match(sseRes.headers.get('content-type') || '', /text\/event-stream/);

    const reader = sseRes.body.getReader();
    const decoder = new TextDecoder();

    // Wait for initial `: connected` comment
    const firstChunk = await reader.read();
    assert.match(decoder.decode(firstChunk.value), /connected mfe-orders/);

    // Edit remote-widget.component.ts on disk
    const widgetFile = path.join(tmpDir, 'src', 'remote-widget.component.ts');
    await writeFile(
      widgetFile,
      `import { Component } from '@angular/core';

@Component({
  selector: 'mfe-orders-widget',
  standalone: true,
  template: '<section class="orders-widget">Orders LIVE RELOADED V2</section>',
})
export class RemoteWidgetComponent {}
`,
    );

    // Wait for SSE `event: mfe-update`
    let sseBuf = '';
    const deadline = Date.now() + 5000;
    while (!sseBuf.includes('event: mfe-update') && Date.now() < deadline) {
      const { value, done } = await reader.read();
      if (done) break;
      sseBuf += decoder.decode(value, { stream: true });
    }
    assert.match(sseBuf, /event: mfe-update/);
    assert.match(sseBuf, /"remoteName":"mfe-orders"/);

    // Verify exposed endpoint now serves the rebuilt V2 template!
    const v2Code = await (await fetch(exposedUrl)).text();
    assert.match(v2Code, /Orders LIVE RELOADED V2/);

    sseController.abort();
    sseController = null;
    await handle.close();
    handle = null;
    await gen.return();
  } finally {
    if (sseController) sseController.abort();
    if (handle?.close) await handle.close().catch(() => {});
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('serveFederation: editing external .html template emits True Component HMR (event: mfe-hmr) and serves /@ng/component', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-comp-hmr-'));
  let handle = null;
  let sseController = null;
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);

    // Switch RemoteWidgetComponent to use an external templateUrl
    await writeFile(
      path.join(tmpDir, 'src', 'remote-widget.component.html'),
      `<section class="orders-widget">External Template V1</section>\n`,
    );
    await writeFile(
      path.join(tmpDir, 'src', 'remote-widget.component.ts'),
      `import { Component } from '@angular/core';

@Component({
  selector: 'mfe-orders-widget',
  standalone: true,
  templateUrl: './remote-widget.component.html',
})
export class RemoteWidgetComponent {}
`,
    );

    const gen = serveFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-orders',
      host: '127.0.0.1',
      port: 0,
      progress: false,
    });
    handle = (await gen.next()).value;
    assert.equal(handle.success, true);

    sseController = new AbortController();
    const sseRes = await fetch(`${handle.baseUrl}@ngrs/mf-hmr`, { signal: sseController.signal });
    const reader = sseRes.body.getReader();
    const decoder = new TextDecoder();
    await reader.read(); // initial `: connected`

    // Edit ONLY the external .html file!
    await writeFile(
      path.join(tmpDir, 'src', 'remote-widget.component.html'),
      `<section class="orders-widget">External Template HMR V2</section>\n`,
    );

    let sseBuf = '';
    const abortTimer = setTimeout(() => sseController?.abort(), 4000);
    try {
      while (!sseBuf.includes('event: mfe-hmr') && !sseBuf.includes('event: mfe-update')) {
        const { value, done } = await reader.read();
        if (done) break;
        sseBuf += decoder.decode(value, { stream: true });
      }
    } finally {
      clearTimeout(abortTimer);
    }
    assert.match(sseBuf, /event: mfe-hmr/, `expected mfe-hmr SSE event, got: ${sseBuf}`);

    const dataLine = sseBuf.split('\n').find((l) => l.startsWith('data: '));
    const payload = JSON.parse(dataLine.slice('data: '.length));
    assert.ok(payload.updates.length >= 1, 'should include at least one component HMR update ID');

    const hmrId = payload.updates[0].id;
    const hmrModRes = await fetch(
      `${handle.baseUrl}@ng/component?c=${encodeURIComponent(hmrId)}&t=${payload.timestamp}`,
    );
    assert.equal(hmrModRes.status, 200);
    assert.equal(hmrModRes.headers.get('access-control-allow-origin'), '*');
    const hmrModCode = await hmrModRes.text();
    assert.match(hmrModCode, /External Template HMR V2/);

    sseController.abort();
    sseController = null;
    await handle.close();
    handle = null;
    await gen.return();
  } finally {
    if (sseController) sseController.abort();
    if (handle?.close) await handle.close().catch(() => {});
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('buildFederation: supports multi-locale i18n (localize: true) with per-locale remoteEntry.json and translated exposed chunks', async () => {
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-mf-i18n-'));
  try {
    await createMinimalAngularRemoteWorkspace(tmpDir);
    await mkdir(path.join(tmpDir, 'src', 'locale'), { recursive: true });

    await writeFile(
      path.join(tmpDir, 'src', 'locale', 'messages.vi.xlf'),
      `<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en-US" target-language="vi">
    <body>
      <trans-unit id="ordersTitle">
        <source>Orders Dashboard</source>
        <target>Bảng Điều Khiển Đơn Hàng</target>
      </trans-unit>
    </body>
  </file>
</xliff>
`,
    );

    // Update remote-widget.component.ts to use $localize
    await writeFile(
      path.join(tmpDir, 'src', 'remote-widget.component.ts'),
      `import { Component } from '@angular/core';
declare const $localize: any;

@Component({
  selector: 'mfe-orders-widget',
  standalone: true,
  template: '<section>Orders</section>',
})
export class RemoteWidgetComponent {
  readonly heading = $localize\`:@@ordersTitle:Orders Dashboard\`;
}
`,
    );

    // Enable i18n + localize: true in angular.json
    const ngJsonPath = path.join(tmpDir, 'angular.json');
    const ngJson = JSON.parse(await readFile(ngJsonPath, 'utf8'));
    ngJson.projects['mfe-orders'].i18n = {
      sourceLocale: 'en-US',
      locales: { vi: 'src/locale/messages.vi.xlf' },
    };
    ngJson.projects['mfe-orders'].architect.build.options.localize = true;
    await writeFile(ngJsonPath, JSON.stringify(ngJson, null, 2));

    const res = await buildFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-orders',
      configuration: 'production',
      progress: false,
    });

    assert.equal(res.success, true);
    assert.ok(res.remoteEntriesByLocale['en-US'], 'should emit en-US remoteEntry.json');
    assert.ok(res.remoteEntriesByLocale['vi'], 'should emit vi remoteEntry.json');

    const enManifest = JSON.parse(await readFile(res.remoteEntriesByLocale['en-US'], 'utf8'));
    const viManifest = JSON.parse(await readFile(res.remoteEntriesByLocale['vi'], 'utf8'));
    const exposedFile = viManifest.exposes.find((e) => e.key === './RemoteWidget').outFileName;

    const enExposed = await readFile(path.join(res.outputPath, 'en-US', exposedFile), 'utf8');
    const viExposed = await readFile(path.join(res.outputPath, 'vi', exposedFile), 'utf8');
    assert.match(enExposed, /Orders Dashboard/);
    assert.match(viExposed, /Bảng Điều Khiển Đơn Hàng/);
    assert.ok(enManifest.shared.some((s) => s.packageName === '@angular/core'));
  } finally {
    await rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
