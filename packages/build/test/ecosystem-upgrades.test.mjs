import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  discoverStaticRoutesFromSource,
  generateAngularArtifact,
} from '../src/index.mjs';

test('discoverStaticRoutesFromSource extracts static routes and respects RenderMode exclusions', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-routes-disc-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.routes.ts'),
      `export const routes = [
        { path: '', component: HomeCmp },
        { path: 'pricing', component: PricingCmp },
        { path: 'users/:id', component: UserCmp },
        { path: 'admin', component: AdminCmp },
        { path: '**', component: NotFoundCmp },
      ];`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.routes.server.ts'),
      `export const serverRoutes = [
        { path: 'admin', renderMode: RenderMode.Server },
        { path: 'docs', renderMode: RenderMode.Prerender },
      ];`,
      'utf8',
    );

    const { discovered } = await discoverStaticRoutesFromSource(path.join(tmpDir, 'src'));
    assert.equal(discovered.includes('/'), true);
    assert.equal(discovered.includes('/pricing'), true);
    assert.equal(discovered.includes('/docs'), true);
    assert.equal(discovered.includes('/admin'), false);
    assert.equal(discovered.some((r) => r.includes(':')), false);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('generateAngularArtifact scaffolds modern standalone OnPush components, services, pipes, guards, and interceptors', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-generate-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          demo: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'acme',
          },
        },
      }),
      'utf8',
    );

    const cmpRes = await generateAngularArtifact({
      schematic: 'c',
      name: 'features/user-card',
      workspaceRoot: tmpDir,
      style: 'scss',
    });
    assert.equal(cmpRes.exitCode, 0);
    const cmpTs = await fs.readFile(
      path.join(tmpDir, 'src/app/features/user-card/user-card.component.ts'),
      'utf8',
    );
    assert.equal(cmpTs.includes("selector: 'acme-user-card'"), true);
    assert.equal(cmpTs.includes('ChangeDetectionStrategy.OnPush'), true);

    await generateAngularArtifact({ schematic: 's', name: 'auth', workspaceRoot: tmpDir });
    await generateAngularArtifact({ schematic: 'p', name: 'currency-short', workspaceRoot: tmpDir });
    await generateAngularArtifact({ schematic: 'g', name: 'admin', workspaceRoot: tmpDir });
    await generateAngularArtifact({ schematic: 'i', name: 'token', workspaceRoot: tmpDir });

    const guardTs = await fs.readFile(path.join(tmpDir, 'src/app/admin.guard.ts'), 'utf8');
    assert.equal(guardTs.includes('export const adminGuard: CanActivateFn'), true);
    const intTs = await fs.readFile(path.join(tmpDir, 'src/app/token.interceptor.ts'), 'utf8');
    assert.equal(intTs.includes('export const tokenInterceptor: HttpInterceptorFn'), true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

import {
  applyI18nLocalizeBuilds,
  createNewAngularWorkspace,
  emitAngularSsrManifests,
  expandDynamicPrerenderRoutes,
  inlineExternalFontsInHtml,
  parseTranslationFile,
  prerenderStaticRoutes,
} from '../src/index.mjs';
import { pathToFileURL } from 'node:url';

test('emitAngularSsrManifests, dynamic getPrerenderParams(), and appShell work 1:1 with Angular 19-21 SSR', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-ssr-dropin-'));
  try {
    const browserDir = path.join(tmpDir, 'dist/browser');
    const serverDir = path.join(tmpDir, 'dist/server');
    const srcRoot = path.join(tmpDir, 'src');
    await fs.mkdir(browserDir, { recursive: true });
    await fs.mkdir(serverDir, { recursive: true });
    await fs.mkdir(path.join(srcRoot, 'app'), { recursive: true });

    await fs.writeFile(
      path.join(browserDir, 'index.html'),
      `<!doctype html><html><head></head><body><app-root></app-root></body></html>`,
      'utf8',
    );
    await fs.writeFile(path.join(browserDir, 'styles.css'), `body { margin: 0; }`, 'utf8');
    await fs.writeFile(
      path.join(serverDir, 'main.server.mjs'),
      `export default async function bootstrap() { return 'bootstrapped'; }\nexport async function renderRoute(url, html) { return html.replace('<app-root></app-root>', '<app-root>SSR:' + url + '</app-root>'); }\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(serverDir, 'app.routes.server.mjs'),
      `export const serverRoutes = [
        {
          path: 'products/:id',
          async getPrerenderParams() {
            return [{ id: 'alpha' }, { id: 'beta' }];
          },
        },
      ];\n`,
      'utf8',
    );

    const { appManifestPath, engineManifestPath } = await emitAngularSsrManifests({
      browserOutDir: browserDir,
      serverOutDir: serverDir,
      baseHref: '/',
      bootstrapChunkFile: 'main.server.mjs',
    });

    const appManifest = (await import(pathToFileURL(appManifestPath).href)).default;
    const engineManifest = (await import(pathToFileURL(engineManifestPath).href)).default;
    assert.equal(typeof appManifest.bootstrap, 'function');
    const bootstrapFn = await appManifest.bootstrap();
    assert.equal(await bootstrapFn(), 'bootstrapped');
    assert.ok(appManifest.assets['index.csr.html']);
    assert.ok(appManifest.assets['index.server.html']);
    assert.ok(appManifest.assets['styles.css']);
    assert.equal(typeof engineManifest.entryPoints[''], 'function');

    const dynRoutes = await expandDynamicPrerenderRoutes(serverDir);
    assert.deepEqual(dynRoutes, ['/products/alpha', '/products/beta']);

    await prerenderStaticRoutes({
      serverOutDir: serverDir,
      browserOutDir: browserDir,
      prerenderOption: true,
      appShellOption: '/app-shell',
      workspaceRoot: tmpDir,
      sourceRoot: srcRoot,
    });

    const alphaHtml = await fs.readFile(path.join(browserDir, 'products/alpha/index.html'), 'utf8');
    assert.equal(alphaHtml.includes('SSR:/products/alpha'), true);
    const rootShellHtml = await fs.readFile(path.join(browserDir, 'index.html'), 'utf8');
    assert.equal(rootShellHtml.includes('SSR:/app-shell'), true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('inlineExternalFontsInHtml inlines Google Fonts CSS and caches on disk for offline builds', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-fonts-'));
  try {
    const cacheDir = path.join(tmpDir, '.angular/cache/ngrs-fonts');
    const html = `<!doctype html><html><head><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;700&display=swap"></head><body></body></html>`;

    let fetchCount = 0;
    const first = await inlineExternalFontsInHtml(html, {
      cacheDir,
      minify: true,
      fetchImpl: async () => {
        fetchCount++;
        return {
          ok: true,
          status: 200,
          async text() {
            return `/* latin */\n@font-face {\n  font-family: 'Inter';\n  src: url(https://fonts.gstatic.com/s/inter/v18/font.woff2) format('woff2');\n}`;
          },
        };
      },
    });
    assert.equal(fetchCount, 1);
    assert.equal(first.content.includes("<style>@font-face{font-family:'Inter'"), true);
    assert.equal(first.content.includes('<link rel="stylesheet"'), false);

    // Second build hits `.angular/cache/ngrs-fonts` with zero network calls even if offline!
    const second = await inlineExternalFontsInHtml(html, {
      cacheDir,
      minify: true,
      fetchImpl: async () => {
        throw new Error('offline');
      },
    });
    assert.equal(second.content, first.content);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('i18n supports .arb Application Resource Bundles and duplicateTranslation enforcement', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-arb-i18n-'));
  try {
    const arbPath = path.join(tmpDir, 'messages.vi.arb');
    await fs.writeFile(
      arbPath,
      JSON.stringify({
        '@@locale': 'vi',
        welcomeTitle: 'Xin chao {$INTERPOLATION}!',
        '@welcomeTitle': { description: 'Hero greeting' },
      }),
      'utf8',
    );
    const map = await parseTranslationFile(arbPath);
    assert.equal(map.has('@@locale'), false);
    assert.equal(map.has('@welcomeTitle'), false);
    assert.equal(map.get('welcomeTitle'), 'Xin chao {$INTERPOLATION}!');

    const browserDir = path.join(tmpDir, 'dist/browser');
    await fs.mkdir(browserDir, { recursive: true });
    await fs.writeFile(path.join(browserDir, 'index.html'), '<html><head><base href="/"></head></html>');
    await fs.writeFile(
      path.join(browserDir, 'main.js'),
      'const msg = $localize`:@@welcomeTitle:Hello ${user}:INTERPOLATION:!`;',
    );

    const dupFile = path.join(tmpDir, 'extra.vi.json');
    await fs.writeFile(dupFile, JSON.stringify({ translations: { welcomeTitle: 'Chao ban!' } }));

    const i18nRes = await applyI18nLocalizeBuilds({
      browserOutDir: browserDir,
      workspaceRoot: tmpDir,
      localizeOption: ['vi'],
      duplicateTranslation: 'error',
      i18nConfig: {
        sourceLocale: 'en-US',
        locales: {
          vi: { translation: ['messages.vi.arb', 'extra.vi.json'] },
        },
      },
    });
    assert.equal(i18nRes.errors.length, 1);
    assert.equal(i18nRes.errors[0].includes('welcomeTitle'), true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('createNewAngularWorkspace (ngrs new) scaffolds standalone SSR + zoneless workspace', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-new-ws-'));
  try {
    const res = await createNewAngularWorkspace({
      name: 'acme-cloud',
      cwd: tmpDir,
      style: 'scss',
      ssr: true,
      zoneless: true,
      skipInstall: true,
      skipGit: true,
    });
    const ngJson = JSON.parse(await fs.readFile(path.join(res.targetDir, 'angular.json'), 'utf8'));
    const buildTarget = ngJson.projects['acme-cloud'].architect.build;
    assert.equal(buildTarget.builder, '@ngrs/build:application');
    assert.deepEqual(buildTarget.options.polyfills, []);
    assert.equal(buildTarget.options.outputMode, 'server');
    assert.equal(buildTarget.options.server, 'src/main.server.ts');
    assert.equal(buildTarget.options.ssr.entry, 'src/server.ts');

    const appConfig = await fs.readFile(
      path.join(res.targetDir, 'src/app/app.config.ts'),
      'utf8',
    );
    assert.equal(appConfig.includes('provideZonelessChangeDetection()'), true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('ngrs init --bun --lint migrates angular.json builders, bundler/runner options, and devDependencies', async () => {
  const { migrateWorkspaceJsoncText, migratePackageJsonForHappyDom } = await import(
    '../src/ng-add.mjs'
  );
  const rawAngularJson = JSON.stringify(
    {
      version: 1,
      projects: {
        portal: {
          projectType: 'application',
          architect: {
            build: {
              builder: '@angular/build:application',
              options: { browser: 'src/main.ts' },
            },
            test: {
              builder: '@angular/build:unit-test',
              options: { tsConfig: 'tsconfig.spec.json' },
            },
            lint: {
              builder: '@angular-eslint/builder:lint',
              options: { lintFilePatterns: ['src/**/*.ts'] },
            },
          },
        },
      },
    },
    null,
    2,
  );

  const migrated = migrateWorkspaceJsoncText(rawAngularJson, { bun: true, lint: true });
  assert.equal(migrated.changed, true);
  const parsed = JSON.parse(migrated.updatedText);
  assert.equal(parsed.projects.portal.architect.build.builder, '@ngrs/build:application');
  assert.equal(parsed.projects.portal.architect.build.options.bundler, 'bun');
  assert.equal(parsed.projects.portal.architect.test.builder, '@ngrs/build:unit-test');
  assert.equal(parsed.projects.portal.architect.test.options.runner, 'bun');
  assert.equal(parsed.projects.portal.architect.lint.builder, '@ngrs/lint:lint');

  // Legacy Karma/Jest test builders and re-running `--bun` on already-migrated `@ngrs/build:*` targets
  const legacyKarmaJson = JSON.stringify(
    {
      version: 1,
      projects: {
        legacy: {
          architect: {
            build: { builder: '@ngrs/build:application', options: {} },
            test: { builder: '@angular-devkit/build-angular:karma', options: {} },
          },
        },
      },
    },
    null,
    2,
  );
  const migratedKarma = migrateWorkspaceJsoncText(legacyKarmaJson);
  assert.equal(migratedKarma.changed, true);
  assert.equal(
    JSON.parse(migratedKarma.updatedText).projects.legacy.architect.test.builder,
    '@ngrs/build:unit-test',
  );
  // Applying `{ bun: true }` to an already-migrated workspace still reports `changed: true`
  const upgradedToBun = migrateWorkspaceJsoncText(migratedKarma.updatedText, { bun: true });
  assert.equal(upgradedToBun.changed, true);
  assert.equal(
    JSON.parse(upgradedToBun.updatedText).projects.legacy.architect.build.options.bundler,
    'bun',
  );

  const pkgRes = migratePackageJsonForHappyDom(
    JSON.stringify({ name: 'portal', devDependencies: { '@angular/cli': '^21.2.0' } }, null, 2),
    { bun: true, lint: true },
  );
  assert.equal(pkgRes.changed, true);
  const updatedPkg = JSON.parse(pkgRes.updatedText);
  assert.ok(updatedPkg.devDependencies['@ngrs/build']);
  assert.ok(updatedPkg.devDependencies['@ngrs/bun']);
  assert.ok(updatedPkg.devDependencies['@ngrs/lint']);

  // Verify `initWorkspaceWithNgrsBuild({ bun: true })` & `mergeBunfigTestPreload` preserve existing
  // custom `bunfig.toml` preloads without duplicating `[test]` sections!
  const { initWorkspaceWithNgrsBuild, mergeBunfigTestPreload } = await import('../src/ng-add.mjs');

  const withCustomArr = mergeBunfigTestPreload(
    `[install]\ncache = true\n\n[test]\npreload = ["./src/custom-preload.ts"]\ntimeout = 8000\n`,
  );
  assert.equal(withCustomArr.changed, true);
  assert.equal((withCustomArr.updatedText.match(/\[test\]/g) || []).length, 1);
  assert.match(
    withCustomArr.updatedText,
    /preload = \["@ngrs\/bun\/preload", "\.\/src\/custom-preload\.ts"\]/,
  );
  // Idempotent on second pass
  assert.equal(mergeBunfigTestPreload(withCustomArr.updatedText).changed, false);

  const withSingleStr = mergeBunfigTestPreload(`[test]\npreload = './src/my-setup.ts'\n`);
  assert.equal(withSingleStr.changed, true);
  assert.match(
    withSingleStr.updatedText,
    /preload = \["@ngrs\/bun\/preload", "\.\/src\/my-setup\.ts"\]/,
  );

  const withoutPreloadKey = mergeBunfigTestPreload(`[test]\ncoverage = true\n`);
  assert.equal(withoutPreloadKey.changed, true);
  assert.equal((withoutPreloadKey.updatedText.match(/\[test\]/g) || []).length, 1);
  assert.match(withoutPreloadKey.updatedText, /preload = \["@ngrs\/bun\/preload"\]/);

  const tmpInitDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-init-bunfig-'));
  try {
    await fs.writeFile(path.join(tmpInitDir, 'angular.json'), rawAngularJson, 'utf8');
    await fs.writeFile(
      path.join(tmpInitDir, 'package.json'),
      JSON.stringify({ name: 'portal', devDependencies: {} }, null, 2),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpInitDir, 'bunfig.toml'),
      `[test]\npreload = ["./src/project-custom-preload.ts"]\n`,
      'utf8',
    );
    const initRes = await initWorkspaceWithNgrsBuild({ workspaceRoot: tmpInitDir, bun: true });
    assert.equal(initRes.bunfigUpdated, true);
    const bunfigText = await fs.readFile(path.join(tmpInitDir, 'bunfig.toml'), 'utf8');
    assert.equal((bunfigText.match(/\[test\]/g) || []).length, 1);
    assert.match(
      bunfigText,
      /preload = \["@ngrs\/bun\/preload", "\.\/src\/project-custom-preload\.ts"\]/,
    );
  } finally {
    await fs.rm(tmpInitDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('PostCSS config & zero-config Tailwind CSS v4 pipeline transforms global and component styles in @ngrs/build', async () => {
  const {
    applyWorkspacePostCss,
    clearPostCssWorkspaceCache,
    hasWorkspacePostCss,
    shouldProcessCssWithPostCss,
  } = await import('@ngrs/compiler/shared/postcss.mjs');
  const { buildApplication } = await import('../src/index.mjs');

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-postcss-tw4-'));
  try {
    // Install lightweight real-API `postcss` + `@tailwindcss/postcss` packages in workspace node_modules
    await fs.mkdir(path.join(tmpDir, 'node_modules/postcss'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/postcss/package.json'),
      JSON.stringify({ name: 'postcss', version: '8.5.0', type: 'module', main: './index.mjs' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/postcss/index.mjs'),
      `export default function postcss(plugins = []) {
  return {
    async process(css, opts = {}) {
      let out = String(css);
      for (const p of plugins) {
        if (typeof p === 'function') out = await p(out, opts);
        else if (p && typeof p.transform === 'function') out = await p.transform(out, opts);
      }
      return { css: out };
    }
  };
}
`,
      'utf8',
    );

    await fs.mkdir(path.join(tmpDir, 'node_modules/@tailwindcss/postcss'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@tailwindcss/postcss/package.json'),
      JSON.stringify({
        name: '@tailwindcss/postcss',
        version: '4.1.0',
        type: 'module',
        main: './index.mjs',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@tailwindcss/postcss/index.mjs'),
      `export default function tailwindPostcss() {
  return async (css) => css
    .replace(/@import\\s+["']tailwindcss["']\\s*;?/g, '.tw-v4-utility{display:flex}')
    .replace(/@apply\\s+font-bold\\s*;?/g, 'font-weight:700;');
}
`,
      'utf8',
    );

    // Zero-config Tailwind v4 detection (no postcss.config.mjs required!)
    clearPostCssWorkspaceCache(tmpDir);
    assert.equal(await hasWorkspacePostCss(tmpDir), true);
    assert.equal(shouldProcessCssWithPostCss('@import "tailwindcss";', tmpDir), true);
    const transformed = await applyWorkspacePostCss('@import "tailwindcss";\n.card { @apply font-bold; }', {
      workspaceRoot: tmpDir,
      filePath: path.join(tmpDir, 'src/styles.css'),
    });
    assert.match(transformed, /\.tw-v4-utility\{display:flex\}/);
    assert.match(transformed, /font-weight:700;/);

    // Full `@ngrs/build:application` Direct Rolldown build with Tailwind v4 in global + component CSS
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        module: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(meta: any): ClassDecorator;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export function ɵɵdefineComponent(d) { return d; }
export function ɵɵelementStart() {}
export function ɵɵelementEnd() {}
export function ɵɵtext() {}
`,
      'utf8',
    );

    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'tw-app', private: true }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['src/main.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      `<!doctype html><html><head></head><body><app-root></app-root></body></html>`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/styles.css'),
      `@import "tailwindcss";\nbody { margin: 0; }\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app.component.css'),
      `.hero { @apply font-bold; }\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-root',
  standalone: true,
  styleUrl: './app.component.css',
  template: '<div class="hero">Hello Tailwind</div>'
})
export class AppComponent {}
console.log(AppComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.css'],
                  optimization: false,
                  outputHashing: 'none',
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    const buildRes = (await buildApplication({ workspaceRoot: tmpDir, project: 'app' }).next()).value;
    assert.equal(buildRes.success, true, JSON.stringify(buildRes.errors));

    const globalCss = await fs.readFile(path.join(tmpDir, 'dist/app/browser/styles.css'), 'utf8');
    assert.match(globalCss, /\.tw-v4-utility\{display:flex\}/);

    const mainJs = await fs.readFile(path.join(tmpDir, 'dist/app/browser/main.js'), 'utf8');
    assert.match(mainJs, /font-weight:\s*700/);
  } finally {
    clearPostCssWorkspaceCache(tmpDir);
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('ngrs cache CLI (info/clean/compact), parallel DAG wave ng-packagr, rolled-up types/<entry>.d.ts, and .angular/cache single-file hygiene', async () => {
  const { spawnSync } = await import('node:child_process');
  const {
    bundleEntryPointDts,
    executeNgPackagrBuild,
    groupEntryPointsByTopoWave,
  } = await import('../src/builders/ng-packagr/index.mjs');

  // 1. Verify DAG topological waves group independent entry points concurrently
  const waves = groupEntryPointsByTopoWave([
    { moduleName: '@acme/kit', deps: [] },
    { moduleName: '@acme/kit/tokens', deps: [] },
    { moduleName: '@acme/kit/button', deps: ['@acme/kit/tokens'] },
    { moduleName: '@acme/kit/card', deps: ['@acme/kit/tokens'] },
    { moduleName: '@acme/kit/dialog', deps: ['@acme/kit/button', '@acme/kit/card'] },
  ]);
  assert.equal(waves.length, 3);
  assert.deepEqual(
    waves[0].map((e) => e.moduleName).sort(),
    ['@acme/kit', '@acme/kit/tokens'],
  );
  assert.deepEqual(
    waves[1].map((e) => e.moduleName).sort(),
    ['@acme/kit/button', '@acme/kit/card'],
  );
  assert.deepEqual(
    waves[2].map((e) => e.moduleName),
    ['@acme/kit/dialog'],
  );

  // 2. Verify `.d.ts` rollup deduplicates colliding `import * as i0 / i1` namespace aliases across files
  const dtsMap = new Map([
    ['public-api.d.ts', `export * from './lib/a.component';\nexport * from './lib/b.component';\n`],
    [
      'lib/internal.d.ts',
      `export interface InternalMeta { id: string; }\n`,
    ],
    [
      'lib/a.component.d.ts',
      `import * as i0 from "@angular/core";\nimport * as i1 from "@angular/common";\nimport { InternalMeta } from "./internal";\nexport declare class AComponent {\n  meta: InternalMeta;\n  static ɵcmp: i0.ɵɵComponentDeclaration<AComponent, "a-cmp", never, {}, {}, never, [typeof i1.NgIf], true, never>;\n}\n`,
    ],
    [
      'lib/b.component.d.ts',
      `import * as i0 from "@angular/core";\nimport * as i1 from "@angular/router";\nexport declare class BComponent {\n  static ɵcmp: i0.ɵɵComponentDeclaration<BComponent, "b-cmp", never, {}, {}, never, [typeof i1.RouterLink], true, never>;\n}\n`,
    ],
  ]);
  const rolled = bundleEntryPointDts('public-api.d.ts', dtsMap);
  assert.ok(rolled);
  assert.match(rolled, /import \* as i0 from '@angular\/core';/);
  assert.match(rolled, /import \* as i1 from '@angular\/common';/);
  assert.match(rolled, /import \* as i2 from '@angular\/router';/);
  assert.match(rolled, /typeof i2\.RouterLink/);
  // `InternalMeta` was only imported internally, not re-exported by `public-api.d.ts`!
  assert.match(rolled, /^interface InternalMeta/m);

  // 3. Build multi-entry library and verify `.angular/cache` ONLY contains `ngrs-cache.bin` + `ngrs cache` CLI works
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-dag-cache-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        module: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(meta: any): ClassDecorator;\nexport declare class InjectionToken<T> { constructor(desc: string); }\nexport declare namespace ɵɵComponentDeclaration {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export class InjectionToken { constructor(d) { this.d = d; } }
export function ɵɵngDeclareComponent(d) { return d; }
`,
      'utf8',
    );

    const libDir = path.join(tmpDir, 'projects/kit');
    await fs.mkdir(path.join(libDir, 'src'), { recursive: true });
    await fs.mkdir(path.join(libDir, 'tokens/src'), { recursive: true });
    await fs.mkdir(path.join(libDir, 'badge/src'), { recursive: true });

    await fs.writeFile(path.join(tmpDir, 'package.json'), JSON.stringify({ name: 'ws', private: true }));
    await fs.writeFile(
      path.join(libDir, 'package.json'),
      JSON.stringify({ name: '@acme/kit', version: '1.0.0' }),
    );
    await fs.writeFile(
      path.join(libDir, 'ng-package.json'),
      JSON.stringify({ dest: '../../dist/kit', lib: { entryFile: 'src/public-api.ts' } }),
    );
    await fs.writeFile(
      path.join(libDir, 'tsconfig.lib.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          declaration: true,
          experimentalDecorators: true,
        },
        files: ['src/public-api.ts'],
      }),
    );
    await fs.writeFile(
      path.join(libDir, 'src/public-api.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'kit-root', standalone: true, template: '<div>Kit</div>' })
export class KitRootComponent {}
`,
    );
    await fs.writeFile(
      path.join(libDir, 'tokens/ng-package.json'),
      JSON.stringify({ lib: { entryFile: 'src/index.ts' } }),
    );
    await fs.writeFile(
      path.join(libDir, 'tokens/src/index.ts'),
      `export const KIT_THEME = 'ocean';\n`,
    );
    await fs.writeFile(
      path.join(libDir, 'badge/ng-package.json'),
      JSON.stringify({ lib: { entryFile: 'src/index.ts' } }),
    );
    await fs.writeFile(
      path.join(libDir, 'badge/src/index.ts'),
      `import { Component } from '@angular/core';
import { KIT_THEME } from '@acme/kit/tokens';
@Component({ selector: 'kit-badge', standalone: true, template: '<span>Badge</span>' })
export class KitBadgeComponent { theme = KIT_THEME; }
`,
    );

    const res = await executeNgPackagrBuild({
      workspaceRoot: tmpDir,
      project: 'projects/kit/ng-package.json',
      tsConfig: 'projects/kit/tsconfig.lib.json',
    });
    assert.equal(res.success, true, JSON.stringify(res.errors));

    const outPkg = JSON.parse(await fs.readFile(path.join(tmpDir, 'dist/kit/package.json'), 'utf8'));
    assert.equal(outPkg.types, './types/acme-kit.d.ts');
    assert.equal(outPkg.exports['./badge'].types, './types/acme-kit-badge.d.ts');

    // Verify `.angular/cache` NEVER contains synthetic `ngrs-ng-packagr` folders!
    const cacheDir = path.join(tmpDir, '.angular/cache');
    if (
      await fs
        .stat(cacheDir)
        .then(() => true)
        .catch(() => false)
    ) {
      const cacheEntries = await fs.readdir(cacheDir);
      assert.deepEqual(cacheEntries, ['ngrs-cache.bin']);
    }

    // Test `ngrs cache info --json` and `ngrs cache clean --json`
    const ngrsBin = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../bin/ngrs.mjs');
    const infoOut = spawnSync(process.execPath, [ngrsBin, 'cache', 'info', '--json'], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(infoOut.status, 0, infoOut.stderr);
    const parsedInfo = JSON.parse(infoOut.stdout);
    assert.ok(parsedInfo.filePath.endsWith('ngrs-cache.bin'));
    assert.ok(Array.isArray(parsedInfo.namespaces));

    const cleanOut = spawnSync(process.execPath, [ngrsBin, 'cache', 'clean', '--json'], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(cleanOut.status, 0, cleanOut.stderr);
    const parsedClean = JSON.parse(cleanOut.stdout);
    assert.equal(parsedClean.action, 'clean');
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Native performance bridges: NGRSNAP2 binary snapshot restore, extraRootNames, getAllEmittedDtsFiles, and linkFileCached stat/disk hits', async () => {
  const { createRequire } = await import('node:module');
  const localReq = createRequire(import.meta.url);
  const { NgrsProgram, linkFileCached, linkFileCachedAsync, diskCacheStats } =
    localReq('@ngrs/compiler');

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-perf-bridges-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(opts: any): any;\nexport interface ɵɵComponentDeclaration<A, B, C, D, E, F, G, H, I = any> {}\nexport declare const ɵɵngDeclareComponent: any;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          declaration: true,
          experimentalDecorators: true,
        },
        files: ['src/main.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-perf', standalone: true, template: '<p>Perf</p>' })
export class PerfComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/extra.server.ts'),
      `export const SERVER_BOOT_FLAG = 'SSR_SINGLE_PASS';\n`,
      'utf8',
    );

    const programOpts = {
      workspaceRoot: tmpDir,
      emitDts: true,
      oneShot: true,
      extraRootNames: [path.join(tmpDir, 'src/extra.server.ts')],
    };

    const coldProg = await NgrsProgram.openAsync(path.join(tmpDir, 'tsconfig.json'), programOpts);
    assert.equal(coldProg.isRestoredFromDiskCache(), false);
    const extraCode = coldProg.getEmittedCode(path.join(tmpDir, 'src/extra.server.ts'));
    assert.ok(extraCode && extraCode.includes('SSR_SINGLE_PASS'));

    const dtsFiles = coldProg.getAllEmittedDtsFiles();
    assert.equal(dtsFiles.length, 2);
    assert.ok(dtsFiles.some((f) => f.dts.includes('PerfComponent')));
    assert.ok(dtsFiles.some((f) => f.dts.includes('SERVER_BOOT_FLAG')));

    // Second open restores directly from NGRSNAP2 binary snapshot inside lazy NativeDiskCache!
    const warmProg = await NgrsProgram.openAsync(path.join(tmpDir, 'tsconfig.json'), programOpts);
    assert.equal(warmProg.isRestoredFromDiskCache(), true);
    assert.equal(warmProg.getAllEmittedDtsFiles().length, 2);
    assert.ok(
      warmProg.getEmittedCode(path.join(tmpDir, 'src/extra.server.ts'))?.includes('SSR_SINGLE_PASS'),
    );

    // Test linkFileCached / linkFileCachedAsync with source=null stat hit
    const partialPkgPath = path.join(tmpDir, 'node_modules/fake-lib.mjs');
    await fs.writeFile(
      partialPkgPath,
      `import * as i0 from '@angular/core';
export class FakeCmp {}
FakeCmp.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: FakeCmp, deps: [], target: i0.ɵɵFactoryTarget.Component });
FakeCmp.ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: "14.0.0", version: "21.0.0", type: FakeCmp, isStandalone: true, selector: "fake-cmp", ngImport: i0, template: "<b>Hi</b>", isInline: true });
`,
      'utf8',
    );

    const cacheDir = path.join(tmpDir, '.angular/cache');
    const firstLink = linkFileCached(cacheDir, partialPkgPath, null, {
      sourceMapping: false,
      optimizeForBundling: true,
    });
    assert.equal(firstLink.linked, true);
    assert.ok(firstLink.code.includes('ɵɵdefineComponent'));

    const secondLink = await linkFileCachedAsync(cacheDir, partialPkgPath, null, {
      sourceMapping: false,
      optimizeForBundling: true,
    });
    assert.equal(secondLink.linked, true);
    assert.equal(secondLink.code, firstLink.code);

    const stats = diskCacheStats(tmpDir);
    assert.ok(stats.namespaces.some((n) => n.namespace === 'program'));
    assert.ok(stats.namespaces.some((n) => n.namespace === 'linker-v2'));
    assert.deepEqual(await fs.readdir(cacheDir), ['ngrs-cache.bin']);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Unified single-pass NgrsProgram + concurrent Direct Rolldown SSR Server build compiles unlisted server entry and keeps .angular/cache pure', async () => {
  const { buildApplication } = await import('../src/index.mjs');
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-unified-ssr-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core/fesm2022'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        module: './fesm2022/core.mjs',
        typings: './index.d.ts',
        exports: {
          '.': { types: './index.d.ts', default: './fesm2022/core.mjs' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(opts: any): any;\nexport interface ɵɵComponentDeclaration<A, B, C, D, E, F, G, H, I = any> {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/fesm2022/core.mjs'),
      `export function Component() { return (t) => t; }\nexport function ɵɵdefineComponent(d) { return d; }\nexport function ɵɵelementStart() {}\nexport function ɵɵelementEnd() {}\nexport function ɵɵtext() {}\n`,
      'utf8',
    );

    // Notice tsconfig.app.json ONLY lists `src/main.ts` — `src/server.ts` is injected via unified `extraRootNames`!
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['src/main.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          webapp: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/webapp',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  server: 'src/server.ts',
                  tsConfig: 'tsconfig.app.json',
                  ssr: true,
                  prerender: { routes: ['/', '/pricing'] },
                },
              },
            },
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/shared.ts'),
      `export const APP_TAG = 'UNIFIED_ROLLED_SSR';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
import { APP_TAG } from './shared';
@Component({ selector: 'app-root', standalone: true, template: '<h1>Unified SSR</h1>' })
export class AppComponent { tag = APP_TAG; }
console.log(AppComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/server.ts'),
      `import { APP_TAG } from './shared';
export async function renderRoute(url: string, indexHtml: string): Promise<string> {
  return indexHtml.replace('<app-root></app-root>', '<app-root>' + APP_TAG + ':' + url + '</app-root>');
}
`,
      'utf8',
    );

    const gen = buildApplication({ workspaceRoot: tmpDir, project: 'webapp', progress: false });
    const { value: res } = await gen.next();
    await gen.return();

    assert.equal(res.success, true);
    const pricingHtml = await fs.readFile(
      path.join(tmpDir, 'dist/webapp/browser/pricing/index.html'),
      'utf8',
    );
    assert.match(pricingHtml, /UNIFIED_ROLLED_SSR:\/pricing/);

    const cacheEntries = await fs.readdir(path.join(tmpDir, '.angular/cache'));
    assert.deepEqual(cacheEntries, ['ngrs-cache.bin']);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Stage 1 & 2 E2E: ngrs build --analyze interactive treemap, ngrs fmt CLI & N-API, ngrs migrate unit-test (Karma -> Bun/Vitest), and zero-install VS Code VSIX server entry', async () => {
  const { spawnSync } = await import('node:child_process');
  const { createRequire } = await import('node:module');
  const req = createRequire(import.meta.url);
  const napi = req('@ngrs/compiler');
  const { buildApplication } = await import('../src/index.mjs');
  const { generateBundledVsixServerEntry } = await import('../../../scripts/package-vsix.mjs');

  assert.equal(typeof napi.formatAngularTemplate, 'function');
  assert.equal(typeof napi.formatAngularFile, 'function');
  assert.equal(typeof napi.formatWorkspace, 'function');

  // Verify zero-install VSIX embedded server generator + ELECTRON_RUN_AS_NODE in extension.mjs
  const vsixEntryCode = generateBundledVsixServerEntry('ngrs.darwin-arm64.node');
  assert.match(vsixEntryCode, /runLspStdio/);
  const vscodeExtSrc = await fs.readFile(
    path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../editors/vscode/src/extension.mjs'),
    'utf8',
  );
  assert.match(vscodeExtSrc, /ELECTRON_RUN_AS_NODE:\s*['"]1['"]/);

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-stage12-e2e-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/lazy'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', module: './index.mjs', typings: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(opts: any): any;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return (t) => t; }\nexport function ɵɵdefineComponent(d) { return d; }\nexport function ɵɵelementStart() {}\nexport function ɵɵelementEnd() {}\nexport function ɵɵtext() {}\nexport function ɵsetClassMetadata() {}\nexport function ɵsetClassDebugInfo() {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['src/main.ts', 'src/lazy/feature.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        projects: {
          webapp: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/webapp',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.css'],
                  analyze: true,
                },
              },
              test: {
                builder: '@angular-devkit/build-angular:karma',
              },
            },
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
      'utf8',
    );
    await fs.writeFile(path.join(tmpDir, 'src/styles.css'), `body { margin: 0; color: #123456; }\n`, 'utf8');
    await fs.writeFile(
      path.join(tmpDir, 'src/app.component.html'),
      `@if(ready){<div><span>{{ title }}</span></div>}@else{<p>Loading</p>}`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/lazy/feature.ts'),
      `export const LAZY_FEATURE = 'ANALYZED_LAZY_CHUNK';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-root', standalone: true, templateUrl: './app.component.html' })
export class AppComponent { ready = true; title = 'Treemap'; load = () => import('./lazy/feature'); }
console.log(AppComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/calc.spec.ts'),
      `describe('Calc Karma Spec', () => {
  it('converts Jasmine spyOn and matchers cleanly', () => {
    const math = { double: (n: number) => n * 2 };
    spyOn(math, 'double').and.returnValue(10);
    expect(math.double(3) === 10).toBeTrue();
    expect([1, 2, 3]).toHaveSize(3);
  });
});
`,
      'utf8',
    );

    // 1. Test `ngrs fmt --check` (exits 1 on unformatted template) -> `ngrs fmt` -> `ngrs fmt --check` (exits 0)
    const ngrsBin = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../bin/ngrs.mjs');
    const fmtCheck1 = spawnSync(process.execPath, [ngrsBin, 'fmt', '--check', 'src/app.component.html'], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(fmtCheck1.status, 1);

    const fmtWrite = spawnSync(process.execPath, [ngrsBin, 'fmt', 'src/app.component.html'], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(fmtWrite.status, 0, fmtWrite.stderr);
    const formattedHtml = await fs.readFile(path.join(tmpDir, 'src/app.component.html'), 'utf8');
    assert.match(formattedHtml, /@if \(ready\) \{\n/);
    assert.match(formattedHtml, /\} @else \{\n/);

    const fmtCheck2 = spawnSync(process.execPath, [ngrsBin, 'fmt', '--check', 'src/app.component.html'], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(fmtCheck2.status, 0, fmtCheck2.stderr);

    // 2. Test `ngrs migrate unit-test --runner bun`
    const migOut = spawnSync(
      process.execPath,
      [ngrsBin, 'migrate', 'unit-test', '--runner', 'bun', '--format', 'json'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(migOut.status, 0, migOut.stderr);
    const migratedSpec = await fs.readFile(path.join(tmpDir, 'src/calc.spec.ts'), 'utf8');
    assert.match(migratedSpec, /import \{ vi \} from 'bun:test';/);
    assert.match(migratedSpec, /vi\.spyOn\(math, 'double'\)\.mockReturnValue\(10\)/);
    assert.match(migratedSpec, /\.toBe\(true\)/);
    assert.match(migratedSpec, /\.toHaveLength\(3\)/);

    // 3. Test `buildApplication` with `analyze: true` -> interactive `dist/webapp/stats.html`
    const gen = buildApplication({ workspaceRoot: tmpDir, project: 'webapp', progress: false });
    const { value: buildRes } = await gen.next();
    await gen.return();

    assert.equal(buildRes.success, true);
    const statsHtmlPath = path.join(tmpDir, 'dist/webapp/stats.html');
    const statsHtml = await fs.readFile(statsHtmlPath, 'utf8');
    assert.match(statsHtml, /ngrs Bundle Treemap/);
    assert.match(statsHtml, /@angular\/core/);
    assert.match(statsHtml, /"gzip":\d+/);
    assert.match(statsHtml, /"brotli":\d+/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Shared Cross-Project & Disk-Persisted node_modules .d.ts Skeleton Cache strips JSDoc while keeping @deprecated and single-file ngrs-cache.bin', async () => {
  const { createRequire } = await import('node:module');
  const require = createRequire(import.meta.url);
  const { NgrsProgram, dtsSkeletonCacheStats, dtsSkeletonCacheClear } = require('@ngrs/compiler');
  assert.equal(typeof dtsSkeletonCacheStats, 'function');
  assert.equal(typeof dtsSkeletonCacheClear, 'function');

  const wsDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-dts-skeleton-ws-'));
  try {
    dtsSkeletonCacheClear();
    await fs.writeFile(
      path.join(wsDir, 'package.json'),
      JSON.stringify({ name: 'ngrs-dts-skeleton-ws', private: true }),
      'utf8',
    );
    await fs.mkdir(path.join(wsDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.2.0', typings: './index.d.ts' }),
      'utf8',
    );
    const verboseJsDoc = Array.from(
      { length: 40 },
      (_, i) => `/**\n * Detailed API doc block ${i} that is irrelevant for typechecking.\n */\nexport interface DocType${i} { id: number; }`,
    ).join('\n');
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/index.d.ts'),
      `${verboseJsDoc}
export interface Component { selector?: string; standalone?: boolean; template?: string; }
export declare function Component(meta: Component): ClassDecorator;
/**
 * @deprecated Prefer modern signal inputs.
 */
export declare function OldDeprecatedApi(): void;
`,
      'utf8',
    );

    const baseCfg = {
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        strict: true,
        experimentalDecorators: true,
        types: [],
      },
      angularCompilerOptions: { strictTemplates: true },
    };
    await fs.writeFile(path.join(wsDir, 'tsconfig.base.json'), JSON.stringify(baseCfg, null, 2));

    for (const appName of ['shop', 'console', 'portal']) {
      await fs.mkdir(path.join(wsDir, `apps/${appName}/src`), { recursive: true });
      await fs.writeFile(
        path.join(wsDir, `apps/${appName}/src/main.ts`),
        `import { Component } from '@angular/core';
@Component({ selector: '${appName}-root', standalone: true, template: '<h1>${appName}</h1>' })
export class RootCmp {}
console.log(RootCmp);
`,
        'utf8',
      );
      await fs.writeFile(
        path.join(wsDir, `apps/${appName}/tsconfig.app.json`),
        JSON.stringify({ extends: '../../tsconfig.base.json', files: ['src/main.ts'] }, null, 2),
        'utf8',
      );
    }

    // 1. Open project 1 (`apps/shop`) -> populates in-memory + disk `.d.ts` skeleton cache
    const p1 = NgrsProgram.open(path.join(wsDir, 'apps/shop/tsconfig.app.json'), {
      workspaceRoot: wsDir,
    });
    assert.equal(p1.getDiagnostics().filter((d) => d.category === 'error').length, 0);
    const s1 = dtsSkeletonCacheStats();
    assert.ok(s1.bytesSaved > 500, `Expected bytesSaved > 500, got ${s1.bytesSaved}`);

    // 2. Open project 2 (`apps/console`) -> hits shared process-wide memory skeleton cache
    const p2 = NgrsProgram.open(path.join(wsDir, 'apps/console/tsconfig.app.json'), {
      workspaceRoot: wsDir,
    });
    assert.equal(p2.getDiagnostics().filter((d) => d.category === 'error').length, 0);
    const s2 = dtsSkeletonCacheStats();
    assert.ok(s2.memoryHits > s1.memoryHits, 'Expected cross-project memoryHits to increase');

    // 3. Clear RAM skeleton cache to simulate a fresh process opening a 3rd sub-project (`apps/portal`)
    //    that has no NGRSNAP2 project snapshot yet, verifying persisted `ngrs-cache.bin` skeleton hit!
    dtsSkeletonCacheClear();
    const p3 = NgrsProgram.open(path.join(wsDir, 'apps/portal/tsconfig.app.json'), {
      workspaceRoot: wsDir,
    });
    assert.equal(p3.getDiagnostics().filter((d) => d.category === 'error').length, 0);
    const s3 = dtsSkeletonCacheStats();
    assert.ok(s3.diskHits > 0, `Expected persisted diskHits > 0, got ${s3.diskHits}`);

    const cacheEntries = await fs.readdir(path.join(wsDir, '.angular/cache'));
    assert.deepEqual(cacheEntries, ['ngrs-cache.bin']);
  } finally {
    await fs.rm(wsDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Native Rust + Rayon $localize bundle translator: nested object braces, named placeholder reordering, and downleveled call form', async () => {
  const {
    applyI18nLocalizeBuilds,
    parseTranslationFile,
    translateLocalizedCode,
  } = await import('../src/i18n-localize.mjs');

  // XLIFF 2.0 with REORDERED named placeholders: French puts DATE before USER!
  const xliff2Fr = `<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="2.0" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="fr">
  <file id="ngi18n" original="ng.template">
    <unit id="welcomeSwap">
      <segment>
        <source>Hello <ph id="USER"/> on <ph id="DATE"/>!</source>
        <target>Le <ph id="DATE"/>, bonjour <ph id="USER"/> !</target>
      </segment>
    </unit>
    <unit id="orderSummary">
      <segment>
        <source>Order <ph id="COUNT"/> for <ph id="USER"/>!</source>
        <target>Commande <ph id="COUNT"/> pour <ph id="USER"/> !</target>
      </segment>
    </unit>
  </file>
</xliff>`;

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-i18n-rust-'));
  try {
    const xlfPath = path.join(tmpDir, 'messages.fr.xlf');
    await fs.writeFile(xlfPath, xliff2Fr);

    const frMap = await parseTranslationFile(xlfPath);
    assert.equal(frMap.get('welcomeSwap'), 'Le {$DATE}, bonjour {$USER} !');

    // 1. Nested `{ a: 1, meta: { tag: 'vip' } }` object literal inside `${...}` + swapped placeholder order + downleveled `$localize([...], ...)` call!
    const bundleJs = `
const msg1 = $localize\`:@@welcomeSwap:Hello \${formatUser({ id: 7, meta: { tag: 'vip' } })}:USER: on \${formatDate(now)}:DATE:!\`;
const msg2 = $localize([":@@orderSummary:Order ", ":COUNT: for ", ":USER:!"], items.length, user.name);
`;
    const missingIds = [];
    const translatedCode = translateLocalizedCode(bundleJs, frMap, { missingIds });
    assert.deepEqual(missingIds, []);

    // Evaluate generated JS to confirm runtime soundness AND swapped expression order!
    const evalFn = new Function(
      'formatUser',
      'formatDate',
      'now',
      'items',
      'user',
      `${translatedCode}\nreturn { msg1, msg2 };`,
    );
    const evaluated = evalFn(
      (u) => `${u.meta.tag}#${u.id}`,
      (d) => d,
      '2026-12-08',
      [1, 2, 3],
      { name: 'Alice' },
    );
    assert.equal(evaluated.msg1, 'Le 2026-12-08, bonjour vip#7 !');
    assert.equal(evaluated.msg2, 'Commande 3 pour Alice !');

    // 2. Multi-locale Rayon batch directory localization (`applyI18nLocalizeBuilds`)
    const baseBrowser = path.join(tmpDir, 'dist/browser');
    await fs.mkdir(baseBrowser, { recursive: true });
    await fs.writeFile(path.join(baseBrowser, 'index.html'), '<!doctype html><html lang="en-US"><head><base href="/"></head><body></body></html>');
    await fs.writeFile(path.join(baseBrowser, 'main.js'), bundleJs);

    const locRes = await applyI18nLocalizeBuilds({
      browserOutDir: baseBrowser,
      workspaceRoot: tmpDir,
      i18nConfig: {
        sourceLocale: 'en-US',
        locales: {
          fr: { translation: 'messages.fr.xlf' },
        },
      },
      localizeOption: true,
    });
    assert.equal(locRes.localizedLocales.length, 2);
    assert.deepEqual(locRes.errors, []);
    const frMain = await fs.readFile(path.join(baseBrowser, 'fr/main.js'), 'utf8');
    assert.ok(!frMain.includes('$localize'), `Expected $localize stripped in fr/main.js:\n${frMain}`);
    assert.match(frMain, /Commande /);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('i18n $localize parallel multi-chunk translator handles multi-byte UTF-8 (ɵ, Vietnamese, emoji) adjacent to $, escaped templates, XLIFF 2.0, and JSON', async () => {
  const { applyI18nLocalizeBuilds } = await import('../src/i18n-localize.mjs');
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-i18n-utf8-'));
  try {
    const baseBrowser = path.join(tmpDir, 'dist', 'browser');
    await fs.mkdir(baseBrowser, { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'messages.vi.xlf'),
      `<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="2.0" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="vi">
  <file id="ngi18n" original="ng.template">
    <unit id="shellGreeting">
      <segment>
        <source>Hello <ph id="0" equiv="USER"/>!</source>
        <target>Xin chào <ph id="0" equiv="USER"/> — hệ thống sẵn sàng!</target>
      </segment>
    </unit>
    <unit id="badgeCount">
      <segment>
        <source>Items: <ph id="0" equiv="COUNT"/></source>
        <target>Số mục: <ph id="0" equiv="COUNT"/></target>
      </segment>
    </unit>
  </file>
</xliff>`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'messages.ja.json'),
      JSON.stringify({
        locale: 'ja',
        translations: {
          shellGreeting: 'こんにちは {$USER}！',
          badgeCount: '件数: {$COUNT}',
        },
      }),
    );

    // Generate 16 parallel chunks containing Angular Ivy `ɵɵdefineComponent`, `$ɵ`, `$localiɵ`,
    // `$a🎉`, and escaped `\ɵ` inside template literals to exercise Rayon worker UTF-8 boundaries.
    for (let i = 0; i < 16; i++) {
      await fs.writeFile(
        path.join(baseBrowser, `chunk-${i}.js`),
        `export class Shell${i} { static ɵcmp = {}; }
const $ɵ = ${i};
const $aɵb = 'ɵ';
const $localiɵ = 'tricky-prefix';
const $emoji🎉 = '🎉';
const tplWithEsc = \`prefix\\ɵ \\🎉 \${$localize\`:@@shellGreeting:Hello \${userName}:USER:!\`}\`;
const badge = $localize(__makeTemplateObject([":@@badgeCount:Items: ", ":COUNT:"], [":@@badgeCount:Items: ", ":COUNT:"]), items.length);
export { $ɵ, $aɵb, $localiɵ, $emoji🎉, tplWithEsc, badge };
`,
      );
    }

    const res = await applyI18nLocalizeBuilds({
      browserOutDir: baseBrowser,
      workspaceRoot: tmpDir,
      i18nConfig: {
        sourceLocale: 'en-US',
        locales: {
          vi: { translation: 'messages.vi.xlf' },
          ja: { translation: 'messages.ja.json' },
        },
      },
      localizeOption: true,
    });

    assert.equal(res.localizedLocales.length, 3);
    assert.deepEqual(res.errors, []);

    const viChunk = await fs.readFile(path.join(baseBrowser, 'vi/chunk-7.js'), 'utf8');
    assert.match(viChunk, /Xin chào \$\{userName\} — hệ thống sẵn sàng!/);
    assert.match(viChunk, /Số mục: \$\{items\.length\}/);
    assert.ok(!viChunk.includes('$localize'), `Expected $localize stripped in vi/chunk-7.js:\n${viChunk}`);

    const jaChunk = await fs.readFile(path.join(baseBrowser, 'ja/chunk-15.js'), 'utf8');
    assert.match(jaChunk, /こんにちは \$\{userName\}！/);
    assert.match(jaChunk, /件数: \$\{items\.length\}/);

    const enChunk = await fs.readFile(path.join(baseBrowser, 'en-US/chunk-0.js'), 'utf8');
    assert.match(enChunk, /Hello \$\{userName\}!/);
    assert.match(enChunk, /Items: \$\{items\.length\}/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Hierarchical SSG route discovery (children + loadChildren + wildcard Server exclusion) and multi-thread worker_threads prerender pool', async () => {
  const { discoverStaticRoutesFromSource, prerenderStaticRoutes } = await import('../src/prerender.mjs');

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-ssg-workers-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'src/app/shop.routes.ts'),
      `export const SHOP_ROUTES = [
        { path: '', component: ShopHomeCmp },
        { path: 'deals', children: [{ path: 'flash', component: FlashDealsCmp }] },
        { path: 'product/:id', component: ProductDetailCmp }
      ];`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.routes.ts'),
      `export const routes = [
        { path: '', component: HomeCmp },
        { path: 'docs', children: [{ path: 'getting-started', component: GettingStartedCmp }] },
        { path: 'shop', loadChildren: () => import('./shop.routes').then(m => m.SHOP_ROUTES) },
        { path: 'admin/users', component: AdminUsersCmp }
      ];`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.routes.server.ts'),
      `export const serverRoutes = [
        { path: 'admin/**', renderMode: RenderMode.Server }
      ];`,
    );

    const { discovered } = await discoverStaticRoutesFromSource(path.join(tmpDir, 'src'));
    assert.deepEqual(discovered, [
      '/',
      '/docs/getting-started',
      '/shop',
      '/shop/deals/flash',
    ]);

    // Multi-thread `worker_threads` SSG rendering across 6 static routes!
    const browserDir = path.join(tmpDir, 'dist/browser');
    const serverDir = path.join(tmpDir, 'dist/server');
    const serverBundle = path.join(serverDir, 'main.server.mjs');
    await fs.mkdir(browserDir, { recursive: true });
    await fs.mkdir(serverDir, { recursive: true });
    await fs.writeFile(path.join(browserDir, 'index.html'), '<html><body><app-root></app-root></body></html>');
    await fs.writeFile(
      serverBundle,
      `export async function renderRoute(url, document) {
        return document.replace('<app-root></app-root>', '<app-root data-route="' + url + '">SSR ' + url + '</app-root>');
      }\n`,
    );

    const ssgRes = await prerenderStaticRoutes({
      serverOutDir: serverDir,
      browserOutDir: browserDir,
      prerenderOption: { discoverRoutes: true },
      workspaceRoot: tmpDir,
      sourceRoot: path.join(tmpDir, 'src'),
      useWorkers: true,
      maxWorkers: 2,
    });
    assert.equal(ssgRes.skipped, false);
    assert.equal(ssgRes.prerenderedRoutes.length, 4);

    const flashHtml = await fs.readFile(path.join(browserDir, 'shop/deals/flash/index.html'), 'utf8');
    assert.match(flashHtml, /SSR \/shop\/deals\/flash/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Batch FFI getAllEmittedModules(), rxResource implicit signal debugName, and Selectorless self-closing migration', async () => {
  const { createRequire } = await import('node:module');
  const require = createRequire(import.meta.url);
  const { NgrsProgram, migrateProject } = require('../../../napi/index.js');

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-batch-rxresource-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core/rxjs-interop'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.writeFile(path.join(tmpDir, 'package.json'), JSON.stringify({ name: 'rx-test', private: true }));
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: 'index.d.ts' }),
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(meta: any): ClassDecorator;\nexport declare function signal<T>(initial: T, opts?: { debugName?: string }): () => T;\nexport declare function input<T>(initial?: T): () => T;\n`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/rxjs-interop/index.d.ts'),
      `export declare function rxResource<T>(opts: { loader: () => T; debugName?: string }): T;\n`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          types: [],
        },
        angularCompilerOptions: { strictTemplates: true },
        files: ['src/app.ts'],
      }),
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app.ts'),
      `import { Component, input, signal } from '@angular/core';
import { rxResource } from '@angular/core/rxjs-interop';

@Component({
  selector: 'app-badge',
  standalone: true,
  template: '<span>{{ tier() }}</span>'
})
export class SelectorlessBadge {
  tier = input<string>();
}

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [SelectorlessBadge],
  template: '<app-badge [tier]="tier()"></app-badge><SelectorlessBadge></SelectorlessBadge>'
})
export class AppCmp {
  tier = signal('pro');
  profileResource = rxResource({ loader: () => 'ok' });
}
`,
    );

    // 1. Verify Selectorless self-closing tag migration (`<SelectorlessBadge></SelectorlessBadge>` -> `<SelectorlessBadge />`)
    const mig = migrateProject({
      schematic: 'self-closing-tags',
      workspaceRoot: tmpDir,
      project: 'tsconfig.json',
      dryRun: false,
    });
    assert.equal(mig.modifiedFiles.length, 1);
    const migratedSrc = await fs.readFile(path.join(tmpDir, 'src/app.ts'), 'utf8');
    assert.match(migratedSrc, /<app-badge \[tier\]="tier\(\)" \/>/);
    assert.match(migratedSrc, /<SelectorlessBadge \/>/);

    // Strip the Selectorless tag after verifying migration so strict template check emits cleanly with 0 errors
    await fs.writeFile(
      path.join(tmpDir, 'src/app.ts'),
      migratedSrc.replace('<SelectorlessBadge />', ''),
    );

    // 2. Verify `program.getAllEmittedModules(false)` returns batch JS outputs in a single FFI crossing AND injects `debugName: "profileResource"` into `rxResource({...})`!
    const prog = NgrsProgram.open(path.join(tmpDir, 'tsconfig.json'), {
      workspaceRoot: tmpDir,
      devMode: true,
    });
    const modules = prog.getAllEmittedModules(false);
    assert.equal(modules.length, 1);
    assert.ok(modules[0].path.endsWith('src/app.ts'));
    assert.match(modules[0].code, /debugName:\s*"profileResource"/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
