import { spawnSync } from 'node:child_process';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import http from 'node:http';
import https from 'node:https';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import {
  buildApplication,
  createWorkspaceBuilderContext,
  executeExtractI18nBuilder,
  executeNgPackagrBuilder,
  executeUnitTestBuilder,
  loadWorkspace,
  serveApplication,
} from '../../packages/build/src/index.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(__dirname, '..', '..');
export const BENCH_NODE_MODULES = path.join(REPO_ROOT, 'benchmarks', 'node_modules');
export const CLI_BIN = path.join(REPO_ROOT, 'packages', 'build', 'bin', 'ngrs-build.mjs');

/**
 * Checks whether `benchmarks/node_modules` has the requested real `@angular/*` packages installed.
 */
export function hasRealAngular(...extraPackages) {
  const required = ['@angular/core', '@angular/common', '@angular/platform-browser', ...extraPackages];
  return required.every((pkg) => {
    const parts = pkg.split('/');
    return fsSync.existsSync(path.join(BENCH_NODE_MODULES, ...parts, 'package.json'));
  });
}

/**
 * Resolves the `bun` binary if installed on the host system.
 */
export function resolveBunBinary() {
  if (process.env.BUN_BIN) return process.env.BUN_BIN;
  if (typeof globalThis.Bun !== 'undefined') return process.execPath;
  const exeName = process.platform === 'win32' ? 'bun.exe' : 'bun';
  const homeBun = path.join(os.homedir(), '.bun', 'bin', exeName);
  if (fsSync.existsSync(homeBun)) return homeBun;
  const check = spawnSync('bun', ['--version'], {
    encoding: 'utf8',
    shell: process.platform === 'win32',
  });
  return check.status === 0 ? 'bun' : null;
}

/**
 * Symlinks `benchmarks/node_modules` into `targetDir/node_modules` in < 1 ms.
 */
export async function symlinkBenchNodeModules(targetDir) {
  if (!fsSync.existsSync(BENCH_NODE_MODULES)) return false;
  const dest = path.join(targetDir, 'node_modules');
  if (fsSync.existsSync(dest)) return true;
  await fs.symlink(
    BENCH_NODE_MODULES,
    dest,
    process.platform === 'win32' ? 'junction' : 'dir',
  );
  return true;
}

/**
 * Creates a capturing logger compatible with `@angular-devkit/core` `LoggerApi`.
 */
export function createCapturingLogger() {
  const logs = { infos: [], warnings: [], errors: [], debugs: [] };
  const makeLogger = () => ({
    logs,
    createChild() {
      return makeLogger();
    },
    log(level, message) {
      const msg = String(message);
      if (level === 'error' || level === 'fatal') logs.errors.push(msg);
      else if (level === 'warn') logs.warnings.push(msg);
      else if (level === 'debug') logs.debugs.push(msg);
      else logs.infos.push(msg);
    },
    debug(msg) {
      logs.debugs.push(String(msg));
    },
    info(msg) {
      logs.infos.push(String(msg));
    },
    warn(msg) {
      logs.warnings.push(String(msg));
    },
    error(msg) {
      logs.errors.push(String(msg));
    },
    fatal(msg) {
      logs.errors.push(String(msg));
    },
  });
  return makeLogger();
}

/**
 * Default Angular 21 workspace files merged when not overridden by caller.
 */
function buildDefaultWorkspaceFiles(projectName, buildOptions, serveOptions, testOptions, i18nConfig) {
  const defaultAngularJson = {
    $schema: './node_modules/@angular/cli/lib/config/schema.json',
    version: 1,
    newProjectRoot: 'projects',
    projects: {
      [projectName]: {
        projectType: 'application',
        root: '',
        sourceRoot: 'src',
        prefix: 'app',
        ...(i18nConfig ? { i18n: i18nConfig } : {}),
        architect: {
          build: {
            builder: '@ngrs/build:application',
            options: {
              outputPath: `dist/${projectName}`,
              index: 'src/index.html',
              browser: 'src/main.ts',
              polyfills: [],
              tsConfig: 'tsconfig.app.json',
              assets: [{ glob: '**/*', input: 'public' }],
              styles: ['src/styles.css'],
              scripts: [],
              optimization: false,
              sourceMap: false,
              outputHashing: 'none',
              ...buildOptions,
            },
            configurations: {
              production: {
                optimization: true,
                outputHashing: 'all',
              },
              development: {
                optimization: false,
                extractLicenses: false,
                sourceMap: true,
              },
            },
            defaultConfiguration: 'development',
          },
          serve: {
            builder: '@ngrs/build:dev-server',
            options: {
              buildTarget: `${projectName}:build:development`,
              port: 0,
              host: '127.0.0.1',
              ...serveOptions,
            },
          },
          'extract-i18n': {
            builder: '@ngrs/build:extract-i18n',
            options: {
              buildTarget: `${projectName}:build`,
            },
          },
          test: {
            builder: '@ngrs/build:unit-test',
            options: {
              tsConfig: 'tsconfig.spec.json',
              buildTarget: `${projectName}:build:development`,
              watch: false,
              ...testOptions,
            },
          },
        },
      },
    },
  };

  const defaultTsconfig = {
    compileOnSave: false,
    compilerOptions: {
      target: 'ES2022',
      module: 'ES2022',
      moduleResolution: 'bundler',
      experimentalDecorators: true,
      importHelpers: true,
      strict: true,
      skipLibCheck: true,
      isolatedModules: true,
    },
    angularCompilerOptions: {
      enableI18nLegacyMessageIdFormat: false,
      strictInjectionParameters: true,
      strictInputAccessModifiers: true,
      strictTemplates: true,
    },
  };

  const defaultTsconfigApp = {
    extends: './tsconfig.json',
    compilerOptions: {
      outDir: './out-tsc/app',
      types: [],
    },
    include: ['src/**/*.ts'],
    exclude: ['src/**/*.spec.ts'],
  };

  const defaultTsconfigSpec = {
    extends: './tsconfig.json',
    compilerOptions: {
      outDir: './out-tsc/spec',
      types: [],
    },
    include: ['src/**/*.ts'],
  };

  return {
    'package.json': JSON.stringify(
      {
        name: projectName,
        version: '0.0.0',
        private: true,
        type: 'module',
      },
      null,
      2,
    ),
    'angular.json': JSON.stringify(defaultAngularJson, null, 2),
    'tsconfig.json': JSON.stringify(defaultTsconfig, null, 2),
    'tsconfig.app.json': JSON.stringify(defaultTsconfigApp, null, 2),
    'tsconfig.spec.json': JSON.stringify(defaultTsconfigSpec, null, 2),
    'src/index.html':
      '<!doctype html><html lang="en"><head><meta charset="utf-8"><title>App</title><base href="/"></head><body><app-root></app-root></body></html>',
    'src/styles.css': 'body { margin: 0; }',
    'public/favicon.ico': 'ngrs-icon',
  };
}

/**
 * Creates a temporary Angular workspace, symlinks `benchmarks/node_modules` (unless `linkNodeModules: false`),
 * writes all files, invokes `fn(ws)`, and cleans up the directory afterwards.
 */
export async function withAngularWorkspace(files, optionsOrFn, maybeFn) {
  const options = typeof optionsOrFn === 'function' ? {} : optionsOrFn || {};
  const fn = typeof optionsOrFn === 'function' ? optionsOrFn : maybeFn;
  const projectName = options.projectName || 'app';
  const prefix = options.prefix || 'ngrs-submod-e2e-';
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), prefix));

  try {
    if (options.linkNodeModules !== false) {
      await symlinkBenchNodeModules(dir);
    }

    const defaults =
      options.bare === true
        ? {}
        : buildDefaultWorkspaceFiles(
            projectName,
            options.buildOptions || {},
            options.serveOptions || {},
            options.testOptions || {},
            options.i18n || null,
          );

    const merged = { ...defaults, ...files };
    for (const [relPath, content] of Object.entries(merged)) {
      if (content === null || content === undefined) continue;
      const absPath = path.join(dir, relPath);
      await fs.mkdir(path.dirname(absPath), { recursive: true });
      if (Buffer.isBuffer(content) || content instanceof Uint8Array) {
        await fs.writeFile(absPath, content);
      } else if (typeof content === 'object') {
        await fs.writeFile(absPath, JSON.stringify(content, null, 2));
      } else {
        await fs.writeFile(absPath, String(content));
      }
    }

    const ws = {
      dir,
      projectName,
      resolve: (...segments) => path.join(dir, ...segments),
      readText: (rel) => fs.readFile(path.join(dir, rel), 'utf8'),
      exists: (rel) => fsSync.existsSync(path.join(dir, rel)),
      writeText: async (rel, text) => {
        const p = path.join(dir, rel);
        await fs.mkdir(path.dirname(p), { recursive: true });
        await fs.writeFile(p, text);
      },
      listFiles: async (relDir = '') => {
        const base = path.join(dir, relDir);
        if (!fsSync.existsSync(base)) return [];
        const out = [];
        async function walk(cur) {
          const entries = await fs.readdir(cur, { withFileTypes: true });
          for (const e of entries) {
            const full = path.join(cur, e.name);
            if (e.isDirectory()) await walk(full);
            else out.push(path.relative(base, full).replace(/\\/g, '/'));
          }
        }
        await walk(base);
        return out.sort();
      },
    };

    return await fn(ws);
  } finally {
    await fs.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }).catch(() => {});
  }
}

/**
 * Runs `@ngrs/build:application` programmatically against `ws` and returns `{ result, logs, browserDir, serverDir }`.
 */
export async function runBuild(ws, optionOverrides = {}, targetOverrides = {}) {
  const logger = createCapturingLogger();
  const loaded = await loadWorkspace(ws.dir);
  const project = targetOverrides.project || ws.projectName;
  const configuration = targetOverrides.configuration;
  const context = createWorkspaceBuilderContext({
    workspaceRoot: ws.dir,
    workspace: loaded.workspace,
    target: {
      project,
      target: targetOverrides.target || 'build',
      ...(configuration ? { configuration } : {}),
    },
    builderName: '@ngrs/build:application',
    logger,
  });

  let result = null;
  try {
    for await (const output of buildApplication(optionOverrides, context)) {
      result = output;
      if (!optionOverrides.watch) break;
    }
  } finally {
    await context.runTeardowns();
  }

  const baseOut =
    typeof optionOverrides.outputPath === 'string'
      ? path.resolve(ws.dir, optionOverrides.outputPath)
      : typeof optionOverrides.outputPath?.base === 'string'
        ? path.resolve(ws.dir, optionOverrides.outputPath.base)
        : path.join(ws.dir, 'dist', project);

  return {
    result,
    logs: logger.logs,
    baseOut,
    browserDir: path.join(baseOut, 'browser'),
    serverDir: path.join(baseOut, 'server'),
  };
}

/**
 * Starts `@ngrs/build:dev-server` on an ephemeral port, runs `fn({ port, baseUrl, output, logs, nextRebuild })`,
 * and guarantees server shutdown.
 */
export async function withDevServer(ws, serveOverrides, fn) {
  const overrides = typeof serveOverrides === 'function' ? {} : serveOverrides || {};
  const callback = typeof serveOverrides === 'function' ? serveOverrides : fn;
  const logger = createCapturingLogger();
  const loaded = await loadWorkspace(ws.dir);
  const project = overrides._project || ws.projectName;
  const cleanOverrides = { port: 0, host: '127.0.0.1', ...overrides };
  delete cleanOverrides._project;

  const context = createWorkspaceBuilderContext({
    workspaceRoot: ws.dir,
    workspace: loaded.workspace,
    target: { project, target: 'serve' },
    builderName: '@ngrs/build:dev-server',
    logger,
  });

  const gen = serveApplication(cleanOverrides, context);
  try {
    const first = await gen.next();
    const output = first.value;
    const baseUrl = (output?.baseUrl || `http://127.0.0.1:${output?.port}`).replace(/\/$/, '');
    return await callback({
      port: output?.port,
      baseUrl,
      output,
      server: output?.server,
      logs: logger.logs,
      nextRebuild: async () => (await gen.next()).value,
    });
  } finally {
    await context.runTeardowns().catch(() => {});
    await gen.return?.().catch(() => {});
  }
}

/**
 * Runs `@ngrs/build:unit-test` programmatically against `ws`.
 */
export async function runUnitTest(ws, optionOverrides = {}, project = ws.projectName) {
  const logger = createCapturingLogger();
  const loaded = await loadWorkspace(ws.dir);
  const context = createWorkspaceBuilderContext({
    workspaceRoot: ws.dir,
    workspace: loaded.workspace,
    target: { project, target: 'test' },
    builderName: '@ngrs/build:unit-test',
    logger,
  });

  let result = null;
  try {
    for await (const out of executeUnitTestBuilder({ watch: false, ...optionOverrides }, context)) {
      result = out;
      break;
    }
  } finally {
    await context.runTeardowns();
  }
  return { result, logs: logger.logs };
}

/**
 * Runs `@ngrs/build:ng-packagr` library builder programmatically against `ws`.
 */
export async function runLibraryBuild(ws, optionOverrides = {}, project = ws.projectName) {
  const logger = createCapturingLogger();
  const loaded = await loadWorkspace(ws.dir);
  const context = createWorkspaceBuilderContext({
    workspaceRoot: ws.dir,
    workspace: loaded.workspace,
    target: { project, target: 'build' },
    builderName: '@ngrs/build:ng-packagr',
    logger,
  });

  let result = null;
  try {
    for await (const out of executeNgPackagrBuilder({ watch: false, ...optionOverrides }, context)) {
      result = out;
      break;
    }
  } finally {
    await context.runTeardowns();
  }
  return { result, logs: logger.logs };
}

/**
 * Runs `@ngrs/build:extract-i18n` programmatically against `ws`.
 */
export async function runExtractI18n(ws, optionOverrides = {}, project = ws.projectName) {
  const logger = createCapturingLogger();
  const loaded = await loadWorkspace(ws.dir);
  const context = createWorkspaceBuilderContext({
    workspaceRoot: ws.dir,
    workspace: loaded.workspace,
    target: { project, target: 'extract-i18n' },
    builderName: '@ngrs/build:extract-i18n',
    logger,
  });
  try {
    const result = await executeExtractI18nBuilder(optionOverrides, context);
    return { result, logs: logger.logs };
  } finally {
    await context.runTeardowns();
  }
}

/**
 * Spawns `ngrs-build.mjs` CLI in `ws.dir` and returns `{ status, stdout, stderr }`.
 */
export function runCli(wsOrDir, args = [], extraEnv = {}) {
  const cwd = typeof wsOrDir === 'string' ? wsOrDir : wsOrDir.dir;
  const res = spawnSync(process.execPath, [CLI_BIN, ...args], {
    cwd,
    encoding: 'utf8',
    env: { ...process.env, NO_COLOR: '1', ...extraEnv },
  });
  return {
    status: res.status ?? 1,
    stdout: res.stdout || '',
    stderr: res.stderr || '',
  };
}

/**
 * Executes an HTTP/HTTPS request and returns `{ status, headers, body }`.
 */
export function httpRequest(method, urlStr, headers = {}, bodyPayload = null) {
  return new Promise((resolve, reject) => {
    const parsed = new URL(urlStr);
    const transport = parsed.protocol === 'https:' ? https : http;
    const req = transport.request(
      parsed,
      {
        method,
        headers,
        rejectUnauthorized: false,
      },
      (res) => {
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('end', () => {
          resolve({
            status: res.statusCode || 0,
            headers: res.headers,
            body: Buffer.concat(chunks).toString('utf8'),
          });
        });
      },
    );
    req.on('error', reject);
    if (bodyPayload) req.write(bodyPayload);
    req.end();
  });
}

export function httpGet(urlStr, headers = {}) {
  return httpRequest('GET', urlStr, headers);
}

/**
 * Boots an emitted `dist/.../browser` Angular bundle inside an isolated Node worker subprocess
 * backed by `happy-dom`, executing real ESM chunks (`main.js`, lazy `@defer` / router chunks, polyfills)
 * and returning `{ html, text, title, errors, customData }`.
 *
 * Running inside a short-lived child `node -e` process avoids polluting global `window`/`document`
 * or `Zone` state across concurrent tests!
 */
export function bootBrowserBundleInHappyDom(browserDir, options = {}) {
  const indexHtmlPath = path.join(browserDir, options.indexFile || 'index.html');
  const routePath = options.routePath || '/';
  const waitMs = options.waitMs ?? 120;
  const preBootScript = options.preBootScript || '';
  const postBootScript = options.postBootScript || '';

  const runnerCode = `
    import fs from 'node:fs';
    import path from 'node:path';
    import { pathToFileURL } from 'node:url';
    import { Window } from ${JSON.stringify(pathToFileURL(path.join(REPO_ROOT, 'node_modules', 'happy-dom', 'lib', 'index.js')).href)};

    const browserDir = ${JSON.stringify(browserDir)};
    const indexHtmlPath = ${JSON.stringify(indexHtmlPath)};
    const html = fs.readFileSync(indexHtmlPath, 'utf8');
    const win = new Window({ url: 'http://localhost:4200' + ${JSON.stringify(routePath)} });
    win.document.write(html);

    const errors = [];
    const origError = console.error;
    console.error = (...args) => {
      errors.push(args.map((a) => (a && a.stack ? a.stack : String(a))).join(' '));
    };

    for (const key of [
      'window', 'document', 'navigator', 'location', 'history',
      'HTMLElement', 'Element', 'Node', 'Text', 'Comment', 'DocumentFragment',
      'Event', 'CustomEvent', 'MouseEvent', 'KeyboardEvent',
      'MutationObserver', 'customElements', 'CSSStyleSheet', 'DOMParser',
      'requestAnimationFrame', 'cancelAnimationFrame', 'getComputedStyle',
      'localStorage', 'sessionStorage',
    ]) {
      const val = key === 'window' ? win : win[key];
      if (val !== undefined) {
        try {
          Object.defineProperty(globalThis, key, { value: val, configurable: true, writable: true });
        } catch {}
      }
    }

    ${preBootScript}

    const scriptSrcs = [];
    for (const m of html.matchAll(/<script\\b[^>]*\\bsrc=["']([^"']+)["'][^>]*>/gi)) {
      scriptSrcs.push(m[1]);
    }

    for (const src of scriptSrcs) {
      const cleanRel = src.replace(/^(?:https?:\\/\\/[^/]+)?\\//, '').replace(/^\\.\\//, '');
      const absScript = path.existsSync?.(path.join(browserDir, cleanRel))
        ? path.join(browserDir, cleanRel)
        : fs.existsSync(path.join(browserDir, cleanRel))
          ? path.join(browserDir, cleanRel)
          : path.join(browserDir, path.basename(cleanRel));
      await import(pathToFileURL(absScript).href);
    }

    await new Promise((r) => setTimeout(r, ${waitMs}));
    let customData = null;
    ${postBootScript}

    console.error = origError;
    process.stdout.write('\\n__HAPPY_DOM_RESULT__' + JSON.stringify({
      html: win.document.body ? win.document.body.innerHTML : win.document.documentElement.outerHTML,
      headHtml: win.document.head ? win.document.head.innerHTML : '',
      text: win.document.body ? win.document.body.textContent : '',
      title: win.document.title || '',
      errors,
      customData,
    }) + '__END_HAPPY_DOM_RESULT__\\n');
    process.exit(0);
  `;

  const res = spawnSync(process.execPath, ['--input-type=module', '-e', runnerCode], {
    cwd: browserDir,
    encoding: 'utf8',
    timeout: 20000,
  });

  const combined = (res.stdout || '') + '\n' + (res.stderr || '');
  const match = /__HAPPY_DOM_RESULT__([\s\S]*?)__END_HAPPY_DOM_RESULT__/.exec(res.stdout || '');
  if (!match) {
    throw new Error(
      `Failed to boot browser bundle in happy-dom (status=${res.status}):\n${combined}`,
    );
  }
  return JSON.parse(match[1]);
}
