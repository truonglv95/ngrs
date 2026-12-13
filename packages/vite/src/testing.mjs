import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { angular } from './index.mjs';
import {
  installTurboCompilerFacade,
  installTurboTestBed,
  shallowComponent,
} from './turbo-testbed.mjs';

export { installTurboCompilerFacade, installTurboTestBed, shallowComponent };

const TURBO_TESTBED_MOD_PATH = fileURLToPath(new URL('./turbo-testbed.mjs', import.meta.url)).replace(
  /\\/g,
  '/',
);

export const VIRTUAL_INIT_COMPILER_FILE = '__ngrs_init_compiler__.mjs';
export const VIRTUAL_INIT_TESTBED_FILE = '__ngrs_init_testbed__.mjs';
export const VIRTUAL_MOCK_PATCH_FILE = '__ngrs_vitest_mock_patch__.mjs';

function toPosixPath(p) {
  return p.replace(/\\/g, '/');
}

function tryResolveFromDirs(specifier, dirs) {
  for (const dir of dirs) {
    try {
      const req = createRequire(path.join(dir, 'package.json'));
      return toPosixPath(req.resolve(specifier));
    } catch {
      // Try next directory
    }
  }
  return null;
}

function readDeclaredDomEnvFromPackageJson(dirs) {
  for (const dir of dirs) {
    try {
      const pkgPath = path.join(dir, 'package.json');
      if (!fs.existsSync(pkgPath)) {
        continue;
      }
      const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
      const hasHappy = Boolean(
        (pkg?.devDependencies && 'happy-dom' in pkg.devDependencies) ||
          (pkg?.dependencies && 'happy-dom' in pkg.dependencies),
      );
      const hasJsdom = Boolean(
        (pkg?.devDependencies && 'jsdom' in pkg.devDependencies) ||
          (pkg?.dependencies && 'jsdom' in pkg.dependencies),
      );
      if (hasJsdom && !hasHappy) {
        return 'jsdom';
      }
      if (hasHappy && !hasJsdom) {
        return 'happy-dom';
      }
    } catch {
      // Ignore unreadable or malformed package.json
    }
  }
  return null;
}

export function detectDefaultTestEnvironment(searchDirs) {
  const hasHappy = Boolean(tryResolveFromDirs('happy-dom', searchDirs));
  const hasJsdom = Boolean(tryResolveFromDirs('jsdom', searchDirs));
  const declared = readDeclaredDomEnvFromPackageJson(searchDirs);
  if (declared === 'jsdom' && hasJsdom) {
    return 'jsdom';
  }
  if (declared === 'happy-dom' && hasHappy) {
    return 'happy-dom';
  }
  if (hasHappy) {
    return 'happy-dom';
  }
  if (hasJsdom) {
    return 'jsdom';
  }
  return 'happy-dom';
}

function createVitestMockPatchCode() {
  // Relative `vi.mock('./x')` / `vi.doMock('../x')` are supported: Vitest hoists them on the
  // JavaScript that `@ngrs/vite` emits, so no rejection patch is installed.
  return `\
const ANGULAR_VITEST_MOCK_PATCH = Symbol.for('@angular/cli/vitest-mock-patch');
globalThis[ANGULAR_VITEST_MOCK_PATCH] = true;
`;
}

export function resolveVitestScratchCacheDir(workspaceRoot, subPath = '') {
  const nmDir = path.join(workspaceRoot, 'node_modules');
  let baseDir;
  if (fs.existsSync(nmDir)) {
    baseDir = path.join(nmDir, '.vite', 'ngrs-vitest');
  } else {
    const wsHash = createHash('sha1').update(workspaceRoot).digest('hex').slice(0, 12);
    baseDir = path.join(os.tmpdir(), `ngrs-vitest-${wsHash}`);
  }
  return subPath ? path.join(baseDir, subPath) : baseDir;
}

function ensureSpecTsconfig(rootDir, workspaceRoot, explicitTsconfig) {
  if (explicitTsconfig) {
    return path.resolve(workspaceRoot, explicitTsconfig);
  }
  const projectSpec = path.resolve(rootDir, 'tsconfig.spec.json');
  if (fs.existsSync(projectSpec)) {
    return projectSpec;
  }
  const wsSpec = path.resolve(workspaceRoot, 'tsconfig.spec.json');
  if (fs.existsSync(wsSpec)) {
    return wsSpec;
  }

  // Synthesize a spec tsconfig outside `.angular/cache` (keeping `.angular/cache` strictly for
  // `ngrs-cache.bin`) if only `tsconfig.app.json` / `tsconfig.json` exists so `*.spec.ts` &
  // `*.test.ts` are always part of the Rust program!
  const baseCandidates = [
    path.resolve(rootDir, 'tsconfig.json'),
    path.resolve(rootDir, 'tsconfig.app.json'),
    path.resolve(workspaceRoot, 'tsconfig.base.json'),
    path.resolve(workspaceRoot, 'tsconfig.json'),
  ];
  const baseTsconfig = baseCandidates.find((p) => fs.existsSync(p));
  if (!baseTsconfig) {
    return path.resolve(rootDir, 'tsconfig.json');
  }

  const cacheDir = resolveVitestScratchCacheDir(workspaceRoot, 'tsconfig');
  fs.mkdirSync(cacheDir, { recursive: true });
  const generatedPath = path.join(
    cacheDir,
    `tsconfig.spec.${path.basename(rootDir) || 'root'}.json`,
  );
  const relExtends = toPosixPath(path.relative(cacheDir, baseTsconfig));
  const relRoot = toPosixPath(path.relative(cacheDir, rootDir)) || '.';
  const generatedJson = {
    extends: relExtends.startsWith('.') ? relExtends : `./${relExtends}`,
    compilerOptions: {
      outDir: './out-tsc/spec',
    },
    files: [],
    include: [
      `${relRoot}/**/*.d.ts`,
      `${relRoot}/**/*.spec.ts`,
      `${relRoot}/**/*.test.ts`,
    ],
  };
  fs.writeFileSync(generatedPath, JSON.stringify(generatedJson, null, 2) + '\n', 'utf8');
  return generatedPath;
}

function createInitCompilerCode(
  polyfills,
  searchDirs,
  { projectRoot, workspaceRoot, eagerCompiler = false } = {},
) {
  const lines = [];
  for (const spec of polyfills) {
    const localCandidate = path.resolve(searchDirs[0], spec);
    if (fs.existsSync(localCandidate) && fs.statSync(localCandidate).isFile()) {
      lines.push(`import ${JSON.stringify(toPosixPath(localCandidate))};`);
    } else {
      const resolved = tryResolveFromDirs(spec, searchDirs) || spec;
      lines.push(`import ${JSON.stringify(resolved)};`);
    }
  }
  if (eagerCompiler) {
    lines.push(`import '@angular/compiler';`);
  }
  lines.push(`import { installTurboCompilerFacade } from ${JSON.stringify(TURBO_TESTBED_MOD_PATH)};`);
  const facadeSearchDirs = [projectRoot, workspaceRoot]
    .filter(Boolean)
    .map((d) => toPosixPath(d));
  const uniqueFacadeDirs = [...new Set(facadeSearchDirs)];
  const facadeArg =
    uniqueFacadeDirs.length > 0
      ? `{ resolveFrom: ${JSON.stringify(uniqueFacadeDirs[0])}, searchDirs: ${JSON.stringify(uniqueFacadeDirs)} }`
      : '';
  lines.push(`installTurboCompilerFacade(${facadeArg});`);
  return lines.join('\n') + '\n';
}

function createInitTestBedCode({ providersFile, teardown = true, hasLocalize = false }) {
  const providersStmt = providersFile
    ? `import providers from ${JSON.stringify(toPosixPath(providersFile))};`
    : `const providers = [];`;

  return `\
${hasLocalize ? "import '@angular/localize/init';\n" : ''}\
import * as i0 from '@angular/core';
import { getTestBed, ɵgetCleanupHook as getCleanupHook, TestComponentRenderer } from '@angular/core/testing';
import { BrowserTestingModule, platformBrowserTesting } from '@angular/platform-browser/testing';
import { ɵgetDOM } from '@angular/common';
import { afterEach, beforeAll, beforeEach } from 'vitest';
import { installTurboTestBed } from ${JSON.stringify(TURBO_TESTBED_MOD_PATH)};
${providersStmt}

const ANGULAR_TESTBED_SETUP = Symbol.for('@angular/cli/testbed-setup');
if (globalThis[ANGULAR_TESTBED_SETUP]) {
  try {
    getTestBed().resetTestingModule();
  } catch {
    // Ignore if TestBed is not yet active
  }
}

if (typeof beforeAll === 'function') {
  beforeAll(() => {
    try {
      i0.ɵflushModuleScopingQueueAsMuchAsPossible?.();
    } catch {}
  });
}
beforeEach(getCleanupHook(false));
afterEach(getCleanupHook(true));

class DynamicDOMTestComponentRenderer extends TestComponentRenderer {
  insertRootElement(rootElId, tagName = 'div') {
    this.removeAllRootElements();
    const dom = ɵgetDOM();
    const doc = dom.getDefaultDocument();
    if (doc && doc.body) {
      const rootElement = doc.createElement(tagName);
      rootElement.setAttribute('id', rootElId);
      doc.body.appendChild(rootElement);
    }
  }

  removeAllRootElements() {
    const dom = ɵgetDOM();
    const doc = dom.getDefaultDocument();
    if (doc && typeof doc.querySelectorAll === 'function') {
      const oldRoots = doc.querySelectorAll('[id^=root]');
      for (let i = 0; i < oldRoots.length; i++) {
        dom.remove(oldRoots[i]);
      }
    }
  }
}

if (!globalThis[ANGULAR_TESTBED_SETUP]) {
  globalThis[ANGULAR_TESTBED_SETUP] = true;

  class NgrsTestProvidersModule {}
  NgrsTestProvidersModule.ɵfac = function NgrsTestProvidersModule_Factory(t) {
    return new (t || NgrsTestProvidersModule)();
  };
  NgrsTestProvidersModule.ɵmod = i0.ɵɵdefineNgModule({ type: NgrsTestProvidersModule });
  NgrsTestProvidersModule.ɵinj = i0.ɵɵdefineInjector({
    providers: [
      ...(typeof Zone !== 'undefined' && typeof i0.provideZoneChangeDetection === 'function'
        ? [i0.provideZoneChangeDetection()]
        : []),
      ...(Array.isArray(providers) ? providers : []),
      { provide: TestComponentRenderer, useClass: DynamicDOMTestComponentRenderer },
    ],
  });

  const testBed = getTestBed();
  const ngrsInitOptions = {
    errorOnUnknownElements: true,
    errorOnUnknownProperties: true,
    ${teardown === false ? 'teardown: { destroyAfterEach: false },' : ''}
  };
  const originalInit = testBed.initTestEnvironment.bind(testBed);
  originalInit(
    [BrowserTestingModule, NgrsTestProvidersModule],
    platformBrowserTesting(),
    ngrsInitOptions,
  );
  if (typeof installTurboTestBed === 'function') {
    installTurboTestBed({ ngCore: i0, coreTesting: { getTestBed } });
  }

  // User \`setupFiles\` (e.g. src/test-setup.ts) commonly call \`initTestEnvironment\` again, which
  // would throw NG0400 / "Cannot set base providers because it has already been called".
  // Make repeated calls cooperative: reset, then re-init while keeping ngrs providers.
  testBed.initTestEnvironment = (ngModule, platform, options) => {
    try {
      testBed.resetTestEnvironment();
    } catch {
      // Ignore if nothing to reset
    }
    const modules = Array.isArray(ngModule) ? [...ngModule] : [ngModule];
    if (!modules.includes(NgrsTestProvidersModule)) {
      modules.push(NgrsTestProvidersModule);
    }
    const res = originalInit(modules, platform, { ...ngrsInitOptions, ...(options || {}) });
    if (typeof installTurboTestBed === 'function') {
      installTurboTestBed({ ngCore: i0, coreTesting: { getTestBed } });
    }
    return res;
  };
}
`;
}

/**
 * First-class Vitest plugin for Angular (`@ngrs/vite/testing`).
 * Configures Angular `TestBed` (`BrowserTestingModule` + `happy-dom` + zoneless / `zone.js/testing`),
 * compiles `*.spec.ts` + components/templates/SCSS via native Rust `NgrsProgram`, and links
 * all Partial-Ivy `node_modules` packages via native Rust Ivy Linker.
 *
 * @param {import('./testing.js').AngularTestingPluginOptions} [options]
 * @returns {import('vite').Plugin[]}
 */
export function angularTesting(options = {}) {
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const projectRoot = path.resolve(workspaceRoot, options.projectRoot || '.');
  const searchDirs = [projectRoot, workspaceRoot, process.cwd()];

  let rawPolyfills = Array.isArray(options.polyfills) ? [...options.polyfills] : [];
  if (rawPolyfills.includes('zone.js') && !rawPolyfills.includes('zone.js/testing')) {
    rawPolyfills.push('zone.js/testing');
  }

  const hasLocalize = Boolean(tryResolveFromDirs('@angular/localize/init', searchDirs));
  const resolvedProvidersFile = options.providersFile
    ? path.resolve(workspaceRoot, options.providersFile)
    : undefined;
  const resolvedTsconfig = ensureSpecTsconfig(projectRoot, workspaceRoot, options.tsconfig);

  let eagerBrowserCompiler = Boolean(options.browsers?.length || options.jit);
  const getInitCompilerCode = () =>
    createInitCompilerCode(rawPolyfills, searchDirs, {
      projectRoot,
      workspaceRoot,
      eagerCompiler: eagerBrowserCompiler,
    });
  const mockPatchCode = createVitestMockPatchCode();
  const initTestBedCode = createInitTestBedCode({
    providersFile: resolvedProvidersFile,
    teardown: options.teardown ?? true,
    hasLocalize,
  });

  // Use non-`\0` POSIX paths anchored at `projectRoot` so Vitest's `evaluatedModules.getModuleById(filepath)`
  // invalidates and re-evaluates setup files before EVERY spec file when `isolate: false` is active!
  const resolvedInitCompilerId = toPosixPath(path.resolve(projectRoot, VIRTUAL_INIT_COMPILER_FILE));
  const resolvedMockPatchId = toPosixPath(path.resolve(projectRoot, VIRTUAL_MOCK_PATCH_FILE));
  const resolvedInitTestBedId = toPosixPath(path.resolve(projectRoot, VIRTUAL_INIT_TESTBED_FILE));

  /** @type {any} */
  let activeCompiler = null;

  /** @type {import('vite').Plugin} */
  const setupPlugin = {
    name: 'ngrs:vitest-setup',
    enforce: 'pre',

    config(userConfig) {
      const existingTest = userConfig?.test || {};
      const isBrowserMode = Boolean(existingTest?.browser?.enabled || options.browsers?.length);
      if (isBrowserMode) {
        eagerBrowserCompiler = true;
      }
      const userSetupRaw = existingTest.setupFiles;
      const userSetupList = Array.isArray(userSetupRaw)
        ? userSetupRaw
        : typeof userSetupRaw === 'string'
          ? [userSetupRaw]
          : [];
      const extraSetup = (options.setupFiles || []).map((f) =>
        toPosixPath(path.resolve(workspaceRoot, f)),
      );

      const mergedSetup =
        options.initTestBed === false
          ? [resolvedMockPatchId, ...extraSetup, ...userSetupList]
          : [
              resolvedInitCompilerId,
              resolvedMockPatchId,
              resolvedInitTestBedId,
              ...extraSetup,
              ...userSetupList,
            ];

      // Match `@angular/build:unit-test`: default `isolate: false` so `happy-dom`/`jsdom`, `zone.js`,
      // `@angular/core`, and `TestBed.initTestEnvironment()` run once per worker thread instead of N times.
      const effectiveIsolate = existingTest.isolate ?? options.isolate ?? false;
      const effectivePool =
        !isBrowserMode && !existingTest.pool && !options.pool
          ? 'threads'
          : existingTest.pool ?? options.pool;

      let computedMaxWorkers = existingTest.maxWorkers ?? options.maxWorkers;
      if (
        !isBrowserMode &&
        computedMaxWorkers === undefined &&
        existingTest.minWorkers === undefined &&
        typeof options.discoveredSpecCount === 'number' &&
        options.discoveredSpecCount > 0
      ) {
        const availCpus = typeof os.availableParallelism === 'function' ? os.availableParallelism() : 4;
        if (!effectiveIsolate) {
          const cpuCap = Math.max(1, Math.min(8, Math.floor(availCpus * 0.75)));
          computedMaxWorkers = Math.max(
            1,
            Math.min(cpuCap, Math.ceil(options.discoveredSpecCount / 20)),
          );
        } else {
          computedMaxWorkers = Math.max(1, Math.min(availCpus, options.discoveredSpecCount));
        }
      }

      return {
        ...(!isBrowserMode
          ? {
              optimizeDeps: {
                noDiscovery: true,
                include: [],
              },
            }
          : {}),
        resolve: {
          mainFields: ['es2020', 'module', 'main'],
        },
        test: {
          globals: existingTest.globals ?? true,
          isolate: effectiveIsolate,
          ...(effectivePool ? { pool: effectivePool } : {}),
          ...(computedMaxWorkers !== undefined ? { maxWorkers: computedMaxWorkers } : {}),
          environment:
            existingTest.environment ??
            options.environment ??
            detectDefaultTestEnvironment(searchDirs),
          fsModuleCache: existingTest.fsModuleCache ?? true,
          fsModuleCachePath:
            existingTest.fsModuleCachePath ??
            resolveVitestScratchCacheDir(workspaceRoot, 'module-cache'),
          sequence: {
            ...(existingTest.sequence || {}),
            setupFiles: 'list',
          },
          setupFiles: mergedSetup,
          ...(options.include ? { include: options.include } : {}),
          ...(options.exclude ? { exclude: options.exclude } : {}),
        },
      };
    },

    configResolved: {
      order: 'post',
      handler(config) {
        if (config.test?.watch === false && config.server) {
          config.server.watch = null;
        }
      },
    },

    configureVitest(context) {
      const defineCacheKeyGenerator =
        context?.defineCacheKeyGenerator ?? context?.experimental_defineCacheKeyGenerator;
      defineCacheKeyGenerator?.(({ id }) => {
        if (!activeCompiler || !id || id.startsWith('\0')) {
          return undefined;
        }
        const cleanId = id.split('?')[0].split('#')[0];
        const posixId = toPosixPath(cleanId);
        if (
          posixId.includes('/node_modules/') ||
          /\.d\.[cm]?ts$/i.test(posixId) ||
          !/\.[cm]?tsx?$/i.test(posixId)
        ) {
          return undefined;
        }
        if (typeof activeCompiler.getEmittedJsFingerprint === 'function') {
          const fp = activeCompiler.getEmittedJsFingerprint(cleanId);
          if (typeof fp === 'string') {
            return fp;
          }
        }
        const emittedJs = activeCompiler.getEmittedJs?.(cleanId);
        if (typeof emittedJs !== 'string') {
          return undefined;
        }
        return createHash('sha1').update(emittedJs).digest('hex');
      });
    },

    resolveId(id) {
      const clean = toPosixPath(id.split('?')[0]);
      if (
        clean === resolvedInitCompilerId ||
        clean === VIRTUAL_INIT_COMPILER_FILE ||
        clean.endsWith(`/${VIRTUAL_INIT_COMPILER_FILE}`)
      ) {
        return resolvedInitCompilerId;
      }
      if (
        clean === resolvedMockPatchId ||
        clean === VIRTUAL_MOCK_PATCH_FILE ||
        clean.endsWith(`/${VIRTUAL_MOCK_PATCH_FILE}`)
      ) {
        return resolvedMockPatchId;
      }
      if (
        clean === resolvedInitTestBedId ||
        clean === VIRTUAL_INIT_TESTBED_FILE ||
        clean.endsWith(`/${VIRTUAL_INIT_TESTBED_FILE}`)
      ) {
        return resolvedInitTestBedId;
      }
      return null;
    },

    load(id) {
      const clean = toPosixPath(id.split('?')[0]);
      if (
        clean === resolvedInitCompilerId ||
        clean === VIRTUAL_INIT_COMPILER_FILE ||
        clean.endsWith(`/${VIRTUAL_INIT_COMPILER_FILE}`)
      ) {
        return getInitCompilerCode();
      }
      if (
        clean === resolvedMockPatchId ||
        clean === VIRTUAL_MOCK_PATCH_FILE ||
        clean.endsWith(`/${VIRTUAL_MOCK_PATCH_FILE}`)
      ) {
        return mockPatchCode;
      }
      if (
        clean === resolvedInitTestBedId ||
        clean === VIRTUAL_INIT_TESTBED_FILE ||
        clean.endsWith(`/${VIRTUAL_INIT_TESTBED_FILE}`)
      ) {
        return initTestBedCode;
      }
      return null;
    },
  };

  const customConditions = Array.isArray(options.conditions)
    ? options.conditions.filter((c) => typeof c === 'string')
    : undefined;
  const buildTestConditions = (platform) => {
    const conds = ['es2015', 'es2020'];
    if (platform) conds.push(platform);
    if (customConditions) {
      conds.push(...customConditions);
    } else {
      conds.push('module', 'development');
    }
    return conds;
  };

  const packageConditionsPlugin = {
    name: 'ngrs:vitest-package-conditions',
    enforce: 'post',
    config: {
      order: 'post',
      handler(config) {
        const isBrowserMode = Boolean(
          (Array.isArray(options.browsers) && options.browsers.length > 0) ||
            config?.test?.browser?.enabled,
        );
        config.resolve ??= {};
        config.resolve.conditions = buildTestConditions(isBrowserMode ? 'browser' : 'node');

        config.environments ??= {};
        const ssr = (config.environments.ssr ??= {});
        ssr.resolve ??= {};
        ssr.resolve.conditions = buildTestConditions('node');
      },
    },
  };

  const userOnCompilerReady = options.onCompilerReady;

  return [
    setupPlugin,
    ...angular({
      ...options,
      tsconfig: resolvedTsconfig,
      workspaceRoot,
      test: true,
      hmr: false,
      deferTypecheck: options.deferTypecheck ?? true,
      linkerSourceMap: false,
      supportTestBed: true,
      supportJitMode: true,
      onCompilerReady(compilerInstance) {
        activeCompiler = compilerInstance;
        userOnCompilerReady?.(compilerInstance);
      },
    }),
    packageConditionsPlugin,
  ];
}

export default angularTesting;
