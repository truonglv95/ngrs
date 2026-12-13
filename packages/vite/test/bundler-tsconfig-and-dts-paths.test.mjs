import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import * as vite from 'vite';
import angular, { prepareBundlerTsconfig } from '../src/index.mjs';

const { build: viteBuild, createServer } = vite;

test('prepareBundlerTsconfig handles clean no-op, multi-level & array extends, JSONC, ${configDir}, .d.ts/extensionless/directory stripping, mixed fallbacks, child paths replacement, and mtime cache invalidation', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-vite-bundler-tsconfig-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'libs/ui/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'libs/feature/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'vendor/mixed'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/types'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/types'), {
      recursive: true,
    });
    await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/fesm2022'), {
      recursive: true,
    });
    await fs.mkdir(path.join(tmpDir, 'apps/remote'), { recursive: true });

    await fs.writeFile(path.join(tmpDir, 'libs/ui/src/index.ts'), 'export const UI = 1;\n', 'utf8');
    await fs.writeFile(
      path.join(tmpDir, 'libs/feature/src/index.ts'),
      'export const FEAT = 2;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'vendor/mixed/entry.d.ts'),
      'export declare const MIX: number;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'vendor/mixed/entry.mjs'),
      'export const MIX = 42;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts'),
      'export declare class HttpClient {}\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(
        tmpDir,
        'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts',
      ),
      'export declare class BsDatepickerModule {}\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(
        tmpDir,
        'node_modules/ngx-bootstrap/datepicker/fesm2022/ngx-bootstrap-datepicker.mjs',
      ),
      'export class BsDatepickerModule {}\n',
      'utf8',
    );

    // 1. Missing / undefined returns undefined; clean tsconfig without `.d.ts` paths returns exact input path
    assert.equal(prepareBundlerTsconfig(undefined), undefined);
    assert.equal(prepareBundlerTsconfig(path.join(tmpDir, 'missing.json')), undefined);

    const cleanTsconfig = path.join(tmpDir, 'tsconfig.clean.json');
    await fs.writeFile(
      cleanTsconfig,
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          moduleResolution: 'bundler',
          paths: {
            '@tcb/ui': ['libs/ui/src/index.ts'],
          },
        },
      }),
      'utf8',
    );
    assert.equal(prepareBundlerTsconfig(cleanTsconfig), cleanTsconfig);

    // 2. JSONC base tsconfig + array `extends` with `.d.ts`, `.d.mts`, extensionless `.d.ts`-only,
    // `node_modules/<pkg>/<subpath>` directory without `package.json`/`index.js`, mixed `[.d.ts, .mjs]`,
    // `${configDir}`, and legacy `moduleResolution: "node"`
    const presetsJson = path.join(tmpDir, 'tsconfig.preset.json');
    await fs.writeFile(
      presetsJson,
      `{
        // Preset comment with /* tricky */ token
        "compilerOptions": {
          "target": "ES2022",
          "experimentalDecorators": true,
        },
      }`,
      'utf8',
    );

    const baseJson = path.join(tmpDir, 'tsconfig.base.json');
    await fs.writeFile(
      baseJson,
      `{
        /* Multi-line JSONC header */
        "compilerOptions": {
          "baseUrl": ".",
          "moduleResolution": "node",
          "paths": {
            "@angular/common/http": ["node_modules/@angular/common/types/http.d.ts"],
            "@angular/common/http-extless": ["node_modules/@angular/common/types/http"],
            "ngx-bootstrap/datepicker": ["node_modules/ngx-bootstrap/datepicker"],
            "@vendor/mixed": ["vendor/mixed/entry.d.ts", "vendor/mixed/entry.mjs"],
            "@tcb/ui": ["libs/ui/src/index.ts"],
            "@tcb/*": ["libs/*/src/index.ts"],
          },
        },
      }`,
      'utf8',
    );

    const appJson = path.join(tmpDir, 'apps/remote/tsconfig.app.json');
    await fs.writeFile(
      appJson,
      JSON.stringify({
        extends: ['../../tsconfig.preset.json', '../../tsconfig.base.json'],
        compilerOptions: {
          useDefineForClassFields: false,
        },
      }),
      'utf8',
    );

    const sanitizedPath1 = prepareBundlerTsconfig(appJson);
    assert.ok(sanitizedPath1 && sanitizedPath1 !== appJson);
    const parsed1 = JSON.parse(await fs.readFile(sanitizedPath1, 'utf8'));
    assert.equal(parsed1.extends, undefined);
    assert.equal(parsed1.compilerOptions.moduleResolution, 'bundler');
    assert.equal(parsed1.compilerOptions.experimentalDecorators, true);
    assert.equal(parsed1.compilerOptions.useDefineForClassFields, false);
    assert.equal(parsed1.compilerOptions.baseUrl, tmpDir.replace(/\\/g, '/'));

    // All 3 `.d.ts`-only / `exports`-only `node_modules` entries must be completely removed
    assert.equal('@angular/common/http' in parsed1.compilerOptions.paths, false);
    assert.equal('@angular/common/http-extless' in parsed1.compilerOptions.paths, false);
    assert.equal('ngx-bootstrap/datepicker' in parsed1.compilerOptions.paths, false);
    // Mixed entry keeps ONLY the runtime `.mjs` target; workspace `.ts` aliases remain intact!
    assert.deepEqual(parsed1.compilerOptions.paths['@vendor/mixed'], ['./vendor/mixed/entry.mjs']);
    assert.deepEqual(parsed1.compilerOptions.paths['@tcb/ui'], ['./libs/ui/src/index.ts']);
    assert.deepEqual(parsed1.compilerOptions.paths['@tcb/*'], ['./libs/*/src/index.ts']);

    // Repeat call hits in-memory stat cache
    assert.equal(prepareBundlerTsconfig(appJson), sanitizedPath1);

    // 3. Child tsconfig overriding `compilerOptions.paths` (with `${configDir}` and inherited `baseUrl`)
    // completely replaces parent `paths` instead of merging deleted parent keys!
    await fs.mkdir(path.join(tmpDir, 'apps/remote/local-lib'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'apps/remote/local-lib/index.ts'),
      'export const LOCAL = true;\n',
      'utf8',
    );
    const childOverrideJson = path.join(tmpDir, 'apps/remote/tsconfig.override.json');
    await fs.writeFile(
      childOverrideJson,
      JSON.stringify({
        extends: '../../tsconfig.base.json',
        compilerOptions: {
          paths: {
            'ngx-bootstrap/datepicker': [
              'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts',
            ],
            '@tcb/feature': ['libs/feature/src/index.ts'],
            '@remote/local': ['${configDir}/local-lib/index.ts'],
          },
        },
      }),
      'utf8',
    );

    const sanitizedChild = prepareBundlerTsconfig(childOverrideJson);
    assert.ok(sanitizedChild && sanitizedChild !== childOverrideJson);
    const parsedChild = JSON.parse(await fs.readFile(sanitizedChild, 'utf8'));
    assert.equal('ngx-bootstrap/datepicker' in parsedChild.compilerOptions.paths, false);
    assert.equal('@tcb/ui' in parsedChild.compilerOptions.paths, false);
    assert.deepEqual(parsedChild.compilerOptions.paths['@tcb/feature'], [
      './libs/feature/src/index.ts',
    ]);
    assert.deepEqual(parsedChild.compilerOptions.paths['@remote/local'], [
      './apps/remote/local-lib/index.ts',
    ]);

    // 4. Editing parent `tsconfig.base.json` invalidates the stat-signature cache automatically
    await new Promise((r) => setTimeout(r, 15));
    await fs.writeFile(
      baseJson,
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          moduleResolution: 'node',
          paths: {
            '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
            '@tcb/feature': ['libs/feature/src/index.ts'],
          },
        },
      }),
      'utf8',
    );
    const sanitizedPath2 = prepareBundlerTsconfig(appJson);
    assert.notEqual(sanitizedPath2, sanitizedPath1);
    const parsed2 = JSON.parse(await fs.readFile(sanitizedPath2, 'utf8'));
    assert.equal('@tcb/ui' in parsed2.compilerOptions.paths, false);
    assert.deepEqual(parsed2.compilerOptions.paths['@tcb/feature'], [
      './libs/feature/src/index.ts',
    ]);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/vite angular() plugin resolves runtime fesm2022 modules in both vite.build and vite.createServer when tsconfig.base.json maps packages to .d.ts files', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-vite-dts-e2e-'));
  let server = null;
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/types'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/fesm2022'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/types'), {
      recursive: true,
    });
    await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/fesm2022'), {
      recursive: true,
    });
    await fs.mkdir(path.join(tmpDir, 'libs/ui/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'vite-dts-app', private: true, type: 'module' }),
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
          './http': { types: './types/http.d.ts', default: './fesm2022/http.mjs' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/_module-chunk.d.ts'),
      `export declare class HttpParams {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts'),
      `import { HttpParams } from './_module-chunk.js';
export declare class HttpClient { readonly kind: string; params?: HttpParams; }
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/fesm2022/http.mjs'),
      `export class HttpClient { constructor() { this.kind = 'runtime-http-client'; } }\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/ngx-bootstrap/package.json'),
      JSON.stringify({
        name: 'ngx-bootstrap',
        version: '21.2.0',
        exports: {
          './datepicker': {
            types: './datepicker/types/ngx-bootstrap-datepicker.d.ts',
            default: './datepicker/fesm2022/ngx-bootstrap-datepicker.mjs',
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(
        tmpDir,
        'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts',
      ),
      `declare class BsDatepickerConfig { theme: string; }
export { BsDatepickerConfig };
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(
        tmpDir,
        'node_modules/ngx-bootstrap/datepicker/fesm2022/ngx-bootstrap-datepicker.mjs',
      ),
      `export class BsDatepickerConfig { constructor() { this.theme = 'bs-runtime'; } }\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'libs/ui/src/index.ts'),
      `export const LIB_BADGE = 'tcb-lib-ok';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { BsDatepickerConfig } from 'ngx-bootstrap/datepicker';
import { LIB_BADGE } from '@tcb/ui';

@Component({
  selector: 'app-vite-root',
  standalone: true,
  template: '<span>Vite OK</span>',
})
export class ViteRootComponent {
  http = new HttpClient();
  cfg = new BsDatepickerConfig();
  badge = LIB_BADGE;
}

export const instance = new ViteRootComponent();
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'node',
          experimentalDecorators: true,
          paths: {
            '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
            'ngx-bootstrap/datepicker': [
              'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts',
            ],
            '@tcb/ui': ['libs/ui/src/index.ts'],
          },
        },
        files: ['src/main.ts'],
      }),
      'utf8',
    );

    // 1. `viteBuild` with `angular()` plugin
    const outDir = path.join(tmpDir, 'dist');
    await viteBuild({
      configFile: false,
      root: tmpDir,
      logLevel: 'silent',
      plugins: angular({
        tsconfig: path.join(tmpDir, 'tsconfig.json'),
        workspaceRoot: tmpDir,
      }),
      build: {
        outDir,
        lib: {
          entry: path.join(tmpDir, 'src/main.ts'),
          formats: ['es'],
          fileName: () => 'bundle.mjs',
        },
      },
    });

    const builtMod = await import(pathToFileURL(path.join(outDir, 'bundle.mjs')).href);
    assert.equal(builtMod.instance.http.kind, 'runtime-http-client');
    assert.equal(builtMod.instance.cfg.theme, 'bs-runtime');
    assert.equal(builtMod.instance.badge, 'tcb-lib-ok');

    // 2. Live `createServer` dev-mode transformRequest on `/src/main.ts`
    server = await createServer({
      configFile: false,
      root: tmpDir,
      logLevel: 'silent',
      server: { middlewareMode: true, hmr: false, watch: null },
      optimizeDeps: { noDiscovery: true },
      plugins: angular({
        tsconfig: path.join(tmpDir, 'tsconfig.json'),
        workspaceRoot: tmpDir,
        hmr: true,
      }),
    });
    const transformed = await server.transformRequest('/src/main.ts');
    assert.ok(transformed?.code.includes('ViteRootComponent'));
    assert.equal(transformed.code.includes('types/http.d.ts'), false);
    assert.equal(transformed.code.includes('ngx-bootstrap-datepicker.d.ts'), false);
  } finally {
    if (server) await server.close();
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
