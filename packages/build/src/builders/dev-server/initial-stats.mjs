import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { getEntryPointName } from '../../stats-table.mjs';
import { resolveAssets, toPosixPath } from '../../workspace.mjs';
import { compileGlobalStyleBundle, resolvePolyfillImportSpecifier } from '../application/index.mjs';
import {
  DYNAMIC_IMPORT_RE,
  hashOrderedModules,
  INLINE_MAP_TAIL_RE,
  loadDevServerTsconfigPathMappings,
  resolveNodeModulesPolyfillBytes,
  resolveProjectImportSpecifier,
  rewriteDevGlobalCssUrls,
  shortHash,
  STATIC_IMPORT_RE,
} from './helpers.mjs';
import { realpathNative } from './tls.mjs';

const ANSI_ESCAPE_RE = /\x1B\[[0-9;]*m/g;

export function createAngularViteCustomLogger(
  createViteLogger,
  logger,
  verbose = false,
  clearScreen = false,
  colors = true,
) {
  const base = createViteLogger('info', { allowClearScreen: clearScreen });
  const sanitize = (msg) =>
    !colors && typeof msg === 'string' ? msg.replace(ANSI_ESCAPE_RE, '') : msg;
  const isInternalViteChatter = (msg) => {
    const plain = String(msg);
    return (
      plain.includes('[vite]') &&
      (plain.includes('hmr update') ||
        plain.includes('page reload') ||
        plain.includes('connected.') ||
        plain.includes('optimizing dependencies') ||
        plain.includes('optimized dependencies changed'))
    );
  };

  return {
    ...base,
    info(msg) {
      if (!verbose && isInternalViteChatter(msg)) return;
      logger.info(sanitize(msg));
    },
    warn(msg) {
      base.hasWarned = true;
      logger.warn(sanitize(msg));
    },
    warnOnce(msg) {
      if (!verbose && isInternalViteChatter(msg)) return;
      base.hasWarned = true;
      logger.warn(sanitize(msg));
    },
    error(msg) {
      logger.error(sanitize(msg));
    },
    clearScreen(type) {
      if (clearScreen) base.clearScreen(type);
    },
  };
}

export function createGlobalStyleState(appOptions, getActiveViteServer) {
  return {
    bundles: new Map(),
    mediaRouteMap: new Map(),
    watchedFiles: new Set(),
    resolvedAssets: [],
    storeBundle(bundleName, css, loadedFiles, srv = getActiveViteServer(), entryDirs = []) {
      const rewrittenCss = rewriteDevGlobalCssUrls(
        css,
        entryDirs,
        loadedFiles,
        appOptions,
        this.mediaRouteMap,
      );
      const mtimes = new Map();
      const filesToWatch = [];
      for (const rawPath of loadedFiles || []) {
        const abs = path.resolve(rawPath);
        try {
          const st = fs.statSync(abs);
          mtimes.set(abs, st.mtimeMs);
        } catch {}
        const posixAbs = toPosixPath(abs);
        if (!this.watchedFiles.has(posixAbs)) {
          this.watchedFiles.add(posixAbs);
          filesToWatch.push(abs);
        }
        try {
          this.watchedFiles.add(toPosixPath(fs.realpathSync(abs)));
          this.watchedFiles.add(toPosixPath(realpathNative(abs)));
        } catch {}
      }
      this.bundles.set(bundleName, { css: rewrittenCss, mtimes });
      if (filesToWatch.length > 0 && typeof srv?.watcher?.add === 'function') {
        srv.watcher.add(filesToWatch);
      }
      return rewrittenCss;
    },
    invalidateBundle(bundleName) {
      this.bundles.delete(bundleName);
    },
    getFreshCss(bundleName) {
      const entry = this.bundles.get(bundleName);
      if (!entry) return null;
      for (const [abs, savedMtime] of entry.mtimes.entries()) {
        try {
          if (fs.statSync(abs).mtimeMs !== savedMtime) return null;
        } catch {
          return null;
        }
      }
      return entry.css;
    },
    touchesFile(filePath) {
      if (!filePath || this.watchedFiles.size === 0) return false;
      const norm = toPosixPath(path.resolve(filePath));
      if (this.watchedFiles.has(norm)) return true;
      try {
        return (
          this.watchedFiles.has(toPosixPath(realpathNative(filePath))) ||
          this.watchedFiles.has(toPosixPath(fs.realpathSync(filePath)))
        );
      } catch {
        return false;
      }
    },
  };
}

async function appendGlobalStylesAndScriptsStats(
  browserStats,
  appOptions,
  onStyleDiagnostics,
  statsOptions,
) {
  if (Array.isArray(statsOptions.cachedGlobalStyleStats)) {
    browserStats.push(...statsOptions.cachedGlobalStyleStats);
  } else {
    const devAppOpts = {
      ...appOptions,
      optimization: {
        ...appOptions.optimization,
        scripts: false,
        styles: { ...appOptions.optimization.styles, minify: false },
      },
    };
    const styleState = statsOptions.globalStyleState ?? null;
    let resolvedAssets = styleState?.resolvedAssets;
    if (styleState && (!Array.isArray(resolvedAssets) || resolvedAssets.length === 0)) {
      resolvedAssets = await resolveAssets(appOptions.assets, appOptions.workspaceRoot);
      styleState.resolvedAssets = resolvedAssets;
    }
    for (const styleBundle of appOptions.globalStyles) {
      try {
        const loadedFiles = new Set();
        const entryDirs = [];
        const css = await compileGlobalStyleBundle(styleBundle, devAppOpts, onStyleDiagnostics, {
          loadedFiles,
          entryDirs,
          resolvedAssets,
        });
        const finalCss = styleState
          ? styleState.storeBundle(styleBundle.name, css, loadedFiles, undefined, entryDirs)
          : css;
        browserStats.push({
          initial: styleBundle.initial,
          stats: [
            `${styleBundle.name}.css`,
            styleBundle.name,
            Buffer.byteLength(finalCss, 'utf8'),
            '-',
          ],
          hash: createHash('sha1').update(css).digest('hex'),
          isGlobalStyle: true,
        });
      } catch (err) {
        styleState?.invalidateBundle(styleBundle.name);
        if (statsOptions.styleErrors) {
          statsOptions.styleErrors.push(err instanceof Error ? err.message : String(err));
        }
      }
    }
  }

  for (const scriptBundle of appOptions.globalScripts) {
    let scriptBytes = 0;
    const scriptHasher = createHash('sha1');
    for (const rawFile of scriptBundle.files) {
      const abs = resolvePolyfillImportSpecifier(
        rawFile,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
      );
      try {
        const st = fs.statSync(abs);
        scriptBytes += st.size;
        scriptHasher.update(abs).update(':').update(`${st.size}-${st.mtimeMs}`).update('\n');
      } catch {}
    }
    browserStats.push({
      initial: scriptBundle.initial,
      stats: [`${scriptBundle.name}.js`, scriptBundle.name, scriptBytes, '-'],
      hash: scriptHasher.digest('hex'),
    });
  }
}

export async function collectDevServerInitialStats(
  compiler,
  appOptions,
  onStyleDiagnostics,
  statsOptions = {},
) {
  const replacementMap = new Map();
  for (const rep of appOptions.fileReplacements || []) {
    replacementMap.set(path.resolve(rep.replace), path.resolve(rep.with));
  }
  const tsconfigMappings =
    statsOptions.tsconfigMappings ||
    loadDevServerTsconfigPathMappings(
      appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
    );
  const polyfillPkgBytesCache = statsOptions.polyfillPkgBytesCache || null;

  const moduleInfoCache = new Map();
  function inspectModule(absFile) {
    const resolved = replacementMap.get(absFile) ?? absFile;
    if (moduleInfoCache.has(resolved)) {
      return moduleInfoCache.get(resolved);
    }
    let rawCode =
      typeof compiler?.getEmittedCode === 'function'
        ? compiler.getEmittedCode(resolved)
        : (compiler?.getEmittedModule?.(resolved)?.code ??
          compiler?.getEmittedJs(resolved) ??
          null);
    if ((rawCode === null || rawCode === undefined) && /\.[cm]?js$/.test(resolved)) {
      try {
        rawCode = fs.readFileSync(resolved, 'utf8');
      } catch {
        rawCode = '';
      }
    }
    const cleanCode = (rawCode || '').includes('sourceMappingURL=')
      ? (rawCode || '').replace(INLINE_MAP_TAIL_RE, '\n')
      : rawCode || '';
    const size = Buffer.byteLength(cleanCode, 'utf8');
    const hash = createHash('sha1').update(cleanCode).digest('hex');
    const staticImports = [];
    const dynamicImports = [];
    const bareImports = [];

    STATIC_IMPORT_RE.lastIndex = 0;
    let m;
    while ((m = STATIC_IMPORT_RE.exec(cleanCode)) !== null) {
      const spec = m[1];
      const target = resolveProjectImportSpecifier(
        resolved,
        spec,
        replacementMap,
        tsconfigMappings,
      );
      if (target) {
        staticImports.push(target);
      } else if (!spec.startsWith('.') && !path.isAbsolute(spec)) {
        bareImports.push(spec);
      }
    }
    DYNAMIC_IMPORT_RE.lastIndex = 0;
    while ((m = DYNAMIC_IMPORT_RE.exec(cleanCode)) !== null) {
      const target = resolveProjectImportSpecifier(
        resolved,
        m[1],
        replacementMap,
        tsconfigMappings,
      );
      if (target) dynamicImports.push(target);
    }

    const info = { file: resolved, size, hash, staticImports, dynamicImports, bareImports };
    moduleInfoCache.set(resolved, info);
    return info;
  }

  const mainModules = new Set();
  const discoveredLazyEntries = new Set();

  if (fs.existsSync(appOptions.browserEntry)) {
    const queue = [appOptions.browserEntry];
    mainModules.add(appOptions.browserEntry);
    for (let i = 0; i < queue.length; i++) {
      const info = inspectModule(queue[i]);
      for (const imp of info.staticImports) {
        if (!mainModules.has(imp)) {
          mainModules.add(imp);
          queue.push(imp);
        }
      }
      for (const dyn of info.dynamicImports) {
        if (!mainModules.has(dyn)) {
          discoveredLazyEntries.add(dyn);
        }
      }
    }
  }

  const lazyQueue = [...discoveredLazyEntries];
  const lazySubgraphs = new Map();
  for (let idx = 0; idx < lazyQueue.length; idx++) {
    const lazyEntry = lazyQueue[idx];
    if (mainModules.has(lazyEntry) || lazySubgraphs.has(lazyEntry)) continue;
    const sub = new Set([lazyEntry]);
    const bfs = [lazyEntry];
    for (let j = 0; j < bfs.length; j++) {
      const info = inspectModule(bfs[j]);
      for (const imp of info.staticImports) {
        if (!mainModules.has(imp) && !sub.has(imp)) {
          sub.add(imp);
          bfs.push(imp);
        }
      }
      for (const dyn of info.dynamicImports) {
        if (!mainModules.has(dyn) && !discoveredLazyEntries.has(dyn)) {
          discoveredLazyEntries.add(dyn);
          lazyQueue.push(dyn);
        }
      }
    }
    lazySubgraphs.set(lazyEntry, sub);
  }

  const lazyConsumersByModule = new Map();
  for (const [lazyEntry, sub] of lazySubgraphs.entries()) {
    for (const mod of sub) {
      let consumers = lazyConsumersByModule.get(mod);
      if (!consumers) {
        consumers = [];
        lazyConsumersByModule.set(mod, consumers);
      }
      consumers.push(lazyEntry);
    }
  }

  const browserStats = [];
  let mainBytes = 0;
  for (const mod of mainModules) {
    mainBytes += inspectModule(mod).size;
  }
  if (mainBytes > 0) {
    browserStats.push({
      initial: true,
      stats: ['main.js', 'main', mainBytes, '-'],
      hash: hashOrderedModules(mainModules, inspectModule),
    });
  }

  if (appOptions.polyfills.length > 0) {
    let polyBytes = 0;
    const polyHasher = createHash('sha1');
    const seenPolyPkgFiles = new Set();
    const resolveCachedPolyPkg = (bareSpec) => {
      if (polyfillPkgBytesCache?.has(bareSpec)) {
        return polyfillPkgBytesCache.get(bareSpec);
      }
      const bytes = resolveNodeModulesPolyfillBytes(
        bareSpec,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
        seenPolyPkgFiles,
      );
      if (polyfillPkgBytesCache && seenPolyPkgFiles.size <= 1) {
        polyfillPkgBytesCache.set(bareSpec, bytes);
      }
      return bytes;
    };
    for (const spec of appOptions.polyfills) {
      const resolved = resolvePolyfillImportSpecifier(
        spec,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
      );
      if (
        !/[\\/]node_modules[\\/]/.test(resolved) &&
        fs.existsSync(resolved) &&
        fs.statSync(resolved).isFile()
      ) {
        const info = inspectModule(resolved);
        polyBytes += info.size || fs.statSync(resolved).size;
        polyHasher.update(resolved).update(':').update(info.hash).update('\n');
        for (const bareSpec of info.bareImports || []) {
          const b = resolveCachedPolyPkg(bareSpec);
          polyBytes += b;
          polyHasher.update(bareSpec).update(':').update(String(b)).update('\n');
        }
      } else {
        const pkgSize = resolveCachedPolyPkg(spec);
        const eff = pkgSize || Buffer.byteLength(`import ${JSON.stringify(spec)};\n`, 'utf8');
        polyBytes += eff;
        polyHasher.update(spec).update(':').update(String(eff)).update('\n');
      }
    }
    browserStats.push({
      initial: true,
      stats: ['polyfills.js', 'polyfills', polyBytes, '-'],
      hash: polyHasher.digest('hex'),
    });
  }

  await appendGlobalStylesAndScriptsStats(
    browserStats,
    appOptions,
    onStyleDiagnostics,
    statsOptions,
  );

  const sharedGroups = new Map();
  const sharedModuleSet = new Set();
  for (const [mod, consumers] of lazyConsumersByModule.entries()) {
    if (consumers.length >= 2 && !lazySubgraphs.has(mod)) {
      sharedModuleSet.add(mod);
      const key = consumers.slice().sort().join('\0');
      let grp = sharedGroups.get(key);
      if (!grp) {
        grp = [];
        sharedGroups.set(key, grp);
      }
      grp.push(mod);
    }
  }

  for (const [key, mods] of sharedGroups.entries()) {
    const bytes = mods.reduce((sum, m) => sum + inspectModule(m).size, 0);
    if (bytes > 0) {
      browserStats.push({
        initial: false,
        stats: [`chunk-${shortHash(key)}.js`, '-', bytes, '-'],
        hash: hashOrderedModules(mods, inspectModule),
      });
    }
  }

  for (const [lazyEntry, sub] of lazySubgraphs.entries()) {
    let bytes = 0;
    const exclusiveMods = [];
    for (const mod of sub) {
      if (!sharedModuleSet.has(mod)) {
        bytes += inspectModule(mod).size;
        exclusiveMods.push(mod);
      }
    }
    if (bytes > 0) {
      browserStats.push({
        initial: false,
        stats: [`chunk-${shortHash(lazyEntry)}.js`, getEntryPointName(lazyEntry), bytes, '-'],
        hash: hashOrderedModules(exclusiveMods, inspectModule),
      });
    }
  }

  return browserStats;
}

export async function collectFastDevServerStats(
  devBundleState,
  compiler,
  appOptions,
  onStyleDiagnostics,
  statsOptions = {},
) {
  if (!devBundleState?.hasChunks) {
    return collectDevServerInitialStats(compiler, appOptions, onStyleDiagnostics, statsOptions);
  }
  const browserStats = devBundleState.getBundleChunkStats(
    appOptions,
    statsOptions.polyfillPkgBytesCache,
  );
  await appendGlobalStylesAndScriptsStats(
    browserStats,
    appOptions,
    onStyleDiagnostics,
    statsOptions,
  );
  return browserStats;
}
