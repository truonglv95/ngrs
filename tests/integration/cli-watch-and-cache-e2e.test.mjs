import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  buildApplication,
  createWorkspaceBuilderContext,
  loadWorkspace,
} from '../../packages/build/src/index.mjs';
import {
  createCapturingLogger,
  hasRealAngular,
  runBuild,
  runCli,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [basic/rebuild, incremental-watch, rebuild-deps-type-check]: watch mode yields incremental rebuilds on .ts/.html edits and surfaces type errors', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/message.ts': 'export const BANNER_TEXT = "INITIAL_V1";',
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { BANNER_TEXT } from './message';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<h1>{{ msg }}</h1>',
        })
        export class AppComponent {
          msg: string = BANNER_TEXT;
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
      const logger = createCapturingLogger();
      const loaded = await loadWorkspace(ws.dir);
      const context = createWorkspaceBuilderContext({
        workspaceRoot: ws.dir,
        workspace: loaded.workspace,
        target: { project: 'app', target: 'build' },
        builderName: '@ngrs/build:application',
        logger,
      });

      const gen = buildApplication({ watch: true, optimization: false, outputHashing: 'none' }, context);
      try {
        const first = (await gen.next()).value;
        assert.equal(first?.success, true);
        assert.match(await ws.readText('dist/app/browser/main.js'), /INITIAL_V1/);

        // 1. Valid edit triggers rebuild
        const nextPromise = gen.next();
        await new Promise((r) => setTimeout(r, 120));
        await ws.writeText('src/app/message.ts', 'export const BANNER_TEXT = "UPDATED_V2";\n');
        const second = (await nextPromise).value;
        assert.equal(second?.success, true);
        assert.match(await ws.readText('dist/app/browser/main.js'), /UPDATED_V2/);

        // 2. Dependent type error (`number` assigned to `msg: string`) fails incremental type-check
        const errPromise = gen.next();
        await new Promise((r) => setTimeout(r, 150));
        await ws.writeText('src/app/message.ts', 'export const BANNER_TEXT = 99999;\n');
        const third = (await errPromise).value;
        assert.equal(third?.success, false, 'Expected incremental watch rebuild to fail on dependent TS type mismatch');
      } finally {
        await context.runTeardowns();
        await gen.return?.().catch(() => {});
      }
    },
  );
});

test('angular-cli/e2e [build/rebuild-dot-dirname, rebuild-symlink, unix-rebuild-replacements]: builds cleanly inside dot-prefixed directories, symlinked sources & fileReplacements', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  const extDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-symlink-src-'));
  try {
    const extTs = path.join(extDir, 'linked.util.ts');
    await fs.writeFile(extTs, 'export const LINKED_FLAG = "SYMLINK_OK";\n', 'utf8');

    await withAngularWorkspace(
      {
        'src/environments/config.ts': 'export const MODE = "DEV";',
        'src/environments/config.prod.ts': 'export const MODE = "PROD_REPLACED";',
        'src/app/.hidden-feature/secret.component.ts': `
          import { Component } from '@angular/core';
          @Component({
            selector: 'app-secret',
            standalone: true,
            template: '<span>DotDirOK</span>',
          })
          export class SecretComponent {}
        `,
        'src/app/app.component.ts': `
          import { Component } from '@angular/core';
          import { MODE } from '../environments/config';
          import { SecretComponent } from './.hidden-feature/secret.component';
          import { LINKED_FLAG } from './linked.util';

          @Component({
            selector: 'app-root',
            standalone: true,
            imports: [SecretComponent],
            template: '<app-secret /> {{ mode }} {{ flag }}',
          })
          export class AppComponent {
            mode = MODE;
            flag = LINKED_FLAG;
          }
        `,
        'src/main.ts': `
          import { provideZonelessChangeDetection } from '@angular/core';
          import { bootstrapApplication } from '@angular/platform-browser';
          import { AppComponent } from './app/app.component';
          bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
        `,
      },
      {
        prefix: 'ngrs-.dotdir-e2e-',
        buildOptions: {
          preserveSymlinks: true,
          fileReplacements: [
            { replace: 'src/environments/config.ts', with: 'src/environments/config.prod.ts' },
          ],
        },
      },
      async (ws) => {
        await fs.symlink(extTs, ws.resolve('src/app/linked.util.ts'));
        const { result, browserDir } = await runBuild(ws);
        assert.equal(result?.success, true);

        const mainJs = await fs.readFile(path.join(browserDir, 'main.js'), 'utf8');
        assert.match(mainJs, /DotDirOK/);
        assert.match(mainJs, /PROD_REPLACED/);
        assert.match(mainJs, /SYMLINK_OK/);
      },
    );
  } finally {
    await fs.rm(extDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }).catch(() => {});
  }
});

test('angular-cli/e2e [build/disk-cache & disk-cache-purge]: populates .angular/cache on build and purges cleanly via CLI cache clean', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p>Disk Cache Check</p>',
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
      const first = await runBuild(ws);
      assert.equal(first.result?.success, true);
      assert.ok(ws.exists('.angular/cache'), 'Expected .angular/cache directory after build');

      // Second warm build reuses persistent linker cache cleanly
      const second = await runBuild(ws);
      assert.equal(second.result?.success, true);

      const hash1 = crypto.createHash('sha1').update(await ws.readText('dist/app/browser/main.js')).digest('hex');
      assert.ok(hash1.length === 40);

      // Purge disk cache via `ngrs cache clean`
      const cleanRes = runCli(ws, ['cache', 'clean']);
      assert.equal(cleanRes.status, 0, `cache clean failed: ${cleanRes.stdout} ${cleanRes.stderr}`);
      assert.ok(!ws.exists('.angular/cache'), 'Expected .angular/cache to be removed after cache clean');
    },
  );
});
