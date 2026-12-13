import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  hasRealAngular,
  runBuild,
  runCli,
  symlinkBenchNodeModules,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [generate/component, directive, pipe, service, guard, interceptor]: CLI generates standalone artifacts (flat, nested, inline-template, custom prefix) & compiles cleanly', async (t) => {
  if (!hasRealAngular('@angular/common', '@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/* not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<h1>Workspace Root</h1>',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent);
      `,
    },
    async (ws) => {
      // 1. Nested component with custom prefix + scss
      assert.equal(
        runCli(ws, ['g', 'component', 'features/user-profile', '--prefix', 'acme', '--style', 'scss']).status,
        0,
      );
      assert.ok(ws.exists('src/app/features/user-profile/user-profile.component.ts'));
      assert.ok(ws.exists('src/app/features/user-profile/user-profile.component.html'));
      assert.ok(ws.exists('src/app/features/user-profile/user-profile.component.scss'));
      assert.ok(ws.exists('src/app/features/user-profile/user-profile.component.spec.ts'));
      assert.match(
        await ws.readText('src/app/features/user-profile/user-profile.component.ts'),
        /selector:\s*'acme-user-profile'/,
      );

      // 2. Flat inline-template component without tests
      assert.equal(
        runCli(ws, ['generate', 'c', 'shared-banner', '--flat', '--inline-template', '--inline-style', '--skip-tests']).status,
        0,
      );
      assert.ok(ws.exists('src/app/shared-banner.component.ts'));
      assert.ok(!ws.exists('src/app/shared-banner.component.spec.ts'));

      // 3. Service, Pipe, Directive, Guard, Interceptor
      assert.equal(runCli(ws, ['g', 'service', 'data-store']).status, 0);
      assert.equal(runCli(ws, ['g', 'pipe', 'truncate']).status, 0);
      assert.equal(runCli(ws, ['g', 'directive', 'highlight']).status, 0);
      assert.equal(runCli(ws, ['g', 'guard', 'auth']).status, 0);
      assert.equal(runCli(ws, ['g', 'interceptor', 'token']).status, 0);

      assert.ok(ws.exists('src/app/data-store.service.ts'));
      assert.ok(ws.exists('src/app/truncate.pipe.ts'));
      assert.ok(ws.exists('src/app/highlight.directive.ts'));
      assert.ok(ws.exists('src/app/auth.guard.ts'));
      assert.ok(ws.exists('src/app/token.interceptor.ts'));

      // Wire generated artifacts into AppComponent and verify full AOT build succeeds!
      await ws.writeText(
        'src/app/app.component.ts',
        `
        import { Component, inject } from '@angular/core';
        import { UserProfileComponent } from './features/user-profile/user-profile.component';
        import { SharedBannerComponent } from './shared-banner.component';
        import { DataStoreService } from './data-store.service';
        import { TruncatePipe } from './truncate.pipe';
        import { HighlightDirective } from './highlight.directive';

        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [UserProfileComponent, SharedBannerComponent, TruncatePipe, HighlightDirective],
          template: '<acme-user-profile /><app-shared-banner /><p appHighlight>{{ "hello" | truncate }}</p>',
        })
        export class AppComponent {
          store = inject(DataStoreService);
        }
      `,
      );

      const { result } = await runBuild(ws);
      assert.equal(result?.success, true);
    },
  );
});

test('angular-cli/e2e [commands/add (ngrs init), cache info/enable/disable, new, unknown-option, unknown-configuration]: CLI commands & diagnostic exit codes', async (t) => {
  // 1. `ngrs new` scaffolds a fresh zoneless workspace and builds with real Angular
  const parentTmp = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-cli-new-'));
  try {
    const newRes = runCli(parentTmp, [
      'new',
      'starter-portal',
      '--zoneless',
      '--style',
      'scss',
      '--skip-install',
      '--skip-git',
    ]);
    assert.equal(newRes.status, 0, `ngrs new failed:\n${newRes.stdout}\n${newRes.stderr}`);
    const newDir = path.join(parentTmp, 'starter-portal');
    const ngJson = JSON.parse(await fs.readFile(path.join(newDir, 'angular.json'), 'utf8'));
    assert.equal(ngJson.projects['starter-portal'].architect.build.builder, '@ngrs/build:application');

    if (hasRealAngular('@angular/router')) {
      await symlinkBenchNodeModules(newDir);
      const buildNew = runCli(newDir, ['build', '-c', 'development']);
      assert.equal(buildNew.status, 0, `Building ngrs new workspace failed:\n${buildNew.stdout}\n${buildNew.stderr}`);
    }
  } finally {
    await fs.rm(parentTmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }).catch(() => {});
  }

  // 2. `ngrs init` migrates `@angular/build:*` & `@angular-devkit/build-angular:karma` -> `@ngrs/build:*`
  await withAngularWorkspace(
    {
      'angular.json': {
        version: 1,
        projects: {
          legacy: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@angular/build:application',
                options: { browser: 'src/main.ts', tsConfig: 'tsconfig.app.json' },
              },
              serve: {
                builder: '@angular/build:dev-server',
                options: { buildTarget: 'legacy:build' },
              },
              test: {
                builder: '@angular-devkit/build-angular:karma',
                options: { tsConfig: 'tsconfig.spec.json' },
              },
            },
          },
        },
      },
      'src/main.ts': 'export {};',
    },
    { linkNodeModules: false },
    async (ws) => {
      assert.equal(runCli(ws, ['init']).status, 0);
      const migrated = JSON.parse(await ws.readText('angular.json'));
      assert.equal(migrated.projects.legacy.architect.build.builder, '@ngrs/build:application');
      assert.equal(migrated.projects.legacy.architect.serve.builder, '@ngrs/build:dev-server');
      assert.equal(migrated.projects.legacy.architect.test.builder, '@ngrs/build:unit-test');

      // Cache subcommands (`info`, `disable`, `enable`)
      assert.equal(runCli(ws, ['cache', 'info']).status, 0);
      assert.equal(runCli(ws, ['cache', 'disable']).status, 0);
      assert.equal(JSON.parse(await ws.readText('angular.json')).cli.cache.enabled, false);
      assert.equal(runCli(ws, ['cache', 'enable']).status, 0);
      assert.equal(JSON.parse(await ws.readText('angular.json')).cli.cache.enabled, true);

      // Unknown option & unknown project/configuration return non-zero status with clear diagnostic
      const badOpt = runCli(ws, ['build', '--non-existent-flag']);
      assert.notEqual(badOpt.status, 0);
      assert.match(badOpt.stderr, /Unknown CLI option/i);

      const badProj = runCli(ws, ['build', 'does-not-exist']);
      assert.notEqual(badProj.status, 0);
      assert.match(badProj.stderr, /does not exist/i);

      const badCfg = runCli(ws, ['build', 'legacy', '-c', 'non-existent-config']);
      assert.notEqual(badCfg.status, 0);
      assert.match(badCfg.stderr, /Configuration "non-existent-config" is not defined/i);
    },
  );
});
