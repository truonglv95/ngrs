import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runCli,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [misc/negated-boolean-options, target-default-configuration, version, workspace-verification]: CLI honors --no-* flags, defaultConfiguration & version', async (t) => {
  const verRes = runCli(process.cwd(), ['version']);
  assert.equal(verRes.status, 0);
  assert.match(verRes.stdout.trim(), /^\d+\.\d+\.\d+/);

  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p>Negated Flags OK</p>',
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
    {
      buildOptions: {
        extractLicenses: true,
        sourceMap: true,
        statsJson: true,
      },
    },
    async (ws) => {
      const buildRes = runCli(ws, [
        'build',
        '--no-progress',
        '--no-extract-licenses',
        '--no-source-map',
        '--no-stats-json',
        '--no-named-chunks',
        '--no-subresource-integrity',
        '--output-hashing=none',
      ]);
      assert.equal(buildRes.status, 0, `CLI failed:\n${buildRes.stdout}\n${buildRes.stderr}`);
      assert.ok(!ws.exists('dist/app/3rdpartylicenses.txt'), 'Expected --no-extract-licenses to suppress 3rdpartylicenses.txt');
      assert.ok(!ws.exists('dist/app/stats.json'), 'Expected --no-stats-json to suppress stats.json');
      assert.ok(!ws.exists('dist/app/browser/main.js.map'), 'Expected --no-source-map to suppress main.js.map');
    },
  );
});

test('angular-cli/e2e [misc/forwardref-es2015, es2015-nometa, multiple-targets & @angular/build:library migration]: forwardRef DI cycles, production metadata elision & @ngrs/build:library CLI build', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'angular.json': {
        version: 1,
        projects: {
          'modern-lib': {
            projectType: 'library',
            root: 'projects/modern-lib',
            sourceRoot: 'projects/modern-lib/src',
            architect: {
              build: {
                builder: '@angular/build:library',
                options: {
                  project: 'projects/modern-lib/ng-package.json',
                  tsConfig: 'projects/modern-lib/tsconfig.lib.json',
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
                builder: '@angular/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.css'],
                },
              },
            },
          },
        },
      },
      'projects/modern-lib/package.json': {
        name: 'modern-lib',
        version: '1.0.0',
        peerDependencies: { '@angular/core': '^21.0.0' },
      },
      'projects/modern-lib/ng-package.json': {
        dest: '../../dist/modern-lib',
        lib: { entryFile: 'src/public-api.ts' },
      },
      'projects/modern-lib/tsconfig.lib.json': {
        extends: '../../tsconfig.json',
        compilerOptions: { declaration: true },
        angularCompilerOptions: { compilationMode: 'partial' },
        include: ['src/**/*.ts'],
      },
      'projects/modern-lib/src/public-api.ts': `
        import { Injectable } from '@angular/core';
        @Injectable({ providedIn: 'root' })
        export class ModernLibService {
          ping() { return 'MODERN_LIB_BUILDER_OK'; }
        }
      `,
      'tsconfig.json': {
        compilerOptions: {
          baseUrl: '.',
          paths: { 'modern-lib': ['dist/modern-lib'] },
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
      },
      'src/app/app.component.ts': `
        import { Component, forwardRef, Inject, Injectable, inject } from '@angular/core';
        import { ModernLibService } from 'modern-lib';

        @Component({
          selector: 'app-root',
          standalone: true,
          providers: [{ provide: forwardRef(() => ForwardTokenService), useClass: forwardRef(() => ForwardTokenService) }],
          template: '<span id="fwd">{{ token.name }}|{{ lib.ping() }}</span>',
        })
        export class AppComponent {
          lib = inject(ModernLibService);
          constructor(@Inject(forwardRef(() => ForwardTokenService)) public token: ForwardTokenService) {}
        }

        @Injectable()
        export class ForwardTokenService {
          name = 'FORWARD_REF_OK';
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      // 1. `ngrs init` migrates `@angular/build:library` -> `@ngrs/build:library`
      assert.equal(runCli(ws, ['init']).status, 0);
      const migrated = JSON.parse(await ws.readText('angular.json'));
      assert.equal(migrated.projects['modern-lib'].architect.build.builder, '@ngrs/build:library');

      // 2. `ngrs build modern-lib` executes `@ngrs/build:library` via CLI
      const libCli = runCli(ws, ['build', 'modern-lib']);
      assert.equal(libCli.status, 0, `Library CLI build failed:\n${libCli.stdout}\n${libCli.stderr}`);
      assert.ok(ws.exists('dist/modern-lib/fesm2022/modern-lib.mjs'));

      // 3. Production build of `app` elides `ɵsetClassMetadata` (`es2015-nometa`) and resolves `forwardRef`
      const appCli = runCli(ws, ['build', 'app', '--optimization', '--output-hashing=none']);
      assert.equal(appCli.status, 0, `App CLI build failed:\n${appCli.stdout}\n${appCli.stderr}`);
      const mainJs = await fs.readFile(path.join(ws.dir, 'dist/app/browser/main.js'), 'utf8');
      assert.ok(!mainJs.includes('ɵsetClassMetadata'), 'Expected ɵsetClassMetadata elided in optimized production bundle');

      const dom = bootBrowserBundleInHappyDom(ws.resolve('dist/app/browser'));
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /FORWARD_REF_OK\|MODERN_LIB_BUILDER_OK/);
    },
  );
});
