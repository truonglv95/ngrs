import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  runLibraryBuild,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [build/library/* & library-with-demo-app]: ng-packagr builds primary + secondary APF entry points, emits sourcemaps, tree-shakes unused decorated classes & runs in demo app', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'angular.json': {
        version: 1,
        newProjectRoot: 'projects',
        projects: {
          'my-lib': {
            projectType: 'library',
            root: 'projects/my-lib',
            sourceRoot: 'projects/my-lib/src',
            prefix: 'lib',
            architect: {
              build: {
                builder: '@ngrs/build:ng-packagr',
                options: {
                  project: 'projects/my-lib/ng-package.json',
                  tsConfig: 'projects/my-lib/tsconfig.lib.json',
                },
              },
            },
          },
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  polyfills: [],
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.css'],
                  scripts: [],
                  optimization: true,
                  outputHashing: 'none',
                },
              },
            },
          },
        },
      },
      'tsconfig.json': {
        compileOnSave: false,
        compilerOptions: {
          baseUrl: '.',
          paths: {
            'my-lib': ['dist/my-lib'],
            'my-lib/*': ['dist/my-lib/*'],
          },
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
      },
      'projects/my-lib/package.json': {
        name: 'my-lib',
        version: '0.0.1',
        sideEffects: false,
        peerDependencies: {
          '@angular/core': '^21.0.0',
        },
      },
      'projects/my-lib/ng-package.json': {
        $schema: '../../node_modules/ng-packagr/ng-package.schema.json',
        dest: '../../dist/my-lib',
        lib: {
          entryFile: 'src/public-api.ts',
        },
      },
      'projects/my-lib/tsconfig.lib.json': {
        extends: '../../tsconfig.json',
        compilerOptions: {
          outDir: '../../out-tsc/lib',
          declaration: true,
          declarationMap: true,
          inlineSources: true,
          types: [],
        },
        angularCompilerOptions: {
          compilationMode: 'partial',
        },
        include: ['src/**/*.ts', 'badge/**/*.ts'],
      },
      'projects/my-lib/src/lib/my-lib.component.ts': `
        import { Component } from '@angular/core';

        function sideEffectDecorator() {
          return function (_target: any, _key: string, _desc: PropertyDescriptor) {
            console.log('UNUSED_DECORATOR_MARKER_XYZ');
          };
        }

        export class UnusedDecoratedClass {
          @sideEffectDecorator()
          noop() {}
        }

        @Component({
          selector: 'lib-greeting',
          standalone: true,
          styles: [':host { color: #0b57d0; }'],
          template: '<strong class="lib-greet">Hello from APF Library!</strong>',
        })
        export class MyLibComponent {}
      `,
      'projects/my-lib/src/public-api.ts': `export * from './lib/my-lib.component';`,
      'projects/my-lib/badge/ng-package.json': {
        lib: {
          entryFile: 'src/public-api.ts',
        },
      },
      'projects/my-lib/badge/src/public-api.ts': `
        import { Component, input } from '@angular/core';
        @Component({
          selector: 'lib-badge',
          standalone: true,
          template: '<em class="lib-sec">{{ tag() }}</em>',
        })
        export class LibBadgeComponent {
          tag = input('SECONDARY-OK');
        }
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { MyLibComponent } from 'my-lib';
        import { LibBadgeComponent } from 'my-lib/badge';

        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [MyLibComponent, LibBadgeComponent],
          template: '<lib-greeting /> | <lib-badge [tag]="\\'APF-SUBENTRY\\'" />',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      // 1. Build the APF library (`my-lib` + `my-lib/badge`)
      const libRes = await runLibraryBuild(ws, {}, 'my-lib');
      assert.equal(libRes.result?.success, true, `Library build failed: ${JSON.stringify(libRes.logs)}`);

      const distPkg = JSON.parse(await ws.readText('dist/my-lib/package.json'));
      assert.equal(distPkg.sideEffects, false);
      assert.ok(distPkg.exports?.['.'], 'Expected primary "." export in APF package.json');
      assert.ok(distPkg.exports?.['./badge'], 'Expected secondary "./badge" export in APF package.json');

      // 2. Build the application consuming `my-lib` and `my-lib/badge` via `tsconfig.json` `paths`
      const appRes = await runBuild(ws, { optimization: true, outputHashing: 'none' }, { project: 'app' });
      assert.equal(appRes.result?.success, true, `App build failed: ${JSON.stringify(appRes.logs)}`);

      const mainJs = await fs.readFile(path.join(appRes.browserDir, 'main.js'), 'utf8');
      assert.ok(
        !mainJs.includes('UNUSED_DECORATOR_MARKER_XYZ'),
        'Expected unused decorated class in sideEffects:false library to be tree-shaken',
      );

      const dom = bootBrowserBundleInHappyDom(appRes.browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Hello from APF Library!/);
      assert.match(dom.text, /APF-SUBENTRY/);

      // 3. Flip `dist/my-lib/package.json` `sideEffects` to `true` -> unused decorated class side effect MUST be retained!
      distPkg.sideEffects = true;
      await ws.writeText('dist/my-lib/package.json', JSON.stringify(distPkg, null, 2));
      const sideEffectAppRes = await runBuild(ws, { optimization: true, outputHashing: 'none' }, { project: 'app' });
      assert.equal(sideEffectAppRes.result?.success, true);
      const sideEffectMainJs = await fs.readFile(path.join(sideEffectAppRes.browserDir, 'main.js'), 'utf8');
      assert.ok(
        sideEffectMainJs.includes('UNUSED_DECORATOR_MARKER_XYZ'),
        'Expected unused decorated class to be retained when library package.json has sideEffects: true',
      );
    },
  );
});
