import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import http from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  BuilderSymbol,
  createBuilder,
  createConsoleLogger,
  createWorkspaceBuilderContext,
} from '../src/architect-compat.mjs';
import { executeExtractI18nBuilder } from '../src/builders/extract-i18n/index.mjs';
import { inlineCriticalCssInHtml, transformIndexHtmlContent } from '../src/index-html.mjs';
import {
  loadProxyConfiguration,
  makeUrlRegExpFromGlob,
  normalizeProxyConfiguration,
} from '../src/proxy.mjs';
import { serveApplication } from '../src/index.mjs';

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const NGRS_BIN = path.resolve(__dirname, '..', 'bin', 'ngrs.mjs');
const NGRS_BUILD_BIN = path.resolve(__dirname, '..', 'bin', 'ngrs-build.mjs');

function resolveBunBinary() {
  const homeBun = path.join(os.homedir(), '.bun', 'bin', 'bun');
  if (fsSync.existsSync(homeBun)) return homeBun;
  const check = spawnSync('bun', ['--version'], { encoding: 'utf8' });
  return check.status === 0 ? 'bun' : null;
}

async function createMinimalWorkspaceWithI18n() {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-build-deep-'));
  await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });

  await fs.writeFile(
    path.join(tmpDir, 'package.json'),
    JSON.stringify({ name: 'deep-build-app', version: '0.0.0', private: true }),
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
      'export declare enum ChangeDetectionStrategy { OnPush = 0, Default = 1 }',
      'export declare function Component(meta: any): ClassDecorator;',
      'export declare function Directive(meta: any): ClassDecorator;',
      'export declare function Input(opts?: any): PropertyDecorator;',
      'export declare function input<T = any>(v?: T): () => T;',
    ].join('\n'),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
    [
      'export const ChangeDetectionStrategy = { OnPush: 0, Default: 1 };',
      'export function Component() { return () => {}; }',
      'export function Directive() { return () => {}; }',
      'export function Input() { return () => {}; }',
      'export function input(v) { return () => v; }',
      'export const ɵɵdefineComponent = (d) => d;',
      'export const ɵɵdefineDirective = (d) => d;',
      'export const ɵɵdefineFactory = (d) => d;',
      'export const ɵɵdomElementStart = () => ɵɵdomElementStart;',
      'export const ɵɵdomElementEnd = () => ɵɵdomElementEnd;',
      'export const ɵɵelementStart = () => ɵɵelementStart;',
      'export const ɵɵelementEnd = () => ɵɵelementEnd;',
      'export const ɵɵtext = () => {};',
      'export const ɵɵtextInterpolate1 = () => {};',
      'export const ɵɵi18n = () => {};',
      'export const ɵɵi18nStart = () => {};',
      'export const ɵɵi18nEnd = () => {};',
      'export const ɵɵi18nAttributes = () => {};',
      'export const ɵɵadvance = () => {};',
      'export const ɵsetClassMetadata = () => {};',
      'export const ɵsetClassDebugInfo = () => {};',
    ].join('\n'),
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
        strict: true,
      },
      angularCompilerOptions: { strictTemplates: true },
      files: ['src/main.ts'],
    }),
    'utf8',
  );

  await fs.writeFile(
    path.join(tmpDir, 'src/index.html'),
    '<!doctype html><html><head><title>App</title></head><body><app-root></app-root></body></html>',
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/styles.css'),
    'body { margin: 0; color: #123456; } .unused-rule { display: none; }\n',
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/app/welcome.component.ts'),
    `import { Component, Input } from '@angular/core';

@Component({
  selector: 'app-welcome',
  standalone: true,
  template: \`<h1 i18n="site header|Welcome heading@@welcomeHeader" i18n-title="@@welcomeTitle" title="Hover greeting">Welcome {{ name }}</h1>\`
})
export class WelcomeComponent {
  @Input() name = 'World';
}
`,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'src/main.ts'),
    `import { Component } from '@angular/core';
import { WelcomeComponent } from './app/welcome.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [WelcomeComponent],
  template: '<app-welcome />'
})
export class AppComponent {}
console.log(AppComponent);
`,
    'utf8',
  );

  await fs.writeFile(
    path.join(tmpDir, 'angular.json'),
    JSON.stringify(
      {
        version: 1,
        defaultProject: 'demo',
        projects: {
          demo: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/demo',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.css'],
                },
                configurations: {
                  production: { optimization: true, outputHashing: 'all' },
                  development: { optimization: false },
                },
              },
              serve: {
                builder: '@ngrs/build:dev-server',
                options: { buildTarget: 'demo:build:development' },
              },
              'extract-i18n': {
                builder: '@ngrs/build:extract-i18n',
                options: { buildTarget: 'demo:build' },
              },
            },
          },
        },
      },
      null,
      2,
    ),
    'utf8',
  );

  return tmpDir;
}

test('@ngrs/build:extract-i18n builder & ngrs xi18n CLI extract XLF 1.2, XLF 2.0, and XMB messages accurately', async () => {
  const tmpDir = await createMinimalWorkspaceWithI18n();
  try {
    const logs = [];
    const logger = {
      info: (m) => logs.push(m),
      warn: () => {},
      error: (m) => logs.push(`ERR:${m}`),
    };

    // 1. XLIFF 1.2 (`xlf`)
    const xlf1Res = await executeExtractI18nBuilder(
      { format: 'xlf', outputPath: 'i18n-out', outFile: 'messages.xlf' },
      { workspaceRoot: tmpDir, target: { project: 'demo' }, logger },
    );
    assert.equal(xlf1Res.success, true);
    const xlf1Content = await fs.readFile(path.join(tmpDir, 'i18n-out/messages.xlf'), 'utf8');
    assert.match(xlf1Content, /id="welcomeHeader"/);
    assert.match(xlf1Content, /id="welcomeTitle"/);
    assert.match(xlf1Content, /version="1\.2"/);

    // 2. XLIFF 2.0 (`xlf2`)
    const xlf2Res = await executeExtractI18nBuilder(
      { format: 'xlf2', outputPath: 'i18n-out', outFile: 'messages.xlf2' },
      { workspaceRoot: tmpDir, target: { project: 'demo' }, logger },
    );
    assert.equal(xlf2Res.success, true);
    const xlf2Content = await fs.readFile(path.join(tmpDir, 'i18n-out/messages.xlf2'), 'utf8');
    assert.match(xlf2Content, /version="2\.0"/);
    assert.match(xlf2Content, /id="welcomeHeader"/);

    // 3. XMB (`xmb`) via `ngrs-build extract-i18n` CLI
    const cliRes = spawnSync(
      process.execPath,
      [
        NGRS_BUILD_BIN,
        'extract-i18n',
        'demo',
        '--format',
        'xmb',
        '--output-path',
        'i18n-out',
        '--out-file',
        'messages.xmb',
      ],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(cliRes.status, 0, `${cliRes.stderr}\n${cliRes.stdout}`);
    const xmbContent = await fs.readFile(path.join(tmpDir, 'i18n-out/messages.xmb'), 'utf8');
    assert.match(xmbContent, /<messagebundle\b/);
    assert.match(xmbContent, /id="welcomeHeader"/);

    // 4. Missing tsConfig on target fails gracefully with success: false
    const badDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-xi18n-bad-'));
    try {
      await fs.writeFile(
        path.join(badDir, 'angular.json'),
        JSON.stringify({
          version: 1,
          projects: { broken: { root: '', architect: { build: { options: {} } } } },
        }),
        'utf8',
      );
      const badRes = await executeExtractI18nBuilder(
        {},
        { workspaceRoot: badDir, target: { project: 'broken' }, logger },
      );
      assert.equal(badRes.success, false);
    } finally {
      await fs.rm(badDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('proxy.mjs normalizes JSONC, CJS, async MJS, array contexts, glob URL regexes, pathRewrite, and proxies live dev-server requests', async () => {
  const tmpDir = await createMinimalWorkspaceWithI18n();
  // Start a real local mock backend API server
  const apiServer = http.createServer((req, res) => {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ proxiedUrl: req.url, method: req.method }));
  });
  await new Promise((resolve) => apiServer.listen(0, '127.0.0.1', resolve));
  const apiPort = apiServer.address().port;

  try {
    // 1. Glob -> URL RegExp matches path + query string without crossing `?`
    const globRe = new RegExp(makeUrlRegExpFromGlob('/api/*/users'));
    assert.equal(globRe.test('/api/v1/users'), true);
    assert.equal(globRe.test('/api/v1/users?page=2'), true);
    assert.equal(globRe.test('/api/v1/v2/users'), false);

    // 2. Array-format proxy with multiple contexts + pathRewrite
    const normArr = normalizeProxyConfiguration([
      {
        context: ['/legacy-api', '/v0'],
        target: `http://127.0.0.1:${apiPort}`,
        pathRewrite: { '^/legacy-api': '/v2', '^/v0': '/v2' },
      },
    ]);
    assert.equal(typeof normArr['/legacy-api'].rewrite, 'function');
    assert.equal(normArr['/legacy-api'].rewrite('/legacy-api/items?limit=5'), '/v2/items?limit=5');
    assert.equal(normArr['/v0'].rewrite('/v0/health'), '/v2/health');

    // 3. JSONC with comments + trailing commas, CJS, async MJS, and invalid/missing file errors
    await fs.writeFile(
      path.join(tmpDir, 'proxy.conf.json'),
      `{
        // Forward backend calls
        "/api": {
          "target": "http://127.0.0.1:${apiPort}",
          "secure": false,
          "changeOrigin": true,
          "pathRewrite": { "^/api": "/backend" },
        },
      }`,
      'utf8',
    );
    const jsonLoaded = await loadProxyConfiguration(tmpDir, 'proxy.conf.json');
    assert.equal(jsonLoaded['/api'].rewrite('/api/orders'), '/backend/orders');

    await fs.writeFile(
      path.join(tmpDir, 'proxy.conf.cjs'),
      `module.exports = [{ context: '/cjs-api', target: 'http://127.0.0.1:${apiPort}' }];\n`,
      'utf8',
    );
    const cjsLoaded = await loadProxyConfiguration(tmpDir, 'proxy.conf.cjs');
    assert.equal(cjsLoaded['/cjs-api'].target, `http://127.0.0.1:${apiPort}`);

    await fs.writeFile(
      path.join(tmpDir, 'proxy.conf.mjs'),
      `export default async () => ({ '/mjs-api': { target: 'http://127.0.0.1:${apiPort}' } });\n`,
      'utf8',
    );
    const mjsLoaded = await loadProxyConfiguration(tmpDir, 'proxy.conf.mjs');
    assert.equal(mjsLoaded['/mjs-api'].target, `http://127.0.0.1:${apiPort}`);

    await assert.rejects(
      () => loadProxyConfiguration(tmpDir, 'does-not-exist.json'),
      /does not exist/,
    );
    await fs.writeFile(path.join(tmpDir, 'broken-proxy.json'), '{ invalid json ', 'utf8');
    await assert.rejects(
      () => loadProxyConfiguration(tmpDir, 'broken-proxy.json'),
      /contains parse errors/,
    );

    // 4. Live Dev-Server HTTP proxy verification (both Vite 8 and Pure-Bun when installed!)
    const bundlersToTest = ['vite', ...(resolveBunBinary() ? ['bun'] : [])];
    for (const bundlerMode of bundlersToTest) {
      for await (const srv of serveApplication(
        {
          port: 0,
          host: '127.0.0.1',
          watch: false,
          prebundle: false,
          proxyConfig: 'proxy.conf.json',
          bundler: bundlerMode,
        },
        {
          workspaceRoot: tmpDir,
          target: { project: 'demo', target: 'serve', configuration: 'development' },
          logger: { info() {}, warn() {}, error() {}, debug() {} },
        },
      )) {
        assert.equal(srv.success, true);
        const base = (srv.baseUrl || `http://127.0.0.1:${srv.port}`).replace(/\/$/, '');
        const res = await fetch(`${base}/api/customers?active=1`);
        assert.equal(res.status, 200);
        const payload = await res.json();
        assert.equal(payload.proxiedUrl, '/backend/customers?active=1');
        break;
      }
    }
  } finally {
    await new Promise((resolve) => apiServer.close(resolve));
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('index-html.mjs handles baseHref, deployUrl, SHA-384 SRI integrity, crossOrigin, modulePreloads, and Rust critical CSS inlining with CSP nonce', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-index-html-'));
  try {
    const cssBody = 'body { color: #112233; margin: 0; } .offscreen-card { padding: 20px; }';
    const jsBody = 'console.log("app-boot");';
    const expectedCssSri = `sha384-${createHash('sha384').update(cssBody, 'utf8').digest('base64')}`;
    const expectedJsSri = `sha384-${createHash('sha384').update(jsBody, 'utf8').digest('base64')}`;

    // 1. Injects <base>, applies deployUrl (skipping absolute/https), generates SRI + crossorigin="anonymous"
    const augmented = transformIndexHtmlContent({
      html: '<!doctype html><html><head><title>Portal</title></head><body ngCspNonce="nonce-xyz"><app-root></app-root></body></html>',
      baseHref: '/portal/',
      deployUrl: 'https://cdn.example.com/assets/',
      sri: true,
      modulePreloads: ['chunk-abc.js', 'https://other.cdn/vendor.js'],
      styles: [{ href: 'styles.css', content: cssBody }],
      scripts: [
        { src: 'legacy.js', isModule: false, content: jsBody },
        { src: 'main.js', isModule: true, content: jsBody },
      ],
    });

    assert.match(augmented, /<base href="\/portal\/">/);
    assert.match(
      augmented,
      /<link rel="modulepreload" href="https:\/\/cdn\.example\.com\/assets\/chunk-abc\.js" crossorigin="anonymous">/,
    );
    assert.match(
      augmented,
      /<link rel="modulepreload" href="https:\/\/other\.cdn\/vendor\.js" crossorigin="anonymous">/,
    );
    assert.equal(augmented.includes(`integrity="${expectedCssSri}"`), true);
    assert.equal(augmented.includes(`integrity="${expectedJsSri}"`), true);
    assert.match(augmented, /<script src="https:\/\/cdn\.example\.com\/assets\/legacy\.js" defer/);
    assert.match(
      augmented,
      /<script src="https:\/\/cdn\.example\.com\/assets\/main\.js" type="module"/,
    );

    // 2. Updates existing `<base href="/">` and `<base>` without href
    const updatedBase1 = transformIndexHtmlContent({
      html: '<html><head><base href="/old/"></head><body></body></html>',
      baseHref: '/new/',
    });
    assert.match(updatedBase1, /<base href="\/new\/">/);
    assert.equal(updatedBase1.includes('/old/'), false);

    const updatedBase2 = transformIndexHtmlContent({
      html: '<html><head><base></head><body></body></html>',
      baseHref: '/added/',
    });
    assert.match(updatedBase2, /<base href="\/added\/">/);

    // 3. Rust `inlineCriticalCssInHtml` inlines matching `body` rule, attaches CSP nonce, and emits `<noscript>`
    await fs.writeFile(path.join(tmpDir, 'styles.css'), cssBody, 'utf8');
    const localHtml =
      '<!doctype html><html><head><link rel="stylesheet" href="styles.css"></head><body ngCspNonce="sec-123"><app-root></app-root></body></html>';
    const { content: inlined } = await inlineCriticalCssInHtml(localHtml, { outputPath: tmpDir });
    assert.match(inlined, /<style[^>]*nonce="sec-123"[^>]*>.*#112233/s);
    assert.match(inlined, /media="print"/);
    assert.match(inlined, /<noscript><link rel="stylesheet" href="styles\.css"><\/noscript>/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('architect-compat & all CJS builder entrypoints load cleanly and implement BuilderContext contracts', async () => {
  const wrapped = createBuilder(async (opts) => ({ success: Boolean(opts.ok) }));
  assert.equal(typeof wrapped.execute, 'function');
  assert.equal((await wrapped.execute({ ok: true })).success, true);
  if (!wrapped.createBuilder) {
    assert.equal(wrapped[BuilderSymbol] !== undefined || typeof wrapped.handler === 'function', true);
  }

  const logger = createConsoleLogger(false);
  assert.equal(typeof logger.createChild().info, 'function');

  let tornDown = 0;
  const ctx = createWorkspaceBuilderContext({
    workspaceRoot: '/tmp/ws',
    workspace: {
      defaultProject: 'portal',
      projects: {
        portal: {
          root: 'apps/portal',
          architect: {
            build: {
              builder: '@ngrs/build:application',
              options: { outputPath: 'dist/portal', optimization: false },
              configurations: { production: { optimization: true } },
            },
          },
        },
      },
    },
    target: { project: 'portal', target: 'build', configuration: 'production' },
    logger,
  });

  ctx.addTeardown(async () => {
    tornDown += 1;
  });
  const meta = await ctx.getProjectMetadata('portal');
  assert.equal(meta.root, 'apps/portal');
  await assert.rejects(() => ctx.getProjectMetadata('missing-proj'), /does not exist/);
  assert.equal(
    await ctx.getBuilderNameForTarget({ project: 'portal', target: 'build' }),
    '@ngrs/build:application',
  );
  const resolvedOpts = await ctx.getTargetOptions({
    project: 'portal',
    target: 'build',
    configuration: 'production',
  });
  assert.equal(resolvedOpts.optimization, true);
  assert.deepEqual(ctx.parseTarget('portal:build:production'), {
    project: 'portal',
    target: 'build',
    configuration: 'production',
  });
  await ctx.runTeardowns();
  assert.equal(tornDown, 1);

  // Verify every CJS builder entrypoint listed in builders.json can be required cleanly
  const buildersJson = require('../builders.json');
  for (const [name, entry] of Object.entries(buildersJson.builders)) {
    const mod = require(path.resolve(__dirname, '..', entry.implementation));
    assert.ok(mod, `Builder ${name} failed to load`);
    assert.equal(
      typeof mod.execute === 'function' || typeof mod.default?.execute === 'function',
      true,
      `Builder ${name} missing .execute()`,
    );
  }
});

test('Unified ngrs & ngrs-build CLIs execute --version, --help, generate, lint, migrate --dry-run, compile, link, and build --bun --subresource-integrity --stats-json', async () => {
  const tmpDir = await createMinimalWorkspaceWithI18n();
  try {
    // 1. `--version` and `--help`
    const ver = spawnSync(process.execPath, [NGRS_BIN, '--version'], { encoding: 'utf8' });
    assert.equal(ver.status, 0);
    assert.match(ver.stdout.trim(), /^ngrs \d+\.\d+\.\d+/);

    const help = spawnSync(process.execPath, [NGRS_BIN, '--help'], { encoding: 'utf8' });
    assert.equal(help.status, 0);
    assert.match(help.stdout, /ngrs new/);

    // 2. `ngrs g directive shared/highlight`
    const genRes = spawnSync(
      process.execPath,
      [NGRS_BIN, 'g', 'directive', 'shared/highlight'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(genRes.status, 0, `${genRes.stderr}\n${genRes.stdout}`);
    assert.equal(
      fsSync.existsSync(path.join(tmpDir, 'src/app/shared/highlight.directive.ts')),
      true,
    );

    // 3. `ngrs lint --format json --quiet` (0 errors on valid welcome component)
    const lintRes = spawnSync(
      process.execPath,
      [NGRS_BIN, 'lint', '-p', 'tsconfig.app.json', '--format', 'json', '--quiet'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(lintRes.status, 0, `${lintRes.stderr}\n${lintRes.stdout}`);
    assert.equal(JSON.parse(lintRes.stdout).errorCount, 0);

    // 4. `ngrs migrate signal-inputs --dry-run`
    const migRes = spawnSync(
      process.execPath,
      [NGRS_BIN, 'migrate', 'signal-inputs', '--dry-run'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(migRes.status, 0, `${migRes.stderr}\n${migRes.stdout}`);
    const welcomeBeforeAfter = await fs.readFile(
      path.join(tmpDir, 'src/app/welcome.component.ts'),
      'utf8',
    );
    assert.match(welcomeBeforeAfter, /@Input\(\) name = 'World'/);

    // 5. `ngrs link` on a standalone Partial-Ivy `.mjs` file
    const partialPath = path.join(tmpDir, 'partial-dir.mjs');
    const linkedOutPath = path.join(tmpDir, 'linked-dir.mjs');
    await fs.writeFile(
      partialPath,
      `import * as i0 from '@angular/core';
export class DemoDir {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: DemoDir, deps: [], target: i0.ɵɵFactoryTarget.Directive });
  static ɵdir = i0.ɵɵngDeclareDirective({ minVersion: "14.0.0", version: "21.0.0", type: DemoDir, isStandalone: true, selector: "[appDemo]", ngImport: i0 });
}
`,
      'utf8',
    );
    const linkCli = spawnSync(
      process.execPath,
      [NGRS_BIN, 'link', partialPath, '-o', linkedOutPath],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(linkCli.status, 0, `${linkCli.stderr}\n${linkCli.stdout}`);
    const linkedDisk = await fs.readFile(linkedOutPath, 'utf8');
    assert.match(linkedDisk, /ɵɵdefineDirective/);

    // 6. `ngrs-build build` with `--subresource-integrity --base-href /sub/ --stats-json` (plus `--bun` when Bun is installed)
    const bunBin = resolveBunBinary();
    const buildArgs = [
      NGRS_BUILD_BIN,
      'build',
      'demo',
      '--base-href',
      '/sub/',
      '--subresource-integrity',
      '--stats-json',
      ...(bunBin ? ['--bun'] : []),
    ];
    const buildCli = spawnSync(process.execPath, buildArgs, { cwd: tmpDir, encoding: 'utf8' });
    assert.equal(buildCli.status, 0, `${buildCli.stderr}\n${buildCli.stdout}`);

    const builtHtml = await fs.readFile(path.join(tmpDir, 'dist/demo/browser/index.html'), 'utf8');
    assert.match(builtHtml, /<base href="\/sub\/">/);
    assert.match(builtHtml, /integrity="sha384-/);
    assert.equal(fsSync.existsSync(path.join(tmpDir, 'dist/demo/stats.json')), true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
