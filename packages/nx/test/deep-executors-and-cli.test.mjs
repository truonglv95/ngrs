import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { toArchitectContext } from '../src/executors/context-adapter.mjs';
import {
  extractI18nExecutor,
  packageExecutor,
  unitTestExecutor,
} from '../src/index.mjs';
import { createNodes, createNodesV2 } from '../src/plugin.mjs';

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PKG_DIR = path.resolve(__dirname, '..');
const NGRS_NX_BIN = path.join(PKG_DIR, 'bin/ngrs-nx.mjs');

function resolveBunBinary() {
  const homeBun = path.join(os.homedir(), '.bun', 'bin', 'bun');
  if (fsSync.existsSync(homeBun)) return homeBun;
  const check = spawnSync('bun', ['--version'], { encoding: 'utf8' });
  return check.status === 0 ? 'bun' : null;
}

async function setupNxWorkspaceFixture() {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-nx-deep-'));
  await fs.mkdir(path.join(tmpDir, 'apps/portal/src'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'libs/ui/src/lib'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'libs/ui/badge/src'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });

  await fs.writeFile(
    path.join(tmpDir, 'package.json'),
    JSON.stringify({ name: '@myorg/source', version: '0.0.0', private: true }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'nx.json'),
    JSON.stringify({
      defaultProject: 'portal',
      targetDefaults: {
        build: {
          cache: true,
          options: {
            outputPath: '{workspaceRoot}/dist/{projectRoot}',
          },
        },
      },
    }),
    'utf8',
  );

  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.0.0',
      type: 'module',
      main: './index.mjs',
      types: './index.d.ts',
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
    [
      'export declare function Component(m: any): ClassDecorator;',
      'export declare function Input(opts?: any): PropertyDecorator;',
    ].join('\n'),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
    [
      'export function Component() { return () => {}; }',
      'export function Input() { return () => {}; }',
      'export const ɵɵdefineComponent = (d) => d;',
      'export const ɵɵdefineFactory = (d) => d;',
      'export const ɵɵngDeclareFactory = (d) => d;',
      'export const ɵɵngDeclareComponent = (d) => d;',
      'export const ɵɵngDeclareClassMetadata = (d) => d;',
      'export const ɵɵFactoryTarget = { Component: 0, Directive: 1, Injectable: 2, Pipe: 3, NgModule: 4 };',
      'export const ɵɵdomElementStart = () => {};',
      'export const ɵɵdomElementEnd = () => {};',
      'export const ɵɵtext = () => {};',
      'export const ɵɵi18n = () => {};',
      'export const ɵsetClassMetadata = () => {};',
      'export const ɵsetClassDebugInfo = () => {};',
    ].join('\n'),
    'utf8',
  );

  await fs.writeFile(
    path.join(tmpDir, 'tsconfig.base.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
        strict: true,
        baseUrl: '.',
        paths: {
          '@myorg/ui': ['libs/ui/src/index.ts'],
          '@myorg/ui/badge': ['libs/ui/badge/src/index.ts'],
        },
      },
    }),
    'utf8',
  );

  // Library `ui` with primary + secondary entry point `@myorg/ui/badge`
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/package.json'),
    JSON.stringify({
      name: '@myorg/ui',
      version: '1.3.0',
      peerDependencies: { '@angular/core': '^21.0.0' },
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/ng-package.json'),
    JSON.stringify({
      dest: '../../dist/libs/ui',
      lib: { entryFile: 'src/index.ts' },
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/tsconfig.lib.json'),
    JSON.stringify({
      extends: '../../tsconfig.base.json',
      compilerOptions: { declaration: true },
      include: ['src/**/*.ts'],
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/src/lib/button.component.ts'),
    `import { Component, Input } from '@angular/core';
@Component({ selector: 'ui-btn', standalone: true, template: '<button>{{ label }}</button>' })
export class UiButtonComponent {
  @Input() label = 'Click';
}
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/src/index.ts'),
    `export * from './lib/button.component';\n`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/badge/ng-package.json'),
    JSON.stringify({ lib: { entryFile: 'src/index.ts' } }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/badge/src/index.ts'),
    `import { Component } from '@angular/core';
import { UiButtonComponent } from '@myorg/ui';
@Component({ selector: 'ui-badge', standalone: true, imports: [UiButtonComponent], template: '<ui-btn />' })
export class UiBadgeComponent {}
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'libs/ui/project.json'),
    JSON.stringify({
      name: 'ui',
      root: 'libs/ui',
      sourceRoot: 'libs/ui/src',
      projectType: 'library',
      targets: {
        build: {
          executor: '@ngrs/nx:package',
          options: {
            project: 'libs/ui/ng-package.json',
            tsConfig: 'libs/ui/tsconfig.lib.json',
          },
        },
      },
    }),
    'utf8',
  );

  // App `portal` with i18n message + spec file
  await fs.writeFile(
    path.join(tmpDir, 'apps/portal/tsconfig.app.json'),
    JSON.stringify({
      extends: '../../tsconfig.base.json',
      files: ['src/main.ts'],
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'apps/portal/src/index.html'),
    '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'apps/portal/src/main.ts'),
    `import { Component } from '@angular/core';
@Component({
  selector: 'app-root',
  standalone: true,
  template: '<h1 i18n="@@portalTitle">Portal Home</h1>'
})
export class PortalAppComponent {
  sum(a: number, b: number) { return a + b; }
}
console.log(PortalAppComponent);
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'apps/portal/src/portal.spec.ts'),
    `import { PortalAppComponent } from './main';

describe('PortalAppComponent Nx UnitTest', () => {
  it('computes sum accurately', () => {
    const comp = new PortalAppComponent();
    expect(comp.sum(7, 8)).toBe(15);
  });

  it('unmatched test when testNamePattern filters', () => {
    expect(1 + 1).toBe(2);
  });
});
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'apps/portal/project.json'),
    JSON.stringify({
      name: 'portal',
      root: 'apps/portal',
      sourceRoot: 'apps/portal/src',
      projectType: 'application',
      targets: {
        build: {
          executor: '@ngrs/nx:application',
          options: {
            outputPath: 'dist/apps/portal',
            index: 'apps/portal/src/index.html',
            browser: 'apps/portal/src/main.ts',
            tsConfig: 'apps/portal/tsconfig.app.json',
          },
        },
        test: {
          executor: '@ngrs/nx:unit-test',
          options: {
            tsConfig: 'apps/portal/tsconfig.app.json',
          },
        },
        'extract-i18n': {
          executor: '@ngrs/nx:extract-i18n',
          options: {
            buildTarget: 'portal:build',
          },
        },
      },
    }),
    'utf8',
  );

  return tmpDir;
}

test('toArchitectContext interpolates {projectRoot}/{projectName}/{workspaceRoot}, merges nx.json targetDefaults, and runs teardowns', async () => {
  const tmpDir = await setupNxWorkspaceFixture();
  try {
    const infoLogs = [];
    const adapted = await toArchitectContext(
      {
        customOut: '{workspaceRoot}/artifacts/{projectName}',
        entryRef: '{projectRoot}/src/main.ts',
      },
      {
        root: tmpDir,
        projectName: 'portal',
        targetName: 'build',
        projectsConfigurations: {
          version: 2,
          projects: {
            portal: {
              root: 'apps/portal',
              targets: {
                build: {
                  executor: '@ngrs/nx:application',
                  options: { browser: '{projectRoot}/src/main.ts' },
                },
              },
            },
          },
        },
        logger: { info: (m) => infoLogs.push(m) },
      },
      '@ngrs/nx:application',
    );

    const posixTmp = tmpDir.replace(/\\/g, '/');
    assert.equal(adapted.projectName, 'portal');
    assert.equal(adapted.options.customOut, `${posixTmp}/artifacts/portal`);
    assert.equal(adapted.options.entryRef, 'apps/portal/src/main.ts');
    assert.equal(adapted.options.browser, 'apps/portal/src/main.ts');
    // Inherited from nx.json targetDefaults!
    assert.equal(adapted.options.outputPath, `${posixTmp}/dist/apps/portal`);

    adapted.logger.info('hello-nx');
    assert.deepEqual(infoLogs, ['hello-nx']);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/nx packageExecutor (Vite & Pure-Bun), unitTestExecutor (Nx option aliases), extractI18nExecutor, and ngrs-nx CLI work end-to-end', async () => {
  const tmpDir = await setupNxWorkspaceFixture();
  const bunBin = resolveBunBinary();
  try {
    // 1. `packageExecutor` with Pure-Bun (if installed) and Vite on multi-entry APF library (`@myorg/ui` + `@myorg/ui/badge`)
    const bundlers = ['vite', ...(bunBin ? ['bun'] : [])];
    for (const bundler of bundlers) {
      const outDest = path.join(tmpDir, `dist-${bundler}/libs/ui`);
      await fs.writeFile(
        path.join(tmpDir, 'libs/ui/ng-package.json'),
        JSON.stringify({
          dest: `../../dist-${bundler}/libs/ui`,
          lib: { entryFile: 'src/index.ts' },
        }),
        'utf8',
      );
      const pkgRes = await packageExecutor(
        {
          project: 'libs/ui/ng-package.json',
          tsConfig: 'libs/ui/tsconfig.lib.json',
          outputPath: outDest,
          bundler,
        },
        { root: tmpDir, projectName: 'ui', targetName: 'build' },
      );
      assert.equal(pkgRes.success, true, `packageExecutor failed for bundler=${bundler}`);
      const builtPkg = JSON.parse(await fs.readFile(path.join(outDest, 'package.json'), 'utf8'));
      assert.ok(builtPkg.exports['.'], `Missing primary export in ${bundler}`);
      assert.ok(builtPkg.exports['./badge'], `Missing ./badge secondary export in ${bundler}`);
      assert.equal(fsSync.existsSync(path.join(outDest, 'index.d.ts')), true);
      assert.equal(fsSync.existsSync(path.join(outDest, 'badge/index.d.ts')), true);
    }

    // 2. `extractI18nExecutor` + `ngrs-nx extract-i18n` CLI (Promise-returning executor path!)
    const xi18nRes = await extractI18nExecutor(
      { format: 'xlf', outputPath: 'dist/i18n', outFile: 'portal.xlf' },
      { root: tmpDir, projectName: 'portal', targetName: 'extract-i18n' },
    );
    assert.equal(xi18nRes.success, true);
    const xlfText = await fs.readFile(path.join(tmpDir, 'dist/i18n/portal.xlf'), 'utf8');
    assert.match(xlfText, /id="portalTitle"/);

    const cliXi18n = spawnSync(process.execPath, [NGRS_NX_BIN, 'extract-i18n', 'portal'], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(cliXi18n.status, 0, `${cliXi18n.stderr}\n${cliXi18n.stdout}`);

    // 3. `unitTestExecutor` with Nx-style `testFile` + `testNamePattern` + `runner: 'bun'`
    if (bunBin) {
      let unitSuccess = false;
      for await (const res of unitTestExecutor(
        {
          runner: 'bun',
          testFile: 'apps/portal/src/portal.spec.ts',
          testNamePattern: 'computes sum accurately',
          watch: false,
        },
        { root: tmpDir, projectName: 'portal', targetName: 'test' },
      )) {
        unitSuccess = Boolean(res.success);
      }
      assert.equal(unitSuccess, true);

      // 4. `ngrs-nx build portal --bun` and `ngrs-nx package ui --bun` via CLI!
      const cliBuild = spawnSync(process.execPath, [NGRS_NX_BIN, 'build', 'portal', '--bun'], {
        cwd: tmpDir,
        encoding: 'utf8',
      });
      assert.equal(cliBuild.status, 0, `${cliBuild.stderr}\n${cliBuild.stdout}`);
      assert.equal(
        fsSync.existsSync(path.join(tmpDir, 'dist/apps/portal/browser/index.html')),
        true,
      );

      const cliPkg = spawnSync(process.execPath, [NGRS_NX_BIN, 'package', 'ui', '--bun'], {
        cwd: tmpDir,
        encoding: 'utf8',
      });
      assert.equal(cliPkg.status, 0, `${cliPkg.stderr}\n${cliPkg.stdout}`);
    }

    // 5. `ngrs-nx --version` and `--help`
    const verCli = spawnSync(process.execPath, [NGRS_NX_BIN, '--version'], { encoding: 'utf8' });
    assert.equal(verCli.status, 0);
    assert.match(verCli.stdout.trim(), /^\d+\.\d+\.\d+/);

    const helpCli = spawnSync(process.execPath, [NGRS_NX_BIN, '--help'], { encoding: 'utf8' });
    assert.equal(helpCli.status, 0);
    assert.match(helpCli.stdout, /ngrs-nx/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('createNodes & createNodesV2 (ESM + CJS) infer cache & outputs across object outputPath.base, unit-test, lint, and all CJS executors/generators load cleanly', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-nx-nodes-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'apps/admin'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'apps/admin/project.json'),
      `{
        // JSONC comments supported in project.json
        "name": "admin",
        "targets": {
          "build": {
            "executor": "@ngrs/nx:application",
            "options": {
              "outputPath": { "base": "dist/custom-admin" }
            }
          },
          "test": {
            "executor": "@ngrs/nx:unit-test"
          },
          "lint": {
            "executor": "@ngrs/lint:lint"
          }
        },
      }`,
      'utf8',
    );

    const v2Res = await createNodesV2[1](['apps/admin/project.json'], {}, { workspaceRoot: tmpDir });
    const targets = v2Res[0][1].projects['apps/admin'].targets;
    assert.equal(targets.build.cache, true);
    assert.deepEqual(targets.build.outputs, ['{options.outputPath.base}']);
    assert.equal(targets.test.cache, true);
    assert.deepEqual(targets.test.outputs, ['{workspaceRoot}/coverage/apps/admin']);
    assert.equal(targets.lint.cache, true);

    const v1Res = await createNodes[1]('apps/admin/project.json', {}, { workspaceRoot: tmpDir });
    assert.deepEqual(v1Res.projects['apps/admin'].targets.build.outputs, ['{options.outputPath.base}']);

    // Verify CJS plugin, executors, and generators all load cleanly via require()
    const cjsPlugin = require(path.join(PKG_DIR, 'src/plugin.cjs'));
    assert.ok(Array.isArray(cjsPlugin.createNodesV2));

    const executorsJson = require(path.join(PKG_DIR, 'executors.json'));
    for (const [name, entry] of Object.entries(executorsJson.executors)) {
      const mod = require(path.resolve(PKG_DIR, entry.implementation));
      assert.equal(typeof (mod.default || mod), 'function', `Executor ${name} must be a function`);
    }

    const generatorsJson = require(path.join(PKG_DIR, 'generators.json'));
    for (const [name, entry] of Object.entries(generatorsJson.generators)) {
      const mod = require(path.resolve(PKG_DIR, entry.factory));
      assert.equal(typeof (mod.default || mod), 'function', `Generator ${name} must be a function`);
    }

    // Verify `migrateNxWorkspaceOnDisk` migrates `@nx/module-federation` (`module-federation.config.ts` + `@nx/angular:module-federation-dev-server`) to `@ngrs/module-federation:*`
    await fs.mkdir(path.join(tmpDir, 'apps/shell'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'apps/shop'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'apps/shell/module-federation.config.ts'),
      `export default { name: 'shell', remotes: ['shop'] };\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/shop/module-federation.config.ts'),
      `export default { name: 'shop', exposes: { './Routes': './src/routes.ts' } };\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/shell/project.json'),
      JSON.stringify({
        name: 'shell',
        targets: {
          build: { executor: '@nx/angular:webpack-browser' },
          serve: { executor: '@nx/angular:module-federation-dev-server' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/shop/project.json'),
      JSON.stringify({
        name: 'shop',
        targets: {
          build: { executor: '@nx/angular:webpack-browser' },
          serve: { executor: '@nx/angular:dev-server' },
        },
      }),
      'utf8',
    );
    const { migrateNxWorkspaceOnDisk } = require(path.join(PKG_DIR, 'src/generators/init/index.cjs'));
    await migrateNxWorkspaceOnDisk(tmpDir, { skipInstall: true });

    const migratedShell = JSON.parse(
      await fs.readFile(path.join(tmpDir, 'apps/shell/project.json'), 'utf8'),
    );
    const migratedShop = JSON.parse(
      await fs.readFile(path.join(tmpDir, 'apps/shop/project.json'), 'utf8'),
    );
    assert.equal(migratedShell.targets.build.executor, '@ngrs/module-federation:build');
    assert.equal(migratedShell.targets.serve.executor, '@ngrs/module-federation:dev-server');
    assert.equal(migratedShop.targets.build.executor, '@ngrs/module-federation:build');
    assert.equal(migratedShop.targets.serve.executor, '@ngrs/module-federation:dev-server');
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
