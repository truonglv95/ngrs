import assert from 'node:assert/strict';
import test from 'node:test';
import {
  hasRealAngular,
  runLibraryBuild,
  withAngularWorkspace,
} from '../integration/_harness.mjs';

test('conformance/library [apf, assets, keepLifecycleScripts, allowedNonPeerDependencies, declarationMap, deleteDestPath, secondary topological DAG]: full ng-packagr option & APF manifest conformance', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'angular.json': {
        version: 1,
        projects: {
          'ui-kit': {
            projectType: 'library',
            root: 'projects/ui-kit',
            sourceRoot: 'projects/ui-kit/src',
            architect: {
              build: {
                builder: '@ngrs/build:ng-packagr',
                options: {
                  project: 'projects/ui-kit/ng-package.json',
                  tsConfig: 'projects/ui-kit/tsconfig.lib.json',
                },
              },
            },
          },
        },
      },
      'projects/ui-kit/README.md': '# UI Kit Library\n',
      'projects/ui-kit/themes/_tokens.scss': '$kit-primary: #005cbb;\n',
      'projects/ui-kit/package.json': {
        name: '@acme/ui-kit',
        version: '2.1.0',
        scripts: {
          postinstall: 'echo lifecycle',
        },
        dependencies: {
          tslib: '^2.8.0',
          lodash: '^4.17.21',
        },
        peerDependencies: {
          '@angular/core': '^21.0.0',
        },
      },
      'projects/ui-kit/ng-package.json': {
        dest: '../../dist/ui-kit',
        assets: ['./themes/**/*.scss'],
        keepLifecycleScripts: false,
        allowedNonPeerDependencies: [],
        lib: {
          entryFile: 'src/public-api.ts',
        },
      },
      'projects/ui-kit/tsconfig.lib.json': {
        extends: '../../tsconfig.json',
        compilerOptions: {
          declaration: true,
          declarationMap: true,
          types: [],
        },
        angularCompilerOptions: {
          compilationMode: 'partial',
        },
        include: ['src/**/*.ts', 'tokens/**/*.ts', 'button/**/*.ts'],
      },
      // Primary entry point
      'projects/ui-kit/src/public-api.ts': `
        export const UI_KIT_VERSION = '2.1.0';
      `,
      // Secondary entry point #1 (`@acme/ui-kit/tokens`)
      'projects/ui-kit/tokens/ng-package.json': {
        lib: { entryFile: 'src/public-api.ts' },
      },
      'projects/ui-kit/tokens/src/public-api.ts': `
        export const DEFAULT_VARIANT = 'filled';
      `,
      // Secondary entry point #2 (`@acme/ui-kit/button`) depending on `@acme/ui-kit/tokens`!
      'projects/ui-kit/button/ng-package.json': {
        lib: { entryFile: 'src/public-api.ts' },
      },
      'projects/ui-kit/button/src/public-api.ts': `
        import { Component, input } from '@angular/core';
        import { DEFAULT_VARIANT } from '@acme/ui-kit/tokens';

        @Component({
          selector: 'acme-btn',
          standalone: true,
          styles: [':host { display: inline-flex; }'],
          template: '<button [attr.data-variant]="variant()"><ng-content /></button>',
        })
        export class AcmeButtonComponent {
          variant = input(DEFAULT_VARIANT);
        }
      `,
    },
    async (ws) => {
      // 1. Default `keepLifecycleScripts: false` strips `scripts` & warns on non-peer dependency `lodash`
      const first = await runLibraryBuild(ws, {}, 'ui-kit');
      assert.equal(first.result?.success, true, `Library build failed: ${JSON.stringify(first.logs)}`);
      assert.ok(
        first.logs.warnings.some((w) => w.includes('lodash')),
        `Expected non-peer dependency warning for lodash, got: ${JSON.stringify(first.logs.warnings)}`,
      );

      const outPkg1 = JSON.parse(await ws.readText('dist/ui-kit/package.json'));
      assert.equal(outPkg1.scripts, undefined, 'Expected lifecycle scripts stripped when keepLifecycleScripts=false');
      assert.ok(outPkg1.exports['.']);
      assert.ok(outPkg1.exports['./tokens']);
      assert.ok(outPkg1.exports['./button']);
      assert.ok(ws.exists('dist/ui-kit/README.md'), 'Expected README.md copied to APF output');
      assert.ok(ws.exists('dist/ui-kit/themes/_tokens.scss'), 'Expected ng-package.json assets copied');
      assert.ok(ws.exists('dist/ui-kit/fesm2022/acme-ui-kit.mjs'));
      assert.ok(ws.exists('dist/ui-kit/fesm2022/acme-ui-kit-tokens.mjs'));
      assert.ok(ws.exists('dist/ui-kit/fesm2022/acme-ui-kit-button.mjs'));

      // 2. `keepLifecycleScripts: true` + `allowedNonPeerDependencies: ['lodash']` + `deleteOutputPath: false`
      await ws.writeText('dist/ui-kit/sentinel.txt', 'KEEP');
      const second = await runLibraryBuild(
        ws,
        {
          keepLifecycleScripts: true,
          allowedNonPeerDependencies: ['lodash'],
          deleteOutputPath: false,
        },
        'ui-kit',
      );
      assert.equal(second.result?.success, true);
      assert.ok(
        !second.logs.warnings.some((w) => w.includes('lodash')),
        'Expected lodash warning suppressed when listed in allowedNonPeerDependencies',
      );
      assert.ok(ws.exists('dist/ui-kit/sentinel.txt'), 'Expected sentinel preserved when deleteOutputPath=false');
      const outPkg2 = JSON.parse(await ws.readText('dist/ui-kit/package.json'));
      assert.equal(outPkg2.scripts?.postinstall, 'echo lifecycle');
    },
  );
});
