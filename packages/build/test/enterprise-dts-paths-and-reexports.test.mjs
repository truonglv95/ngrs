import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import { buildApplication, executeDevServerBuilder } from '../src/index.mjs';

async function createEnterpriseLegacyRepoFixture() {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-enterprise-dts-paths-'));

  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/types'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/fesm2022'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/localize/types'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/localize/fesm2022'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@types/dummy'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/types'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/fesm2022'), {
    recursive: true,
  });
  await fs.mkdir(path.join(tmpDir, 'libs/ui/input-bs-datepicker/src'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'apps/approval-log-remote-app/src'), { recursive: true });

  await fs.writeFile(
    path.join(tmpDir, 'package.json'),
    JSON.stringify({
      name: 'enterprise-repo',
      private: true,
      dependencies: {
        '@angular/core': '21.2.0',
        '@angular/common': '21.2.0',
        '@angular/localize': '21.2.0',
        'ngx-bootstrap': '21.2.0',
      },
    }),
    'utf8',
  );

  // 1. Minimal `@angular/core` runtime + types
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.2.0',
      typings: './index.d.ts',
      module: './index.mjs',
      exports: {
        '.': { types: './index.d.ts', default: './index.mjs' },
      },
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
    `
export declare function Component(opts: any): ClassDecorator;
export declare function Directive(opts: any): ClassDecorator;
export declare function Injectable(opts?: any): ClassDecorator;
export declare function NgModule(opts: any): ClassDecorator;
export declare function Input(alias?: any): PropertyDecorator;
export type ɵɵFactoryDeclaration<T, CtorDependencies> = unknown;
export type ɵɵComponentDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, NgContentSelectors, IsStandalone, HostDirectives> = unknown;
export type ɵɵDirectiveDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, HostDirectives, IsStandalone, Unused> = unknown;
export type ɵɵInjectableDeclaration<T> = unknown;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;
export type ɵɵInjectorDeclaration<T> = unknown;
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
    `
export function Component() { return () => {}; }
export function Directive() { return () => {}; }
export function Injectable() { return () => {}; }
export function NgModule() { return () => {}; }
export function Input() { return () => {}; }
export function ɵɵdefineComponent(def) { return def; }
export function ɵɵdefineDirective(def) { return def; }
export function ɵɵdefineInjectable(def) { return def; }
export function ɵɵdefineNgModule(def) { return def; }
export function ɵɵdefineInjector(def) { return def; }
export function ɵɵsetNgModuleScope() {}
export function ɵsetClassMetadata() {}
export function ɵsetClassDebugInfo() {}
export function ɵɵelement() {}
export function ɵɵproperty() {}
export function ɵɵdomElement() {}
export function ɵɵdomProperty() {}
`,
    'utf8',
  );

  // 2. `@angular/common` with rolled-up APF `.d.ts` chunk (`import './_module-chunk.js'` inside `types/http.d.ts`,
  // where only `types/_module-chunk.d.ts` exists on disk!)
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
    `export declare class HttpRequest<T> { readonly url: string; constructor(url: string); }\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/common/types/common.d.ts'),
    `import * as i0 from '@angular/core';
export declare class CommonModule {
  static ɵfac: i0.ɵɵFactoryDeclaration<CommonModule, never>;
  static ɵmod: i0.ɵɵNgModuleDeclaration<CommonModule, never, never, never>;
  static ɵinj: i0.ɵɵInjectorDeclaration<CommonModule>;
}
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts'),
    `import { HttpRequest } from './_module-chunk.js';
export declare class HttpClient {
  request<T>(req: HttpRequest<T>): T;
}
export { HttpRequest };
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
    `export class HttpRequest { constructor(url) { this.url = url; } }
export class HttpClient { request(req) { return req.url; } }
`,
    'utf8',
  );

  // 3. `@angular/localize` (shipped in `node_modules/@angular/localize`, NOT `node_modules/@types`)
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/localize/package.json'),
    JSON.stringify({
      name: '@angular/localize',
      version: '21.2.0',
      typings: './types/localize.d.ts',
      module: './fesm2022/localize.mjs',
      exports: {
        '.': { types: './types/localize.d.ts', default: './fesm2022/localize.mjs' },
        './init': { types: './types/init.d.ts', default: './fesm2022/init.mjs' },
      },
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/localize/types/localize.d.ts'),
    `declare global { const $localize: (messageParts: TemplateStringsArray, ...expressions: readonly any[]) => string; }
export {};
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/localize/types/init.d.ts'),
    `import './localize.js';\nexport {};\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/localize/fesm2022/localize.mjs'),
    `export const $localize = (parts) => parts.join('');\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/localize/fesm2022/init.mjs'),
    `export {};\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@types/dummy/index.d.ts'),
    `declare const __DUMMY_GLOBAL__: string;\n`,
    'utf8',
  );

  // 4. `ngx-bootstrap` v21 (`exports`-only secondary entry point `ngx-bootstrap/datepicker`, NO `datepicker/package.json`,
  // rolled-up `declare class ...; export { BsDatepickerConfig, BsDatepickerDirective, BsDatepickerModule }`)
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
    path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts'),
    `import * as i0 from '@angular/core';
declare class BsDatepickerConfig {
  containerClass: string;
  static ɵfac: i0.ɵɵFactoryDeclaration<BsDatepickerConfig, never>;
  static ɵprov: i0.ɵɵInjectableDeclaration<BsDatepickerConfig>;
}
declare class BsDatepickerDirective {
  bsConfig?: Partial<BsDatepickerConfig>;
  static ɵfac: i0.ɵɵFactoryDeclaration<BsDatepickerDirective, never>;
  static ɵdir: i0.ɵɵDirectiveDeclaration<BsDatepickerDirective, '[bsDatepicker]', never, { 'bsConfig': { 'alias': 'bsConfig'; 'required': false; } }, {}, never, never, true, never>;
}
declare class BsDatepickerModule {
  static ɵfac: i0.ɵɵFactoryDeclaration<BsDatepickerModule, never>;
  static ɵmod: i0.ɵɵNgModuleDeclaration<BsDatepickerModule, never, [typeof BsDatepickerDirective], [typeof BsDatepickerDirective]>;
  static ɵinj: i0.ɵɵInjectorDeclaration<BsDatepickerModule>;
}
export { BsDatepickerConfig, BsDatepickerDirective, BsDatepickerModule };
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(
      tmpDir,
      'node_modules/ngx-bootstrap/datepicker/fesm2022/ngx-bootstrap-datepicker.mjs',
    ),
    `import * as i0 from '@angular/core';
export class BsDatepickerConfig {
  constructor() { this.containerClass = 'theme-green'; }
  static ɵfac = () => new BsDatepickerConfig();
  static ɵprov = i0.ɵɵdefineInjectable({ token: BsDatepickerConfig, factory: BsDatepickerConfig.ɵfac });
}
export class BsDatepickerDirective {
  static ɵfac = () => new BsDatepickerDirective();
  static ɵdir = i0.ɵɵdefineDirective({ type: BsDatepickerDirective, selectors: [['', 'bsDatepicker', '']], inputs: { bsConfig: 'bsConfig' }, standalone: true });
}
export class BsDatepickerModule {
  static ɵfac = () => new BsDatepickerModule();
  static ɵmod = i0.ɵɵdefineNgModule({ type: BsDatepickerModule });
  static ɵinj = i0.ɵɵdefineInjector({});
}
`,
    'utf8',
  );

  // 5. Workspace UI library testing BOTH direct `ngx-bootstrap/datepicker` AND local wrapper re-export
  // with `new BsDatepickerConfig()` + `<input bsDatepicker [bsConfig]="bsConfig" />`
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/input-bs-datepicker/src/datepicker-wrapper.ts'),
    `export { BsDatepickerModule, BsDatepickerConfig } from 'ngx-bootstrap/datepicker';\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/input-bs-datepicker/src/input-bs-datepicker.component.ts'),
    `import { Component, Input } from '@angular/core';
import { BsDatepickerConfig } from './datepicker-wrapper';

@Component({
  selector: 'app-input-bs-datepicker',
  standalone: false,
  template: \`<input bsDatepicker [bsConfig]="bsConfig" />\`,
})
export class InputBsDatepickerComponent {
  @Input() bsConfig: Partial<BsDatepickerConfig> = new BsDatepickerConfig();
}
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/input-bs-datepicker/src/input-bs-datepicker.module.ts'),
    `import { NgModule } from '@angular/core';
import { CommonModule } from '@angular/common';
import { BsDatepickerModule } from './datepicker-wrapper';
import { InputBsDatepickerComponent } from './input-bs-datepicker.component';

@NgModule({
  declarations: [InputBsDatepickerComponent],
  imports: [CommonModule, BsDatepickerModule],
  exports: [InputBsDatepickerComponent, BsDatepickerModule],
})
export class InputBsDatepickerModule {}
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/input-bs-datepicker/src/index.ts'),
    `export * from './input-bs-datepicker.component';
export * from './input-bs-datepicker.module';
`,
    'utf8',
  );

  // 6. Remote application entry importing `@angular/common/http`, `@tcb/ui-datepicker`, and `ngx-bootstrap/datepicker`
  await fs.writeFile(
    path.join(tmpDir, 'apps/approval-log-remote-app/src/index.html'),
    `<!doctype html><html><body><app-root></app-root></body></html>\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'apps/approval-log-remote-app/src/main.ts'),
    `import { Component, NgModule } from '@angular/core';
import { HttpClient, HttpRequest } from '@angular/common/http';
import { BsDatepickerConfig, BsDatepickerModule } from 'ngx-bootstrap/datepicker';
import { InputBsDatepickerComponent, InputBsDatepickerModule } from '@tcb/ui-datepicker';

@Component({
  selector: 'app-root',
  standalone: false,
  template: \`<app-input-bs-datepicker></app-input-bs-datepicker>\`,
})
export class AppComponent {
  directCfg = new BsDatepickerConfig();
  sampleUrl = new HttpClient().request(new HttpRequest('/api/approvals'));
}

@NgModule({
  declarations: [AppComponent],
  imports: [InputBsDatepickerModule, BsDatepickerModule],
  bootstrap: [AppComponent],
})
export class AppModule {}

(globalThis as any).__ENTERPRISE_VERIFY__ = {
  app: new AppComponent(),
  cmp: new InputBsDatepickerComponent(),
};
`,
    'utf8',
  );

  // 7. Legacy root `tsconfig.base.json` with `moduleResolution: "node"`, `typeRoots: ["node_modules/@types"]`,
  // and `.d.ts` `paths` overrides pointing directly into `node_modules/.../*.d.ts`!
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
          typeRoots: ['node_modules/@types'],
          paths: {
            '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
            'ngx-bootstrap/datepicker': [
              'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts',
            ],
            '@tcb/ui-datepicker': ['libs/ui/input-bs-datepicker/src/index.ts'],
          },
        },
      },
      null,
      2,
    ),
    'utf8',
  );

  // App `tsconfig.app.json` with `"types": ["@angular/localize"]` (no manual `tsconfig.app.ngrs.json` needed!)
  await fs.writeFile(
    path.join(tmpDir, 'apps/approval-log-remote-app/tsconfig.app.json'),
    JSON.stringify(
      {
        extends: '../../tsconfig.base.json',
        compilerOptions: {
          types: ['@angular/localize'],
        },
        files: ['src/main.ts'],
      },
      null,
      2,
    ),
    'utf8',
  );

  return tmpDir;
}

test('enterprise repo with legacy moduleResolution:node, .d.ts paths overrides in node_modules, typeRoots + @angular/localize, wrapper re-exports of ngx-bootstrap/datepicker, and direct Nx ExecutorContext builds and executes cleanly', async () => {
  const tmpDir = await createEnterpriseLegacyRepoFixture();
  try {
    // Invoke `buildApplication` directly with an Nx-style `ExecutorContext` (`root`, `projectName`,
    // `targetName: 'build-ngrs'`, `projectsConfigurations`, and `{projectRoot}` / `{projectName}` tokens)
    const nxContext = {
      root: tmpDir,
      projectName: 'approval-log-remote-app',
      targetName: 'build-ngrs',
      projectsConfigurations: {
        version: 2,
        projects: {
          'approval-log-remote-app': {
            root: 'apps/approval-log-remote-app',
            sourceRoot: 'apps/approval-log-remote-app/src',
            projectType: 'application',
            targets: {
              // Deliberately broken legacy `build` target to verify `build-ngrs` is selected via `context.targetName`!
              build: {
                executor: '@angular-devkit/build-angular:browser',
                options: {
                  tsConfig: 'apps/approval-log-remote-app/DOES_NOT_EXIST.json',
                },
              },
              'build-ngrs': {
                executor: '@ngrs/build:application',
                options: {
                  browser: '{projectRoot}/src/main.ts',
                  index: '{projectRoot}/src/index.html',
                  tsConfig: '{projectRoot}/tsconfig.app.json',
                  outputPath: 'dist/{projectName}',
                  optimization: false,
                  outputHashing: 'none',
                  progress: false,
                },
              },
            },
          },
        },
      },
    };

    const results = [];
    for await (const out of buildApplication({}, nxContext)) {
      results.push(out);
    }
    assert.equal(results.length, 1);
    assert.equal(results[0].success, true, `Build failed: ${JSON.stringify(results[0].errors)}`);

    const mainJsPath = path.join(tmpDir, 'dist/approval-log-remote-app/browser/main.js');
    const mainJsCode = await fs.readFile(mainJsPath, 'utf8');

    // Never leaks relative `.d.ts` paths into `node_modules`!
    assert.equal(mainJsCode.includes('ngx-bootstrap-datepicker.d.ts'), false);
    assert.equal(mainJsCode.includes('node_modules/ngx-bootstrap/datepicker/types'), false);

    // Execute the emitted bundle in V8 and verify real runtime instantiation of `BsDatepickerConfig` and `HttpClient`!
    delete globalThis.__ENTERPRISE_VERIFY__;
    await import(`${pathToFileURL(mainJsPath).href}?t=${Date.now()}`);
    assert.ok(globalThis.__ENTERPRISE_VERIFY__, 'Bundle must execute and populate __ENTERPRISE_VERIFY__');
    assert.equal(globalThis.__ENTERPRISE_VERIFY__.app.directCfg.containerClass, 'theme-green');
    assert.equal(globalThis.__ENTERPRISE_VERIFY__.app.sampleUrl, '/api/approvals');
    assert.equal(globalThis.__ENTERPRISE_VERIFY__.cmp.bsConfig.containerClass, 'theme-green');
    delete globalThis.__ENTERPRISE_VERIFY__;

    // Ensure `.angular/cache` still only contains single-file `ngrs-cache.bin`
    const cacheEntries = await fs.readdir(path.join(tmpDir, '.angular/cache'));
    assert.deepEqual(cacheEntries, ['ngrs-cache.bin']);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('executeDevServerBuilder honors direct Nx ExecutorContext (serve-ngrs -> build-ngrs, {projectRoot} tokens) and serves live /@ngrs/entry.js cleanly when tsconfig.base.json has .d.ts paths overrides', async () => {
  const tmpDir = await createEnterpriseLegacyRepoFixture();
  let activeClose = null;
  try {
    const nxServeContext = {
      root: tmpDir,
      projectName: 'approval-log-remote-app',
      targetName: 'serve-ngrs',
      projectsConfigurations: {
        version: 2,
        projects: {
          'approval-log-remote-app': {
            root: 'apps/approval-log-remote-app',
            sourceRoot: 'apps/approval-log-remote-app/src',
            projectType: 'application',
            targets: {
              // Broken legacy targets to prove `serve-ngrs` & `build-ngrs` are selected via Nx `targetName`
              build: {
                executor: '@angular-devkit/build-angular:browser',
                options: { tsConfig: 'apps/approval-log-remote-app/MISSING_BUILD.json' },
              },
              serve: {
                executor: '@angular-devkit/build-angular:dev-server',
                options: { buildTarget: 'approval-log-remote-app:build' },
              },
              'build-ngrs': {
                executor: '@ngrs/build:application',
                options: {
                  browser: '{projectRoot}/src/main.ts',
                  index: '{projectRoot}/src/index.html',
                  tsConfig: '{projectRoot}/tsconfig.app.json',
                  outputPath: 'dist/{projectName}',
                  progress: false,
                },
              },
              'serve-ngrs': {
                executor: '@ngrs/build:dev-server',
                options: {
                  buildTarget: '{projectName}:build-ngrs',
                  port: 0,
                  watch: false,
                },
              },
            },
          },
        },
      },
    };

    for await (const out of executeDevServerBuilder({}, nxServeContext)) {
      activeClose = out.close;
      assert.equal(out.success, true);
      assert.ok(out.baseUrl.startsWith('http://'));

      const htmlRes = await fetch(out.baseUrl);
      assert.equal(htmlRes.status, 200);
      const htmlText = await htmlRes.text();
      assert.ok(htmlText.includes('<app-root></app-root>'));

      const entryRes = await fetch(new URL('/@ngrs/entry.js', out.baseUrl));
      assert.equal(entryRes.status, 200);
      const entryCode = await entryRes.text();
      assert.equal(entryCode.includes('ngx-bootstrap-datepicker.d.ts'), false);
      assert.equal(entryCode.includes('types/http.d.ts'), false);
      assert.ok(entryCode.includes('InputBsDatepickerComponent'));
      break;
    }
  } finally {
    if (activeClose) await activeClose();
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Web Worker bundling (createAngularWebWorkerPlugin), vite.build fallback (extensions.plugins), and star/import-then-export re-export chains work with .d.ts paths overrides in tsconfig.base.json', async () => {
  const tmpDir = await createEnterpriseLegacyRepoFixture();
  try {
    // Exercise `export * from` AND `import ...; export { ... }` re-export chains
    await fs.writeFile(
      path.join(tmpDir, 'libs/ui/input-bs-datepicker/src/star-reexport.ts'),
      `export * from 'ngx-bootstrap/datepicker';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'libs/ui/input-bs-datepicker/src/datepicker-wrapper.ts'),
      `import { BsDatepickerModule, BsDatepickerConfig } from './star-reexport';
export { BsDatepickerModule, BsDatepickerConfig };
`,
      'utf8',
    );

    // Add a TypeScript Web Worker importing BOTH `@angular/common/http` and `@tcb/ui-datepicker`
    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/approval.worker.ts'),
      `import { HttpClient, HttpRequest } from '@angular/common/http';
import { BsDatepickerConfig } from 'ngx-bootstrap/datepicker';

const workerRes = {
  url: new HttpClient().request(new HttpRequest('/api/worker-ping')),
  theme: new BsDatepickerConfig().containerClass,
};
postMessage(workerRes);
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'apps/approval-log-remote-app/src/main.ts'),
      `import { Component, NgModule } from '@angular/core';
import { InputBsDatepickerComponent, InputBsDatepickerModule } from '@tcb/ui-datepicker';

export function spawnApprovalWorker() {
  return new Worker(new URL('./approval.worker', import.meta.url), { type: 'module' });
}

@Component({
  selector: 'app-root',
  standalone: false,
  template: '<app-input-bs-datepicker></app-input-bs-datepicker>',
})
export class AppComponent {}

@NgModule({
  declarations: [AppComponent],
  imports: [InputBsDatepickerModule],
  bootstrap: [AppComponent],
})
export class AppModule {}

(globalThis as any).__WORKER_CMP_VERIFY__ = new InputBsDatepickerComponent();
`,
      'utf8',
    );

    // 1. Direct Rolldown path (exercises `createAngularWebWorkerPlugin` in `packages/build/src/web-worker.mjs`)
    const rolldownOpts = {
      workspaceRoot: tmpDir,
      project: 'approval-log-remote-app',
      browser: 'apps/approval-log-remote-app/src/main.ts',
      index: 'apps/approval-log-remote-app/src/index.html',
      tsConfig: 'apps/approval-log-remote-app/tsconfig.app.json',
      outputPath: 'dist/worker-rolldown',
      optimization: false,
      outputHashing: 'none',
      progress: false,
    };
    for await (const res of buildApplication(rolldownOpts, { workspaceRoot: tmpDir })) {
      assert.equal(res.success, true, `Direct Rolldown worker build failed: ${JSON.stringify(res.errors)}`);
    }

    const browserDir = path.join(tmpDir, 'dist/worker-rolldown/browser');
    const outFiles = await fs.readdir(browserDir);
    const workerFile = outFiles.find((f) => f.startsWith('approval.worker') && f.endsWith('.js'));
    assert.ok(workerFile, `Expected emitted worker bundle in ${outFiles.join(', ')}`);
    const workerCode = await fs.readFile(path.join(browserDir, workerFile), 'utf8');
    assert.ok(workerCode.includes('/api/worker-ping'));
    assert.ok(workerCode.includes('theme-green'));
    assert.equal(workerCode.includes('types/http.d.ts'), false);

    // 2. `viteBuild` fallback path (activated by passing `extensions.plugins`)
    let customPluginRan = false;
    for await (const res of buildApplication(
      { ...rolldownOpts, outputPath: 'dist/vite-fallback' },
      { workspaceRoot: tmpDir },
      {
        plugins: [
          {
            name: 'test:force-vite-fallback',
            buildStart() {
              customPluginRan = true;
            },
          },
        ],
      },
    )) {
      assert.equal(res.success, true, `Vite fallback build failed: ${JSON.stringify(res.errors)}`);
    }
    assert.equal(customPluginRan, true);
    const viteMainPath = path.join(tmpDir, 'dist/vite-fallback/browser/main.js');
    delete globalThis.__WORKER_CMP_VERIFY__;
    await import(`${pathToFileURL(viteMainPath).href}?t=${Date.now()}`);
    assert.equal(globalThis.__WORKER_CMP_VERIFY__?.bsConfig?.containerClass, 'theme-green');
    delete globalThis.__WORKER_CMP_VERIFY__;
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
