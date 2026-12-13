import fs from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { prepareBundlerTsconfig } from '@ngrs/vite';
import { getPackageConditions } from '../../resolve-conditions.mjs';
import { createAngularSsrManifestPlugin } from '../../ssr-manifest.mjs';
import { createAngularWebWorkerPlugin } from '../../web-worker.mjs';
import { toPosixPath } from '../../workspace.mjs';
import { resolvePolyfillImportSpecifier } from './bun-bundler.mjs';
import {
  isBundlingOptimizationDisabledByEnv,
  RESOLVED_ENTRY_ID,
  RESOLVED_POLYFILLS_ID,
  stripQueryAndHash,
  VIRTUAL_ENTRY_ID,
  VIRTUAL_POLYFILLS_ID,
} from './compiler-host.mjs';

const localRequire = createRequire(import.meta.url);
const {
  linkFile,
  linkFileAsync,
  linkFilesAsync,
  linkFileCachedAsync,
  linkFilesCachedAsync,
  detectWorkspaceCssVarNamespacing,
  purgeMemory,
} = localRequire('@ngrs/compiler');

const DIRECT_STATIC_ASSET_MODULE_TYPES = {
  '.png': 'asset',
  '.jpg': 'asset',
  '.jpeg': 'asset',
  '.gif': 'asset',
  '.svg': 'asset',
  '.webp': 'asset',
  '.avif': 'asset',
  '.ico': 'asset',
  '.woff': 'asset',
  '.woff2': 'asset',
  '.ttf': 'asset',
  '.eot': 'asset',
};

function buildRolldownModuleTypes(loaderOption) {
  if (!loaderOption || typeof loaderOption !== 'object') {
    return DIRECT_STATIC_ASSET_MODULE_TYPES;
  }
  const merged = { ...DIRECT_STATIC_ASSET_MODULE_TYPES };
  for (const [ext, mode] of Object.entries(loaderOption)) {
    merged[ext] = mode === 'file' ? 'asset' : mode;
  }
  return merged;
}

function buildDirectRolldownAliasRecord(appOptions) {
  const aliasRecord = {};
  let hasAliasEntries = false;
  for (const r of appOptions.fileReplacements || []) {
    const repAbs = path.resolve(appOptions.workspaceRoot, r.replace);
    if (/\.[cm]?tsx?$/i.test(repAbs) && !/\.d\.[cm]?ts$/i.test(repAbs)) {
      continue;
    }
    const withAbs = path.resolve(appOptions.workspaceRoot, r.with);
    aliasRecord[repAbs] = [withAbs];
    hasAliasEntries = true;
  }
  return hasAliasEntries ? aliasRecord : undefined;
}

/**
 * Coalesces concurrent Rolldown `transform()` calls into multi-core Rayon `linkFilesCachedAsync`
 * batches backed by `.angular/cache/ngrs-cache.bin` (including `wrapPureDecorators` in Rust!).
 */
const pendingDirectLinkerBatches = new Map();

function enqueueDirectLinkerRayon(cacheDir, filePath, source, opts) {
  const optsKey = `${cacheDir}|${opts?.sourceMapping ? 1 : 0}:${opts?.linkerJitMode ? 1 : 0}:${opts?.optimizeForBundling ? 1 : 0}:${opts?.wrapPureDecorators ? 1 : 0}:${opts?.enableCssVarNamespacing ? 1 : 0}`;
  let batch = pendingDirectLinkerBatches.get(optsKey);
  if (!batch) {
    batch = { cacheDir, opts, items: [] };
    pendingDirectLinkerBatches.set(optsKey, batch);
    queueMicrotask(() => {
      pendingDirectLinkerBatches.delete(optsKey);
      const items = batch.items;
      if (items.length === 1) {
        const single = items[0];
        const p =
          batch.cacheDir && typeof linkFileCachedAsync === 'function'
            ? linkFileCachedAsync(batch.cacheDir, single.path, single.content, batch.opts)
            : typeof linkFileAsync === 'function'
              ? linkFileAsync(single.path, single.content, batch.opts)
              : Promise.resolve(linkFile(single.path, single.content, batch.opts));
        p.then(single.resolve, single.reject);
        return;
      }
      const batchInputs = items.map((it) => ({ path: it.path, content: it.content }));
      const batchPromise =
        batch.cacheDir && typeof linkFilesCachedAsync === 'function'
          ? linkFilesCachedAsync(batch.cacheDir, batchInputs, batch.opts)
          : linkFilesAsync(
              items.map((it) => ({ path: it.path, content: it.content ?? '' })),
              batch.opts,
            );
      batchPromise.then(
        (results) => {
          for (let i = 0; i < items.length; i++) {
            items[i].resolve(results[i]);
          }
        },
        (err) => {
          for (const it of items) {
            it.reject(err);
          }
        },
      );
    });
  }
  return new Promise((resolve, reject) => {
    batch.items.push({ path: filePath, content: source, resolve, reject });
  });
}

function createDirectRolldownIvyLinkerPlugin({
  appOptions,
  linkerCacheDir,
  enableSourceMap,
  linkerJitMode,
  optimizeForBundling,
  enableCssVarNamespacing,
  recordDiagnostics,
  compilerErrors,
  timingStats,
}) {
  return {
    name: 'ngrs:ivy-linker',
    transform: {
      filter: {
        id: /\.[cm]?js(?:$|\?)/,
        code: /(?:ngDeclare|setClassMetadata|setClassDebugInfo|static\s+ɵ|InjectionToken|__decorate|\\u0275)/,
      },
      async handler(code, id) {
        if (id.startsWith('\0')) return null;
        const tLinkStart = timingStats ? performance.now() : 0;
        const cleanId = stripQueryAndHash(id);
        const posixId = toPosixPath(cleanId);
        if (!/\.[cm]?js$/.test(posixId)) return null;
        const isNodeModules = posixId.includes('/node_modules/');

        const wantLinkerSourceMap = isNodeModules
          ? Boolean(appOptions.sourceMap.vendor)
          : enableSourceMap;
        const linkOpts = {
          sourceMapping: wantLinkerSourceMap,
          linkerJitMode,
          unknownDeclarationVersionHandling: 'error',
          optimizeForBundling,
          wrapPureDecorators: Boolean(optimizeForBundling),
          enableCssVarNamespacing,
        };

        if (timingStats) {
          timingStats.calls += 1;
        }
        const result = await enqueueDirectLinkerRayon(
          isNodeModules ? linkerCacheDir : '',
          cleanId,
          code,
          linkOpts,
        );
        if (timingStats) {
          timingStats.totalMs += performance.now() - tLinkStart;
        }
        if (result.diagnostics?.length) {
          recordDiagnostics(result.diagnostics);
          if (result.diagnostics.some((d) => d.category === 'error')) {
            this.error(compilerErrors.join('\n') || 'Angular Ivy Linker failed.');
          }
        }
        if (!result.linked) {
          return null;
        }
        return {
          code: result.code,
          map: wantLinkerSourceMap && result.sourceMap ? result.sourceMap : null,
        };
      },
    },
  };
}

export async function executeDirectRolldownBrowserBuild({
  rolldownMod,
  appOptions,
  browserOutDir,
  entryInputs,
  externalPatterns,
  defineMap,
  browserBundlerOptions,
  resolvedTsconfig,
  readyCompilerPromise,
  deferTypecheckJoinToCaller = false,
  recordDiagnostics,
  compilerErrors,
}) {
  const enableSourceMap = Boolean(appOptions.sourceMap.scripts);
  const linkerJitMode = !appOptions.aot;
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && !linkerJitMode && !isBundlingOptimizationDisabledByEnv(),
  );
  const enableCssVarNamespacing = detectWorkspaceCssVarNamespacing(appOptions.workspaceRoot);
  const timingEnabled = process.env.NGRS_TIMING === '1';

  const { opened, emittedModuleMap, finishTypecheck, timing } = await readyCompilerPromise;
  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  let pendingDeferredTypecheck = !deferTypecheckJoinToCaller;
  const linkerTiming = timingEnabled ? { calls: 0, totalMs: 0 } : null;
  let tBuildStart = 0;
  let tBuildEnd = 0;
  let tRenderStart = 0;

  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport + polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') + '\n';
  const entryCode =
    (polyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  const aliasRecord = buildDirectRolldownAliasRecord(appOptions);
  const modeEnv = appOptions.optimization.scripts ? 'production' : 'development';
  const browserConditions = getPackageConditions({
    platform: 'browser',
    customConditions: appOptions.conditions,
    optimization: Boolean(appOptions.optimization.scripts),
  });

  const bundlerTsconfig = fs.existsSync(resolvedTsconfig)
    ? prepareBundlerTsconfig(resolvedTsconfig)
    : undefined;
  let bundle = null;
  try {
    bundle = await rolldownMod.rolldown({
      cwd: appOptions.workspaceRoot,
      input: entryInputs,
      platform: 'browser',
      tsconfig: bundlerTsconfig ?? false,
      external: externalPatterns.length > 0 ? externalPatterns : undefined,
      moduleTypes: buildRolldownModuleTypes(appOptions.loader),
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        symlinks: !appOptions.preserveSymlinks,
        tsconfigFilename: bundlerTsconfig,
        alias: aliasRecord,
        conditionNames: browserConditions,
        mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main'],
      },
      transform: {
        target: 'es2022',
        define: {
          ...defineMap,
          'process.env.NODE_ENV': JSON.stringify(modeEnv),
        },
      },
      plugins: [
        {
          name: 'ngrs:application-virtual-entry',
          resolveId: {
            filter: { id: /^\/@ngrs\/(?:polyfills|entry)\.js$/ },
            handler(source) {
              if (source === VIRTUAL_POLYFILLS_ID) return RESOLVED_POLYFILLS_ID;
              if (source === VIRTUAL_ENTRY_ID) return RESOLVED_ENTRY_ID;
              return null;
            },
          },
          load: {
            filter: { id: /^\0ngrs:(?:polyfills|entry)\.js$/ },
            handler(id) {
              if (id === RESOLVED_POLYFILLS_ID) return polyfillCode;
              if (id === RESOLVED_ENTRY_ID) return entryCode;
              return null;
            },
          },
        },
        createAngularWebWorkerPlugin({
          rolldownMod,
          workspaceRoot: appOptions.workspaceRoot,
          webWorkerTsConfig: appOptions.webWorkerTsConfig,
          tsconfigPath: appOptions.tsconfigPath,
          minify: Boolean(appOptions.optimization.scripts),
          sourceMap: enableSourceMap,
          outputHashing: appOptions.outputHashing,
          define: defineMap,
        }),
        {
          name: 'ngrs:angular-compiler',
          load: {
            filter: {
              id: {
                include: /\.[cm]?tsx?(?:$|\?)/,
                exclude: [/[\\/]node_modules[\\/]/, /\.d\.[cm]?ts$/],
              },
            },
            handler(id) {
              if (id.startsWith('\0')) return null;
              const cleanId = stripQueryAndHash(id);
              const posixId = toPosixPath(cleanId);
              if (posixId.includes('/node_modules/') || /\.d\.[cm]?ts$/.test(posixId)) {
                return null;
              }
              const mod =
                emittedModuleMap?.get(posixId) ??
                emittedModuleMap?.get(cleanId) ??
                opened.getEmittedModule(cleanId);
              if (!mod) return null;
              if (!enableSourceMap || !mod.map) {
                return { code: mod.code, map: null };
              }
              return { code: mod.code, map: mod.map };
            },
          },
          buildStart() {
            if (timingEnabled) tBuildStart = performance.now();
          },
          buildEnd() {
            if (timingEnabled) tBuildEnd = performance.now();
          },
          renderStart() {
            if (timingEnabled) tRenderStart = performance.now();
          },
          async generateBundle() {
            if (pendingDeferredTypecheck) {
              pendingDeferredTypecheck = false;
              const tTcWaitStart = timingEnabled ? performance.now() : 0;
              const diags = await finishTypecheck();
              if (timingEnabled) {
                const tNow = performance.now();
                console.error(
                  `[ngrs:timing:build] open=${Math.round(timing.tOpenDone - timing.t0)}ms fallbackSass=${Math.round(timing.tFallbackDone - timing.tOpenDone)}ms(${timing.fallbackCount}) rolldownScan=${Math.round(tBuildEnd - tBuildStart)}ms ivyLinker=${Math.round(linkerTiming.totalMs)}ms(calls=${linkerTiming.calls}) rolldownRenderMinify=${Math.round(tTcWaitStart - tRenderStart)}ms typecheckTailWait=${Math.round(tNow - tTcWaitStart)}ms rss=${Math.round(process.memoryUsage().rss / 1048576)}MiB`,
                );
              }
              if (typeof purgeMemory === 'function') {
                purgeMemory();
              }
              recordDiagnostics(diags);
              if (compilerErrors.length > 0) {
                this.error(compilerErrors.join('\n'));
              }
            }
          },
        },
        createDirectRolldownIvyLinkerPlugin({
          appOptions,
          linkerCacheDir,
          enableSourceMap,
          linkerJitMode,
          optimizeForBundling,
          enableCssVarNamespacing,
          recordDiagnostics,
          compilerErrors,
          timingStats: linkerTiming,
        }),
      ],
    });

    return await bundle.write({
      dir: browserOutDir,
      format: 'es',
      minify: Boolean(appOptions.optimization.scripts),
      sourcemap: appOptions.sourceMap.scripts
        ? appOptions.sourceMap.hidden
          ? 'hidden'
          : true
        : false,
      entryFileNames: browserBundlerOptions.output.entryFileNames,
      chunkFileNames: browserBundlerOptions.output.chunkFileNames,
      assetFileNames: browserBundlerOptions.output.assetFileNames,
    });
  } finally {
    if (bundle) {
      await bundle.close().catch(() => {});
    }
    if (pendingDeferredTypecheck) {
      pendingDeferredTypecheck = false;
      await finishTypecheck().catch(() => {});
    }
  }
}

export async function executeDirectRolldownServerBuild({
  rolldownMod,
  appOptions,
  serverOutDir,
  serverInputs,
  externalPatterns,
  defineMap,
  resolvedTsconfig,
  readyCompilerPromise,
  recordDiagnostics,
  compilerErrors,
}) {
  const enableSourceMap = Boolean(appOptions.sourceMap.scripts);
  const linkerJitMode = !appOptions.aot;
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && !linkerJitMode && !isBundlingOptimizationDisabledByEnv(),
  );
  const enableCssVarNamespacing = detectWorkspaceCssVarNamespacing(appOptions.workspaceRoot);
  const { opened, emittedModuleMap } = await readyCompilerPromise;
  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const aliasRecord = buildDirectRolldownAliasRecord(appOptions);
  const modeEnv = appOptions.optimization.scripts ? 'production' : 'development';
  const isNeutralServer =
    typeof appOptions.ssr === 'object' &&
    appOptions.ssr !== null &&
    appOptions.ssr.platform === 'neutral';
  const serverConditions = getPackageConditions({
    platform: isNeutralServer ? undefined : 'node',
    customConditions: appOptions.conditions,
    optimization: Boolean(appOptions.optimization.scripts),
  });
  const bundlerTsconfig = fs.existsSync(resolvedTsconfig)
    ? prepareBundlerTsconfig(resolvedTsconfig)
    : undefined;
  const serverExternal = [/^express(?:$|\/)/, /^fsevents(?:$|\/)/, ...externalPatterns];

  await mkdir(serverOutDir, { recursive: true });
  let bundle = null;
  try {
    bundle = await rolldownMod.rolldown({
      cwd: appOptions.workspaceRoot,
      input: serverInputs,
      platform: 'node',
      tsconfig: bundlerTsconfig ?? false,
      external: serverExternal,
      moduleTypes: buildRolldownModuleTypes(appOptions.loader),
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        symlinks: !appOptions.preserveSymlinks,
        tsconfigFilename: bundlerTsconfig,
        alias: aliasRecord,
        conditionNames: serverConditions,
        mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'main'],
      },
      transform: {
        target: 'es2022',
        define: {
          ...defineMap,
          ngServerMode: 'true',
          'process.env.NODE_ENV': JSON.stringify(modeEnv),
        },
      },
      plugins: [
        createAngularSsrManifestPlugin({
          serverEntry: appOptions.ssrEntry || appOptions.serverEntry,
          mainServerEntry: appOptions.serverEntry,
          hasAngularSsr: fs.existsSync(
            path.join(appOptions.workspaceRoot, 'node_modules/@angular/ssr'),
          ),
        }),
        {
          name: 'ngrs:angular-compiler-ssr',
          load: {
            filter: {
              id: {
                include: /\.[cm]?tsx?(?:$|\?)/,
                exclude: [/[\\/]node_modules[\\/]/, /\.d\.[cm]?ts$/],
              },
            },
            handler(id) {
              if (id.startsWith('\0')) return null;
              const cleanId = stripQueryAndHash(id);
              const posixId = toPosixPath(cleanId);
              if (posixId.includes('/node_modules/') || /\.d\.[cm]?ts$/.test(posixId)) {
                return null;
              }
              const mod =
                emittedModuleMap?.get(posixId) ??
                emittedModuleMap?.get(cleanId) ??
                opened.getEmittedModule(cleanId);
              if (!mod) return null;
              if (!enableSourceMap || !mod.map) {
                return { code: mod.code, map: null };
              }
              return { code: mod.code, map: mod.map };
            },
          },
        },
        createDirectRolldownIvyLinkerPlugin({
          appOptions,
          linkerCacheDir,
          enableSourceMap,
          linkerJitMode,
          optimizeForBundling,
          enableCssVarNamespacing,
          recordDiagnostics,
          compilerErrors,
          timingStats: null,
        }),
      ],
    });

    return await bundle.write({
      dir: serverOutDir,
      format: 'es',
      minify: false,
      sourcemap: appOptions.sourceMap.scripts
        ? appOptions.sourceMap.hidden
          ? 'hidden'
          : true
        : false,
      entryFileNames: '[name].mjs',
      chunkFileNames: 'chunk-[hash].mjs',
      assetFileNames: `${appOptions.outputOptions.media}/[name]-[hash][extname]`,
    });
  } finally {
    if (bundle) {
      await bundle.close().catch(() => {});
    }
  }
}
