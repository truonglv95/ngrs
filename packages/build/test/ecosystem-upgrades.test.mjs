import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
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
});
