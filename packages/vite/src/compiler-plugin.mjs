import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import * as viteNamespace from 'vite';
import {
  discoverLocalLinkedPackages,
  loadTsconfigPathMappings,
  resolveViaTsconfigPaths,
} from './bundler-tsconfig.mjs';
import {
  discoverPartialIvySsrNoExternal,
  loadEmittedModuleFromCompiler,
  resolveDefaultTsconfig,
} from './hmr-utils.mjs';
import {
  DTS_FILE_RE,
  processHotUpdate,
  supportsEnvironmentHotUpdate,
  syncOnDiskChangesForTs,
  TS_FILE_RE,
} from './hot-update.mjs';
import {
  getQueryString,
  installNativeViteSassInterceptor,
  SASS_FILE_RE,
  stripQueryAndHash,
  toPosixPath,
} from './sass-interceptor.mjs';
import { createCompilerPluginState } from './style-snapshot-state.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');
const { NgrsProgram } = napi;

const VITE_SPECIAL_QUERY_RE = /(?:^|&)(?:raw|url|worker|sharedworker|inline|commonjs-proxy)(?:&|=|$)/;
const ANGULAR_HMR_COMPONENT_PATH = '/@ng/component';

/**
 * Plugin 1: `ngrs:angular-compiler`
 *
 * Stateful incremental Angular TypeScript + Ivy template/style compiler backed by
 * `NgrsProgram` (`@ngrs/compiler`).
 *
 * @param {import('./index.js').AngularVitePluginOptions} [options]
 * @returns {import('vite').Plugin}
 */
export function angularCompilerPlugin(options = {}) {
  const state = createCompilerPluginState(options);

  const initialIsTestMode = Boolean(options.test || process.env.VITEST);
  const initialTsconfigCandidate = resolveDefaultTsconfig(
    state.workspaceRoot,
    options.tsconfig,
    initialIsTestMode,
  );
  const initialMappings = options._skipBuildTransform
    ? loadTsconfigPathMappings(initialTsconfigCandidate)
    : null;
  const initialSkipResolveId =
    Boolean(options._skipBuildTransform) &&
    initialMappings !== null &&
    initialMappings.length === 0;

  function resolveIncludePaths(rootDir, viteConfig) {
    const preOpts = viteConfig?.css?.preprocessorOptions;
    const rawPaths = [
      ...(options.stylePreprocessorOptions?.includePaths || []),
      ...(Array.isArray(preOpts?.scss?.loadPaths) ? preOpts.scss.loadPaths : []),
      ...(Array.isArray(preOpts?.scss?.includePaths) ? preOpts.scss.includePaths : []),
      ...(Array.isArray(preOpts?.sass?.loadPaths) ? preOpts.sass.loadPaths : []),
      ...(Array.isArray(preOpts?.sass?.includePaths) ? preOpts.sass.includePaths : []),
    ];
    const seen = new Set();
    const out = [];
    for (const p of rawPaths) {
      if (typeof p !== 'string' || p.length === 0) continue;
      const abs = path.resolve(rootDir, p);
      if (!seen.has(abs)) {
        seen.add(abs);
        out.push(abs);
      }
    }
    return out;
  }

  function resolveFileReplacements(rootDir) {
    return (options.fileReplacements || []).map((entry) => ({
      replace: path.resolve(rootDir, entry.replace),
      with: path.resolve(rootDir, entry.with),
    }));
  }

  function resolveRequestToProjectTsFile(rawUrl) {
    const parsed = new URL(rawUrl, 'http://localhost');
    let pathname = decodeURIComponent(parsed.pathname);
    const base = state.resolvedConfig?.base || '/';
    if (base !== '/' && pathname.startsWith(base)) {
      pathname = '/' + pathname.slice(base.length).replace(/^\/+/, '');
    }
    if (pathname.startsWith('/@fs/')) {
      const fsPath = pathname.slice('/@fs'.length);
      return fs.existsSync(fsPath) ? fsPath : fsPath.replace(/^\/([A-Za-z]:\/)/, '$1');
    }
    if (
      !pathname.startsWith('/') ||
      pathname.startsWith('/@') ||
      pathname.includes('/node_modules/')
    ) {
      return null;
    }
    return path.resolve(state.workspaceRoot, pathname.slice(1));
  }

  return {
    name: 'ngrs:angular-compiler',
    enforce: 'pre',

    config(userConfig, env) {
      if (
        options.useRolldown === undefined &&
        this?.meta &&
        ('rolldownVersion' in this.meta || 'rollupVersion' in this.meta || 'viteVersion' in this.meta)
      ) {
        state.activeIsRolldown = Boolean(this.meta.rolldownVersion);
      }
      const rootDir = path.resolve(options.workspaceRoot || userConfig.root || process.cwd());
      const resolvedIncPaths = resolveIncludePaths(rootDir);
      const resolvedReplacements = resolveFileReplacements(rootDir);
      const linkedPkgs = discoverLocalLinkedPackages([rootDir, process.cwd()]);

      /** @type {import('vite').UserConfig} */
      const patch = {};
      const aliases = [
        ...resolvedReplacements.map((r) => ({ find: r.replace, replacement: r.with })),
        ...linkedPkgs.missingNodeModulesAliases.map((a) => ({
          find: a.pkgName,
          replacement: a.targetDir,
        })),
      ];
      if (aliases.length > 0) {
        patch.resolve = { alias: aliases };
      }

      if (resolvedIncPaths.length > 0) {
        patch.css = {
          preprocessorOptions: {
            scss: { loadPaths: resolvedIncPaths },
            sass: { loadPaths: resolvedIncPaths },
          },
        };
      }

      if (env.command === 'serve') {
        const allowDirs = new Set([
          rootDir,
          ...(userConfig.root ? [path.resolve(userConfig.root)] : []),
          process.cwd(),
          ...linkedPkgs.allowDirs,
          ...(Array.isArray(userConfig?.server?.fs?.allow) ? userConfig.server.fs.allow : []),
        ]);
        for (const d of [...allowDirs]) {
          try {
            allowDirs.add(fs.realpathSync(d));
          } catch {}
          try {
            if (typeof fs.realpathSync.native === 'function') {
              allowDirs.add(fs.realpathSync.native(d));
            }
          } catch {}
        }
        const existingHotUpdateEnvs = userConfig?.server?.hotUpdateEnvironments;
        patch.server = {
          fs: { allow: [...allowDirs] },
          ...(supportsEnvironmentHotUpdate
            ? {
                async hotUpdateEnvironments(srv, hmr) {
                  if (state.pendingHandledComponentHtmlCount > 0) {
                    state.pendingHandledComponentHtmlCount--;
                    const nonClientEnvs = Object.values(srv.environments).filter(
                      (e) => e.name !== 'client',
                    );
                    await Promise.all(nonClientEnvs.map((e) => hmr(e)));
                    return;
                  }
                  if (typeof existingHotUpdateEnvs === 'function') {
                    return existingHotUpdateEnvs(srv, hmr);
                  }
                  await Promise.all(Object.values(srv.environments).map((e) => hmr(e)));
                },
              }
            : {}),
        };
        if (userConfig?.ssr?.noExternal !== true) {
          const discovered = discoverPartialIvySsrNoExternal([rootDir, process.cwd()]);
          const existingNoExt = userConfig?.ssr?.noExternal;
          const merged = Array.isArray(existingNoExt)
            ? [...existingNoExt, ...discovered]
            : existingNoExt
              ? [existingNoExt, ...discovered]
              : discovered;
          patch.ssr = { noExternal: merged };
        }
      }

      return patch;
    },

    configResolved(config) {
      state.resolvedConfig = config;
      state.workspaceRoot = path.resolve(options.workspaceRoot || config.root || process.cwd());
      const isTestMode = Boolean(
        options.test || process.env.VITEST || config.mode === 'test' || config.test,
      );
      state.tsconfigPath = resolveDefaultTsconfig(state.workspaceRoot, options.tsconfig, isTestMode);
      if (initialMappings !== null && state.tsconfigPath === initialTsconfigCandidate) {
        state.refreshTsconfigMappings(state.tsconfigPath, initialMappings);
      } else {
        state.refreshTsconfigMappings(state.tsconfigPath);
      }
      state.includePaths = resolveIncludePaths(state.workspaceRoot, config);
      state.normalizedReplacements = resolveFileReplacements(state.workspaceRoot);
      state.enableHmr = isTestMode
        ? false
        : (options.hmr ?? (config.command === 'serve' && config.server?.hmr !== false));
      state.enableSourceMap =
        options.sourceMap ??
        (isTestMode
          ? config.test?.watch !== false || Boolean(config.test?.coverage?.enabled)
          : config.command === 'serve'
            ? true
            : Boolean(config.build?.sourcemap));

      installNativeViteSassInterceptor(config, () => ({
        workspaceRoot: state.workspaceRoot,
        includePaths: state.includePaths,
        ngSassOptions: options.stylePreprocessorOptions?.sass,
      }));
    },

    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        if (!req.url || res.writableEnded) {
          next();
          return;
        }
        const parsed = new URL(req.url, 'http://localhost');
        if (parsed.pathname.endsWith(ANGULAR_HMR_COMPONENT_PATH)) {
          const compId = parsed.searchParams.get('c');
          if (!compId) {
            res.statusCode = 400;
            res.end();
            return;
          }
          const encoded = encodeURIComponent(compId);
          const code =
            state.activeHmrUpdates.get(encoded) ??
            state.activeHmrUpdates.get(compId) ??
            'export default null;\n';
          res.statusCode = 200;
          res.setHeader('Content-Type', 'text/javascript; charset=utf-8');
          res.setHeader('Cache-Control', 'no-cache');
          res.end(code);
          return;
        }

        if (state.compiler && (req.method === 'GET' || req.method === 'HEAD')) {
          const candidateTs = resolveRequestToProjectTsFile(req.url);
          if (
            candidateTs &&
            TS_FILE_RE.test(candidateTs) &&
            !DTS_FILE_RE.test(candidateTs) &&
            fs.existsSync(candidateTs)
          ) {
            try {
              await syncOnDiskChangesForTs(state, candidateTs, server);
            } catch (err) {
              next(err);
              return;
            }
          }
        }

        next();
      });
    },

    async buildStart() {
      if (
        options.useRolldown === undefined &&
        this?.meta &&
        ('rolldownVersion' in this.meta || 'rollupVersion' in this.meta || 'viteVersion' in this.meta)
      ) {
        state.activeIsRolldown = Boolean(this.meta.rolldownVersion);
      }
      state.resetForBuildStart();

      const pluginCtx = this;
      const oneShot = state.isOneShotBuild();
      const oneShotExec = state.isOneShotExecution();
      const isTestMode = state.isTestEnvironment();
      const modeName =
        options.compilationMode ??
        (isTestMode && options.typeCheck === false ? 'experimental-local' : 'full');
      const isProdOptimized =
        oneShot && !isTestMode && state.resolvedConfig?.define?.ngDevMode === 'false';
      const skipTypecheck = options.typeCheck === false;
      const useDeferredTypecheck =
        !skipTypecheck &&
        (oneShotExec ? (options.deferTypecheck ?? true) : Boolean(options.deferTypecheck)) &&
        modeName !== 'experimental-local' &&
        typeof NgrsProgram.prototype.finishDeferredTypecheckAsync === 'function';

      const hasCustomJsSass = Boolean(
        options.stylePreprocessorOptions?.sass?.functions !== undefined ||
          options.stylePreprocessorOptions?.sass?.importers !== undefined,
      );
      const canUseNativeExternalSass =
        !hasCustomJsSass &&
        typeof NgrsProgram.prototype.getUncompiledExternalSassFiles === 'function';
      const needCollectedComponentStyles = typeof options.onComponentStylesCollected === 'function';
      const silenceSassDeprecations = Array.isArray(
        options.stylePreprocessorOptions?.sass?.silenceDeprecations,
      )
        ? options.stylePreprocessorOptions.sass.silenceDeprecations.map(String)
        : undefined;

      const programOptions = {
        workspaceRoot: state.workspaceRoot,
        fileReplacements: state.normalizedReplacements,
        hmr: state.enableHmr,
        sourceMap: state.enableSourceMap,
        compilationMode: modeName,
        emitDts: options.emitDts ?? false,
        deferTypecheck: useDeferredTypecheck,
        ...(skipTypecheck ? { skipTypecheck: true } : {}),
        ...(typeof options.checkers === 'number' && options.checkers > 0
          ? { checkers: Math.floor(options.checkers) }
          : {}),
        ...(typeof options.maxMemory === 'string' && options.maxMemory.trim().length > 0
          ? { maxMemory: options.maxMemory.trim() }
          : {}),
        ...(options.fast ? { fast: true } : {}),
        oneShot: oneShotExec,
        trackResources: !oneShotExec || needCollectedComponentStyles || hasCustomJsSass,
        inlineStyleLanguage: options.inlineStyleLanguage,
        styleIncludePaths: state.includePaths,
        disableNativeExternalSass: hasCustomJsSass,
        emitOnError: !oneShotExec,
        ...(silenceSassDeprecations ? { silenceSassDeprecations } : {}),
        ...(options.enableCssVarNamespacing !== undefined
          ? { enableCssVarNamespacing: options.enableCssVarNamespacing }
          : {}),
        ...(options.stripStyles !== undefined ? { stripStyles: Boolean(options.stripStyles) } : {}),
        ...(isTestMode
          ? {
              supportTestBed: options.supportTestBed ?? true,
              supportJitMode: options.supportJitMode ?? true,
            }
          : isProdOptimized
            ? {
                supportTestBed: options.supportTestBed ?? false,
                supportJitMode: options.supportJitMode ?? Boolean(options.jit),
              }
            : {}),
      };

      state.compilerOpenStartMs = Date.now();
      const prewarmed = state.pendingPrewarmedCompilerPromise;
      state.pendingPrewarmedCompilerPromise = null;
      const openPromise =
        prewarmed ??
        (typeof NgrsProgram.openAsync === 'function'
          ? NgrsProgram.openAsync(state.tsconfigPath, programOptions)
          : Promise.resolve().then(() => NgrsProgram.open(state.tsconfigPath, programOptions)));

      state.compilerReadyPromise = (async () => {
        const opened = await openPromise;
        const fallbackScss = canUseNativeExternalSass
          ? opened.getUncompiledExternalSassFiles()
          : [];
        const needAllResources =
          !oneShotExec || needCollectedComponentStyles || !canUseNativeExternalSass;
        const allResources = needAllResources ? opened.getAllResources() : [];

        if (!oneShotExec) {
          state.recordSnapshot(state.tsconfigPath);
          state.recordSnapshot(path.join(state.workspaceRoot, 'tsconfig.json'), true);
          for (const res of allResources) {
            state.recordSnapshot(res, true);
          }
          const emittedSourcePaths =
            typeof opened.getEmittedSourcePaths === 'function'
              ? opened.getEmittedSourcePaths()
              : (opened.getAllEmittedFiles?.() || []).map((em) => em?.path).filter(Boolean);
          for (const emPath of emittedSourcePaths) {
            state.recordSnapshot(emPath, true);
            const candidateTs = emPath.replace(/\.(?:m?js|cjs)$/i, '.ts');
            if (candidateTs !== emPath) {
              state.recordSnapshot(candidateTs, true);
            }
          }
        }

        if (canUseNativeExternalSass) {
          if (!oneShotExec || needCollectedComponentStyles) {
            const fallbackNormSet = new Set(
              fallbackScss.map((f) => toPosixPath(path.resolve(state.workspaceRoot, f))),
            );
            for (const rawRes of allResources) {
              if (!SASS_FILE_RE.test(rawRes)) continue;
              const absRes = path.resolve(state.workspaceRoot, rawRes);
              const normStylePath = toPosixPath(absRes);
              if (!fallbackNormSet.has(normStylePath)) {
                state.compiledComponentStyleSet.add(normStylePath);
              }
              if (needCollectedComponentStyles) {
                const compiledCss = opened.getCompiledStyleCss(absRes);
                if (compiledCss !== null && compiledCss !== undefined) {
                  state.compiledComponentStyleCss.set(normStylePath, compiledCss);
                }
              }
              if (!oneShotExec) {
                const partials = opened.getSassPartialsForStyle(absRes) || [];
                const nextPartials = new Set();
                for (const loaded of partials) {
                  const normLoaded = toPosixPath(loaded);
                  if (normLoaded !== normStylePath) {
                    nextPartials.add(normLoaded);
                    state.recordSnapshot(normLoaded, true);
                    let dependents = state.partialToComponentStyles.get(normLoaded);
                    if (!dependents) {
                      dependents = new Set();
                      state.partialToComponentStyles.set(normLoaded, dependents);
                    }
                    dependents.add(normStylePath);
                  }
                }
                state.componentStyleToPartials.set(normStylePath, nextPartials);
              }
            }
          }

          if (fallbackScss.length > 0) {
            const sassOverrides = await state.preprocessComponentStyles(fallbackScss);
            if (sassOverrides.length > 0) {
              opened.setResourceOverrides(sassOverrides);
              opened.rebuild(sassOverrides.map((o) => o.path));
            }
          }
        } else {
          const sassOverrides = await state.preprocessComponentStyles(allResources);
          if (sassOverrides.length > 0) {
            opened.setResourceOverrides(sassOverrides);
            opened.rebuild(sassOverrides.map((o) => o.path));
          }
        }

        state.compiler = opened;
        if (needCollectedComponentStyles) {
          state.collectComponentStylesForBudgets();
        }
        if (useDeferredTypecheck) {
          const hasWarmLinkerCache = Boolean(
            options.linkerCache !== false &&
              fs.existsSync(path.join(state.workspaceRoot, '.angular', 'cache', 'ngrs-cache.bin')),
          );
          if (!oneShot || isTestMode || hasWarmLinkerCache) {
            opened.startDeferredTypecheck();
          }
          state.pendingDeferredTypecheck = true;
          options.onDeferredTypecheckReady?.(async () => {
            if (!state.compiler || !state.pendingDeferredTypecheck) {
              if (state.deferredTypecheckFinishPromise) {
                await state.deferredTypecheckFinishPromise.catch(() => {});
              }
              return { warnings: [], errors: [] };
            }
            state.pendingDeferredTypecheck = false;
            const p = state.compiler.finishDeferredTypecheckAsync();
            state.deferredTypecheckFinishPromise = p;
            const diags = await p;
            return state.surfaceDiagnostics(diags, null, null);
          });
        } else {
          state.surfaceDiagnostics(opened.getDiagnostics(), pluginCtx, null);
        }
        options.onCompilerReady?.(opened);
        return opened;
      })();

      if (options._deferCompilerOpen && oneShotExec && !isTestMode) {
        state.compilerReadyPromise.catch(() => {});
        return;
      }
      await state.compilerReadyPromise;
    },

    renderStart() {
      if (state.compiler && state.pendingDeferredTypecheck) {
        state.compiler.startDeferredTypecheck();
      }
    },

    async generateBundle() {
      if (!state.compiler && state.compilerReadyPromise) {
        await state.compilerReadyPromise;
      }
      if (state.compiler && state.pendingDeferredTypecheck) {
        state.pendingDeferredTypecheck = false;
        const p = state.compiler.finishDeferredTypecheckAsync();
        state.deferredTypecheckFinishPromise = p;
        const diags = await p;
        state.surfaceDiagnostics(diags, this, null);
      }
    },

    async buildEnd(err) {
      if (!state.compiler && state.compilerReadyPromise) {
        if (err) {
          await state.compilerReadyPromise.catch(() => {});
        } else {
          await state.compilerReadyPromise;
        }
      }
      if (state.compiler && state.pendingDeferredTypecheck) {
        if (err) {
          state.pendingDeferredTypecheck = false;
          const p = state.compiler.finishDeferredTypecheckAsync();
          state.deferredTypecheckFinishPromise = p;
          await p.catch(() => {});
        } else if (state.isOneShotTestRun()) {
          state.pendingDeferredTypecheck = false;
          const p = state.compiler.finishDeferredTypecheckAsync();
          state.deferredTypecheckFinishPromise = p;
          const diags = await p;
          state.surfaceDiagnostics(diags, this, null);
        }
      }
    },

    async closeBundle() {
      if (!state.compiler && state.compilerReadyPromise) {
        await state.compilerReadyPromise.catch(() => {});
      }
      if (state.compiler && state.pendingDeferredTypecheck) {
        state.pendingDeferredTypecheck = false;
        const p = state.compiler.finishDeferredTypecheckAsync();
        state.deferredTypecheckFinishPromise = p;
        await p.catch(() => {});
      } else if (state.deferredTypecheckFinishPromise) {
        await state.deferredTypecheckFinishPromise.catch(() => {});
      }
    },

    ...(initialSkipResolveId
      ? {}
      : {
          resolveId: {
            filter: { id: { exclude: /^(?:\.\.?\/|\/|\0)/ } },
            handler(source) {
              if (
                !state.tsconfigPathMappings.length ||
                !source ||
                source.startsWith('.') ||
                source.startsWith('/') ||
                source.startsWith('\0')
              ) {
                return null;
              }
              if (state.tsconfigResolveCache.has(source)) {
                return state.tsconfigResolveCache.get(source);
              }
              let mayMatch = state.tsconfigExactPatterns.has(source);
              if (!mayMatch) {
                for (let i = 0; i < state.tsconfigWildcardPrefixes.length; i++) {
                  if (source.startsWith(state.tsconfigWildcardPrefixes[i])) {
                    mayMatch = true;
                    break;
                  }
                }
              }
              if (!mayMatch) {
                state.tsconfigResolveCache.set(source, null);
                return null;
              }
              const resolved = resolveViaTsconfigPaths(source, state.tsconfigPathMappings);
              state.tsconfigResolveCache.set(source, resolved);
              return resolved;
            },
          },
        }),

    load: {
      filter: {
        id: {
          include: TS_FILE_RE,
          exclude: [/[\\/]node_modules[\\/]/, DTS_FILE_RE],
        },
      },
      handler(id) {
        if (
          (!state.compiler && !state.compilerReadyPromise) ||
          !state.isOneShotExecution() ||
          id.startsWith('\0')
        ) {
          return null;
        }
        const query = getQueryString(id);
        if (query && VITE_SPECIAL_QUERY_RE.test(query)) {
          return null;
        }
        const cleanId = stripQueryAndHash(id);
        const posixId = toPosixPath(cleanId);
        if (
          posixId.includes('/node_modules/') ||
          DTS_FILE_RE.test(posixId) ||
          !TS_FILE_RE.test(posixId)
        ) {
          return null;
        }
        const testFallback = state.isTestEnvironment() ? state.coverageFallbackCache : null;
        if (state.compiler) {
          const out = loadEmittedModuleFromCompiler(
            state.compiler,
            cleanId,
            state.enableSourceMap,
            testFallback,
            state.includePaths,
          );
          if (!out) return null;
          state.servedViaLoad.add(cleanId);
          return state.activeIsRolldown ? { ...out, moduleType: 'js' } : out;
        }
        return state.compilerReadyPromise.then((readyCompiler) => {
          const out = loadEmittedModuleFromCompiler(
            readyCompiler,
            cleanId,
            state.enableSourceMap,
            testFallback,
            state.includePaths,
          );
          if (!out) return null;
          state.servedViaLoad.add(cleanId);
          return state.activeIsRolldown ? { ...out, moduleType: 'js' } : out;
        });
      },
    },

    ...(options._skipBuildTransform
      ? {}
      : {
          transform: {
            filter: {
              id: {
                include: TS_FILE_RE,
                exclude: [/[\\/]node_modules[\\/]/, DTS_FILE_RE],
              },
            },
            async handler(_code, id, transformOpts) {
              if ((!state.compiler && !state.compilerReadyPromise) || id.startsWith('\0')) {
                return null;
              }
              const query = getQueryString(id);
              if (query && VITE_SPECIAL_QUERY_RE.test(query)) {
                return null;
              }
              const cleanId = stripQueryAndHash(id);
              if (state.servedViaLoad.has(cleanId)) {
                return null;
              }
              const posixId = toPosixPath(cleanId);
              if (
                posixId.includes('/node_modules/') ||
                DTS_FILE_RE.test(posixId) ||
                !TS_FILE_RE.test(posixId)
              ) {
                return null;
              }

              const activeCompiler = state.compiler || (await state.compilerReadyPromise);
              if (!activeCompiler) {
                return null;
              }

              if (
                state.resolvedConfig?.command === 'serve' &&
                (!state.isTestEnvironment() || state.hasSeenHotUpdate)
              ) {
                await syncOnDiskChangesForTs(state, cleanId, null);
              }

              const modOut = loadEmittedModuleFromCompiler(
                activeCompiler,
                cleanId,
                state.enableSourceMap,
                state.isTestEnvironment() ? state.coverageFallbackCache : null,
                state.includePaths,
              );
              if (!modOut) {
                return null;
              }

              if (!state.isOneShotExecution()) {
                state.recordSnapshot(cleanId, true);
                const resourceDeps = activeCompiler.getResourceDependencies(cleanId);
                for (const dep of resourceDeps) {
                  state.recordSnapshot(dep, true);
                  this.addWatchFile(dep);
                  const normDep = toPosixPath(path.resolve(state.workspaceRoot, dep));
                  const partials = state.componentStyleToPartials.get(normDep);
                  if (partials) {
                    for (const partialPath of partials) {
                      state.recordSnapshot(partialPath, true);
                      this.addWatchFile(partialPath);
                    }
                  }
                }
              }

              if (
                (transformOpts?.ssr || state.resolvedConfig?.command === 'serve') &&
                typeof viteNamespace.transformWithOxc === 'function'
              ) {
                const userDefines =
                  state.resolvedConfig?.define &&
                  Object.keys(state.resolvedConfig.define).length > 0
                    ? state.resolvedConfig.define
                    : undefined;
                const stripped = await viteNamespace.transformWithOxc(modOut.code, cleanId, {
                  lang: 'ts',
                  sourcemap: Boolean(modOut.map),
                  ...(userDefines ? { define: userDefines } : {}),
                });
                return state.activeIsRolldown
                  ? { code: stripped.code, map: stripped.map ?? null, moduleType: 'js' }
                  : { code: stripped.code, map: stripped.map ?? null };
              }
              return state.activeIsRolldown ? { ...modOut, moduleType: 'js' } : modOut;
            },
          },
        }),

    ...(supportsEnvironmentHotUpdate
      ? {
          async hotUpdate(ctx) {
            if (this.environment && this.environment.name !== 'client') {
              return undefined;
            }
            return processHotUpdate(state, ctx);
          },
        }
      : {
          async handleHotUpdate(ctx) {
            return processHotUpdate(state, ctx);
          },
        }),
  };
}
