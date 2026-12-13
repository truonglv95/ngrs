import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { loadTsconfigPathMappings } from './bundler-tsconfig.mjs';
import { formatEsbuildDiagnostics } from './diagnostics.mjs';
import { isRolldownVite } from './linker-plugin.mjs';
import {
  compileSassResource,
  realpathNative,
  SASS_FILE_RE,
  toPosixPath,
} from './sass-interceptor.mjs';

function readDiskTextSafe(absPath) {
  try {
    return fs.readFileSync(absPath, 'utf8');
  } catch {
    return null;
  }
}

function hashSnapshotText(text) {
  return crypto.createHash('sha1').update(text).digest('base64');
}

export function createCompilerPluginState(options = {}) {
  let compilerMutex = Promise.resolve();

  const state = {
    options,
    resolvedConfig: null,
    workspaceRoot: options.workspaceRoot ? path.resolve(options.workspaceRoot) : process.cwd(),
    tsconfigPath: '',
    compiler: null,
    compilerReadyPromise: null,
    pendingPrewarmedCompilerPromise: options._prewarmedCompilerPromise ?? null,
    pendingDeferredTypecheck: false,
    pendingHandledComponentHtmlCount: 0,
    hasSeenHotUpdate: false,
    compilerOpenStartMs: 0,
    hadDevServerErrorOverlay: false,
    enableHmr: true,
    enableSourceMap: true,
    activeIsRolldown: options.useRolldown ?? isRolldownVite,
    includePaths: [],
    normalizedReplacements: [],
    coverageFallbackCache: new Map(),
    tsconfigPathMappings: [],
    tsconfigExactPatterns: new Set(),
    tsconfigWildcardPrefixes: [],
    tsconfigResolveCache: new Map(),
    partialToComponentStyles: new Map(),
    componentStyleToPartials: new Map(),
    jsFallbackSassWarnings: new Map(),
    compiledComponentStyleCss: new Map(),
    compiledComponentStyleSet: new Set(),
    activeHmrUpdates: new Map(),
    fileContentSnapshots: new Map(),
    servedViaLoad: new Set(),
    deferredTypecheckFinishPromise: null,

    withCompilerLock(fn) {
      const next = compilerMutex.then(fn, fn);
      compilerMutex = next.then(
        () => undefined,
        () => undefined,
      );
      return next;
    },

    refreshTsconfigMappings(cfgPath, preloadedMappings = null) {
      state.tsconfigPathMappings = preloadedMappings ?? loadTsconfigPathMappings(cfgPath);
      state.tsconfigResolveCache.clear();
      state.tsconfigExactPatterns = new Set();
      const prefixes = new Set();
      for (const m of state.tsconfigPathMappings) {
        if (m.hasWildcard) {
          prefixes.add(m.prefix);
        } else {
          state.tsconfigExactPatterns.add(m.pattern);
        }
      }
      state.tsconfigWildcardPrefixes = [...prefixes];
    },

    resetForBuildStart() {
      state.activeHmrUpdates.clear();
      state.coverageFallbackCache.clear();
      state.partialToComponentStyles.clear();
      state.componentStyleToPartials.clear();
      state.compiledComponentStyleCss.clear();
      state.compiledComponentStyleSet.clear();
      state.jsFallbackSassWarnings.clear();
      state.hadDevServerErrorOverlay = false;
      state.fileContentSnapshots.clear();
      state.servedViaLoad.clear();
      state.compiler = null;
      state.compilerReadyPromise = null;
      state.pendingDeferredTypecheck = false;
      state.deferredTypecheckFinishPromise = null;
      state.pendingHandledComponentHtmlCount = 0;
      state.hasSeenHotUpdate = false;
    },

    resolveWorkspaceFileCandidates(rawFilePath) {
      const abs = path.resolve(rawFilePath);
      const out = [abs, toPosixPath(abs)];
      const pushUnique = (p) => {
        if (p && !out.includes(p)) out.push(p);
        const posix = p ? toPosixPath(p) : '';
        if (posix && !out.includes(posix)) out.push(posix);
      };
      try {
        pushUnique(fs.realpathSync(abs));
        const realAbs = realpathNative(abs);
        pushUnique(realAbs);
        const realRoot = realpathNative(state.workspaceRoot);
        if (realRoot !== state.workspaceRoot) {
          if (realAbs.startsWith(realRoot + path.sep)) {
            pushUnique(path.join(state.workspaceRoot, realAbs.slice(realRoot.length)));
          } else if (abs.startsWith(state.workspaceRoot + path.sep)) {
            pushUnique(path.join(realRoot, abs.slice(state.workspaceRoot.length)));
          }
        }
      } catch {
        // Ignore missing realpath
      }
      return out;
    },

    isOneShotBuild() {
      return state.resolvedConfig?.command === 'build' && !state.resolvedConfig?.build?.watch;
    },

    isTestEnvironment() {
      return Boolean(
        options.test ||
          process.env.VITEST ||
          state.resolvedConfig?.mode === 'test' ||
          state.resolvedConfig?.test,
      );
    },

    isOneShotTestRun() {
      return state.isTestEnvironment() && state.resolvedConfig?.test?.watch === false;
    },

    isOneShotExecution() {
      return state.isOneShotBuild() || state.isOneShotTestRun();
    },

    recordSnapshot(absPath, onlyIfMissing = false) {
      const norm = toPosixPath(path.resolve(state.workspaceRoot, absPath));
      if (onlyIfMissing && state.fileContentSnapshots.has(norm)) {
        return;
      }
      let mtimeMs = -1;
      let size = -1;
      try {
        const st = fs.statSync(norm);
        mtimeMs = st.mtimeMs;
        size = st.size;
      } catch {
        return;
      }
      const text = readDiskTextSafe(norm);
      if (text !== null) {
        const snap = { hash: hashSnapshotText(text), mtimeMs, size };
        state.fileContentSnapshots.set(norm, snap);
        try {
          const realNorm = toPosixPath(fs.realpathSync(norm));
          if (realNorm !== norm) {
            state.fileContentSnapshots.set(realNorm, snap);
          }
          const nativeNorm = toPosixPath(realpathNative(norm));
          if (nativeNorm !== norm && nativeNorm !== realNorm) {
            state.fileContentSnapshots.set(nativeNorm, snap);
          }
        } catch {
          // Ignore missing realpath
        }
      }
    },

    hasSnapshotFileChanged(normPath) {
      const snap = state.fileContentSnapshots.get(normPath);
      if (!snap) {
        return false;
      }
      let st;
      try {
        st = fs.statSync(normPath);
      } catch {
        return false;
      }
      if (snap.mtimeMs >= 0 && st.mtimeMs === snap.mtimeMs && st.size === snap.size) {
        return false;
      }
      const curText = readDiskTextSafe(normPath);
      if (curText === null) {
        return false;
      }
      if (hashSnapshotText(curText) === snap.hash) {
        snap.mtimeMs = st.mtimeMs;
        snap.size = st.size;
        return false;
      }
      return true;
    },

    isUnchangedOrStaleStartupFile(normTarget) {
      const snap = state.fileContentSnapshots.get(normTarget);
      if (snap) {
        try {
          const st = fs.statSync(normTarget);
          if (snap.mtimeMs >= 0 && st.mtimeMs === snap.mtimeMs && st.size === snap.size) {
            return true;
          }
        } catch {
          return false;
        }
        const diskNow = readDiskTextSafe(normTarget);
        return diskNow !== null && snap.hash === hashSnapshotText(diskNow);
      }
      if (state.compilerOpenStartMs > 0) {
        try {
          if (fs.statSync(normTarget).mtimeMs <= state.compilerOpenStartMs) {
            state.recordSnapshot(normTarget);
            return true;
          }
        } catch {
          // Ignore stat race
        }
      }
      return false;
    },

    collectChangedDepsOnDisk(tsAbsPath) {
      if (!state.compiler) {
        return { changedTs: false, changedResources: [] };
      }
      const normTs = toPosixPath(path.resolve(state.workspaceRoot, tsAbsPath));
      const changedTs = state.hasSnapshotFileChanged(normTs);

      const changedResources = [];
      const deps = state.compiler.getResourceDependencies(tsAbsPath) || [];
      for (const dep of deps) {
        const normDep = toPosixPath(path.resolve(state.workspaceRoot, dep));
        if (state.hasSnapshotFileChanged(normDep)) {
          changedResources.push(normDep);
          continue;
        }
        const partials = state.componentStyleToPartials.get(normDep);
        if (partials) {
          for (const p of partials) {
            if (state.hasSnapshotFileChanged(p)) {
              changedResources.push(normDep);
              break;
            }
          }
        }
      }
      return { changedTs, changedResources };
    },

    async preprocessComponentStyles(stylePaths) {
      const scssPaths = stylePaths.filter((p) => SASS_FILE_RE.test(p));
      if (scssPaths.length === 0) {
        return [];
      }

      const overrides = [];
      for (const rawStylePath of scssPaths) {
        const absStylePath = path.resolve(state.workspaceRoot, rawStylePath);
        if (!fs.existsSync(absStylePath)) {
          continue;
        }
        const normStylePath = toPosixPath(absStylePath);

        const { css, loadedFiles, warnings: styleWarnings } = await compileSassResource(
          absStylePath,
          state.includePaths,
          options.stylePreprocessorOptions?.sass,
          state.workspaceRoot,
        );
        if (Array.isArray(styleWarnings) && styleWarnings.length > 0) {
          state.jsFallbackSassWarnings.set(normStylePath, styleWarnings);
        } else {
          state.jsFallbackSassWarnings.delete(normStylePath);
        }

        const prevPartials = state.componentStyleToPartials.get(normStylePath);
        if (prevPartials) {
          for (const p of prevPartials) {
            state.partialToComponentStyles.get(p)?.delete(normStylePath);
          }
        }

        const nextPartials = new Set();
        for (const loaded of loadedFiles) {
          if (loaded !== normStylePath) {
            nextPartials.add(loaded);
            state.recordSnapshot(loaded);
            let dependents = state.partialToComponentStyles.get(loaded);
            if (!dependents) {
              dependents = new Set();
              state.partialToComponentStyles.set(loaded, dependents);
            }
            dependents.add(normStylePath);
          }
        }
        state.componentStyleToPartials.set(normStylePath, nextPartials);
        state.compiledComponentStyleSet.add(normStylePath);
        if (typeof options.onComponentStylesCollected === 'function') {
          state.compiledComponentStyleCss.set(normStylePath, css);
        }
        state.recordSnapshot(normStylePath);
        overrides.push({ path: absStylePath, content: css });
      }

      return overrides;
    },

    collectComponentStylesForBudgets() {
      if (typeof options.onComponentStylesCollected !== 'function' || !state.compiler) {
        return;
      }
      const collected = [];
      for (const resPath of state.compiler.getAllResources()) {
        if (!/\.(?:css|scss|sass|less)$/i.test(resPath)) {
          continue;
        }
        const absRes = path.resolve(state.workspaceRoot, resPath);
        const norm = toPosixPath(absRes);
        const cssText =
          state.compiledComponentStyleCss.get(norm) ??
          state.compiler.getCompiledStyleCss?.(absRes) ??
          undefined;
        if (cssText !== undefined) {
          collected.push({
            file: norm,
            css: cssText,
            size: Buffer.byteLength(cssText, 'utf8'),
          });
        } else {
          let size = 0;
          try {
            size = fs.statSync(norm).size;
          } catch {
            size = 0;
          }
          collected.push({ file: norm, css: '', size });
        }
      }
      options.onComponentStylesCollected(collected);
    },

    mergeWithJsSassWarnings(diagnostics) {
      if (state.jsFallbackSassWarnings.size === 0) {
        return diagnostics || [];
      }
      const extra = [];
      for (const list of state.jsFallbackSassWarnings.values()) {
        extra.push(...list);
      }
      return [...(diagnostics || []), ...extra];
    },

    surfaceDiagnostics(rawDiagnostics, pluginContext, viteServer) {
      const diagnostics = state.mergeWithJsSassWarnings(rawDiagnostics);
      options.onDiagnostics?.(diagnostics);
      const { warnings, errors, firstError } = formatEsbuildDiagnostics(diagnostics, {
        rootDir: state.workspaceRoot,
        colors: false,
      });
      const logger = state.resolvedConfig?.logger ?? console;
      const suppressLog = Boolean(options.suppressViteDiagnosticsLog);

      if (!suppressLog && warnings.length > 0) {
        logger.warn(warnings.join('\n'));
      }

      if (errors.length > 0) {
        const combined = errors.join('\n');
        if (
          state.resolvedConfig?.command === 'build' &&
          !options.ignoreDiagnostics &&
          pluginContext
        ) {
          pluginContext.error({
            message: combined,
            id: firstError?.file,
            loc:
              firstError?.file && firstError?.line
                ? {
                    file: firstError.file,
                    line: firstError.line,
                    column: firstError.column ?? 1,
                  }
                : undefined,
          });
        } else {
          if (!suppressLog) {
            logger.error(combined);
          }
          if (viteServer?.ws) {
            state.hadDevServerErrorOverlay = true;
            viteServer.ws.send({
              type: 'error',
              err: {
                message: combined,
                stack: '',
                id: firstError?.file,
                loc:
                  firstError?.file && firstError?.line
                    ? {
                        file: firstError.file,
                        line: firstError.line,
                        column: firstError.column ?? 1,
                      }
                    : undefined,
                plugin: 'angular-compiler',
              },
            });
          }
        }
      } else if (state.hadDevServerErrorOverlay && viteServer?.ws) {
        state.hadDevServerErrorOverlay = false;
        viteServer.ws.send({ type: 'update', updates: [] });
      }
      return { warnings, errors };
    },
  };

  return state;
}
