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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpInitDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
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
    await fs.rm(tmpDir, { recursive: true, force: true });
  }
});
