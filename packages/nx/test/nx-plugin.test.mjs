import assert from 'node:assert/strict';
import fs from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { loadWorkspace, resolveProjectName } from '@ngrs/build';
import { angularTesting } from '@ngrs/vite/testing';
import {
  applicationExecutor,
  createNodesV2,
  devServerExecutor,
  initGenerator,
  migrateNxWorkspaceOnDisk,
  packageExecutor,
  unitTestExecutor,
} from '../src/index.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');

const MINIMAL_ANGULAR_CORE_DTS = `
export interface Component {
  selector?: string;
  standalone?: boolean;
  template?: string;
  imports?: any[];
}
export declare function Component(meta: Component): ClassDecorator;
export declare const ɵɵFactoryTarget: {
  readonly Directive: 0;
  readonly Component: 1;
  readonly Injectable: 2;
  readonly Pipe: 3;
  readonly NgModule: 4;
};
export type ɵɵFactoryDeclaration<T, CtorDependencies> = unknown;
export type ɵɵComponentDeclaration<T, Selector, ExportAs, InputMap, OutputMap, QueryFields, NgContentSelectors, IsStandalone, HostDirectives> = unknown;
export declare function ɵɵdefineComponent(def: any): any;
export declare function ɵɵngDeclareComponent(decl: any): any;
export declare function ɵɵdefineFactory(def: any): any;
export declare function ɵɵngDeclareFactory(decl: any): any;
`;

const MINIMAL_ANGULAR_CORE_MJS = `
export function Component() { return (cls) => cls; }
export const ɵɵFactoryTarget = { Directive: 0, Component: 1, Injectable: 2, Pipe: 3, NgModule: 4 };
export function ɵɵdefineComponent(def) { globalThis.__ng = def; return def; }
export function ɵɵdefineFactory(def) { return def.factory; }
export function ɵɵdomElementStart(...a) { globalThis.__ng = a; return ɵɵdomElementStart; }
export function ɵɵdomElementEnd(...a) { globalThis.__ng = a; return ɵɵdomElementEnd; }
export function ɵɵdomElement(...a) { globalThis.__ng = a; return ɵɵdomElement; }
export function ɵɵelementStart(...a) { globalThis.__ng = a; return ɵɵelementStart; }
export function ɵɵelementEnd(...a) { globalThis.__ng = a; return ɵɵelementEnd; }
export function ɵɵelement(...a) { globalThis.__ng = a; return ɵɵelement; }
export function ɵɵtext(...a) { globalThis.__ng = a; }
export function ɵɵtextInterpolate1(...a) { globalThis.__ng = a; }
export function ɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
export function ɵɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
`;

async function createNxMonorepoFixture(dir) {
  await mkdir(path.join(dir, 'node_modules', '@angular', 'core'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.0.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
  );
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.d.ts'),
    MINIMAL_ANGULAR_CORE_DTS,
  );
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.mjs'),
    MINIMAL_ANGULAR_CORE_MJS,
  );

  // Pure Nx monorepo: `package.json` + `nx.json` + `apps/shop/project.json` + `libs/ui-kit/project.json` (NO angular.json!)
  await writeFile(
    path.join(dir, 'package.json'),
    JSON.stringify(
      {
        name: 'acme-monorepo',
        private: true,
        devDependencies: {
          '@ngrs/nx': '^0.3.8',
          jsdom: '^28.0.0',
          vitest: '^4.0.8',
        },
      },
      null,
      2,
    ) + '\n',
  );
  await writeFile(
    path.join(dir, 'nx.json'),
    `{
  // Nx Monorepo configuration comment
  "defaultProject": "shop",
  "targetDefaults": {
    "@nx/angular:application": {
      "cache": true,
      "options": {
        "outputPath": "dist/{projectRoot}"
      }
    }
  }
}
`,
  );

  await writeFile(
    path.join(dir, 'tsconfig.base.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
        strict: true,
        baseUrl: '.',
        paths: {
          '@acme/ui-kit': ['dist/libs/ui-kit'],
          '@acme/ui-kit/button': ['dist/libs/ui-kit/button'],
        },
      },
    }),
  );

  // Buildable Angular library `libs/ui-kit` with `assets` + secondary entry point `libs/ui-kit/button`
  await mkdir(path.join(dir, 'libs', 'ui-kit', 'src', 'lib'), { recursive: true });
  await mkdir(path.join(dir, 'libs', 'ui-kit', 'styles'), { recursive: true });
  await mkdir(path.join(dir, 'libs', 'ui-kit', 'button', 'src'), { recursive: true });
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'styles', '_theme.scss'),
    `$ui-radius: 6px;\n`,
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'package.json'),
    JSON.stringify({
      name: '@acme/ui-kit',
      version: '1.2.0',
    }),
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'ng-package.json'),
    JSON.stringify({
      dest: '../../dist/libs/ui-kit',
      lib: { entryFile: 'src/index.ts' },
      assets: ['./styles/**/*.scss'],
    }),
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'button', 'ng-package.json'),
    JSON.stringify({
      lib: { entryFile: 'src/index.ts' },
    }),
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'button', 'src', 'index.ts'),
    `import { Component } from '@angular/core';
import { UiBadgeComponent } from '@acme/ui-kit';

@Component({
  selector: 'acme-button',
  standalone: true,
  imports: [UiBadgeComponent],
  template: '<button class="acme-btn"><acme-badge></acme-badge></button>',
})
export class UiButtonComponent {}
`,
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'tsconfig.lib.json'),
    JSON.stringify({
      extends: '../../tsconfig.base.json',
      compilerOptions: { declaration: true },
      include: ['src/**/*.ts'],
    }),
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'src', 'lib', 'ui-badge.component.ts'),
    `import { Component } from '@angular/core';
@Component({
  selector: 'acme-badge',
  standalone: true,
  template: '<span class="acme-badge">Nx APF Badge</span>',
})
export class UiBadgeComponent {}
`,
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'src', 'index.ts'),
    `export * from './lib/ui-badge.component';\n`,
  );
  await writeFile(
    path.join(dir, 'libs', 'ui-kit', 'project.json'),
    `{
  "name": "ui-kit",
  "projectType": "library",
  "sourceRoot": "libs/ui-kit/src",
  "targets": {
    "build": {
      "executor": "@nx/angular:package",
      "options": {
        "project": "libs/ui-kit/ng-package.json",
        "tsConfig": "libs/ui-kit/tsconfig.lib.json"
      }
    },
    "test": {
      "executor": "@nx/vite:test"
    }
  }
}
`,
  );

  // Nx Application `apps/shop`
  await mkdir(path.join(dir, 'apps', 'shop', 'src', 'app'), { recursive: true });
  await writeFile(
    path.join(dir, 'apps', 'shop', 'src', 'index.html'),
    `<!doctype html><html><head><base href="/"></head><body><shop-root></shop-root></body></html>\n`,
  );
  await writeFile(
    path.join(dir, 'apps', 'shop', 'src', 'styles.scss'),
    `$brand: #0f766e;\nbody { color: $brand; }\n`,
  );
  await writeFile(
    path.join(dir, 'apps', 'shop', 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import { UiBadgeComponent } from '@acme/ui-kit';
import { UiButtonComponent } from '@acme/ui-kit/button';

@Component({
  selector: 'shop-root',
  standalone: true,
  imports: [UiBadgeComponent, UiButtonComponent],
  template: '<h1>Nx Shop</h1><acme-button></acme-button>',
})
export class ShopAppComponent {}
`,
  );
  await writeFile(
    path.join(dir, 'apps', 'shop', 'src', 'main.ts'),
    `import { ShopAppComponent } from './app/app.component';\nconsole.log(ShopAppComponent);\n`,
  );
  await writeFile(
    path.join(dir, 'apps', 'shop', 'tsconfig.app.json'),
    JSON.stringify({
      extends: '../../tsconfig.base.json',
      files: ['src/main.ts'],
    }),
  );
  await writeFile(
    path.join(dir, 'apps', 'shop', 'project.json'),
    `{
  // Nx Shop App project.json
  "name": "shop",
  "projectType": "application",
  "sourceRoot": "apps/shop/src",
  "targets": {
    "build": {
      "executor": "@nx/angular:application",
      "options": {
        "index": "{projectRoot}/src/index.html",
        "browser": "{projectRoot}/src/main.ts",
        "tsConfig": "{projectRoot}/tsconfig.app.json",
        "styles": ["{projectRoot}/src/styles.scss"]
      },
      "configurations": {
        "production": {
          "outputHashing": "all"
        },
        "development": {
          "optimization": false,
          "sourceMap": true
        }
      },
      "defaultConfiguration": "production"
    },
    "serve": {
      "executor": "@nx/angular:dev-server",
      "configurations": {
        "development": {
          "buildTarget": "shop:build:development"
        }
      },
      "defaultConfiguration": "development"
    },
    "test": {
      "executor": "@analogjs/vitest-angular:test"
    }
  }
}
`,
  );
}

test('@ngrs/nx initGenerator, createNodesV2 plugin, packageExecutor (APF library), applicationExecutor & devServerExecutor work end-to-end on a pure Nx monorepo (zero angular.json)', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-nx-e2e-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await createNxMonorepoFixture(dir);

  assert.equal(fs.existsSync(path.join(dir, 'angular.json')), false, 'Must have no angular.json');

  // 1. Migrate Nx monorepo via `@ngrs/nx` generator (`migrateNxWorkspaceOnDisk` & Nx Devkit `initGenerator(tree, opts)`)
  const { updates } = await migrateNxWorkspaceOnDisk(dir);
  assert.ok(updates.length >= 6);

  const nxPkgJson = JSON.parse(
    await readFile(path.join(REPO_ROOT, 'packages', 'nx', 'package.json'), 'utf8'),
  );
  assert.equal('happy-dom' in (nxPkgJson.dependencies || {}), false);
  assert.equal(nxPkgJson.peerDependencies.vite, '^8.0.0');
  assert.equal(nxPkgJson.peerDependenciesMeta.jsdom.optional, true);
  assert.equal(nxPkgJson.peerDependenciesMeta['happy-dom'].optional, true);

  const migratedPkgJson = JSON.parse(await readFile(path.join(dir, 'package.json'), 'utf8'));
  // Existing `jsdom` MUST be preserved (never deleted!), `happy-dom` not forced, `@ngrs/nx` pinned exact, `vite` added!
  assert.equal(migratedPkgJson.devDependencies.jsdom, '^28.0.0');
  assert.equal('happy-dom' in (migratedPkgJson.devDependencies || {}), false);
  assert.doesNotMatch(migratedPkgJson.devDependencies['@ngrs/nx'], /^[~^]/);
  assert.equal(migratedPkgJson.devDependencies.vite, '^8.3.8');

  // Verify `angularTesting()` hardcodes `happy-dom`, disables optimizeDeps crawling, and externalizes node_modules
  const testingPlugins = angularTesting({ workspaceRoot: dir });
  const setupCfg = testingPlugins[0].config({});
  assert.equal(setupCfg.test.environment, 'happy-dom');
  assert.deepEqual(setupCfg.optimizeDeps, { noDiscovery: true, include: [] });
  assert.equal(setupCfg.test?.server?.deps?.inline, undefined);

  const migratedNxJsonText = await readFile(path.join(dir, 'nx.json'), 'utf8');
  assert.match(migratedNxJsonText, /\/\/ Nx Monorepo configuration comment/);
  assert.match(migratedNxJsonText, /@ngrs\/nx\/plugin/);
  assert.match(migratedNxJsonText, /@ngrs\/nx:application/);

  const shopProjJson = JSON.parse(
    (await readFile(path.join(dir, 'apps', 'shop', 'project.json'), 'utf8')).replace(
      /^\s*\/\/.*$/gm,
      '',
    ),
  );
  assert.equal(shopProjJson.targets.build.executor, '@ngrs/nx:application');
  assert.equal(shopProjJson.targets.serve.executor, '@ngrs/nx:dev-server');
  assert.equal(shopProjJson.targets.test.executor, '@ngrs/nx:unit-test');

  const libProjJson = JSON.parse(
    await readFile(path.join(dir, 'libs', 'ui-kit', 'project.json'), 'utf8'),
  );
  assert.equal(libProjJson.targets.build.executor, '@ngrs/nx:package');
  assert.equal(libProjJson.targets.test.executor, '@ngrs/nx:unit-test');

  // Verify `initGenerator(nxDevkitTree, opts)` contract directly as well
  let devkitTreeWrites = 0;
  const mockDevkitTree = {
    exists: (p) => p === 'nx.json',
    read: () => Buffer.from('{"plugins":[]}', 'utf8'),
    write: () => {
      devkitTreeWrites += 1;
    },
    children: () => [],
    isFile: () => false,
  };
  const postTask = initGenerator(mockDevkitTree, { addPlugin: true });
  assert.equal(typeof postTask, 'function');
  assert.equal(devkitTreeWrites, 1);

  // 2. Verify `@ngrs/nx/plugin` `createNodesV2` infers Nx cache + outputs
  const [globPattern, createNodesHandler] = createNodesV2;
  assert.equal(globPattern, '**/project.json');
  const nodeResults = await createNodesHandler(
    ['apps/shop/project.json', 'libs/ui-kit/project.json'],
    undefined,
    { workspaceRoot: dir },
  );
  assert.equal(nodeResults.length, 2);
  const shopInferred = nodeResults[0][1].projects['apps/shop'].targets;
  assert.equal(shopInferred.build.cache, true);
  assert.deepEqual(shopInferred.build.outputs, ['{workspaceRoot}/dist/apps/shop']);
  assert.deepEqual(shopInferred.test.outputs, ['{workspaceRoot}/coverage/apps/shop']);

  // 3. Verify `@ngrs/build` `loadWorkspace` discovers pure Nx `nx.json` + `**/project.json`
  const loadedWs = await loadWorkspace(dir);
  assert.equal(resolveProjectName(loadedWs.workspace), 'shop');
  assert.ok('ui-kit' in loadedWs.workspace.projects);

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };

  // 4. Execute `@ngrs/nx:package` to build `libs/ui-kit` into APF FESM2022 + `.d.ts`!
  const libBuildOut = await packageExecutor(
    libProjJson.targets.build.options,
    {
      root: dir,
      projectName: 'ui-kit',
      targetName: 'build',
      projectsConfigurations: { version: 2, projects: loadedWs.workspace.projects },
      logger: silentLogger,
    },
  );
  assert.equal(libBuildOut.success, true, JSON.stringify(libBuildOut));

  const fesmPath = path.join(dir, 'dist', 'libs', 'ui-kit', 'fesm2022', 'acme-ui-kit.mjs');
  const secFesmPath = path.join(dir, 'dist', 'libs', 'ui-kit', 'fesm2022', 'acme-ui-kit-button.mjs');
  const dtsPath = path.join(dir, 'dist', 'libs', 'ui-kit', 'lib', 'ui-badge.component.d.ts');
  const secDtsPath = path.join(dir, 'dist', 'libs', 'ui-kit', 'button', 'index.d.ts');
  const copiedScssAsset = path.join(dir, 'dist', 'libs', 'ui-kit', 'styles', '_theme.scss');
  assert.equal(fs.existsSync(fesmPath), true);
  assert.equal(fs.existsSync(secFesmPath), true, 'Expected secondary entry point FESM2022 bundle');
  assert.equal(fs.existsSync(dtsPath), true);
  assert.equal(fs.existsSync(secDtsPath), true, 'Expected secondary entry point index.d.ts');
  assert.equal(fs.existsSync(copiedScssAsset), true, 'Expected ng-package.json assets copied to dist');
  const emittedLibPkg = JSON.parse(
    await readFile(path.join(dir, 'dist', 'libs', 'ui-kit', 'package.json'), 'utf8'),
  );
  assert.ok(emittedLibPkg.exports['./button'], 'Expected ./button export in dist package.json');
  const fesmCode = await readFile(fesmPath, 'utf8');
  const secFesmCode = await readFile(secFesmPath, 'utf8');
  // APF library output uses Partial-Ivy `ɵɵngDeclareComponent`, resolved directly via tsconfig.base.json `paths`!
  assert.match(fesmCode, /ɵɵngDeclareComponent/);
  assert.match(fesmCode, /Nx APF Badge/);
  assert.match(secFesmCode, /ɵɵngDeclareComponent/);
  assert.match(secFesmCode, /acme-btn/);

  // 4b. Verify `unitTestExecutor` supports Nx `passWithNoTests: true` on spec-less libraries
  const testOuts = [];
  for await (const tOut of unitTestExecutor(
    { passWithNoTests: true },
    {
      root: dir,
      projectName: 'ui-kit',
      targetName: 'test',
      projectsConfigurations: { version: 2, projects: loadedWs.workspace.projects },
      nxJsonConfiguration: loadedWs.workspace.nxJson,
      logger: silentLogger,
    },
  )) {
    testOuts.push(tOut);
  }
  assert.equal(testOuts[0]?.success, true);

  // 5. Execute `@ngrs/nx:application` on `apps/shop` via Nx `ExecutorContext` (inheriting `outputPath: "dist/{projectRoot}"` from `nx.json` `targetDefaults` and `{projectRoot}` tokens in `project.json`!)
  const appOutputs = [];
  for await (const out of applicationExecutor(
    {},
    {
      root: dir,
      projectName: 'shop',
      targetName: 'build',
      configurationName: 'production',
      projectsConfigurations: { version: 2, projects: loadedWs.workspace.projects },
      nxJsonConfiguration: loadedWs.workspace.nxJson,
      logger: silentLogger,
    },
  )) {
    appOutputs.push(out);
  }
  assert.equal(appOutputs.length, 1);
  assert.equal(appOutputs[0].success, true);

  const shopBrowserDir = path.join(dir, 'dist', 'apps', 'shop', 'browser');
  const mainJsFile = fs.readdirSync(shopBrowserDir).find((f) => /^main-.*\.js$/.test(f));
  assert.ok(mainJsFile);
  const mainJs = await readFile(path.join(shopBrowserDir, mainJsFile), 'utf8');
  // Partial-Ivy `@acme/ui-kit` + `@acme/ui-kit/button` were linked into full Ivy (`Nx APF Badge` + `acme-btn` present, zero `ɵɵngDeclare`!)
  assert.match(mainJs, /Nx Shop/);
  assert.match(mainJs, /Nx APF Badge/);
  assert.match(mainJs, /acme-btn/);
  assert.doesNotMatch(mainJs, /ɵɵngDeclare/);

  // 6. Execute `@ngrs/nx:dev-server` on `apps/shop` via Nx `ExecutorContext` (resolving `{projectRoot}` + `nx.json` `targetDefaults` via `buildTarget`!)
  for await (const srv of devServerExecutor(
    { port: 0, watch: false, prebundle: false },
    {
      root: dir,
      projectName: 'shop',
      targetName: 'serve',
      configurationName: 'development',
      projectsConfigurations: { version: 2, projects: loadedWs.workspace.projects },
      nxJsonConfiguration: loadedWs.workspace.nxJson,
      logger: silentLogger,
    },
  )) {
    assert.equal(srv.success, true);
    const res = await fetch(srv.baseUrl);
    assert.equal(res.status, 200);
    const html = await res.text();
    assert.match(html, /<shop-root><\/shop-root>/);
    assert.match(html, /<link\s+rel="stylesheet"\s+href="styles\.css"\s*>/i);
    assert.doesNotMatch(html, /\/@fs\//);
    break;
  }
});

test('@ngrs/nx createNodesV2 infers computation cache & outputs for @ngrs/module-federation:build targets', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-nx-mf-plugin-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await mkdir(path.join(dir, 'apps', 'mfe-orders'), { recursive: true });
  await writeFile(
    path.join(dir, 'apps', 'mfe-orders', 'project.json'),
    JSON.stringify({
      name: 'mfe-orders',
      projectType: 'application',
      targets: {
        build: {
          executor: '@ngrs/module-federation:build',
          options: { outputPath: 'dist/apps/mfe-orders' },
        },
      },
    }),
  );

  const [, createNodesFn] = createNodesV2;
  const results = await createNodesFn(['apps/mfe-orders/project.json'], {}, { workspaceRoot: dir });
  assert.equal(results.length, 1);
  const target = results[0][1].projects['apps/mfe-orders'].targets.build;
  assert.equal(target.cache, true);
  assert.deepEqual(target.outputs, ['{options.outputPath}']);
});

test('Nx batchImplementation executors (@ngrs/nx batchPackageExecutor + computeTaskGraphWaves + @ngrs/lint batchLintExecutor)', async (t) => {
  const { batchPackageExecutor, computeTaskGraphWaves } = await import('../src/index.mjs');
  const { batchLintExecutor } = await import('../../lint/src/batch.mjs');

  // 1. Verify topological DAG wave computation + cycle safety
  const waves = computeTaskGraphWaves({
    tasks: {
      'tokens:build': { id: 'tokens:build', target: { project: 'tokens', target: 'build' } },
      'icons:build': { id: 'icons:build', target: { project: 'icons', target: 'build' } },
      'ui:build': { id: 'ui:build', target: { project: 'ui', target: 'build' } },
      'feature:build': { id: 'feature:build', target: { project: 'feature', target: 'build' } },
    },
    dependencies: {
      'tokens:build': [],
      'icons:build': [],
      'ui:build': ['tokens:build', 'icons:build'],
      'feature:build': ['ui:build'],
    },
  });
  assert.deepEqual(waves, [
    ['icons:build', 'tokens:build'],
    ['ui:build'],
    ['feature:build'],
  ]);

  // 2. Real multi-library Nx batch execution (`batchPackageExecutor` + `batchLintExecutor`) in a shared worker process!
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-nx-batch-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await mkdir(path.join(dir, 'node_modules', '@angular', 'core'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'package.json'),
    JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: 'index.d.ts' }),
  );
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.d.ts'),
    MINIMAL_ANGULAR_CORE_DTS,
  );
  await writeFile(path.join(dir, 'package.json'), JSON.stringify({ name: 'nx-batch-ws', private: true }));
  await writeFile(
    path.join(dir, 'tsconfig.base.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
        declaration: true,
        paths: {
          '@batch/tokens': ['dist/libs/tokens'],
          '@batch/ui': ['dist/libs/ui'],
        },
      },
    }),
  );

  for (const libName of ['tokens', 'ui']) {
    const libDir = path.join(dir, 'libs', libName);
    await mkdir(path.join(libDir, 'src'), { recursive: true });
    await writeFile(
      path.join(libDir, 'package.json'),
      JSON.stringify({ name: `@batch/${libName}`, version: '1.0.0' }),
    );
    await writeFile(
      path.join(libDir, 'ng-package.json'),
      JSON.stringify({ dest: `../../dist/libs/${libName}`, lib: { entryFile: 'src/index.ts' } }),
    );
    await writeFile(
      path.join(libDir, 'tsconfig.lib.json'),
      JSON.stringify({ extends: '../../tsconfig.base.json', include: ['src/**/*.ts'] }),
    );
  }
  await writeFile(
    path.join(dir, 'libs', 'tokens', 'src', 'index.ts'),
    `import { Component } from '@angular/core';
@Component({ selector: 'batch-token', standalone: true, template: '<span>Token</span>' })
export class BatchTokenCmp {}
`,
  );
  await writeFile(
    path.join(dir, 'libs', 'ui', 'src', 'index.ts'),
    `import { Component } from '@angular/core';
import { BatchTokenCmp } from '@batch/tokens';
@Component({ selector: 'batch-ui', standalone: true, imports: [BatchTokenCmp], template: '<batch-token></batch-token>' })
export class BatchUiCmp {}
`,
  );

  const baseContext = {
    root: dir,
    projectsConfigurations: {
      version: 2,
      projects: {
        tokens: { root: 'libs/tokens', sourceRoot: 'libs/tokens/src', projectType: 'library' },
        ui: { root: 'libs/ui', sourceRoot: 'libs/ui/src', projectType: 'library' },
      },
    },
    nxJsonConfiguration: {},
  };

  // Run `batchPackageExecutor`: `ui:build` depends on `tokens:build` (written to `dist/libs/tokens` in Wave 1 before `ui:build` runs in Wave 2!)
  const pkgBatchGraph = {
    tasks: {
      'tokens:build': { id: 'tokens:build', target: { project: 'tokens', target: 'build' } },
      'ui:build': { id: 'ui:build', target: { project: 'ui', target: 'build' } },
    },
    dependencies: {
      'tokens:build': [],
      'ui:build': ['tokens:build'],
    },
  };
  const pkgBatchResults = await batchPackageExecutor(
    pkgBatchGraph,
    {
      'tokens:build': { project: 'libs/tokens/ng-package.json', tsConfig: 'libs/tokens/tsconfig.lib.json' },
      'ui:build': { project: 'libs/ui/ng-package.json', tsConfig: 'libs/ui/tsconfig.lib.json' },
    },
    {},
    baseContext,
  );
  assert.equal(pkgBatchResults['tokens:build']?.success, true);
  assert.equal(pkgBatchResults['ui:build']?.success, true);
  assert.equal(fs.existsSync(path.join(dir, 'dist/libs/ui/fesm2022/batch-ui.mjs')), true);

  // Run `batchLintExecutor` across both projects concurrently in one process!
  const lintTaskGraph = {
    tasks: {
      'tokens:lint': { id: 'tokens:lint', target: { project: 'tokens', target: 'lint' } },
      'ui:lint': { id: 'ui:lint', target: { project: 'ui', target: 'lint' } },
    },
    dependencies: { 'tokens:lint': [], 'ui:lint': [] },
  };
  const lintBatchResults = await batchLintExecutor(
    lintTaskGraph,
    {
      'tokens:lint': { tsConfig: 'libs/tokens/tsconfig.lib.json', quiet: true },
      'ui:lint': { tsConfig: 'libs/ui/tsconfig.lib.json', quiet: true },
    },
    {},
    baseContext,
  );
  assert.equal(lintBatchResults['tokens:lint']?.success, true);
  assert.equal(lintBatchResults['ui:lint']?.success, true);
});
