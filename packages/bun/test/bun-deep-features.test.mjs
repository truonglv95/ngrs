import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
const BUN_SRC_DIR = path.resolve(__dirname, '..', 'src');

function resolveBunBinary() {
  if (typeof globalThis.Bun !== 'undefined') {
    return process.execPath;
  }
  const homeBun = path.join(os.homedir(), '.bun', 'bin', 'bun');
  if (fsSync.existsSync(homeBun)) return homeBun;
  const check = spawnSync('bun', ['--version'], { encoding: 'utf8' });
  return check.status === 0 ? 'bun' : null;
}

async function writeMinimalAngularCore(tmpDir, extraRuntimeCode = '') {
  const coreDir = path.join(tmpDir, 'node_modules', '@angular', 'core');
  await fs.mkdir(coreDir, { recursive: true });
  await fs.writeFile(
    path.join(coreDir, 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.0.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
    'utf8',
  );
  await fs.writeFile(
    path.join(coreDir, 'index.d.ts'),
    [
      'export declare const CORE_INSTANCE_ID: symbol;',
      'export declare function Component(m: any): ClassDecorator;',
      'export declare function Directive(m: any): ClassDecorator;',
      'export declare function Pipe(m: any): ClassDecorator;',
      'export declare function Injectable(m?: any): ClassDecorator;',
      'export declare function NgModule(m: any): ClassDecorator;',
      'export declare function Input(m?: any): PropertyDecorator;',
      'export declare function signal<T>(v: T): () => T;',
      'export type ɵɵDirectiveDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, HostDirectives, IsStandalone, Unused> = unknown;',
      'export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;',
    ].join('\n'),
    'utf8',
  );
  await fs.writeFile(
    path.join(coreDir, 'index.mjs'),
    [
      'export const CORE_INSTANCE_ID = Symbol("workspace-angular-core");',
      'export function Component() { return () => {}; }',
      'export function Directive() { return () => {}; }',
      'export function Pipe() { return () => {}; }',
      'export function Injectable() { return () => {}; }',
      'export function NgModule() { return () => {}; }',
      'export function Input() { return () => {}; }',
      'export function signal(v) { return () => v; }',
      'export const ɵɵdefineComponent = (d) => d;',
      'export const ɵɵdefineDirective = (d) => d;',
      'export const ɵɵdefinePipe = (d) => d;',
      'export const ɵɵdefineInjectable = (d) => d;',
      'export const ɵɵdefineNgModule = (d) => d;',
      'export const ɵɵdefineInjector = (d) => d;',
      'export const ɵɵsetNgModuleScope = () => {};',
      'export const ɵɵdefineFactory = (d) => d;',
      'export const ɵɵdomElementStart = () => ɵɵdomElementStart;',
      'export const ɵɵdomElementEnd = () => ɵɵdomElementEnd;',
      'export const ɵɵdomElement = () => ɵɵdomElement;',
      'export const ɵɵdomProperty = () => ɵɵdomProperty;',
      'export const ɵɵelementStart = () => ɵɵelementStart;',
      'export const ɵɵelementEnd = () => ɵɵelementEnd;',
      'export const ɵɵelement = () => ɵɵelement;',
      'export const ɵɵproperty = () => ɵɵproperty;',
      'export const ɵɵtext = () => {};',
      'export const ɵɵtextInterpolate1 = () => {};',
      'export const ɵɵadvance = () => {};',
      'export const ɵsetClassMetadata = () => {};',
      'export const ɵsetClassDebugInfo = () => {};',
      extraRuntimeCode,
    ].join('\n'),
    'utf8',
  );
}

test('@ngrs/bun generic optional peerDependenciesMeta & optionalDependencies Proxy fallback vs strict error on missing required deps', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-opt-peer-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'dev-ssr-app', private: true }),
      'utf8',
    );
    await writeMinimalAngularCore(tmpDir);
    const platSrvDir = path.join(tmpDir, 'node_modules', '@angular', 'platform-server');
    await fs.mkdir(platSrvDir, { recursive: true });
    await fs.writeFile(
      path.join(platSrvDir, 'package.json'),
      JSON.stringify({ name: '@angular/platform-server', version: '21.0.0', type: 'module', main: './index.mjs' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(platSrvDir, 'index.mjs'),
      `export async function renderApplication(bootstrapFn, { document, url }) {
  const tag = await bootstrapFn();
  return document.replace('<app-root></app-root>', \`<app-root data-ssr="\${url}">\${tag}</app-root>\`);
}
`,
      'utf8',
    );

    // 1. `@acme/fancy-ui` declares `@acme/opt-motion` as optional peer and `@acme/opt-theme` as optionalDependency
    const fancyDir = path.join(tmpDir, 'node_modules', '@acme', 'fancy-ui');
    await fs.mkdir(path.join(fancyDir, 'fesm2022'), { recursive: true });
    await fs.writeFile(
      path.join(fancyDir, 'package.json'),
      JSON.stringify({
        name: '@acme/fancy-ui',
        version: '1.0.0',
        type: 'module',
        exports: {
          '.': { types: './index.d.ts', default: './fesm2022/fancy-ui.mjs' },
        },
        peerDependencies: {
          '@angular/core': '^21.0.0',
          '@acme/opt-motion': '^2.0.0',
        },
        peerDependenciesMeta: {
          '@acme/opt-motion': { optional: true },
        },
        optionalDependencies: {
          '@acme/opt-theme': '^1.0.0',
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(fancyDir, 'index.d.ts'),
      'export declare function runFancyEffect(): string;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(fancyDir, 'fesm2022', 'fancy-ui.mjs'),
      `import { animateWidget, MotionBuilder } from '@acme/opt-motion/browser';
import { currentPalette } from '@acme/opt-theme';

export function runFancyEffect() {
  const instance = new MotionBuilder();
  animateWidget.nested.configure({ fast: true });
  void currentPalette.primary;
  return typeof instance === 'object' || typeof instance === 'function' ? 'proxy-ok' : 'bad';
}
`,
      'utf8',
    );

    // 2. `@acme/broken-pkg` imports `@acme/missing-required` which is NOT marked optional
    const brokenDir = path.join(tmpDir, 'node_modules', '@acme', 'broken-pkg');
    await fs.mkdir(brokenDir, { recursive: true });
    await fs.writeFile(
      path.join(brokenDir, 'package.json'),
      JSON.stringify({
        name: '@acme/broken-pkg',
        version: '1.0.0',
        type: 'module',
        main: './index.mjs',
        peerDependencies: {
          '@acme/missing-required': '^1.0.0',
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(brokenDir, 'index.mjs'),
      `import { mustExist } from '@acme/missing-required';\nexport const v = mustExist();\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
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
      path.join(tmpDir, 'src', 'main.ts'),
      `import { Component } from '@angular/core';
import { runFancyEffect } from '@acme/fancy-ui';

@Component({
  selector: 'app-root',
  standalone: true,
  template: '<div>{{ status }}</div>',
})
export class AppComponent {
  status = runFancyEffect();
}
console.log('FANCY_STATUS:' + new AppComponent().status);
`,
      'utf8',
    );

    const runnerScript = path.join(tmpDir, 'verify.mjs');
    await fs.writeFile(
      runnerScript,
      `import { buildAngularWithBun, angularLinkerBunPlugin } from ${JSON.stringify(path.join(BUN_SRC_DIR, 'index.mjs'))};
import path from 'node:path';

const root = ${JSON.stringify(tmpDir)};
const okRes = await buildAngularWithBun({
  workspaceRoot: root,
  entrypoints: ['src/main.ts'],
  outdir: 'dist/ok',
  minify: false,
  splitting: true,
  outputHashing: true,
});
if (!okRes.success) {
  console.error('Expected optional peer build to succeed:', okRes);
  process.exit(1);
}

// Execute emitted bundle to verify runtime Proxy behavior
const mainOut = okRes.outputs.find((o) => path.basename(o.path).startsWith('main-'));
if (!mainOut) {
  console.error('Expected hashed main-[hash].js output, got:', okRes.outputs.map((o) => o.path));
  process.exit(1);
}
await import(mainOut.path);

// Verify missing NON-optional dependency still fails cleanly!
let failedAsExpected = false;
try {
  const badRes = await Bun.build({
    entrypoints: [path.join(root, 'node_modules/@acme/broken-pkg/index.mjs')],
    outdir: path.join(root, 'dist/bad'),
    plugins: [angularLinkerBunPlugin({ workspaceRoot: root })],
  });
  if (!badRes.success) failedAsExpected = true;
} catch {
  failedAsExpected = true;
}
if (!failedAsExpected) {
  console.error('Expected non-optional missing peer dependency to fail Bun.build!');
  process.exit(1);
}
console.log('REQUIRED_FAIL_OK');
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [runnerScript], { cwd: tmpDir, encoding: 'utf8' });
    assert.equal(run.status, 0, `Bun optional peer check failed:\n${run.stderr}\n${run.stdout}`);
    assert.match(run.stdout, /FANCY_STATUS:proxy-ok/);
    assert.match(run.stdout, /REQUIRED_FAIL_OK/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun deduplicates @angular/core across external file:// symlinked libraries with nested node_modules', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed');
    return;
  }

  const baseDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-symlink-dedup-'));
  try {
    const appDir = path.join(baseDir, 'app');
    const extLibDir = path.join(baseDir, 'external-ui-lib');
    await fs.mkdir(path.join(appDir, 'src'), { recursive: true });
    await fs.mkdir(path.join(extLibDir, 'fesm2022'), { recursive: true });
    await fs.mkdir(path.join(extLibDir, 'node_modules', '@angular', 'core'), { recursive: true });

    await writeMinimalAngularCore(appDir);

    // Put a DIFFERENT `@angular/core` copy inside `external-ui-lib/node_modules/@angular/core`
    await fs.writeFile(
      path.join(extLibDir, 'node_modules', '@angular', 'core', 'package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', type: 'module', main: './index.mjs' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(extLibDir, 'node_modules', '@angular', 'core', 'index.mjs'),
      `export const CORE_INSTANCE_ID = Symbol("DUPLICATE-EXTERNAL-CORE");
export const ɵɵdefineDirective = (d) => d;
export const ɵɵdefineFactory = (d) => d;
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(extLibDir, 'package.json'),
      JSON.stringify({
        name: '@ext/ui-lib',
        version: '1.0.0',
        type: 'module',
        exports: { '.': { types: './index.d.ts', default: './fesm2022/ui-lib.mjs' } },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(extLibDir, 'index.d.ts'),
      'export declare const EXT_CORE_ID: symbol;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(extLibDir, 'fesm2022', 'ui-lib.mjs'),
      `import * as i0 from '@angular/core';
export const EXT_CORE_ID = i0.CORE_INSTANCE_ID;
export class ExtDir {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: ExtDir, deps: [], target: { Directive: 1 }.Directive });
}
`,
      'utf8',
    );

    // Symlink `app/node_modules/@ext/ui-lib` -> `../../external-ui-lib`
    await fs.mkdir(path.join(appDir, 'node_modules', '@ext'), { recursive: true });
    await fs.symlink(
      extLibDir,
      path.join(appDir, 'node_modules', '@ext', 'ui-lib'),
      process.platform === 'win32' ? 'junction' : 'dir',
    );

    await fs.writeFile(
      path.join(appDir, 'tsconfig.json'),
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
      path.join(appDir, 'src', 'main.ts'),
      `import { CORE_INSTANCE_ID } from '@angular/core';
import { EXT_CORE_ID } from '@ext/ui-lib';
console.log('SAME_CORE_INSTANCE:' + String(CORE_INSTANCE_ID === EXT_CORE_ID));
`,
      'utf8',
    );

    const scriptPath = path.join(appDir, 'run-dedup.mjs');
    await fs.writeFile(
      scriptPath,
      `import { buildAngularWithBun } from ${JSON.stringify(path.join(BUN_SRC_DIR, 'index.mjs'))};
const res = await buildAngularWithBun({
  workspaceRoot: ${JSON.stringify(appDir)},
  entrypoints: ['src/main.ts'],
  outdir: 'dist/browser',
  minify: false,
  typeCheck: false,
});
if (!res.success) {
  console.error(res);
  process.exit(1);
}
await import(res.outputs[0].path);
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [scriptPath], { cwd: appDir, encoding: 'utf8' });
    assert.equal(run.status, 0, `Dedup build failed:\n${run.stderr}\n${run.stdout}`);
    assert.match(run.stdout, /SAME_CORE_INSTANCE:true/);
  } finally {
    await fs.rm(baseDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/ssr createBunSsrFetchHandler & serveAngularSsrWithBun: immutable caching, path-traversal safety, prerendered routes, AngularAppEngine & renderRoute', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-ssr-suite-'));
  try {
    const browserDir = path.join(tmpDir, 'dist', 'browser');
    const serverDir = path.join(tmpDir, 'dist', 'server');
    await fs.mkdir(path.join(browserDir, 'about'), { recursive: true });
    await fs.mkdir(serverDir, { recursive: true });

    await fs.writeFile(path.join(tmpDir, 'dist', 'secret.txt'), 'TOP_SECRET_OUTSIDE_BROWSER', 'utf8');
    await fs.writeFile(path.join(browserDir, 'index.csr.html'), '<html><body>CSR_SHELL</body></html>', 'utf8');
    await fs.writeFile(path.join(browserDir, 'index.html'), '<html><body>WRONG_INDEX</body></html>', 'utf8');
    await fs.writeFile(path.join(browserDir, 'main-a1b2c3d4.js'), 'console.log("hashed");', 'utf8');
    await fs.writeFile(path.join(browserDir, 'favicon.ico'), 'ico-bytes', 'utf8');
    await fs.writeFile(path.join(browserDir, 'about', 'index.html'), '<html><body>STATIC_ABOUT_SSG</body></html>', 'utf8');

    // Server entry 1: `angularAppEngine.handle(req)` + `renderRoute(url, baseHtml)` fallback
    await fs.writeFile(
      path.join(serverDir, 'server.mjs'),
      `export const angularAppEngine = {
  async handle(req) {
    const u = new URL(req.url);
    if (u.pathname === '/engine-route') {
      return new Response('ENGINE_OK:' + u.searchParams.get('tab'), {
        headers: { 'Content-Type': 'text/html; charset=utf-8' },
      });
    }
    return null;
  },
};

export async function renderRoute(url, baseHtml) {
  if (url.startsWith('/dynamic')) {
    return baseHtml.replace('CSR_SHELL', 'DYNAMIC_SSR:' + url);
  }
  return null;
}
`,
      'utf8',
    );

    const scriptPath = path.join(tmpDir, 'test-ssr.mjs');
    await fs.writeFile(
      scriptPath,
      `import assert from 'node:assert/strict';
import { serveAngularSsrWithBun } from ${JSON.stringify(path.join(BUN_SRC_DIR, 'ssr.mjs'))};

const server = await serveAngularSsrWithBun({
  distDir: ${JSON.stringify(path.join(tmpDir, 'dist'))},
  port: 0,
  hostname: '127.0.0.1',
});

try {
  const base = \`http://127.0.0.1:\${server.port}\`;

  // 1. Hashed asset -> immutable cache header
  const hashedRes = await fetch(\`\${base}/main-a1b2c3d4.js\`);
  assert.equal(hashedRes.status, 200);
  assert.match(hashedRes.headers.get('cache-control') || '', /immutable/);
  assert.equal(await hashedRes.text(), 'console.log("hashed");');

  // 2. Unhashed asset -> must-revalidate
  const icoRes = await fetch(\`\${base}/favicon.ico\`);
  assert.equal(icoRes.status, 200);
  assert.match(icoRes.headers.get('cache-control') || '', /must-revalidate/);

  // 3. Pre-rendered static route /about -> serves /about/index.html
  const aboutRes = await fetch(\`\${base}/about\`);
  assert.equal(await aboutRes.text(), '<html><body>STATIC_ABOUT_SSG</body></html>');

  // 4. AngularAppEngine Web Request pass-through
  const engRes = await fetch(\`\${base}/engine-route?tab=metrics\`);
  assert.equal(await engRes.text(), 'ENGINE_OK:metrics');

  // 5. renderRoute(url, baseHtml) uses index.csr.html over index.html and preserves query string
  const dynRes = await fetch(\`\${base}/dynamic?page=2\`);
  assert.equal(await dynRes.text(), '<html><body>DYNAMIC_SSR:/dynamic?page=2</body></html>');

  // 6. Unknown SPA route falls back to CSR shell
  const fallbackRes = await fetch(\`\${base}/unknown-spa-route\`);
  assert.equal(fallbackRes.status, 200);
  assert.equal(await fallbackRes.text(), '<html><body>CSR_SHELL</body></html>');

  // 7. Path traversal attempt (%2e%2e) NEVER leaks ../secret.txt
  const travRes = await fetch(\`\${base}/%2e%2e/secret.txt\`);
  const travBody = await travRes.text();
  assert.equal(travBody.includes('TOP_SECRET_OUTSIDE_BROWSER'), false);

  console.log('SSR_SUITE_OK');
} finally {
  server.stop(true);
}
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [scriptPath], { cwd: tmpDir, encoding: 'utf8' });
    assert.equal(run.status, 0, `SSR suite failed:\n${run.stderr}\n${run.stdout}`);
    assert.match(run.stdout, /SSR_SUITE_OK/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/dev-server supports live Dev SSR, customFetch, transformIndexHtml, externalAliases, and SCSS cache invalidation', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-dev-adv-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'dev-ssr-app', private: true }),
      'utf8',
    );
    await writeMinimalAngularCore(tmpDir);
    const platSrvDir = path.join(tmpDir, 'node_modules', '@angular', 'platform-server');
    await fs.mkdir(platSrvDir, { recursive: true });
    await fs.writeFile(
      path.join(platSrvDir, 'package.json'),
      JSON.stringify({ name: '@angular/platform-server', version: '21.0.0', type: 'module', main: './index.mjs' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(platSrvDir, 'index.mjs'),
      `export async function renderApplication(bootstrapFn, { document, url }) {
  const tag = await bootstrapFn();
  return document.replace('<app-root></app-root>', \`<app-root data-ssr="\${url}">\${tag}</app-root>\`);
}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['src/main.ts', 'src/main.server.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src', 'index.html'),
      '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src', '_tokens.scss'),
      '$accent: #112233;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src', 'styles.scss'),
      "@use 'tokens';\nbody { color: tokens.$accent; }\n",
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src', 'main.ts'),
      `import { Component } from '@angular/core';
import { remoteHelper } from 'shop/Utils';

@Component({
  selector: 'app-root',
  standalone: true,
  template: '<h1>Hello Dev</h1>',
})
export class AppComponent {}
console.log(remoteHelper, AppComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src', 'main.server.ts'),
      `export default async function bootstrap() {
  return 'SSR_READY';
}
`,
      'utf8',
    );

    const scriptPath = path.join(tmpDir, 'run-dev-adv.mjs');
    await fs.writeFile(
      scriptPath,
      `import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { serveAngularWithBun } from ${JSON.stringify(path.join(BUN_SRC_DIR, 'dev-server.mjs'))};

const root = ${JSON.stringify(tmpDir)};
const handle = await serveAngularWithBun({
  workspaceRoot: root,
  tsconfig: 'tsconfig.json',
  browser: 'src/main.ts',
  ssr: true,
  serverEntry: 'src/main.server.ts',
  index: 'src/index.html',
  styles: ['src/styles.scss'],
  port: 0,
  host: '127.0.0.1',
  externalDependencies: ['shop/*'],
  externalAliasMap: new Map([['shop/Utils', '/@virtual/shop-utils.js']]),
  customFetch: (req, pathname) => {
    if (pathname === '/@custom/ping') {
      return Response.json({ ok: true });
    }
    return null;
  },
  transformIndexHtml: (html) => html.replace('</head>', '<meta name="x-ngrs" content="1"></head>'),
});

try {
  // 1. Custom fetch hook
  const ping = await (await fetch(\`\${handle.baseUrl}/@custom/ping\`)).json();
  assert.equal(ping.ok, true);

  // 2. Live Dev SSR + transformIndexHtml + script injection
  const ssrHtml = await (await fetch(\`\${handle.baseUrl}/orders?filter=open\`)).text();
  assert.equal(ssrHtml.includes('<meta name="x-ngrs" content="1">'), true);
  assert.equal(ssrHtml.includes('/orders?filter=open">SSR_READY'), true);
  assert.equal(ssrHtml.includes('/@ngrs/main.js'), true);

  // 3. External alias rewritten inside emitted /@ngrs/main.js
  const mainJs = await (await fetch(\`\${handle.baseUrl}/@ngrs/main.js\`)).text();
  assert.equal(mainJs.includes('/@virtual/shop-utils.js'), true);

  // 4. Initial global SCSS + live partial update
  const css1 = await (await fetch(\`\${handle.baseUrl}/styles.css\`)).text();
  assert.match(css1, /#112233/);

  await fs.writeFile(path.join(root, 'src', '_tokens.scss'), '$accent: #ff0055;\\n', 'utf8');
  await handle.triggerFileUpdate([path.join(root, 'src', '_tokens.scss')]);
  const css2 = await (await fetch(\`\${handle.baseUrl}/styles.css\`)).text();
  assert.match(css2, /#ff0055/);

  console.log('DEV_ADV_OK');
} finally {
  await handle.close();
}
`,
      'utf8',
    );

    const run = spawnSync(bunBin, [scriptPath], { cwd: tmpDir, encoding: 'utf8' });
    assert.equal(run.status, 0, `Dev-server advanced test failed:\n${run.stderr}\n${run.stdout}`);
    assert.match(run.stdout, /DEV_ADV_OK/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/testing shallowComponent & parallel isolated Zone.js + TestBed execution', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed');
    return;
  }

  // Part A: Always test `shallowComponent` (keep, remove, replace, add, stripDirectives, stripPipes) in any CI environment
  const tmpShallow = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-shallow-'));
  try {
    const shallowScript = path.join(tmpShallow, 'shallow-check.mjs');
    await fs.writeFile(
      shallowScript,
      `import assert from 'node:assert/strict';
import { shallowComponent } from ${JSON.stringify(path.join(BUN_SRC_DIR, 'testing.mjs'))};

class HeavyChartComp {
  static ɵcmp = { type: HeavyChartComp, selectors: [['app-heavy-chart']] };
}
class KeepBadgeComp {
  static ɵcmp = { type: KeepBadgeComp, selectors: [['app-keep-badge']] };
}
class MockChartComp {
  static ɵcmp = { type: MockChartComp, selectors: [['app-heavy-chart']] };
}
class TooltipDir {
  static ɵdir = { type: TooltipDir, selectors: [['', 'appTooltip', '']] };
}
class UpperPipe {
  static ɵpipe = { type: UpperPipe, name: 'upper' };
}
class ExtraHelperDir {
  static ɵdir = { type: ExtraHelperDir, selectors: [['', 'appExtra', '']] };
}
class StandaloneHostComp {
  static ɵcmp = {
    type: StandaloneHostComp,
    standalone: true,
    selectors: [['app-standalone-host']],
    dependencies: () => [HeavyChartComp, KeepBadgeComp, TooltipDir, UpperPipe],
  };
}

// 1. Standalone shallowComponent filters child components, replaces, keeps, strips directives/pipes, and adds extras!
const s1 = shallowComponent(StandaloneHostComp, {
  keep: [KeepBadgeComp],
  replace: [[HeavyChartComp, MockChartComp]],
  add: [ExtraHelperDir],
  stripDirectives: true,
  stripPipes: true,
});
assert.equal(s1, StandaloneHostComp);
const filteredDeps = StandaloneHostComp.ɵcmp.dependencies();
assert.equal(filteredDeps.includes(KeepBadgeComp), true);
assert.equal(filteredDeps.includes(MockChartComp), true);
assert.equal(filteredDeps.includes(ExtraHelperDir), true);
assert.equal(filteredDeps.includes(HeavyChartComp), false);
assert.equal(filteredDeps.includes(TooltipDir), false);
assert.equal(filteredDeps.includes(UpperPipe), false);

// 2. NgModule component attaches shallow-spec onto ɵcmp
class ModuleHostComp {
  static ɵcmp = {
    type: ModuleHostComp,
    standalone: false,
    selectors: [['app-module-host']],
  };
}
shallowComponent(ModuleHostComp, { keep: [KeepBadgeComp], stripPipes: true });
const specSymbol = Symbol.for('@ngrs/testing/shallow-spec');
assert.ok(ModuleHostComp.ɵcmp[specSymbol]);
assert.equal(ModuleHostComp.ɵcmp[specSymbol].stripPipes, true);

// 3. Calling shallowComponent on a plain class without ɵcmp throws a clear error
class NotAComponent {}
assert.throws(() => shallowComponent(NotAComponent), /does not have an Angular static ɵcmp/);

console.log('SHALLOW_API_OK');
`,
      'utf8',
    );
    const shallowRun = spawnSync(bunBin, [shallowScript], { cwd: tmpShallow, encoding: 'utf8' });
    assert.equal(shallowRun.status, 0, `${shallowRun.stderr}\n${shallowRun.stdout}`);
    assert.match(shallowRun.stdout, /SHALLOW_API_OK/);
  } finally {
    await fs.rm(tmpShallow, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }

  // Part B: If real Angular + zone.js are installed in benchmarks/node_modules, verify `bun test --parallel --isolate` with fakeAsync/tick!
  const benchNodeModules = path.join(REPO_ROOT, 'benchmarks', 'node_modules');
  if (!fsSync.existsSync(path.join(benchNodeModules, 'zone.js')) || !fsSync.existsSync(path.join(benchNodeModules, '@angular', 'core'))) {
    return;
  }

  const tmpZone = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-zone-isolate-'));
  try {
    await fs.symlink(benchNodeModules, path.join(tmpZone, 'node_modules'), 'dir');
    await fs.mkdir(path.join(tmpZone, 'src'), { recursive: true });
    await fs.writeFile(
      path.join(tmpZone, 'package.json'),
      JSON.stringify({
        name: 'zone-isolate-app',
        private: true,
        dependencies: { 'zone.js': '^0.15.0', 'happy-dom': '^20.0.0' },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpZone, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        include: ['src/**/*.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpZone, 'src', 'timer-box.component.ts'),
      `import { Component } from '@angular/core';

@Component({
  selector: 'app-timer-box',
  standalone: true,
  template: '<p class="msg">{{ label }}</p>',
})
export class TimerBoxComponent {
  label = 'initial';
  scheduleUpdate(next: string) {
    setTimeout(() => {
      this.label = next;
    }, 50);
  }
}
`,
      'utf8',
    );

    // 4 spec files executed concurrently under `--parallel --isolate` using fakeAsync + tick + xit + test.skip!
    for (let i = 1; i <= 4; i++) {
      await fs.writeFile(
        path.join(tmpZone, 'src', `timer-box-${i}.spec.ts`),
        `import { TestBed, fakeAsync, tick } from '@angular/core/testing';
import { TimerBoxComponent } from './timer-box.component';

describe('Zone Isolate Suite ${i}', () => {
  xit('supports skipped xit under zone.js/testing', () => {
    throw new Error('should never run');
  });

  it('supports fakeAsync + tick + TestBed DOM rendering in isolated context ${i}', fakeAsync(() => {
    TestBed.configureTestingModule({ imports: [TimerBoxComponent] });
    const fixture = TestBed.createComponent(TimerBoxComponent);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.msg').textContent).toBe('initial');

    fixture.componentInstance.scheduleUpdate('updated-${i}');
    tick(60);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.msg').textContent).toBe('updated-${i}');
  }));
});
`,
        'utf8',
      );
    }

    const preloadPath = path.join(BUN_SRC_DIR, 'preload.mjs');
    const zoneRun = spawnSync(
      bunBin,
      ['test', '--preload', preloadPath, '--parallel', '--isolate'],
      { cwd: tmpZone, encoding: 'utf8' },
    );
    assert.equal(
      zoneRun.status,
      0,
      `bun test --parallel --isolate with zone.js failed:\n${zoneRun.stderr}\n${zoneRun.stdout}`,
    );
  } finally {
    await fs.rm(tmpZone, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/preload respects useDefineForClassFields: false (including from tsconfig.app.json) and supports hoisted vi.mock(..., async (importOriginal) => ...) + vi.hoisted()', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-udfcf-vimock-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/lib'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'udfcf-vimock-app', private: true, type: 'module' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '20.0.0', exports: { '.': './index.mjs' } }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `
export function Component() { return () => {}; }
export function Injectable() { return () => {}; }
export function ɵɵdirectiveInject() { return null; }
export function ɵɵinject() { return null; }
export function ɵɵdefineComponent(d) { return d; }
export function ɵɵdefineInjectable(d) { return d; }
export function ɵsetClassMetadata() {}
export function ɵsetClassDebugInfo() {}
`,
      'utf8',
    );

    // Put `useDefineForClassFields: false` ONLY in `tsconfig.app.json` while `tsconfig.spec.json`
    // extends `tsconfig.json` without repeating `useDefineForClassFields` (exact enterprise Angular setup!)
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          paths: {
            '@myorg/navigation': ['./src/lib/navigation.ts'],
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        extends: './tsconfig.json',
        compilerOptions: {
          useDefineForClassFields: false,
        },
        include: ['src/**/*.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        extends: './tsconfig.json',
        include: ['src/**/*.spec.ts'],
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/lib/navigation.ts'),
      `
export const NAV_PREFIX = 'REAL_PREFIX';
export function resolveUserModeRoute(role: string): string {
  return \`\${NAV_PREFIX}:\${role}:unmocked\`;
}
`,
      'utf8',
    );

    // Non-Angular helper class relying on `useDefineForClassFields: false`
    await fs.writeFile(
      path.join(tmpDir, 'src/permission-facade.ts'),
      `
export class UserPermissionsService {
  canManageBranch = true;
}

export class PermissionFacade {
  allowed = this.userPermissionsService.canManageBranch;
  constructor(private userPermissionsService: UserPermissionsService) {}
}
`,
      'utf8',
    );

    // Angular @Component relying on BOTH `useDefineForClassFields: false` AND `@myorg/navigation`
    await fs.writeFile(
      path.join(tmpDir, 'src/user-mode-nav.component.ts'),
      `import { Component } from '@angular/core';
import { resolveUserModeRoute } from '@myorg/navigation';
import { UserPermissionsService } from './permission-facade';

@Component({
  selector: 'app-user-mode-nav',
  standalone: true,
  template: '<nav>{{ routeLabel }}</nav>',
})
export class UserModeNavComponent {
  canEdit = this.userPermissionsService.canManageBranch;
  routeLabel = resolveUserModeRoute('admin');

  constructor(private userPermissionsService: UserPermissionsService) {}
}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/user-mode-nav.spec.ts'),
      `import { describe, it, expect, vi } from 'vitest';
import { UserModeNavComponent } from './user-mode-nav.component';
import { PermissionFacade, UserPermissionsService } from './permission-facade';
import { NAV_PREFIX, resolveUserModeRoute } from '@myorg/navigation';

const hoistedState = vi.hoisted(() => ({ suffix: 'MOCKED_VIA_HOIST' }));

vi.mock('@myorg/navigation', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@myorg/navigation')>();
  return {
    ...actual,
    resolveUserModeRoute: vi.fn((role: string) => \`\${actual.NAV_PREFIX}:\${role}:\${hoistedState.suffix}\`),
  };
});

describe('useDefineForClassFields: false + hoisted vi.mock(importOriginal)', () => {
  it('assigns constructor parameter properties BEFORE class field initializers in both @Component and plain TS classes', () => {
    const svc = new UserPermissionsService();
    const facade = new PermissionFacade(svc);
    expect(facade.allowed).toBe(true);

    const comp = new UserModeNavComponent(svc);
    expect(comp.canEdit).toBe(true);
    expect(comp.routeLabel).toBe('REAL_PREFIX:admin:MOCKED_VIA_HOIST');
    expect(NAV_PREFIX).toBe('REAL_PREFIX');
    expect(resolveUserModeRoute('ops')).toBe('REAL_PREFIX:ops:MOCKED_VIA_HOIST');
  });
});
`,
      'utf8',
    );

    const preloadPath = path.join(REPO_ROOT, 'packages/bun/src/preload.mjs');
    const run = spawnSync(bunBin, ['test', '--preload', preloadPath], {
      cwd: tmpDir,
      encoding: 'utf8',
    });
    assert.equal(
      run.status,
      0,
      `bun test failed for useDefineForClassFields: false + vi.mock:\n${run.stderr}\n${run.stdout}`,
    );
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun loadTsconfigPathMappings, resolveTsconfigPathAlias, and buildAngularWithBun strip .d.ts-only paths, honor child paths replacement with inherited baseUrl, and bundle wrapper re-exports cleanly', async (t) => {
  const {
    buildAngularWithBun,
    loadTsconfigPathMappings,
    resolveTsconfigPathAlias,
  } = await import('../src/index.mjs');

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-dts-paths-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'libs/ui/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'libs/other/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'vendor/mixed'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/types'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/common/fesm2022'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/localize/types'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@types/dummy'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/types'), {
      recursive: true,
    });
    await fs.mkdir(path.join(tmpDir, 'node_modules/ngx-bootstrap/datepicker/fesm2022'), {
      recursive: true,
    });
    await fs.mkdir(path.join(tmpDir, 'apps/remote/src'), { recursive: true });

    await writeMinimalAngularCore(tmpDir);
    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'bun-dts-repo', private: true, type: 'module' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'libs/ui/src/wrapper.ts'),
      `export { BsDatepickerModule, BsDatepickerConfig } from 'ngx-bootstrap/datepicker';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'libs/ui/src/index.ts'),
      `import { Component, Input, NgModule } from '@angular/core';
import { BsDatepickerConfig, BsDatepickerModule } from './wrapper';

@Component({
  selector: 'app-bun-dp',
  standalone: false,
  template: '<input bsDatepicker [bsConfig]="bsConfig" />',
})
export class BunDpComponent {
  @Input() bsConfig: Partial<BsDatepickerConfig> = new BsDatepickerConfig();
}

@NgModule({
  declarations: [BunDpComponent],
  imports: [BsDatepickerModule],
  exports: [BunDpComponent, BsDatepickerModule],
})
export class BunDpModule {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'libs/other/src/index.ts'),
      `export const OTHER_LIB = 'other-ok';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'vendor/mixed/mod.d.ts'),
      `export declare const VENDOR_VAL: string;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'vendor/mixed/mod.mjs'),
      `export const VENDOR_VAL = 'vendor-mjs-ok';\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/package.json'),
      JSON.stringify({
        name: '@angular/common',
        version: '21.2.0',
        exports: {
          './http': { types: './types/http.d.ts', default: './fesm2022/http.mjs' },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/_module-chunk.d.ts'),
      `export declare class HttpContext {}\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts'),
      `import { HttpContext } from './_module-chunk.js';
export declare class HttpClient { tag: string; ctx?: HttpContext; }
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/common/fesm2022/http.mjs'),
      `export class HttpClient { constructor() { this.tag = 'bun-http-ok'; } }\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/localize/package.json'),
      JSON.stringify({
        name: '@angular/localize',
        version: '21.2.0',
        typings: './types/localize.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/localize/types/localize.d.ts'),
      `declare global { const $localize: any; }\nexport {};\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@types/dummy/index.d.ts'),
      `declare const __DUMMY_BUN__: boolean;\n`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'node_modules/ngx-bootstrap/package.json'),
      JSON.stringify({
        name: 'ngx-bootstrap',
        version: '21.2.0',
        exports: {
          './datepicker': {
            types: './datepicker/types/ngx-bootstrap-datepicker.d.ts',
            default: './datepicker/fesm2022/ngx-bootstrap-datepicker.mjs',
          },
        },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(
        tmpDir,
        'node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts',
      ),
      `import * as i0 from '@angular/core';
declare class BsDatepickerConfig {
  mode: string;
  static ɵfac: any;
  static ɵprov: any;
}
declare class BsDatepickerDirective {
  bsConfig?: Partial<BsDatepickerConfig>;
  static ɵfac: any;
  static ɵdir: i0.ɵɵDirectiveDeclaration<BsDatepickerDirective, '[bsDatepicker]', never, { 'bsConfig': { 'alias': 'bsConfig'; 'required': false; } }, {}, never, never, true, never>;
}
declare class BsDatepickerModule {
  static ɵfac: any;
  static ɵmod: i0.ɵɵNgModuleDeclaration<BsDatepickerModule, never, [typeof BsDatepickerDirective], [typeof BsDatepickerDirective]>;
  static ɵinj: any;
}
export { BsDatepickerConfig, BsDatepickerDirective, BsDatepickerModule };
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(
        tmpDir,
        'node_modules/ngx-bootstrap/datepicker/fesm2022/ngx-bootstrap-datepicker.mjs',
      ),
      `import * as i0 from '@angular/core';
export class BsDatepickerConfig { constructor() { this.mode = 'bun-datepicker-ok'; } }
export class BsDatepickerDirective {
  static ɵdir = i0.ɵɵdefineDirective({ type: BsDatepickerDirective, selectors: [['', 'bsDatepicker', '']], inputs: { bsConfig: 'bsConfig' }, standalone: true });
}
export class BsDatepickerModule {
  static ɵmod = i0.ɵɵdefineNgModule({ type: BsDatepickerModule });
}
`,
      'utf8',
    );

    const baseTsconfig = path.join(tmpDir, 'tsconfig.base.json');
    await fs.writeFile(
      baseTsconfig,
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'node',
          experimentalDecorators: true,
          typeRoots: ['node_modules/@types'],
          paths: {
            '@angular/common/http': ['node_modules/@angular/common/types/http.d.ts'],
            '@angular/common/http-extless': ['node_modules/@angular/common/types/http'],
            'ngx-bootstrap/datepicker': ['node_modules/ngx-bootstrap/datepicker'],
            '@vendor/mixed': ['vendor/mixed/mod.d.ts', 'vendor/mixed/mod.mjs'],
            '@tcb/ui': ['libs/ui/src/index.ts'],
            '@tcb/legacy-parent-only': ['libs/other/src/index.ts'],
          },
        },
      }),
      'utf8',
    );

    const inheritedAppTsconfig = path.join(tmpDir, 'apps/remote/tsconfig.app.json');
    await fs.writeFile(
      inheritedAppTsconfig,
      JSON.stringify({
        extends: '../../tsconfig.base.json',
        compilerOptions: {
          types: ['@angular/localize'],
        },
        files: ['src/main.ts'],
      }),
      'utf8',
    );

    // 1. Unit assertions on `loadTsconfigPathMappings` & `resolveTsconfigPathAlias` (runs directly in Node!)
    const inheritedMappings = loadTsconfigPathMappings(inheritedAppTsconfig);
    assert.equal(resolveTsconfigPathAlias('@angular/common/http', inheritedMappings), null);
    assert.equal(resolveTsconfigPathAlias('@angular/common/http-extless', inheritedMappings), null);
    assert.equal(resolveTsconfigPathAlias('ngx-bootstrap/datepicker', inheritedMappings), null);
    assert.equal(
      resolveTsconfigPathAlias('@vendor/mixed', inheritedMappings),
      path.join(tmpDir, 'vendor/mixed/mod.mjs'),
    );
    assert.equal(
      resolveTsconfigPathAlias('@tcb/ui', inheritedMappings),
      path.join(tmpDir, 'libs/ui/src/index.ts'),
    );

    // Direct `.d.ts` target passed into `resolveTsconfigPathAlias` must NEVER match!
    assert.equal(
      resolveTsconfigPathAlias('manual-dts', [
        {
          prefix: 'manual-dts',
          suffix: '',
          wildcard: false,
          targets: [path.join(tmpDir, 'node_modules/@angular/common/types/http.d.ts')],
        },
      ]),
      null,
    );

    // Child overriding `paths` without repeating `baseUrl` must replace parent `paths` (not merge `@tcb/legacy-parent-only`)
    const childOverrideTsconfig = path.join(tmpDir, 'apps/remote/tsconfig.child.json');
    await fs.writeFile(
      childOverrideTsconfig,
      JSON.stringify({
        extends: ['../../tsconfig.base.json'],
        compilerOptions: {
          paths: {
            '@tcb/ui': ['libs/ui/src/index.ts'],
          },
        },
      }),
      'utf8',
    );
    const childMappings = loadTsconfigPathMappings(childOverrideTsconfig);
    assert.equal(resolveTsconfigPathAlias('@tcb/legacy-parent-only', childMappings), null);
    assert.equal(
      resolveTsconfigPathAlias('@tcb/ui', childMappings),
      path.join(tmpDir, 'libs/ui/src/index.ts'),
    );

    // 2. Full `Bun.build` (`buildAngularWithBun`) end-to-end execution under Bun runtime
    const bunBin = resolveBunBinary();
    if (!bunBin) {
      t.skip('Bun binary not installed on this machine');
      return;
    }

    await fs.writeFile(
      path.join(tmpDir, 'apps/remote/src/main.ts'),
      `import { HttpClient } from '@angular/common/http';
import { BsDatepickerConfig } from 'ngx-bootstrap/datepicker';
import { BunDpComponent, BunDpModule } from '@tcb/ui';
import { VENDOR_VAL } from '@vendor/mixed';

const dp = new BunDpComponent();
const http = new HttpClient();
const directCfg = new BsDatepickerConfig();
if (dp.bsConfig.mode !== 'bun-datepicker-ok') throw new Error('Bad dp.bsConfig.mode');
if (http.tag !== 'bun-http-ok') throw new Error('Bad http.tag');
if (directCfg.mode !== 'bun-datepicker-ok') throw new Error('Bad directCfg.mode');
if (VENDOR_VAL !== 'vendor-mjs-ok') throw new Error('Bad VENDOR_VAL');
console.log('BUN_DTS_PATHS_E2E_OK', Boolean(BunDpModule));
`,
      'utf8',
    );

    const bunIndexUrl = path.join(BUN_SRC_DIR, 'index.mjs').replace(/\\/g, '/');
    const buildRunner = path.join(tmpDir, 'run-bun-build.mjs');
    await fs.writeFile(
      buildRunner,
      `import { buildAngularWithBun } from '${bunIndexUrl}';
import path from 'node:path';
const root = ${JSON.stringify(tmpDir)};
const res = await buildAngularWithBun({
  workspaceRoot: root,
  tsconfig: path.join(root, 'apps/remote/tsconfig.app.json'),
  entrypoints: [path.join(root, 'apps/remote/src/main.ts')],
  outdir: path.join(root, 'dist-bun'),
  minify: false,
});
if (!res.success) {
  console.error(res.logs);
  process.exit(1);
}
await import(path.join(root, 'dist-bun/main.js'));
`,
      'utf8',
    );

    const bunRun = spawnSync(bunBin, [buildRunner], { cwd: tmpDir, encoding: 'utf8' });
    assert.equal(
      bunRun.status,
      0,
      `buildAngularWithBun with .d.ts paths failed:\n${bunRun.stderr}\n${bunRun.stdout}`,
    );
    assert.ok(bunRun.stdout.includes('BUN_DTS_PATHS_E2E_OK true'));
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/testing + runner:"bun" defaults to fast non-isolated mode, preserves Partial-Ivy NgModule exports (linkerJitMode:true), works under CI=1 with zone.js, and keeps .angular/cache strictly ngrs-cache.bin', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-fast-ci-ngmod-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@fake-ng/ui/fesm2022'), { recursive: true });
    await fs.symlink(
      path.join(REPO_ROOT, 'node_modules/happy-dom'),
      path.join(tmpDir, 'node_modules/happy-dom'),
      'dir',
    );

    // Minimal @angular/core runtime verifying `ɵɵdefineNgModule({ imports, exports })` receives non-empty exports!
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        main: './index.mjs',
        module: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(m: any): ClassDecorator;\nexport declare function Directive(m: any): ClassDecorator;\nexport declare function NgModule(m: any): ClassDecorator;\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export function Directive() { return () => {}; }
export function NgModule() { return () => {}; }
export const ɵɵFactoryTarget = { Directive: 0, Component: 1, Injectable: 2, Pipe: 3, NgModule: 4 };
export const ɵɵdefineComponent = (d) => d;
export const ɵɵdefineDirective = (d) => d;
export const ɵɵdefineNgModule = (d) => d;
export const ɵɵdefineInjector = (d) => d;
export const ɵɵgetComponentDepsFactory = (_t, raw) => () => raw;
export const ɵɵdomElementStart = () => ɵɵdomElementStart;
export const ɵɵdomElementEnd = () => ɵɵdomElementEnd;
export const ɵɵtext = () => {};
export const ɵsetClassMetadata = () => {};
export const ɵsetClassDebugInfo = () => {};
`,
      'utf8',
    );

    // Partial-Ivy library in `node_modules/@fake-ng/ui` using `ɵɵngDeclareNgModule` with `exports: [FakeHighlightDirective]`
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@fake-ng/ui/package.json'),
      JSON.stringify({
        name: '@fake-ng/ui',
        version: '1.0.0',
        type: 'module',
        fesm2022: './fesm2022/ui.mjs',
        module: './fesm2022/ui.mjs',
        types: './index.d.ts',
        peerDependencies: { '@angular/core': '^21.0.0' },
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@fake-ng/ui/index.d.ts'),
      `import * as i0 from '@angular/core';
export declare class FakeHighlightDirective {
  static ɵfac: any;
  static ɵdir: any;
}
export declare class FakeUiModule {
  static ɵfac: any;
  static ɵmod: any;
  static ɵinj: any;
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@fake-ng/ui/fesm2022/ui.mjs'),
      `import * as i0 from '@angular/core';
export class FakeHighlightDirective {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: FakeHighlightDirective, deps: [], target: i0.ɵɵFactoryTarget.Directive });
  static ɵdir = i0.ɵɵngDeclareDirective({ minVersion: "14.0.0", version: "21.0.0", type: FakeHighlightDirective, isStandalone: true, selector: "[fakeHighlight]", ngImport: i0 });
}
export class FakeUiModule {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: FakeUiModule, deps: [], target: i0.ɵɵFactoryTarget.NgModule });
  static ɵmod = i0.ɵɵngDeclareNgModule({ minVersion: "14.0.0", version: "21.0.0", ngImport: i0, type: FakeUiModule, imports: [FakeHighlightDirective], exports: [FakeHighlightDirective] });
  static ɵinj = i0.ɵɵngDeclareInjector({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: FakeUiModule });
}
`,
      'utf8',
    );

    // Link real `zone.js` if present in `benchmarks/node_modules/zone.js`, or write a realistic
    // `zone.js` + `zone.js/testing` `patchJest` contract stub so `CI=1` + `fdescribe.each` / `fit.each`
    // is ALWAYS verified even on cleanroom CI machines!
    const benchZoneDir = path.join(REPO_ROOT, 'benchmarks/node_modules/zone.js');
    if (fsSync.existsSync(benchZoneDir)) {
      await fs.symlink(benchZoneDir, path.join(tmpDir, 'node_modules/zone.js'), 'dir');
    } else {
      await fs.mkdir(path.join(tmpDir, 'node_modules/zone.js'), { recursive: true });
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/zone.js/package.json'),
        JSON.stringify({
          name: 'zone.js',
          version: '0.15.0',
          exports: { '.': './index.mjs', './testing': './testing.mjs' },
        }),
        'utf8',
      );
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/zone.js/index.mjs'),
        `globalThis.Zone = { current: { get: () => null, fork: () => ({ run: (fn, ctx, args) => fn.apply(ctx, args) }) }, __symbol__: (n) => '__zone_symbol__' + n };\n`,
        'utf8',
      );
      await fs.writeFile(
        path.join(tmpDir, 'node_modules/zone.js/testing.mjs'),
        `for (const k of ['describe', 'xdescribe', 'fdescribe', 'it', 'xit', 'fit', 'test', 'xtest']) {
  const fn = globalThis[k];
  if (typeof fn !== 'function' || typeof fn.each !== 'function') {
    throw new Error('zone-testing patchJest expected ' + k + ' and ' + k + '.each to be functions');
  }
}
`,
        'utf8',
      );
    }

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'fast-bun-ci-app', private: true, type: 'module' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: { target: 'ES2022', module: 'ES2022', moduleResolution: 'bundler' },
        include: ['src/**/*.ts'],
      }),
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
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  tsConfig: 'tsconfig.spec.json',
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/card.component.ts'),
      `import { Component } from '@angular/core';
import { FakeUiModule } from '@fake-ng/ui';

@Component({
  selector: 'app-card',
  standalone: true,
  imports: [FakeUiModule],
  template: '<div fakeHighlight>Card</div>',
})
export class CardComponent {}
`,
      'utf8',
    );

    // Multiple spec files running under `CI=1` with default `isolate: false`:
    // verifies `FakeUiModule.ɵmod.exports` is preserved by `linkerJitMode: true`,
    // `fdescribe`/`fit` lazy wrappers don't throw `.only is disabled in CI`,
    // and DOM/storage is cleaned between specs even without `--isolate`!
    for (let i = 0; i < 3; i++) {
      await fs.writeFile(
        path.join(tmpDir, `src/app/card-${i}.spec.ts`),
        `import { FakeUiModule, FakeHighlightDirective } from '@fake-ng/ui';
import { CardComponent } from './card.component';

describe('Card spec ${i} under CI=1', () => {
  it('preserves Partial-Ivy NgModule exports and cleans DOM/storage between specs', () => {
    expect(typeof fdescribe).toBe('function');
    expect(typeof fit).toBe('function');
    expect(Array.isArray(FakeUiModule.ɵmod.exports) || typeof FakeUiModule.ɵmod.exports === 'function').toBe(true);
    const exported = typeof FakeUiModule.ɵmod.exports === 'function' ? FakeUiModule.ɵmod.exports() : FakeUiModule.ɵmod.exports;
    expect(exported).toContain(FakeHighlightDirective);
    expect(Boolean(CardComponent.ɵcmp)).toBe(true);

    expect(document.body.innerHTML).toBe('');
    expect(localStorage.getItem('ci_leak')).toBeNull();
    document.body.innerHTML = '<span>dirty-${i}</span>';
    localStorage.setItem('ci_leak', 'val-${i}');
  });
});
`,
        'utf8',
      );
    }

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    const prevCi = process.env.CI;
    process.env.BUN_BIN = bunBin;
    process.env.CI = '1';
    try {
      const gen = executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false });
      const res = (await gen.next()).value;
      assert.equal(res?.success, true, 'Expected executeUnitTestBuilder(runner:"bun") under CI=1 to succeed');
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
      if (prevCi === undefined) delete process.env.CI;
      else process.env.CI = prevCi;
    }

    const cacheEntries = await fs.readdir(path.join(tmpDir, '.angular', 'cache'));
    assert.deepEqual(
      cacheEntries,
      ['ngrs-cache.bin'],
      `Expected .angular/cache to contain strictly ['ngrs-cache.bin'], got: ${cacheEntries.join(', ')}`,
    );
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun supports custom project preloads in bunfig.toml AND angular.json setupFiles/preload without duplicate execution in both direct `bun test` and `executeUnitTestBuilder`', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-custom-preloads-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/shared'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@ngrs'), { recursive: true });
    await fs.symlink(
      path.join(REPO_ROOT, 'node_modules/happy-dom'),
      path.join(tmpDir, 'node_modules/happy-dom'),
      'dir',
    );
    await fs.symlink(
      path.join(REPO_ROOT, 'packages/bun'),
      path.join(tmpDir, 'node_modules/@ngrs/bun'),
      'dir',
    );

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'custom-preload-app', private: true, type: 'module' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          target: 'ES2022',
          module: 'ES2022',
          paths: { '@shared/*': ['src/shared/*'] },
        },
        include: ['src/**/*.ts'],
      }),
      'utf8',
    );
    // `bunfig.toml` has BOTH `@ngrs/bun/preload` AND a custom project preload (`./src/bunfig-custom.ts`)
    // that uses `tsconfig.paths` (`@shared/token`) + `window` (proving `@ngrs/bun/preload` ran first!)
    await fs.writeFile(
      path.join(tmpDir, 'bunfig.toml'),
      `[test]\npreload = ["@ngrs/bun/preload", "./src/bunfig-custom.ts"]\n`,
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
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  tsConfig: 'tsconfig.spec.json',
                  // Notice `./src/bunfig-custom.ts` overlaps with `bunfig.toml` (must NOT run twice!)
                  // while `src/ng-setup.ts` is only in `angular.json` (must run once in BOTH direct `bun test` and `ng test`!)
                  setupFiles: ['src/bunfig-custom.ts', 'src/ng-setup.ts'],
                },
              },
            },
          },
        },
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/shared/token.ts'),
      `export const CUSTOM_TOKEN = 'ALIAS_RESOLVED_IN_PRELOAD';\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/bunfig-custom.ts'),
      `import { CUSTOM_TOKEN } from '@shared/token';
(globalThis as any).__BUNFIG_CUSTOM_COUNT = ((globalThis as any).__BUNFIG_CUSTOM_COUNT || 0) + 1;
(globalThis as any).__BUNFIG_CUSTOM_INFO = {
  token: CUSTOM_TOKEN,
  hadDomReady: typeof document !== 'undefined',
};
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/ng-setup.ts'),
      `import { CUSTOM_TOKEN } from '@shared/token';
(globalThis as any).__NG_SETUP_COUNT = ((globalThis as any).__NG_SETUP_COUNT || 0) + 1;
(globalThis as any).__NG_SETUP_TOKEN = CUSTOM_TOKEN;
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/custom-preload.spec.ts'),
      `describe('Custom Preloads (bunfig.toml + angular.json setupFiles)', () => {
  it('runs both custom preloads exactly once after @ngrs/bun/preload', () => {
    expect((globalThis as any).__BUNFIG_CUSTOM_COUNT).toBe(1);
    expect((globalThis as any).__BUNFIG_CUSTOM_INFO).toEqual({
      token: 'ALIAS_RESOLVED_IN_PRELOAD',
      hadDomReady: true,
    });
    expect((globalThis as any).__NG_SETUP_COUNT).toBe(1);
    expect((globalThis as any).__NG_SETUP_TOKEN).toBe('ALIAS_RESOLVED_IN_PRELOAD');
  });
});
`,
      'utf8',
    );

    // 1. Direct `bun test` (zero flags!)
    const directRun = spawnSync(bunBin, ['test'], { cwd: tmpDir, encoding: 'utf8' });
    assert.equal(
      directRun.status,
      0,
      `Direct bun test with custom preloads failed:\n${directRun.stderr}\n${directRun.stdout}`,
    );

    // 2. Via `executeUnitTestBuilder` (`ng test` / `ngrs test`)
    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const gen = executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false });
      const res = (await gen.next()).value;
      assert.equal(res?.success, true, 'executeUnitTestBuilder with custom preloads must succeed');
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun/testing provides full Vitest vi.* parity, happy-dom Web APIs (ResizeObserver/SVG/matchMedia), cross-spec vi.mock isolation, and real Zoneless TestBed + HttpClientTesting', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }
  const benchCore = path.join(REPO_ROOT, 'benchmarks/node_modules/@angular/core');
  if (!fsSync.existsSync(benchCore)) {
    t.skip('benchmarks/node_modules/@angular/* not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-vitest-parity-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular'), { recursive: true });
    for (const pkg of ['core', 'common', 'compiler', 'platform-browser']) {
      await fs.symlink(
        path.join(REPO_ROOT, 'benchmarks/node_modules/@angular', pkg),
        path.join(tmpDir, 'node_modules/@angular', pkg),
        'dir',
      );
    }
    for (const pkg of ['rxjs', 'tslib', 'zone.js', 'happy-dom']) {
      await fs.symlink(
        path.join(REPO_ROOT, 'benchmarks/node_modules', pkg),
        path.join(tmpDir, 'node_modules', pkg),
        'dir',
      );
    }

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'app',
        projects: {
          app: {
            root: '',
            sourceRoot: 'src',
            projectType: 'application',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: { polyfills: ['zone.js'], tsConfig: 'tsconfig.spec.json' },
              },
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  tsConfig: 'tsconfig.spec.json',
                  setupFiles: ['src/test-setup.ts'],
                },
              },
            },
          },
        },
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/test-setup.ts'),
      `import { NgModule, provideZonelessChangeDetection } from '@angular/core';
import { getTestBed } from '@angular/core/testing';
import { BrowserTestingModule, platformBrowserTesting } from '@angular/platform-browser/testing';

@NgModule({
  providers: [provideZonelessChangeDetection()],
})
class ZonelessSetupModule {}

getTestBed().initTestEnvironment(
  [BrowserTestingModule, ZonelessSetupModule],
  platformBrowserTesting(),
);
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/auth.service.ts'),
      `import { HttpClient } from '@angular/common/http';
import { inject, Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class AuthService {
  private http = inject(HttpClient);
  status() {
    return 'REAL-AUTH';
  }
  fetchUser() {
    return this.http.get<{ name: string }>('/api/me');
  }
}
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/gantt.component.ts'),
      `import { Component, signal } from '@angular/core';

@Component({
  selector: 'app-gantt',
  standalone: true,
  template: '<div class="wrap">{{ width() }}</div>',
})
export class GanttComponent {
  readonly width = signal(0);
  constructor() {
    const ro = new ResizeObserver(() => {});
    ro.disconnect();
    const mm = window.matchMedia('(min-width: 768px)');
    this.width.set(typeof mm.matches === 'boolean' ? 100 : 0);
  }
}
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/a-mocked.spec.ts'),
      `import { describe, it, expect, vi } from 'vitest';
import { TestBed } from '@angular/core/testing';
import { AuthService } from './auth.service';
import { GanttComponent } from './gantt.component';

vi.mock('./auth.service', () => ({
  AuthService: class MockAuth {
    status() {
      return 'MOCKED-AUTH';
    }
  },
}));

describe('Vitest parity + happy-dom Web APIs + Zoneless TestBed', () => {
  it('supports vi.mock, vi.mocked, vi.stubGlobal, vi.stubEnv, vi.setSystemTime, and fake timers async', async () => {
    const svc = new (AuthService as any)();
    expect(svc.status()).toBe('MOCKED-AUTH');

    const spy = vi.fn((x: number) => x * 2);
    expect(vi.isMockFunction(spy)).toBe(true);
    vi.mocked(spy).mockReturnValue(99);
    expect(spy(5)).toBe(99);

    vi.stubGlobal('__CUSTOM_FLAG__', 42);
    expect((globalThis as any).__CUSTOM_FLAG__).toBe(42);
    vi.unstubAllGlobals();
    expect((globalThis as any).__CUSTOM_FLAG__).toBeUndefined();

    vi.stubEnv('MY_TEST_ENV', 'hello');
    expect(process.env['MY_TEST_ENV']).toBe('hello');
    vi.unstubAllEnvs();
    expect(process.env['MY_TEST_ENV']).toBeUndefined();

    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-01-01T00:00:00.000Z'));
    expect(new Date().getUTCFullYear()).toBe(2026);
    let fired = false;
    setTimeout(() => { fired = true; }, 500);
    await vi.advanceTimersByTimeAsync(500);
    expect(fired).toBe(true);
    vi.useRealTimers();

    let ready = false;
    setTimeout(() => { ready = true; }, 10);
    await vi.waitFor(() => {
      if (!ready) throw new Error('not yet');
    });
    expect(ready).toBe(true);
  });

  it('exposes ResizeObserver, IntersectionObserver, SVGElement, DOMParser, KeyboardEvent, and mounts Zoneless component', () => {
    expect(typeof ResizeObserver).toBe('function');
    expect(typeof IntersectionObserver).toBe('function');
    expect(typeof SVGElement).toBe('function');
    expect(typeof DOMParser).toBe('function');
    expect(typeof KeyboardEvent).toBe('function');

    const fix = TestBed.createComponent(GanttComponent);
    fix.detectChanges();
    expect(fix.nativeElement.textContent).toContain('100');
  });
});
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/b-http.spec.ts'),
      `import { TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { AuthService } from './auth.service';

describe('HttpClientTesting + vi.mock non-leakage under isolate:false', () => {
  it('sees real AuthService and mocks HTTP request via HttpTestingController', () => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    const auth = TestBed.inject(AuthService);
    const httpMock = TestBed.inject(HttpTestingController);

    expect(auth.status()).toBe('REAL-AUTH');

    let userName = '';
    auth.fetchUser().subscribe((u) => { userName = u.name; });
    const req = httpMock.expectOne('/api/me');
    req.flush({ name: 'Ada' });
    expect(userName).toBe('Ada');
    httpMock.verify();
  });
});
`,
    );

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const res = (
        await executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false }).next()
      ).value;
      assert.equal(res?.success, true, 'Vitest-parity + Zoneless TestBed + HttpClientTesting must pass in @ngrs/bun');
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/build:unit-test runner:"bun" with stripStyles:true + isolate:true shares pre-warmed NGRSNAP2 snapshot cache', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-snap-strip-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.symlink(
      path.join(REPO_ROOT, 'node_modules/happy-dom'),
      path.join(tmpDir, 'node_modules/happy-dom'),
      'dir',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', type: 'module', main: './index.mjs', types: './index.d.ts' }),
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare function Component(m: any): ClassDecorator;\n`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      `export function Component() { return () => {}; }
export const ɵɵFactoryTarget = { Component: 1 };
export const ɵɵdefineComponent = (d) => d;
export const ɵɵdomElementStart = () => {};
export const ɵɵdomElementEnd = () => {};
export const ɵɵtext = () => {};
export const ɵsetClassMetadata = () => {};
export const ɵsetClassDebugInfo = () => {};
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'app',
        projects: {
          app: {
            root: '',
            sourceRoot: 'src',
            projectType: 'application',
            architect: {
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  isolate: true,
                  stripStyles: true,
                  polyfills: [],
                  tsConfig: 'tsconfig.spec.json',
                },
              },
            },
          },
        },
      }),
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        include: ['src/**/*.ts'],
      }),
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/panel.component.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-panel', standalone: true, template: '<div>ok</div>', styles: ['.heavy { color: magenta; }'] })
export class PanelComponent {}`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/panel.component.spec.ts'),
      `import { PanelComponent } from './panel.component';
describe('PanelComponent stripStyles snapshot', () => {
  it('omits style strings in ɵcmp.styles while preserving snapshot execution across workers', () => {
    const styles = (PanelComponent as any).ɵcmp?.styles || [];
    expect(styles.length).toBe(0);
  });
});`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/second.spec.ts'),
      `import { PanelComponent } from './panel.component';
describe('Second spec', () => {
  it('reuses persisted snapshot', () => {
    expect(((PanelComponent as any).ɵcmp?.styles || []).length).toBe(0);
  });
});`,
    );

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const res = (await executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false }).next()).value;
      assert.equal(res?.success, true);
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/bun fixes es2015 __awaiter hoisting, URL.createObjectURL, iframe.srcdoc/print, GET Request empty body, and workspace-relative node:fs reads', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-enterprise-fixes-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'apps/web/src'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules'), { recursive: true });
    await fs.symlink(
      path.join(REPO_ROOT, 'node_modules/happy-dom'),
      path.join(tmpDir, 'node_modules/happy-dom'),
      process.platform === 'win32' ? 'junction' : 'dir',
    );

    await fs.writeFile(
      path.join(tmpDir, 'apps/web/src/index.html'),
      '<!doctype html><html><body><div>\${API_BASE_URL}</div></body></html>',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/web/tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'es2015',
          module: 'esnext',
          moduleResolution: 'bundler',
          strict: true,
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'web',
        projects: {
          web: {
            root: 'apps/web',
            sourceRoot: 'apps/web/src',
            projectType: 'application',
            architect: {
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  tsConfig: 'apps/web/tsconfig.spec.json',
                  polyfills: [],
                },
              },
            },
          },
        },
      }),
    );

    await fs.writeFile(path.join(tmpDir, 'apps/web/src/dep.ts'), `export const depVal = () => 'real';\n`);

    await fs.writeFile(
      path.join(tmpDir, 'apps/web/src/enterprise-parity.spec.ts'),
      `import { describe, expect, it, vi } from 'vitest';
import { depVal } from './dep';

vi.mock('./dep', async () => ({
  depVal: () => 'mocked-async-es2015',
}));

describe('enterprise bun/happy-dom parity fixes', () => {
  it('supports target:es2015 async vi.mock without __awaiter TDZ error', () => {
    expect(depVal()).toBe('mocked-async-es2015');
  });

  it('provides URL.createObjectURL and URL.revokeObjectURL on window.URL and globalThis.URL', () => {
    const blob = new Blob(['csv,data'], { type: 'text/csv' });
    const u1 = URL.createObjectURL(blob);
    const u2 = window.URL.createObjectURL(blob);
    expect(typeof u1).toBe('string');
    expect(u1.startsWith('blob:')).toBe(true);
    expect(typeof u2).toBe('string');
    URL.revokeObjectURL(u1);
    window.URL.revokeObjectURL(u2);
  });

  it('supports iframe.srcdoc, iframe.contentWindow.print(), window.print(), and afterprint event', () => {
    let afterPrintCount = 0;
    window.addEventListener('afterprint', () => {
      afterPrintCount += 1;
    });

    const iframe = document.createElement('iframe');
    iframe.srcdoc = '<div id="receipt">PRINT-OK</div>';
    document.body.appendChild(iframe);
    expect(iframe.contentDocument?.body?.innerHTML).toContain('PRINT-OK');

    iframe.contentWindow?.print();
    window.print();
    expect(afterPrintCount).toBe(2);
    iframe.remove();
  });

  it('allows GET/HEAD Request with body: null or body: "" without throwing InvalidStateError', () => {
    const rNull = new Request('http://localhost/api/profile', { method: 'GET', body: null as any });
    const rEmpty = new window.Request('http://localhost/api/profile', { method: 'HEAD', body: '' });
    expect(rNull.method).toBe('GET');
    expect(rEmpty.method).toBe('HEAD');
  });

  it('resolves both project-relative and workspace-relative paths in node:fs', async () => {
    const fsMod = await import('node:fs');
    const viaProjRel = fsMod.readFileSync('src/index.html', 'utf8');
    const viaWsRel = fsMod.readFileSync('apps/web/src/index.html', 'utf8');
    expect(viaProjRel).toContain('API_BASE_URL');
    expect(viaWsRel).toContain('API_BASE_URL');
    expect(fsMod.existsSync('apps/web/src/index.html')).toBe(true);
  });
});
`,
    );

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const res = (
        await executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'web', watch: false }).next()
      ).value;
      assert.equal(res?.success, true);
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
