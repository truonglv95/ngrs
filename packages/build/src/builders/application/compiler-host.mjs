import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  applyWorkspacePostCss,
  shouldProcessCssWithPostCss,
} from '@ngrs/compiler/shared/postcss.mjs';
import { toPosixPath } from '../../workspace.mjs';
import { resolvePolyfillImportSpecifier } from './bun-bundler.mjs';

const localRequire = createRequire(import.meta.url);
const {
  NgrsProgram,
  compileSassWithDeps,
  version: getCompilerVersion,
} = localRequire('@ngrs/compiler');

export const COMPILER_CACHE_VERSION =
  typeof getCompilerVersion === 'function' ? getCompilerVersion() : '0.3.31';

export const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
export const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
export const RESOLVED_POLYFILLS_ID = '\0ngrs:polyfills.js';
export const RESOLVED_ENTRY_ID = '\0ngrs:entry.js';

export function stripQueryAndHash(id) {
  const qIdx = id.indexOf('?');
  const withoutQuery = qIdx === -1 ? id : id.slice(0, qIdx);
  const hIdx = withoutQuery.indexOf('#');
  return hIdx === -1 ? withoutQuery : withoutQuery.slice(0, hIdx);
}

export function isBundlingOptimizationDisabledByEnv() {
  const raw = process.env.NGRS_OPTIMIZE_FOR_BUNDLING;
  return raw === '0' || raw === 'false';
}

let cachedDirectRolldownPromise = null;
export function loadDirectRolldown() {
  if (cachedDirectRolldownPromise !== null) {
    return cachedDirectRolldownPromise;
  }
  cachedDirectRolldownPromise = (async () => {
    try {
      const vitePkgPath = localRequire.resolve('vite/package.json');
      const viteReq = createRequire(vitePkgPath);
      const rolldownEntry = viteReq.resolve('rolldown');
      const mod = await import(pathToFileURL(rolldownEntry).href);
      if (mod && typeof mod.rolldown === 'function') {
        return mod;
      }
    } catch {
      // Fallback to vite.build on non-Rolldown Vite versions
    }
    return null;
  })();
  return cachedDirectRolldownPromise;
}

let cachedViteDepsPromise = null;
export function loadViteAndPlugin() {
  if (!cachedViteDepsPromise) {
    cachedViteDepsPromise = Promise.all([import('vite'), import('@ngrs/vite')]).then(
      ([viteMod, ngrsViteMod]) => ({
        vite: viteMod,
        viteBuild: viteMod.build,
        isRolldownVite: 'rolldownVersion' in viteMod && Boolean(viteMod.rolldownVersion),
        angular: ngrsViteMod.angular,
        formatDiagnostics: ngrsViteMod.formatDiagnostics,
      }),
    );
  }
  return cachedViteDepsPromise;
}

let cachedDartSassModule;
export async function loadDartSassFallback(workspaceRoot) {
  if (cachedDartSassModule !== undefined) {
    return cachedDartSassModule;
  }
  const loaders = [
    () => {
      if (!workspaceRoot) throw new Error('No workspaceRoot');
      const rootReq = createRequire(path.join(workspaceRoot, 'package.json'));
      return Promise.resolve(rootReq('sass'));
    },
    () => import('sass'),
  ];
  for (const load of loaders) {
    try {
      const mod = await load();
      const resolved = typeof mod?.compile === 'function' ? mod : mod?.default;
      if (resolved && typeof resolved.compile === 'function') {
        cachedDartSassModule = resolved;
        return resolved;
      }
    } catch {
      // Optional fallback when user provides custom JS Sass callbacks
    }
  }
  cachedDartSassModule = null;
  return null;
}

export function createVirtualEntryPlugin(appOptions) {
  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport + polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') + '\n';
  const entryCode =
    (polyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  return {
    name: 'ngrs:application-virtual-entry',
    enforce: 'pre',
    resolveId(source) {
      if (source === VIRTUAL_POLYFILLS_ID) return RESOLVED_POLYFILLS_ID;
      if (source === VIRTUAL_ENTRY_ID) return RESOLVED_ENTRY_ID;
      return null;
    },
    load(id) {
      if (id === RESOLVED_POLYFILLS_ID) return polyfillCode;
      if (id === RESOLVED_ENTRY_ID) return entryCode;
      return null;
    },
  };
}

export async function prepareOpenedApplicationCompiler({
  prewarmedCompilerPromise,
  resolvedTsconfig,
  programOpts,
  appOptions,
  hasComponentStyleBudget,
  hasCustomJsSass,
  workspaceUsesPostCss,
  setCollectedStyles,
}) {
  const includePaths = programOpts.styleIncludePaths || [];
  const timingEnabled = process.env.NGRS_TIMING === '1';
  const t0 = timingEnabled ? performance.now() : 0;
  const opened = await (
    prewarmedCompilerPromise ??
    Promise.resolve().then(() => NgrsProgram.open(resolvedTsconfig, programOpts))
  );
  const tOpenDone = timingEnabled ? performance.now() : 0;

  const fallbackScss = !hasCustomJsSass
    ? opened.getUncompiledExternalSassFiles?.() || []
    : (opened.getAllResources?.() || []).filter((r) => /\.(?:scss|sass)$/i.test(r));
  let tFallbackDone = tOpenDone;
  if (fallbackScss.length > 0) {
    const sassOverrides = [];
    for (const rawStylePath of fallbackScss) {
      const absStylePath = path.resolve(appOptions.workspaceRoot, rawStylePath);
      if (!fs.existsSync(absStylePath)) continue;
      let cssText = null;
      if (!hasCustomJsSass && typeof compileSassWithDeps === 'function') {
        try {
          cssText = compileSassWithDeps(absStylePath, includePaths, false).css;
        } catch {
          cssText = null;
        }
      }
      if (cssText === null) {
        const sass = await loadDartSassFallback(appOptions.workspaceRoot);
        if (!sass) {
          throw new Error(
            `Component stylesheet "${absStylePath}" requires installing the "sass" package.`,
          );
        }
        const pkgImporters =
          typeof sass.NodePackageImporter === 'function'
            ? [new sass.NodePackageImporter(appOptions.workspaceRoot)]
            : [];
        const componentSassLoadPaths = [
          ...new Set(
            [
              path.dirname(absStylePath),
              ...includePaths,
              appOptions.projectRoot ? path.join(appOptions.projectRoot, 'node_modules') : null,
              path.join(appOptions.workspaceRoot, 'node_modules'),
            ].filter(Boolean),
          ),
        ];
        cssText = sass.compile(absStylePath, {
          loadPaths: componentSassLoadPaths,
          syntax: absStylePath.toLowerCase().endsWith('.sass') ? 'indented' : 'scss',
          style: 'expanded',
          ...(appOptions.stylePreprocessorOptions?.sass || {}),
          importers: [
            ...(appOptions.stylePreprocessorOptions?.sass?.importers || []),
            ...pkgImporters,
          ],
        }).css;
      }
      sassOverrides.push({ path: absStylePath, content: cssText });
    }
    if (sassOverrides.length > 0) {
      opened.setResourceOverrides(sassOverrides);
      opened.rebuild(sassOverrides.map((o) => o.path));
    }
    if (timingEnabled) tFallbackDone = performance.now();
  }

  if (workspaceUsesPostCss) {
    const postCssOverrides = [];
    for (const rawRes of opened.getAllResources?.() || []) {
      if (!/\.(?:css|scss|sass)$/i.test(rawRes)) continue;
      const absRes = path.resolve(appOptions.workspaceRoot, rawRes);
      if (!fs.existsSync(absRes)) continue;
      const baseCss = /\.(?:scss|sass)$/i.test(absRes)
        ? opened.getCompiledStyleCss?.(absRes) ?? fs.readFileSync(absRes, 'utf8')
        : fs.readFileSync(absRes, 'utf8');
      if (
        !shouldProcessCssWithPostCss(
          baseCss,
          appOptions.projectRoot,
          appOptions.workspaceRoot,
        )
      ) {
        continue;
      }
      const processed = await applyWorkspacePostCss(baseCss, absRes, {
        projectRoot: appOptions.projectRoot,
        workspaceRoot: appOptions.workspaceRoot,
      });
      if (processed !== baseCss) {
        postCssOverrides.push({ path: absRes, content: processed });
      }
    }
    if (postCssOverrides.length > 0) {
      opened.setResourceOverrides(postCssOverrides);
      opened.rebuild(postCssOverrides.map((o) => o.path));
    }
  }

  if (hasComponentStyleBudget && typeof setCollectedStyles === 'function') {
    const collected = [];
    for (const resPath of opened.getAllResources()) {
      if (!/\.(?:css|scss|sass|less)$/i.test(resPath)) continue;
      const absRes = path.resolve(appOptions.workspaceRoot, resPath);
      const norm = toPosixPath(absRes);
      const cssText = opened.getCompiledStyleCss?.(absRes) ?? null;
      if (cssText !== null && cssText !== undefined) {
        collected.push({ file: norm, css: cssText, size: Buffer.byteLength(cssText, 'utf8') });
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
    setCollectedStyles(collected);
  }

  let emittedModuleMap = null;
  if (typeof opened.getAllEmittedModules === 'function') {
    const bulkModules = opened.getAllEmittedModules(Boolean(programOpts.sourceMap));
    emittedModuleMap = new Map();
    const wsNorm = toPosixPath(appOptions.workspaceRoot).replace(/\/+$/, '');
    let wsRealNorm = wsNorm;
    try {
      wsRealNorm = toPosixPath(fs.realpathSync.native(appOptions.workspaceRoot)).replace(/\/+$/, '');
    } catch {}
    const hasWsSymlinkAlias = wsRealNorm !== wsNorm;
    for (let i = 0; i < bulkModules.length; i++) {
      const m = bulkModules[i];
      emittedModuleMap.set(m.path, m);
      const posixPath = toPosixPath(m.path);
      if (posixPath !== m.path) {
        emittedModuleMap.set(posixPath, m);
      }
      if (hasWsSymlinkAlias) {
        if (posixPath.startsWith(`${wsRealNorm}/`)) {
          emittedModuleMap.set(`${wsNorm}${posixPath.slice(wsRealNorm.length)}`, m);
        } else if (posixPath.startsWith(`${wsNorm}/`)) {
          emittedModuleMap.set(`${wsRealNorm}${posixPath.slice(wsNorm.length)}`, m);
        }
      }
    }
  }

  if (programOpts.deferTypecheck) {
    opened.startDeferredTypecheck();
    if (
      programOpts.oneShot &&
      emittedModuleMap &&
      emittedModuleMap.size > 0 &&
      typeof opened.releaseEmittedJsCache === 'function'
    ) {
      opened.releaseEmittedJsCache();
    }
  }
  let finishedDiagsPromise = null;
  const finishTypecheck = () => {
    if (!finishedDiagsPromise) {
      finishedDiagsPromise = programOpts.deferTypecheck
        ? opened.finishDeferredTypecheckAsync()
        : Promise.resolve().then(() => opened.getDiagnostics());
    }
    return finishedDiagsPromise;
  };

  return {
    opened,
    emittedModuleMap,
    finishTypecheck,
    timing: {
      t0,
      tOpenDone,
      tFallbackDone,
      fallbackCount: fallbackScss.length,
    },
  };
}
