import crypto, { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { formatEsbuildDiagnostics, prepareBundlerTsconfig } from '@ngrs/vite';
import {
  applyWorkspacePostCss,
  hasWorkspacePostCss,
  shouldProcessCssWithPostCss,
} from '@ngrs/compiler/shared/postcss.mjs';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { checkBudgets } from '../../budgets.mjs';
import { applyI18nLocalizeBuilds } from '../../i18n-localize.mjs';
import {
  inlineCriticalCssInHtml,
  inlineExternalFontsInHtml,
  transformIndexHtmlContent,
} from '../../index-html.mjs';
import { prerenderStaticRoutes } from '../../prerender.mjs';
import { augmentAppWithServiceWorker } from '../../service-worker.mjs';
import {
  createAngularSsrManifestPlugin,
  emitAngularSsrManifests,
} from '../../ssr-manifest.mjs';
import { createAngularWebWorkerPlugin } from '../../web-worker.mjs';
import {
  calculateEstimatedTransferSizes,
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  getEntryPointName,
  resolveColorsOption,
  withProgress,
} from '../../stats-table.mjs';
import {
  interpolateNxTokens,
  isSubDirectory,
  loadWorkspace,
  normalizeApplicationOptions,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';

const localRequire = createRequire(import.meta.url);
const {
  NgrsProgram,
  needsLinking,
  linkFile,
  linkFileAsync,
  linkFilesAsync,
  compileSass: nativeCompileSass,
  compileSassString: nativeCompileSassString,
  compileSassWithDeps,
  bundleGlobalStyle: nativeBundleGlobalStyle,
  diskCacheGet,
  diskCacheSet,
  diskCacheSetBatch,
  purgeMemory,
  version: getCompilerVersion,
} = localRequire('@ngrs/compiler');

export const COMPILER_CACHE_VERSION =
  typeof getCompilerVersion === 'function' ? getCompilerVersion() : '0.2.0';

/** @type {Map<string, boolean>} */
const cssVarNamespacingSupportCache = new Map();

function detectWorkspaceCssVarNamespacing(startDir) {
  const root = path.resolve(startDir || process.cwd());
  const cached = cssVarNamespacingSupportCache.get(root);
  if (cached !== undefined) {
    return cached;
  }
  let cur = root;
  let supported = false;
  while (true) {
    const pbPkgPath = path.join(cur, 'node_modules', '@angular', 'platform-browser', 'package.json');
    if (fs.existsSync(pbPkgPath)) {
      try {
        const pkg = JSON.parse(fs.readFileSync(pbPkgPath, 'utf8'));
        const ver = String(pkg?.version || '').trim();
        const majorMatch = /^(\d+)\./.exec(ver);
        const major = majorMatch ? Number(majorMatch[1]) : 0;
        if (ver && !ver.startsWith('0.0.0') && major < 22) {
          supported = false;
          break;
        }
        for (const rel of [
          'types/platform-browser.d.ts',
          'index.d.ts',
          'fesm2022/platform-browser.mjs',
        ]) {
          const candidate = path.join(cur, 'node_modules', '@angular', 'platform-browser', rel);
          if (fs.existsSync(candidate)) {
            const text = fs.readFileSync(candidate, 'utf8');
            supported =
              text.includes('provideCssVarNamespacing') || text.includes('CSS_VAR_NAMESPACE');
            break;
          }
        }
      } catch {
        supported = false;
      }
      break;
    }
    const corePkgPath = path.join(cur, 'node_modules', '@angular', 'core', 'package.json');
    if (fs.existsSync(corePkgPath)) {
      try {
        const pkg = JSON.parse(fs.readFileSync(corePkgPath, 'utf8'));
        const ver = String(pkg?.version || '').trim();
        const m = /^(\d+)\.(\d+)/.exec(ver);
        const major = m ? Number(m[1]) : 0;
        const minor = m ? Number(m[2]) : 0;
        supported = !ver.startsWith('0.0.0') && (major > 22 || (major === 22 && minor >= 4));
      } catch {
        supported = false;
      }
      break;
    }
    const parent = path.dirname(cur);
    if (!parent || parent === cur) {
      break;
    }
    cur = parent;
  }
  cssVarNamespacingSupportCache.set(root, supported);
  return supported;
}

const fastSha1Hex =
  typeof crypto.hash === 'function'
    ? (prefix, source) => crypto.hash('sha1', prefix + source, 'hex')
    : (prefix, source) => crypto.createHash('sha1').update(prefix).update(source).digest('hex');

/** @type {Map<string, { code: string, sourceMap: string | null }>} */
const directLinkerMemoryCache = new Map();
const pendingDirectLinkerBatches = new Map();

function enqueueDirectLinkFileRayon(filePath, source, opts) {
  if (typeof linkFilesAsync !== 'function') {
    return typeof linkFileAsync === 'function'
      ? linkFileAsync(filePath, source, opts)
      : Promise.resolve(linkFile(filePath, source, opts));
  }
  const optsKey = `${opts?.sourceMapping ? 1 : 0}:${opts?.linkerJitMode ? 1 : 0}:${opts?.unknownDeclarationVersionHandling ?? ''}:${opts?.optimizeForBundling ? 1 : 0}:${opts?.enableCssVarNamespacing === undefined ? '' : opts.enableCssVarNamespacing ? 1 : 0}`;
  let batch = pendingDirectLinkerBatches.get(optsKey);
  if (!batch) {
    batch = { opts, items: [] };
    pendingDirectLinkerBatches.set(optsKey, batch);
    queueMicrotask(() => {
      pendingDirectLinkerBatches.delete(optsKey);
      const items = batch.items;
      if (items.length === 1) {
        const single = items[0];
        const p =
          typeof linkFileAsync === 'function'
            ? linkFileAsync(single.path, single.content, batch.opts)
            : Promise.resolve(linkFile(single.path, single.content, batch.opts));
        p.then(single.resolve, single.reject);
        return;
      }
      linkFilesAsync(
        items.map((it) => ({ path: it.path, content: it.content })),
        batch.opts,
      ).then(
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

function stripQueryAndHash(id) {
  const qIdx = id.indexOf('?');
  const withoutQuery = qIdx === -1 ? id : id.slice(0, qIdx);
  const hIdx = withoutQuery.indexOf('#');
  return hIdx === -1 ? withoutQuery : withoutQuery.slice(0, hIdx);
}

function formatCompilerDiagnostics(diagnostics, rootDir = process.cwd(), colors = false) {
  return formatEsbuildDiagnostics(diagnostics, { rootDir, colors });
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
      const mod = await import(rolldownEntry);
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
function loadViteAndPlugin() {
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

const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
const RESOLVED_POLYFILLS_ID = '\0ngrs:polyfills.js';
const RESOLVED_ENTRY_ID = '\0ngrs:entry.js';

let cachedDartSassModule;
async function loadDartSassFallback(workspaceRoot) {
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

let cachedLightningCss;
function loadLightningCss() {
  if (cachedLightningCss !== undefined) {
    return cachedLightningCss;
  }
  try {
    const vitePkgPath = localRequire.resolve('vite/package.json');
    const viteReq = createRequire(vitePkgPath);
    cachedLightningCss = viteReq('lightningcss');
  } catch {
    cachedLightningCss = null;
  }
  return cachedLightningCss;
}

function shortContentHash(content) {
  return createHash('sha256').update(content).digest('hex').slice(0, 8).toUpperCase();
}

export function resolvePolyfillImportSpecifier(specifier, workspaceRoot, projectRoot) {
  const candidateWorkspace = path.resolve(workspaceRoot, specifier);
  if (fs.existsSync(candidateWorkspace) && fs.statSync(candidateWorkspace).isFile()) {
    return toPosixPath(candidateWorkspace);
  }
  const candidateProject = path.resolve(projectRoot, specifier);
  if (fs.existsSync(candidateProject) && fs.statSync(candidateProject).isFile()) {
    return toPosixPath(candidateProject);
  }
  const bases = [projectRoot, workspaceRoot, process.cwd()];
  for (const base of bases) {
    try {
      const req = createRequire(path.join(base, 'package.json'));
      return toPosixPath(req.resolve(specifier));
    } catch {
      // Try next base
    }
  }
  return specifier;
}

function createVirtualEntryPlugin(appOptions) {
  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport +
    polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') +
    '\n';
  const entryCode =
    (polyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  return {
    name: 'ngrs:application-virtual-entry',
    enforce: 'pre',
    resolveId(source) {
      if (source === VIRTUAL_POLYFILLS_ID) {
        return RESOLVED_POLYFILLS_ID;
      }
      if (source === VIRTUAL_ENTRY_ID) {
        return RESOLVED_ENTRY_ID;
      }
      return null;
    },
    load(id) {
      if (id === RESOLVED_POLYFILLS_ID) {
        return polyfillCode;
      }
      if (id === RESOLVED_ENTRY_ID) {
        return entryCode;
      }
      return null;
    },
  };
}

function resolveCssImportSpecifier(specifier, originatingFile, appOptions) {
  const cleaned = specifier.replace(/^~/, '');
  const origDir = originatingFile ? path.dirname(originatingFile) : appOptions.projectRoot;
  const tryWithCssExt = (candidate) => {
    for (const p of [candidate, `${candidate}.css`]) {
      if (fs.existsSync(p) && fs.statSync(p).isFile()) {
        return p;
      }
    }
    return null;
  };

  if (specifier.startsWith('.') || path.isAbsolute(specifier)) {
    const direct = tryWithCssExt(path.resolve(origDir, specifier));
    if (direct) return direct;
  }

  const searchDirs = [
    origDir,
    ...(appOptions.stylePreprocessorOptions?.includePaths || []),
    appOptions.projectSourceRoot,
    appOptions.projectRoot,
    appOptions.workspaceRoot,
    process.cwd(),
  ].filter(Boolean);

  for (const dir of searchDirs) {
    const localHit = tryWithCssExt(path.resolve(dir, cleaned));
    if (localHit) return localHit;
  }

  for (const dir of [origDir, appOptions.projectRoot, appOptions.workspaceRoot, process.cwd()].filter(
    Boolean,
  )) {
    try {
      const req = createRequire(path.join(dir, 'package.json'));
      return req.resolve(cleaned);
    } catch {
      try {
        const req = createRequire(path.join(dir, 'package.json'));
        return req.resolve(`${cleaned}.css`);
      } catch {
        // Try next directory
      }
    }
  }
  return path.resolve(origDir, cleaned);
}

function rebaseRelativeCssUrls(cssText, fromDir, toDir) {
  if (fromDir === toDir) {
    return cssText;
  }
  return cssText.replace(
    /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)/gi,
    (full, dq, sq, bare) => {
      const rawUrl = (dq ?? sq ?? bare ?? '').trim();
      if (
        !rawUrl ||
        /^(?:data:|https?:|\/\/|#|blob:|chrome:)/i.test(rawUrl) ||
        rawUrl.startsWith('/')
      ) {
        return full;
      }
      const qIdx = rawUrl.search(/[?#]/);
      const cleanRel = qIdx === -1 ? rawUrl : rawUrl.slice(0, qIdx);
      const suffix = qIdx === -1 ? '' : rawUrl.slice(qIdx);
      const absAsset = path.resolve(fromDir, cleanRel);
      let rebased = toPosixPath(path.relative(toDir, absAsset));
      if (!rebased.startsWith('.')) {
        rebased = `./${rebased}`;
      }
      const quote = dq !== undefined ? '"' : sq !== undefined ? "'" : '"';
      return `url(${quote}${rebased}${suffix}${quote})`;
    },
  );
}

async function inlineCssImportsFallback(absFile, appOptions, rootEntryDir, loadedFiles, visited) {
  const realOrAbs = path.resolve(absFile);
  if (visited.has(realOrAbs) || !fs.existsSync(realOrAbs)) {
    return '';
  }
  visited.add(realOrAbs);
  loadedFiles?.add(realOrAbs);

  const rawCss = await readFile(realOrAbs, 'utf8');
  const currentDir = path.dirname(realOrAbs);
  const externalImports = [];
  const importRe =
    /@import\s+(?:url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)|"([^"]+)"|'([^']+)')([^;\n]*);?/gi;

  const chunks = [];
  let lastIndex = 0;
  let match;
  while ((match = importRe.exec(rawCss)) !== null) {
    chunks.push(rebaseRelativeCssUrls(rawCss.slice(lastIndex, match.index), currentDir, rootEntryDir));
    lastIndex = importRe.lastIndex;
    const spec = (match[1] ?? match[2] ?? match[3] ?? match[4] ?? match[5] ?? '').trim();
    const mediaTail = (match[6] ?? '').trim();
    if (!spec || /^(?:https?:|\/\/|data:)/i.test(spec)) {
      externalImports.push(match[0]);
      continue;
    }
    const resolvedImp = resolveCssImportSpecifier(spec, realOrAbs, appOptions);
    if (fs.existsSync(resolvedImp) && fs.statSync(resolvedImp).isFile()) {
      const inlined = await inlineCssImportsFallback(
        resolvedImp,
        appOptions,
        rootEntryDir,
        loadedFiles,
        visited,
      );
      chunks.push(mediaTail ? `@media ${mediaTail} {\n${inlined}\n}` : inlined);
    } else {
      externalImports.push(match[0]);
    }
  }
  chunks.push(rebaseRelativeCssUrls(rawCss.slice(lastIndex), currentDir, rootEntryDir));
  const prefix = externalImports.length > 0 ? `${externalImports.join('\n')}\n` : '';
  return prefix + chunks.join('\n');
}

async function bundlePlainCssFile(absFile, appOptions, loadedFiles) {
  loadedFiles?.add(absFile);
  const rawPreview = await readFile(absFile, 'utf8');
  if (!/@import\b/i.test(rawPreview)) {
    return rawPreview;
  }

  const lcss = loadLightningCss();
  if (lcss && typeof lcss.bundleAsync === 'function') {
    try {
      const bundled = await lcss.bundleAsync({
        filename: absFile,
        minify: Boolean(appOptions.optimization.styles.minify),
        resolver: {
          read(filePath) {
            loadedFiles?.add(filePath);
            return fs.readFileSync(filePath, 'utf8');
          },
          resolve(specifier, originatingFile) {
            if (/^(?:https?:|\/\/|data:)/i.test(specifier)) {
              return specifier;
            }
            return resolveCssImportSpecifier(specifier, originatingFile, appOptions);
          },
        },
      });
      return Buffer.from(bundled.code).toString('utf8');
    } catch {
      // Fall back to pure-JS recursive `@import` bundler if non-standard CSS syntax trips lightningcss
    }
  }

  return inlineCssImportsFallback(
    absFile,
    appOptions,
    path.dirname(absFile),
    loadedFiles,
    new Set(),
  );
}

export async function compileGlobalStyleBundle(
  bundle,
  appOptions,
  onStyleDiagnostics,
  styleContext = null,
) {
  const sassCustomOpts = appOptions.stylePreprocessorOptions?.sass;
  const hasJsSassCallbacks = Boolean(
    sassCustomOpts &&
      (sassCustomOpts.functions !== undefined || sassCustomOpts.importers !== undefined),
  );
  const loadedFiles = styleContext?.loadedFiles ?? null;
  const localLoadedFiles = loadedFiles ?? new Set();
  const entryDirs = styleContext?.entryDirs ?? null;
  const workspaceUsesPostCss = hasWorkspacePostCss(
    appOptions.projectRoot,
    appOptions.workspaceRoot,
  );
  let primaryAbsStyleFile = path.join(
    appOptions.projectRoot || appOptions.workspaceRoot,
    `${bundle.name}.css`,
  );

  // Fast 100% Native Rust global stylesheet bundler (`@use`, `@forward`, recursive `.css` `@import`,
  // relative `url(...)` rebasing, and compression) when no custom JS Sass callbacks are registered!
  if (!hasJsSassCallbacks && typeof nativeBundleGlobalStyle === 'function') {
    for (let i = 0; i < bundle.files.length; i++) {
      const rawFile = bundle.files[i];
      const absFile = resolvePolyfillImportSpecifier(
        rawFile,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
      );
      if (!fs.existsSync(absFile)) {
        throw new Error(`Global stylesheet "${rawFile}" could not be found at "${absFile}".`);
      }
      if (i === 0) primaryAbsStyleFile = absFile;
      entryDirs?.push(path.dirname(absFile));
      localLoadedFiles.add(absFile);
    }
    const mergedIncludePaths = [...(appOptions.stylePreprocessorOptions?.includePaths || [])];
    for (const assetCfg of appOptions.assets || []) {
      if (assetCfg && typeof assetCfg.input === 'string' && !assetCfg.output) {
        const absInput = path.resolve(appOptions.workspaceRoot, assetCfg.input);
        if (!mergedIncludePaths.includes(absInput)) {
          mergedIncludePaths.push(absInput);
        }
      }
    }
    const assetMap = {};
    const resolvedAssets = styleContext?.resolvedAssets;
    if (Array.isArray(resolvedAssets)) {
      for (const item of resolvedAssets) {
        if (item?.destination && item?.source) {
          const cleanDest = toPosixPath(item.destination).replace(/^\/+/, '');
          if (cleanDest) {
            assetMap[cleanDest] = item.source;
          }
        }
      }
    }
    try {
      const nativeRes = nativeBundleGlobalStyle(bundle.files, {
        workspaceRoot: appOptions.workspaceRoot,
        projectRoot: appOptions.projectRoot,
        projectSourceRoot: appOptions.projectSourceRoot,
        includePaths: mergedIncludePaths,
        // Defer minification until after PostCSS/Tailwind runs when configured!
        minify: workspaceUsesPostCss ? false : Boolean(appOptions.optimization?.styles?.minify),
        removeSpecialComments: Boolean(
          appOptions.optimization?.styles?.removeSpecialComments ?? true,
        ),
        assetMap,
      });
      if (Array.isArray(nativeRes.loadedFiles)) {
        for (const lf of nativeRes.loadedFiles) {
          localLoadedFiles.add(lf);
        }
      }
      if (Array.isArray(nativeRes.warnings) && nativeRes.warnings.length > 0) {
        const silenced = Array.isArray(sassCustomOpts?.silenceDeprecations)
          ? new Set(sassCustomOpts.silenceDeprecations.map(String))
          : null;
        const filteredWarnings = silenced
          ? nativeRes.warnings.filter((w) => {
              const noteText =
                w.relatedInformation?.[0]?.message ||
                w.related_information?.[0]?.message ||
                '';
              if (
                (silenced.has('global-builtin') || silenced.has('import')) &&
                noteText.includes('Global built-in functions are deprecated')
              ) {
                return false;
              }
              if (
                silenced.has('color-functions') &&
                noteText.includes('https://sass-lang.com/d/color-functions')
              ) {
                return false;
              }
              return true;
            })
          : nativeRes.warnings;
        if (filteredWarnings.length > 0) {
          onStyleDiagnostics?.(filteredWarnings);
        }
      }
      let finalCss = nativeRes.css;
      if (workspaceUsesPostCss && finalCss.trim().length > 0) {
        finalCss = await applyWorkspacePostCss(finalCss, primaryAbsStyleFile, {
          projectRoot: appOptions.projectRoot,
          workspaceRoot: appOptions.workspaceRoot,
          loadedFiles: localLoadedFiles,
        });
      }
      if (appOptions.optimization?.styles?.minify && finalCss.trim().length > 0) {
        try {
          const lcss = loadLightningCss();
          if (lcss && typeof lcss.transform === 'function') {
            const out = lcss.transform({
              filename: `${bundle.name}.css`,
              code: Buffer.from(finalCss, 'utf8'),
              minify: true,
            });
            finalCss = Buffer.from(out.code).toString('utf8');
          } else if (workspaceUsesPostCss && typeof nativeCompileSassString === 'function') {
            finalCss = nativeCompileSassString(finalCss, null, true, false);
          }
        } catch {
          // Keep native Rust minified CSS
        }
      }
      return finalCss;
    } catch (nativeBundleErr) {
      const sass = await loadDartSassFallback(appOptions.workspaceRoot);
      if (!sass) {
        throw nativeBundleErr;
      }
    }
  }

  const parts = [];
  let allInputsAlreadyMinified = bundle.files.length > 0 && Boolean(appOptions.optimization.styles.minify);
  for (const rawFile of bundle.files) {
    const absFile = resolvePolyfillImportSpecifier(
      rawFile,
      appOptions.workspaceRoot,
      appOptions.projectRoot,
    );
    if (!fs.existsSync(absFile)) {
      throw new Error(`Global stylesheet "${rawFile}" could not be found at "${absFile}".`);
    }
    entryDirs?.push(path.dirname(absFile));
    localLoadedFiles.add(absFile);
    const lower = absFile.toLowerCase();
    if (lower.endsWith('.scss') || lower.endsWith('.sass')) {
      const sassCustomOpts = appOptions.stylePreprocessorOptions.sass;
      const sassLoadPaths = [
        ...new Set(
          [
            path.dirname(absFile),
            ...(appOptions.stylePreprocessorOptions.includePaths || []),
            appOptions.projectSourceRoot,
            appOptions.projectRoot ? path.join(appOptions.projectRoot, 'src') : null,
            appOptions.projectRoot,
            appOptions.workspaceRoot,
          ].filter(Boolean),
        ),
      ];
      const hasJsSassCallbacks =
        sassCustomOpts &&
        (sassCustomOpts.functions !== undefined || sassCustomOpts.importers !== undefined);
      let compiledCss = null;
      let nativeError = null;
      if (
        !hasJsSassCallbacks &&
        (typeof compileSassWithDeps === 'function' || typeof nativeCompileSass === 'function')
      ) {
        try {
          if (typeof compileSassWithDeps === 'function') {
            const minifyFlag = Boolean(appOptions.optimization.styles.minify);
            const globalSassCacheKey = appOptions.workspaceRoot
              ? createHash('sha256')
                  .update(
                    JSON.stringify([
                      absFile,
                      sassLoadPaths,
                      minifyFlag,
                      sassCustomOpts?.silenceDeprecations || null,
                    ]),
                  )
                  .digest('hex')
                  .slice(0, 32)
              : null;
            let cacheHit = false;
            if (globalSassCacheKey && typeof diskCacheGet === 'function') {
              try {
                const rawCached = diskCacheGet(
                  appOptions.workspaceRoot,
                  'global-sass',
                  globalSassCacheKey,
                );
                if (typeof rawCached === 'string') {
                  const cached = JSON.parse(rawCached);
                  if (
                    cached &&
                    typeof cached.css === 'string' &&
                    Array.isArray(cached.deps) &&
                    cached.deps.length > 0 &&
                    cached.deps.every(([depPath, savedMtime, savedSize]) => {
                      try {
                        const st = fs.statSync(depPath);
                        return st.mtimeMs === savedMtime && st.size === savedSize;
                      } catch {
                        return false;
                      }
                    })
                  ) {
                    compiledCss = cached.css;
                    for (const [depPath] of cached.deps) {
                      localLoadedFiles.add(depPath);
                    }
                    cacheHit = true;
                  }
                }
              } catch {
                // Fall through to live compilation on corrupted cache entry
              }
            }
            if (!cacheHit) {
              const nativeRes = compileSassWithDeps(absFile, sassLoadPaths, minifyFlag);
              compiledCss = nativeRes.css;
              const depPaths = new Set([absFile]);
              if (Array.isArray(nativeRes.loadedFiles)) {
                for (const lf of nativeRes.loadedFiles) {
                  localLoadedFiles.add(lf);
                  depPaths.add(lf);
                }
              }
              let hasVisibleWarnings = false;
              if (Array.isArray(nativeRes.warnings) && nativeRes.warnings.length > 0) {
                const silenced = Array.isArray(sassCustomOpts?.silenceDeprecations)
                  ? new Set(sassCustomOpts.silenceDeprecations.map(String))
                  : null;
                const filteredWarnings = silenced
                  ? nativeRes.warnings.filter((w) => {
                      const noteText =
                        w.relatedInformation?.[0]?.message ||
                        w.related_information?.[0]?.message ||
                        '';
                      if (
                        (silenced.has('global-builtin') || silenced.has('import')) &&
                        noteText.includes('Global built-in functions are deprecated')
                      ) {
                        return false;
                      }
                      if (
                        silenced.has('color-functions') &&
                        noteText.includes('https://sass-lang.com/d/color-functions')
                      ) {
                        return false;
                      }
                      return true;
                    })
                  : nativeRes.warnings;
                if (filteredWarnings.length > 0) {
                  hasVisibleWarnings = true;
                  onStyleDiagnostics?.(filteredWarnings);
                }
              }
              if (
                !hasVisibleWarnings &&
                globalSassCacheKey &&
                appOptions.workspaceRoot &&
                typeof diskCacheSet === 'function'
              ) {
                try {
                  const deps = [];
                  for (const dp of depPaths) {
                    const st = fs.statSync(dp);
                    deps.push([dp, st.mtimeMs, st.size]);
                  }
                  diskCacheSet(
                    appOptions.workspaceRoot,
                    'global-sass',
                    globalSassCacheKey,
                    JSON.stringify({ css: compiledCss, deps }),
                  );
                } catch {
                  // Best-effort persistent disk cache
                }
              }
            }
          } else {
            compiledCss = nativeCompileSass(
              absFile,
              sassLoadPaths,
              Boolean(appOptions.optimization.styles.minify),
            );
          }
        } catch (err) {
          nativeError = err;
          compiledCss = null;
        }
      }
      if (compiledCss === null) {
        const sass = await loadDartSassFallback(appOptions.workspaceRoot);
        if (!sass) {
          if (nativeError) {
            throw nativeError;
          }
          if (hasJsSassCallbacks) {
            throw new Error(
              `Custom JavaScript Sass functions/importers for "${absFile}" require installing the "sass" package (e.g. npm i -D sass).`,
            );
          }
          throw new Error(
            `Global stylesheet "${absFile}" uses Sass/SCSS, and native compilation is unavailable.`,
          );
        }
        const jsSassWarnings = [];
        const userLogger = sassCustomOpts?.logger;
        const compiled = sass.compile(absFile, {
          loadPaths: sassLoadPaths,
          syntax: lower.endsWith('.sass') ? 'indented' : 'scss',
          style: appOptions.optimization.styles.minify ? 'compressed' : 'expanded',
          quietDeps: true,
          ...(sassCustomOpts || {}),
          logger: {
            ...(userLogger || {}),
            warn(text, warnOpts) {
              userLogger?.warn?.(text, warnOpts);
              const span = warnOpts?.span;
              let warnFile;
              if (span?.url && span.url.protocol === 'file:') {
                try {
                  warnFile = toPosixPath(fileURLToPath(span.url));
                } catch {
                  warnFile = undefined;
                }
              }
              const notes = [];
              if (warnOpts?.deprecation) {
                notes.push({ message: String(text || '').trimEnd() });
              } else if (warnOpts?.stack && !span) {
                notes.push({ message: String(warnOpts.stack).trimEnd() });
              }
              jsSassWarnings.push({
                code: 0,
                category: 'warning',
                message: warnOpts?.deprecation ? 'Deprecation' : String(text || '').trimEnd(),
                file: warnFile || toPosixPath(absFile),
                length: 1,
                line: span?.start ? span.start.line + 1 : undefined,
                column: span?.start ? span.start.column + 1 : undefined,
                character: span?.start ? span.start.column : undefined,
                lineText:
                  typeof span?.context === 'string'
                    ? span.context.replace(/\r?\n$/, '')
                    : undefined,
                source: 'sass',
                plugin: 'angular-sass',
                relatedInformation: notes.length > 0 ? notes : undefined,
              });
            },
          },
        });
        if (jsSassWarnings.length > 0) {
          onStyleDiagnostics?.(jsSassWarnings);
        }
        if (Array.isArray(compiled.loadedUrls)) {
          for (const u of compiled.loadedUrls) {
            if (u && u.protocol === 'file:') {
              try {
                localLoadedFiles.add(fileURLToPath(u));
              } catch {
                // Ignore non-file URL
              }
            }
          }
        }
        compiledCss = compiled.css;
      }
      // If compiled SCSS still contains plain CSS `@import`s (e.g. `@import "pkg.css"` or nested `@use 'global'` -> `@import "./tokens.css"`), inline local ones
      if (/@import\b/i.test(compiledCss)) {
        const tmpInlined = await (async () => {
          const importRe =
            /@import\s+(?:url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)|"([^"]+)"|'([^']+)')([^;\n]*);?/gi;
          let lastIdx = 0;
          let m;
          const segs = [];
          const extImps = [];
          const baseDir = path.dirname(absFile);
          const originCandidates = [absFile, ...localLoadedFiles];
          while ((m = importRe.exec(compiledCss)) !== null) {
            segs.push(compiledCss.slice(lastIdx, m.index));
            lastIdx = importRe.lastIndex;
            const spec = (m[1] ?? m[2] ?? m[3] ?? m[4] ?? m[5] ?? '').trim();
            const mediaTail = (m[6] ?? '').trim();
            if (!spec || /^(?:https?:|\/\/|data:)/i.test(spec)) {
              extImps.push(m[0]);
              continue;
            }
            let resolvedImp = '';
            for (const originFile of originCandidates) {
              const cand = resolveCssImportSpecifier(spec, originFile, appOptions);
              if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
                resolvedImp = cand;
                break;
              }
            }
            if (resolvedImp) {
              const inlined = await inlineCssImportsFallback(
                resolvedImp,
                appOptions,
                baseDir,
                localLoadedFiles,
                new Set(),
              );
              segs.push(mediaTail ? `@media ${mediaTail} {\n${inlined}\n}` : inlined);
            } else {
              extImps.push(m[0]);
            }
          }
          segs.push(compiledCss.slice(lastIdx));
          return (extImps.length > 0 ? `${extImps.join('\n')}\n` : '') + segs.join('\n');
        })();
        compiledCss = tmpInlined;
      }
      parts.push(compiledCss);
    } else {
      allInputsAlreadyMinified = false;
      parts.push(await bundlePlainCssFile(absFile, appOptions, localLoadedFiles));
    }
  }

  let css = parts.join('\n');
  if (workspaceUsesPostCss && css.trim().length > 0) {
    css = await applyWorkspacePostCss(css, primaryAbsStyleFile, {
      projectRoot: appOptions.projectRoot,
      workspaceRoot: appOptions.workspaceRoot,
      loadedFiles: localLoadedFiles,
    });
    allInputsAlreadyMinified = false;
  }
  if (appOptions.optimization.styles.minify && !allInputsAlreadyMinified && css.trim().length > 0) {
    try {
      const lcss = loadLightningCss();
      if (lcss && typeof lcss.transform === 'function') {
        const out = lcss.transform({
          filename: `${bundle.name}.css`,
          code: Buffer.from(css, 'utf8'),
          minify: true,
        });
        css = Buffer.from(out.code).toString('utf8');
      } else if (typeof nativeCompileSassString === 'function') {
        css = nativeCompileSassString(css, null, true, false);
      } else {
        const { vite, isRolldownVite } = await loadViteAndPlugin();
        if (isRolldownVite) {
          const sass = await loadDartSassFallback(appOptions.workspaceRoot);
          if (sass) {
            css = sass.compileString(css, { style: 'compressed' }).css;
          }
        } else if (typeof vite.transformWithEsbuild === 'function') {
          const minified = await vite.transformWithEsbuild(css, `${bundle.name}.css`, {
            loader: 'css',
            minify: true,
            legalComments: appOptions.optimization.styles.removeSpecialComments ? 'none' : 'inline',
          });
          css = minified.code;
        }
      }
    } catch {
      // Keep compiled CSS if minifier encounters non-standard syntax
    }
  }
  return css;
}

async function compileGlobalScriptBundle(bundle, appOptions) {
  const parts = [];
  for (const rawFile of bundle.files) {
    const absFile = resolvePolyfillImportSpecifier(
      rawFile,
      appOptions.workspaceRoot,
      appOptions.projectRoot,
    );
    if (!fs.existsSync(absFile)) {
      throw new Error(`Global script "${rawFile}" could not be found at "${absFile}".`);
    }
    parts.push(await readFile(absFile, 'utf8'));
  }

  let js = parts.join('\n;\n');
  if (appOptions.optimization.scripts && js.trim().length > 0) {
    const { vite } = await loadViteAndPlugin();
    if ('minify' in vite && typeof vite.minify === 'function') {
      const minified = await vite.minify(`${bundle.name}.js`, js, {
        sourcemap: false,
      });
      js = minified.code;
    } else if (typeof vite.transformWithEsbuild === 'function') {
      const minified = await vite.transformWithEsbuild(js, `${bundle.name}.js`, {
        loader: 'js',
        minify: true,
      });
      js = minified.code;
    }
  }
  return js;
}

const MODULE_PRELOAD_MAX = 10;
const LICENSE_FILES = ['LICENSE', 'LICENSE.txt', 'LICENSE.md'];
const CUSTOM_LICENSE_PREFIX = 'see license in ';
const LICENSE_SEPARATOR = `${'-'.repeat(80)}\n`;

function collectInitialModulePreloads(emittedOutputs) {
  const chunkByFileName = new Map();
  const depthByFileName = new Map();
  const queue = [];

  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      chunkByFileName.set(item.fileName, item);
      if (item.isEntry) {
        depthByFileName.set(item.fileName, 0);
        queue.push(item.fileName);
      }
    }
  }

  for (let i = 0; i < queue.length; i++) {
    const fileName = queue[i];
    const parentDepth = depthByFileName.get(fileName) ?? 0;
    const chunk = chunkByFileName.get(fileName);
    if (!chunk) continue;
    for (const staticImp of chunk.imports || []) {
      if (!depthByFileName.has(staticImp) && chunkByFileName.has(staticImp)) {
        depthByFileName.set(staticImp, parentDepth + 1);
        queue.push(staticImp);
      }
    }
  }

  const candidates = [];
  for (const [fileName, depth] of depthByFileName.entries()) {
    const chunk = chunkByFileName.get(fileName);
    if (!chunk || chunk.isEntry || depth < 1) {
      continue;
    }
    candidates.push({ fileName, depth });
  }
  candidates.sort((a, b) => a.depth - b.depth);
  return candidates.slice(0, MODULE_PRELOAD_MAX).map((c) => c.fileName);
}

async function rewriteAndCollectCssMediaAssets({
  css,
  targetCssFileName,
  candidateDirs,
  appOptions,
  mediaSubdir,
  hashMedia,
  emittedMediaMap,
}) {
  if (!css || !css.includes('url(')) {
    return css;
  }
  const searchDirs = [
    ...candidateDirs,
    ...(appOptions.stylePreprocessorOptions?.includePaths || []),
    appOptions.projectSourceRoot,
    appOptions.projectRoot,
    appOptions.workspaceRoot,
  ].filter(Boolean);

  const urlRe = /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)/gi;
  const matches = [...css.matchAll(urlRe)];
  if (matches.length === 0) {
    return css;
  }

  let out = '';
  let lastIndex = 0;
  const cssDirPosix = path.posix.dirname(toPosixPath(targetCssFileName));

  for (const match of matches) {
    const start = match.index ?? 0;
    out += css.slice(lastIndex, start);
    lastIndex = start + match[0].length;

    const dq = match[1];
    const sq = match[2];
    const bare = match[3];
    const rawUrl = (dq ?? sq ?? bare ?? '').trim();
    if (
      !rawUrl ||
      /^(?:data:|https?:|\/\/|#|blob:|chrome:)/i.test(rawUrl) ||
      rawUrl.startsWith('/')
    ) {
      out += match[0];
      continue;
    }

    const qIdx = rawUrl.search(/[?#]/);
    const cleanRel = qIdx === -1 ? rawUrl : rawUrl.slice(0, qIdx);
    const suffix = qIdx === -1 ? '' : rawUrl.slice(qIdx);

    let resolvedSource = null;
    for (const baseDir of searchDirs) {
      const cand = path.resolve(baseDir, cleanRel);
      if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        resolvedSource = cand;
        break;
      }
    }

    if (!resolvedSource) {
      out += match[0];
      continue;
    }

    let mediaRecord = emittedMediaMap.get(resolvedSource);
    if (!mediaRecord) {
      const buf = await readFile(resolvedSource);
      const ext = path.extname(resolvedSource);
      const stem = path.basename(resolvedSource, ext);
      const destBase = hashMedia
        ? `${stem}-${shortContentHash(buf)}${ext}`
        : `${stem}${ext}`;
      const destRelPosix = toPosixPath(
        mediaSubdir ? path.posix.join(toPosixPath(mediaSubdir), destBase) : destBase,
      );
      mediaRecord = {
        source: resolvedSource,
        destRelPosix,
        bytes: buf,
        size: buf.byteLength,
      };
      emittedMediaMap.set(resolvedSource, mediaRecord);
    }

    let relHref = path.posix.relative(cssDirPosix, mediaRecord.destRelPosix);
    if (!relHref.startsWith('.')) {
      relHref = `./${relHref}`;
    }
    const quote = dq !== undefined ? '"' : sq !== undefined ? "'" : '';
    out += `url(${quote}${relHref}${suffix}${quote})`;
  }

  out += css.slice(lastIndex);
  return out;
}

async function extractThirdPartyLicenses(inputPaths, workspaceRoot) {
  let content = `\n${LICENSE_SEPARATOR}`;
  const seenPaths = new Set();
  const seenPackages = new Set();

  for (const rawInputPath of inputPaths) {
    if (!rawInputPath || typeof rawInputPath !== 'string' || rawInputPath.startsWith('\0')) {
      continue;
    }
    const cleanPath = stripQueryAndHash(rawInputPath);
    if (seenPaths.has(cleanPath)) {
      continue;
    }
    seenPaths.add(cleanPath);
    if (!cleanPath.includes('node_modules')) {
      continue;
    }

    let baseDirectory = path.isAbsolute(cleanPath)
      ? cleanPath
      : path.join(workspaceRoot, cleanPath);
    let nameOrScope;
    let nameOrFile;
    let found = false;
    while (baseDirectory !== path.dirname(baseDirectory)) {
      const segment = path.basename(baseDirectory);
      if (segment === 'node_modules') {
        found = true;
        break;
      }
      nameOrFile = nameOrScope;
      nameOrScope = segment;
      baseDirectory = path.dirname(baseDirectory);
    }
    if (!found || !nameOrScope) {
      continue;
    }

    const packageName = nameOrScope.startsWith('@')
      ? `${nameOrScope}/${nameOrFile}`
      : nameOrScope;
    const packageDirectory = path.join(baseDirectory, packageName);
    const packageJsonPath = path.join(packageDirectory, 'package.json');
    let packageJson;
    try {
      packageJson = JSON.parse(await readFile(packageJsonPath, 'utf8'));
    } catch {
      continue;
    }

    const packageId = `${packageName}@${packageJson.version}`;
    if (seenPackages.has(packageId)) {
      continue;
    }
    seenPackages.add(packageId);

    let licenseText = '';
    if (
      typeof packageJson.license === 'string' &&
      packageJson.license.toLowerCase().startsWith(CUSTOM_LICENSE_PREFIX)
    ) {
      const customFile = path.normalize(
        packageJson.license.slice(CUSTOM_LICENSE_PREFIX.length).trim(),
      );
      if (!customFile.startsWith('..') && !path.isAbsolute(customFile)) {
        try {
          licenseText = await readFile(path.join(packageDirectory, customFile), 'utf8');
        } catch {
          // Ignore missing custom license file
        }
      }
    } else {
      for (const candidate of LICENSE_FILES) {
        try {
          licenseText = await readFile(path.join(packageDirectory, candidate), 'utf8');
          break;
        } catch {
          // Try next candidate
        }
      }
    }

    content += `Package: ${packageJson.name}\n`;
    content += `License: ${JSON.stringify(packageJson.license, null, 2)}\n`;
    content += `\n${licenseText}\n`;
    content += LICENSE_SEPARATOR;
  }

  return content;
}

function classifyBundlerOutputs(emittedOutputs) {
  const chunkByFileName = new Map();
  const initialChunkNames = new Map();

  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      chunkByFileName.set(item.fileName, item);
      if (item.isEntry) {
        const entryName =
          item.name ||
          (item.facadeModuleId && !item.facadeModuleId.startsWith('\0')
            ? getEntryPointName(item.facadeModuleId)
            : '-');
        initialChunkNames.set(item.fileName, entryName);
      }
    }
  }

  // BFS transitive static imports from entry chunks (1:1 with `findTransitiveInitialFiles` in @angular/build)
  const queue = [...initialChunkNames.keys()];
  for (let i = 0; i < queue.length; i++) {
    const fileName = queue[i];
    const chunk = chunkByFileName.get(fileName);
    if (!chunk) continue;
    for (const staticImp of chunk.imports || []) {
      if (!initialChunkNames.has(staticImp) && chunkByFileName.has(staticImp)) {
        initialChunkNames.set(staticImp, '-');
        queue.push(staticImp);
      }
    }
  }

  const classified = [];
  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      const isInitial = initialChunkNames.has(item.fileName);
      let displayName = '-';
      if (isInitial) {
        displayName = initialChunkNames.get(item.fileName) ?? '-';
      } else if (item.isDynamicEntry) {
        if (item.facadeModuleId && !item.facadeModuleId.startsWith('\0')) {
          displayName = getEntryPointName(item.facadeModuleId);
        } else if (item.name && item.name !== 'chunk') {
          displayName = item.name.replace(/[\\/.]/g, '-');
        }
      }
      classified.push({
        kind: 'chunk',
        item,
        fileName: item.fileName,
        name: displayName,
        initial: isInitial,
        contents: item.code,
        size: Buffer.byteLength(item.code, 'utf8'),
      });
    } else if (item.type === 'asset') {
      const size =
        typeof item.source === 'string'
          ? Buffer.byteLength(item.source, 'utf8')
          : item.source.byteLength;
      const isCss = item.fileName.endsWith('.css');
      const stem = isCss
        ? path.basename(item.fileName, '.css').replace(/-[A-Za-z0-9_-]{8,}$/, '') || '-'
        : '-';
      classified.push({
        kind: 'asset',
        item,
        fileName: item.fileName,
        name: stem,
        initial: isCss,
        contents: item.source,
        size,
      });
    }
  }

  return classified;
}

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

function isBundlingOptimizationDisabledByEnv() {
  const raw = process.env.NGRS_OPTIMIZE_FOR_BUNDLING;
  return raw === '0' || raw === 'false';
}

async function executeDirectRolldownBrowserBuild({
  rolldownMod,
  appOptions,
  browserOutDir,
  entryInputs,
  externalPatterns,
  defineMap,
  browserBundlerOptions,
  resolvedTsconfig,
  programOpts,
  prewarmedCompilerPromise,
  hasComponentStyleBudget,
  hasCustomJsSass,
  recordDiagnostics,
  compilerErrors,
  setCollectedStyles,
}) {
  const enableSourceMap = Boolean(appOptions.sourceMap.scripts);
  const linkerJitMode = !appOptions.aot;
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && !linkerJitMode && !isBundlingOptimizationDisabledByEnv(),
  );
  const enableCssVarNamespacing = detectWorkspaceCssVarNamespacing(appOptions.workspaceRoot);
  const includePaths = programOpts.styleIncludePaths || [];

  const timingEnabled = process.env.NGRS_TIMING === '1';
  const t0 = timingEnabled ? performance.now() : 0;
  const opened = await (
    prewarmedCompilerPromise ??
    Promise.resolve().then(() => NgrsProgram.open(resolvedTsconfig, programOpts))
  );
  const tOpenDone = timingEnabled ? performance.now() : 0;

  // Handle custom JS Sass callbacks or external `.scss` fallback if needed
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
        cssText = sass.compile(absStylePath, {
          loadPaths: includePaths,
          syntax: absStylePath.toLowerCase().endsWith('.sass') ? 'indented' : 'scss',
          style: 'expanded',
          ...(appOptions.stylePreprocessorOptions?.sass || {}),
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

  // Apply PostCSS / Tailwind v3 & v4 to component stylesheets when configured in the workspace
  if (hasWorkspacePostCss(appOptions.projectRoot, appOptions.workspaceRoot)) {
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

  if (hasComponentStyleBudget) {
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

  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  /** @type {Record<string, { mtimeMs: number, size: number, key: string }>} */
  let linkerStatIndex = {};
  if (typeof diskCacheGet === 'function') {
    try {
      const rawStatIdx = diskCacheGet(linkerCacheDir, 'linker-meta', 'stat-index.json');
      if (typeof rawStatIdx === 'string') {
        const parsed = JSON.parse(rawStatIdx);
        if (parsed && typeof parsed === 'object') {
          linkerStatIndex = parsed;
        }
      }
    } catch {
      linkerStatIndex = {};
    }
  }
  let linkerStatIndexDirty = false;
  // Start background TypeScript + Angular template type-checking immediately so it overlaps
  // across BOTH `rolldown()` scanning/linking AND `bundle.write()` rendering/minifying!
  opened.startDeferredTypecheck();
  let pendingDeferredTypecheck = true;
  const pendingLinkerCacheWrites = [];
  let linkerCalls = 0;
  let linkerCacheHits = 0;
  let linkerRayonRuns = 0;
  let linkerTotalMs = 0;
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

  const aliasRecord = {};
  let hasAliasEntries = false;
  for (const r of appOptions.fileReplacements || []) {
    const repAbs = path.resolve(appOptions.workspaceRoot, r.replace);
    if (/\.[cm]?tsx?$/i.test(repAbs) && !/\.d\.[cm]?ts$/i.test(repAbs)) {
      // `.ts` `fileReplacements` are overlaid inside `NgrsProgram` under `repAbs` so full Angular
      // AOT compilation & typechecking apply to `r.with`!
      continue;
    }
    const withAbs = path.resolve(appOptions.workspaceRoot, r.with);
    aliasRecord[repAbs] = [withAbs];
    hasAliasEntries = true;
  }

  const modeEnv = appOptions.optimization.scripts ? 'production' : 'development';
  const defaultConditions = ['es2022', 'es2015', 'module', 'import', 'browser', modeEnv, 'default'];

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
      moduleTypes: DIRECT_STATIC_ASSET_MODULE_TYPES,
      onLog(level, log, defaultHandler) {
        if (level === 'error') {
          defaultHandler(level, log);
        }
      },
      resolve: {
        symlinks: !appOptions.preserveSymlinks,
        tsconfigFilename: bundlerTsconfig,
        alias: hasAliasEntries ? aliasRecord : undefined,
        conditionNames: appOptions.conditions?.length ? appOptions.conditions : defaultConditions,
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
              const mod = opened.getEmittedModule(cleanId);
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
            if (pendingDeferredTypecheck) {
              opened.startDeferredTypecheck();
            }
          },
          async generateBundle() {
            if (pendingDeferredTypecheck) {
              pendingDeferredTypecheck = false;
              const tTcWaitStart = timingEnabled ? performance.now() : 0;
              const diags = await opened.finishDeferredTypecheckAsync();
              if (timingEnabled) {
                const tNow = performance.now();
                console.error(
                  `[ngrs:timing:build] open=${Math.round(tOpenDone - t0)}ms fallbackSass=${Math.round(tFallbackDone - tOpenDone)}ms(${fallbackScss.length}) rolldownScan=${Math.round(tBuildEnd - tBuildStart)}ms ivyLinker=${Math.round(linkerTotalMs)}ms(calls=${linkerCalls},hits=${linkerCacheHits},linked=${linkerRayonRuns}) rolldownRenderMinify=${Math.round(tTcWaitStart - tRenderStart)}ms typecheckTailWait=${Math.round(tNow - tTcWaitStart)}ms rss=${Math.round(process.memoryUsage().rss / 1048576)}MiB`,
                );
              }
              if (typeof purgeMemory === 'function') {
                purgeMemory();
              }
              recordDiagnostics(diags);
              if (compilerErrors.length > 0) {
                this.error(compilerErrors.join('\n'));
              }
            } else if (timingEnabled) {
              const tNow = performance.now();
              console.error(
                `[ngrs:timing:build] open=${Math.round(tOpenDone - t0)}ms fallbackSass=${Math.round(tFallbackDone - tOpenDone)}ms(${fallbackScss.length}) rolldownScan=${Math.round(tBuildEnd - tBuildStart)}ms ivyLinker=${Math.round(linkerTotalMs)}ms(calls=${linkerCalls},hits=${linkerCacheHits},linked=${linkerRayonRuns}) rolldownRenderMinify=${Math.round(tNow - tRenderStart)}ms typecheckTailWait=0ms rss=${Math.round(process.memoryUsage().rss / 1048576)}MiB`,
              );
            }
          },
        },
        {
          name: 'ngrs:ivy-linker',
          transform: {
            filter: {
              id: /\.[cm]?js(?:$|\?)/,
              code: /(?:ngDeclare|setClassMetadata|setClassDebugInfo|static\s+ɵ|InjectionToken|\\u0275)/,
            },
            handler(code, id) {
              if (id.startsWith('\0')) return null;
              const tLinkStart = timingEnabled ? performance.now() : 0;
              const cleanId = stripQueryAndHash(id);
              const posixId = toPosixPath(cleanId);
              if (!/\.[cm]?js$/.test(posixId)) return null;
              const isNodeModules = posixId.includes('/node_modules/');

              const canOptimizeWithoutLinking =
                isNodeModules &&
                optimizeForBundling &&
                (posixId.includes('/node_modules/@angular/') ||
                  code.includes('setClassMetadata') ||
                  code.includes('setClassDebugInfo') ||
                  code.includes('static ɵ') ||
                  code.includes('InjectionToken'));

              if (
                !canOptimizeWithoutLinking &&
                !needsLinking(cleanId, code) &&
                !code.includes('\\u0275')
              ) {
                return null;
              }

              const wantLinkerSourceMap = isNodeModules
                ? Boolean(appOptions.sourceMap.vendor)
                : enableSourceMap;
              const linkOpts = {
                sourceMapping: wantLinkerSourceMap,
                linkerJitMode,
                unknownDeclarationVersionHandling: 'error',
                optimizeForBundling,
                enableCssVarNamespacing,
              };
              const cachePrefix = `${COMPILER_CACHE_VERSION}|${wantLinkerSourceMap ? 1 : 0}|${linkerJitMode ? 1 : 0}|error|${optimizeForBundling ? 1 : 0}|${enableCssVarNamespacing ? 1 : 0}|`;
              const statIndexKey = isNodeModules ? `${cachePrefix}${cleanId}` : '';
              let fileStat = null;
              let cacheKey = '';
              if (isNodeModules) {
                const statEntry = linkerStatIndex[statIndexKey];
                if (statEntry) {
                  try {
                    fileStat = fs.statSync(cleanId);
                    if (fileStat.mtimeMs === statEntry.mtimeMs && fileStat.size === statEntry.size) {
                      cacheKey = statEntry.key;
                    }
                  } catch {
                    fileStat = null;
                  }
                }
                if (!cacheKey) {
                  cacheKey = fastSha1Hex(cachePrefix, code);
                }
              }

              if (cacheKey) {
                let cached = directLinkerMemoryCache.get(cacheKey) ?? null;
                if (!cached && typeof diskCacheGet === 'function') {
                  try {
                    if (!wantLinkerSourceMap) {
                      const cachedCode = diskCacheGet(
                        linkerCacheDir,
                        'linker',
                        `${cacheKey}.js`,
                      );
                      if (typeof cachedCode === 'string') {
                        cached = { code: cachedCode, sourceMap: null };
                        directLinkerMemoryCache.set(cacheKey, cached);
                      }
                    } else {
                      const raw = diskCacheGet(
                        linkerCacheDir,
                        'linker',
                        `${cacheKey}.json`,
                      );
                      if (typeof raw === 'string') {
                        const parsed = JSON.parse(raw);
                        if (parsed && typeof parsed.code === 'string') {
                          cached = parsed;
                          directLinkerMemoryCache.set(cacheKey, cached);
                        }
                      }
                    }
                  } catch {
                    cached = null;
                  }
                }
                if (cached) {
                  if (timingEnabled) {
                    linkerCalls += 1;
                    linkerCacheHits += 1;
                    linkerTotalMs += performance.now() - tLinkStart;
                  }
                  return {
                    code: cached.code,
                    map: wantLinkerSourceMap && cached.sourceMap ? cached.sourceMap : null,
                  };
                }
              }

              const pluginCtx = this;
              return (async () => {
                if (timingEnabled) {
                  linkerCalls += 1;
                  linkerRayonRuns += 1;
                }
                const result = await enqueueDirectLinkFileRayon(cleanId, code, linkOpts);
                if (timingEnabled) {
                  linkerTotalMs += performance.now() - tLinkStart;
                }
                if (result.diagnostics?.length) {
                  recordDiagnostics(result.diagnostics);
                  const hasErr = result.diagnostics.some((d) => d.category === 'error');
                  if (hasErr) {
                    pluginCtx.error(compilerErrors.join('\n') || 'Angular Ivy Linker failed.');
                  }
                }
                if (!result.linked) {
                  return null;
                }
                if (cacheKey && (!result.diagnostics || result.diagnostics.length === 0)) {
                  const entry = {
                    code: result.code,
                    sourceMap: wantLinkerSourceMap ? (result.sourceMap ?? null) : null,
                  };
                  directLinkerMemoryCache.set(cacheKey, entry);
                  pendingLinkerCacheWrites.push({
                    key: cacheKey,
                    entry,
                    sourceMapping: wantLinkerSourceMap,
                  });
                  if (statIndexKey) {
                    try {
                      const st = fileStat || fs.statSync(cleanId);
                      linkerStatIndex[statIndexKey] = {
                        mtimeMs: st.mtimeMs,
                        size: st.size,
                        key: cacheKey,
                      };
                      linkerStatIndexDirty = true;
                    } catch {
                      // Best-effort stat index
                    }
                  }
                }
                return {
                  code: result.code,
                  map: wantLinkerSourceMap && result.sourceMap ? result.sourceMap : null,
                };
              })();
            },
          },
        },
      ],
    });

    const writeOut = await bundle.write({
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

    if (pendingLinkerCacheWrites.length > 0 || linkerStatIndexDirty) {
      try {
        if (pendingLinkerCacheWrites.length > 0 && typeof diskCacheSetBatch === 'function') {
          diskCacheSetBatch(
            linkerCacheDir,
            'linker',
            pendingLinkerCacheWrites.map(({ key, entry, sourceMapping }) => ({
              key: sourceMapping ? `${key}.json` : `${key}.js`,
              value: sourceMapping ? JSON.stringify(entry) : entry.code,
            })),
          );
        }
        if (linkerStatIndexDirty && typeof diskCacheSet === 'function') {
          diskCacheSet(
            linkerCacheDir,
            'linker-meta',
            'stat-index.json',
            JSON.stringify(linkerStatIndex),
          );
        }
      } catch {
        // Ignore read-only cache dir errors
      }
    }

    return writeOut;
  } finally {
    if (bundle) {
      await bundle.close().catch(() => {});
    }
    if (pendingDeferredTypecheck) {
      pendingDeferredTypecheck = false;
      await opened.finishDeferredTypecheckAsync().catch(() => {});
    }
  }
}

/**
 * Executes a single production/development browser (and optional server) build for a normalized
 * `@ngrs/build` application configuration using native Rust Rolldown directly in one-shot builds
 * (with `vite.build` fallback when watch mode, custom Vite plugins, or Vite 6/7 is active).
 *
 * @param {import('../../workspace.mjs').NormalizedApplicationOptions} appOptions
 * @param {object} [logger]
 * @param {object} [extensions]
 */
export async function executeApplicationBuild(
  appOptions,
  logger = createConsoleLogger(appOptions.verbose),
  extensions = {},
) {
  const colors = resolveColorsOption(appOptions.colors);
  const progressTitle = extensions?.rebuild ? 'Changes detected. Rebuilding...' : 'Building...';
  const startTime = performance.now();
  const { outputOptions } = appOptions;
  const browserOutDir = outputOptions.browserDir;

  const compilerWarnings = [];
  const compilerErrors = [];

  const recordDiagnostics = (diags) => {
    const formatted = formatCompilerDiagnostics(diags, appOptions.workspaceRoot, colors);
    for (const w of formatted.warnings) {
      if (!compilerWarnings.includes(w)) compilerWarnings.push(w);
    }
    for (const e of formatted.errors) {
      if (!compilerErrors.includes(e)) compilerErrors.push(e);
    }
  };

  let executionOutcome;
  try {
    executionOutcome = await withProgress(
      progressTitle,
      appOptions.progress ?? true,
      colors,
      logger,
      async () => {
        /** @type {Array<{ file: string, css: string, size: number }>} */
        let collectedComponentStyles = [];
        const hasComponentStyleBudget =
          Array.isArray(appOptions.budgets) &&
          appOptions.budgets.some((b) => b?.type === 'anyComponentStyle');
        const hasCustomJsSass = Boolean(
          appOptions.stylePreprocessorOptions?.sass?.functions !== undefined ||
            appOptions.stylePreprocessorOptions?.sass?.importers !== undefined,
        );
        const resolvedTsconfig = appOptions.tsconfigPath
          ? path.resolve(appOptions.workspaceRoot, appOptions.tsconfigPath)
          : path.resolve(appOptions.workspaceRoot, 'tsconfig.app.json');
        const programOpts = {
          fileReplacements: (appOptions.fileReplacements || []).map((entry) => ({
            replace: path.resolve(appOptions.workspaceRoot, entry.replace),
            with: path.resolve(appOptions.workspaceRoot, entry.with),
          })),
          hmr: false,
          workspaceRoot: appOptions.workspaceRoot,
          sourceMap: Boolean(appOptions.sourceMap.scripts),
          compilationMode: 'full',
          emitDts: false,
          deferTypecheck: true,
          oneShot: true,
          trackResources: hasComponentStyleBudget || hasCustomJsSass,
          inlineStyleLanguage: appOptions.inlineStyleLanguage,
          styleIncludePaths: (appOptions.stylePreprocessorOptions?.includePaths || []).map((p) =>
            path.resolve(appOptions.workspaceRoot, p),
          ),
          disableNativeExternalSass: hasCustomJsSass,
          ...(appOptions.fast ? { fast: true } : {}),
          ...(appOptions.checkers ? { checkers: appOptions.checkers } : {}),
          ...(appOptions.maxMemory ? { maxMemory: appOptions.maxMemory } : {}),
          ...(appOptions.optimization.scripts
            ? {
                supportTestBed: false,
                supportJitMode: !appOptions.aot,
              }
            : {}),
        };

        const useBunNativeBundler =
          appOptions.bundler === 'bun' &&
          typeof globalThis.Bun?.build === 'function' &&
          !appOptions.watch &&
          !(Array.isArray(extensions?.plugins) && extensions.plugins.length > 0);
        const canTryDirectRolldown =
          !useBunNativeBundler &&
          !appOptions.watch &&
          !(Array.isArray(extensions?.plugins) && extensions.plugins.length > 0);
        const prewarmedCompilerPromise =
          !appOptions.watch && typeof NgrsProgram?.openAsync === 'function'
            ? NgrsProgram.openAsync(resolvedTsconfig, programOpts)
            : null;
        prewarmedCompilerPromise?.catch(() => {});

        // Load direct `rolldown` (`~22 ms`, skipping Vite's 50-module wrapper & 25 built-in JS plugins!)
        // on the JS thread while `NgrsProgram.openAsync` compiles across all Rust CPU cores in parallel!
        const directRolldownPromise = canTryDirectRolldown
          ? loadDirectRolldown()
          : Promise.resolve(null);
        directRolldownPromise.catch(() => {});

        const styleContexts = appOptions.globalStyles.map(() => ({
          loadedFiles: new Set(),
          entryDirs: [],
        }));
        const prebuildAssetsPromise = resolveAssets(appOptions.assets, appOptions.workspaceRoot);
        const prebuildGlobalStylesPromise = prebuildAssetsPromise.then((resolvedAssetFiles) =>
          Promise.all(
            appOptions.globalStyles.map((styleBundle, idx) => {
              styleContexts[idx].resolvedAssets = resolvedAssetFiles;
              return compileGlobalStyleBundle(
                styleBundle,
                appOptions,
                recordDiagnostics,
                styleContexts[idx],
              );
            }),
          ),
        );
        const prebuildGlobalScriptsPromise = Promise.all(
          appOptions.globalScripts.map((scriptBundle) =>
            compileGlobalScriptBundle(scriptBundle, appOptions),
          ),
        );
        prebuildGlobalStylesPromise.catch(() => {});
        prebuildGlobalScriptsPromise.catch(() => {});
        prebuildAssetsPromise.catch(() => {});

        if (
          outputOptions.clean &&
          outputOptions.base !== appOptions.workspaceRoot &&
          isSubDirectory(appOptions.workspaceRoot, outputOptions.base)
        ) {
          await rm(outputOptions.base, { recursive: true, force: true });
        }
        await mkdir(browserOutDir, { recursive: true });

        const hashBundles =
          appOptions.outputHashing === 'all' || appOptions.outputHashing === 'bundles';
        const hashMedia =
          appOptions.outputHashing === 'all' || appOptions.outputHashing === 'media';

        const entryInputs = {
          ...(appOptions.polyfills.length > 0 ? { polyfills: VIRTUAL_POLYFILLS_ID } : {}),
          main: VIRTUAL_ENTRY_ID,
        };

        const defineMap = {
          ...(appOptions.optimization.scripts
            ? {
                ngDevMode: 'false',
                ngI18nClosureMode: 'false',
                ...(appOptions.aot !== false ? { ngJitMode: 'false' } : {}),
              }
            : {}),
          ngServerMode: 'false',
          ...(appOptions.define || {}),
        };

        const externalPatterns = appOptions.externalDependencies.map(
          (dep) => new RegExp(`^${dep.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?:$|\\/)`),
        );

        const browserBundlerOptions = {
          input: entryInputs,
          external: externalPatterns.length > 0 ? externalPatterns : undefined,
          output: {
            format: 'es',
            entryFileNames: hashBundles ? '[name]-[hash].js' : '[name].js',
            chunkFileNames: appOptions.namedChunks
              ? hashBundles
                ? '[name]-[hash].js'
                : '[name].js'
              : hashBundles
                ? 'chunk-[hash].js'
                : 'chunk-[name].js',
            assetFileNames: hashMedia
              ? `${outputOptions.media}/[name]-[hash][extname]`
              : `${outputOptions.media}/[name][extname]`,
          },
        };

        const directRolldownMod = await directRolldownPromise;
        let buildOutput;
        if (useBunNativeBundler) {
          buildOutput = await executeBunNativeBrowserBuild({
            appOptions,
            browserOutDir,
            hashBundles,
            hashMedia,
            outputOptions,
            defineMap,
            resolvedTsconfig,
            programOpts,
            prewarmedCompilerPromise,
            recordDiagnostics,
            compilerErrors,
          });
        } else if (directRolldownMod) {
          buildOutput = await executeDirectRolldownBrowserBuild({
            rolldownMod: directRolldownMod,
            appOptions,
            browserOutDir,
            entryInputs,
            externalPatterns,
            defineMap,
            browserBundlerOptions,
            resolvedTsconfig,
            programOpts,
            prewarmedCompilerPromise,
            hasComponentStyleBudget,
            hasCustomJsSass,
            recordDiagnostics,
            compilerErrors,
            setCollectedStyles(styles) {
              collectedComponentStyles = styles;
            },
          });
        } else {
          const { viteBuild, isRolldownVite, angular } = await loadViteAndPlugin();
          const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
          buildOutput = await viteBuild({
            configFile: false,
            envDir: false,
            root: appOptions.workspaceRoot,
            base: appOptions.deployUrl || appOptions.baseHref || './',
            mode: appOptions.optimization.scripts ? 'production' : 'development',
            logLevel: 'silent',
            publicDir: false,
            define: defineMap,
            resolve: {
              preserveSymlinks: appOptions.preserveSymlinks,
              alias: appOptions.fileReplacements.map((r) => ({
                find: r.replace,
                replacement: r.with,
              })),
              ...(appOptions.conditions?.length ? { conditions: appOptions.conditions } : {}),
            },
            css: {
              preprocessorOptions: {
                scss: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
                sass: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
              },
            },
            plugins: [
              createVirtualEntryPlugin(appOptions),
              ...angular({
                tsconfig: appOptions.tsconfigPath,
                workspaceRoot: appOptions.workspaceRoot,
                fileReplacements: appOptions.fileReplacements,
                hmr: false,
                sourceMap: appOptions.sourceMap.scripts,
                inlineStyleLanguage: appOptions.inlineStyleLanguage,
                stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
                jit: !appOptions.aot,
                useRolldown: isRolldownVite,
                optimizeForBundling: Boolean(
                  appOptions.optimization.scripts &&
                    appOptions.aot !== false &&
                    !isBundlingOptimizationDisabledByEnv(),
                ),
                suppressViteDiagnosticsLog: true,
                _skipBuildTransform: !appOptions.watch,
                _prewarmedCompilerPromise: prewarmedCompilerPromise,
                onDiagnostics: recordDiagnostics,
                ...(hasComponentStyleBudget
                  ? {
                      onComponentStylesCollected(styles) {
                        collectedComponentStyles = styles;
                      },
                    }
                  : {}),
              }),
              ...(extensions?.plugins || []),
            ],
            build: {
              outDir: browserOutDir,
              emptyOutDir: false,
              target: 'es2022',
              minify: appOptions.optimization.scripts
                ? isRolldownVite
                  ? 'oxc'
                  : 'esbuild'
                : false,
              cssMinify: appOptions.optimization.styles.minify
                ? isRolldownVite
                  ? 'lightningcss'
                  : true
                : false,
              sourcemap: appOptions.sourceMap.scripts
                ? appOptions.sourceMap.hidden
                  ? 'hidden'
                  : true
                : false,
              [bundlerOptionsKey]: browserBundlerOptions,
            },
          });
        }

        const bundlerResults = Array.isArray(buildOutput) ? buildOutput : [buildOutput];
        const emittedOutputs = bundlerResults.flatMap((r) => r.output || []);
        const classifiedBrowser = classifyBundlerOutputs(emittedOutputs);

        /** @type {Array<{ files: string[], names: string[], initial: boolean }>} */
        const budgetChunks = [];
        /** @type {Array<{ name: string, size: number, componentStyle?: boolean }>} */
        const budgetAssets = [];
        /** @type {Array<{ path: string, contents: Buffer | Uint8Array | string, size: number, initial: boolean, name: string }>} */
        const statsFiles = [];

        let polyfillsBundleFile = null;
        let polyfillsContent = '';
        let mainBundleFile = null;
        let mainContent = '';

        for (const entry of classifiedBrowser) {
          if (entry.kind === 'chunk') {
            budgetChunks.push({
              files: [entry.fileName],
              names: entry.name !== '-' ? [entry.name] : [],
              initial: entry.initial,
            });
            budgetAssets.push({
              name: entry.fileName,
              size: entry.size,
            });
            statsFiles.push({
              path: entry.fileName,
              contents: entry.contents,
              size: entry.size,
              initial: entry.initial,
              name: entry.name,
            });
            if (entry.item.name === 'polyfills' && entry.item.isEntry) {
              polyfillsBundleFile = entry.fileName;
              polyfillsContent = entry.contents;
            } else if (entry.item.name === 'main' && entry.item.isEntry) {
              mainBundleFile = entry.fileName;
              mainContent = entry.contents;
            }
          } else {
            budgetAssets.push({
              name: entry.fileName,
              size: entry.size,
            });
            if (/\.(?:css|m?js)$/.test(entry.fileName)) {
              statsFiles.push({
                path: entry.fileName,
                contents: entry.contents,
                size: entry.size,
                initial: entry.initial,
                name: entry.name,
              });
            }
          }
        }

        const [compiledGlobalStyles, compiledGlobalScripts, resolvedAssetFiles] =
          await Promise.all([
            prebuildGlobalStylesPromise,
            prebuildGlobalScriptsPromise,
            prebuildAssetsPromise,
          ]);

        // Copy static assets FIRST so compiled `styles` / `scripts` bundles (including `inject: false`
        // entries inside `assets/...`) are never overwritten by raw source files, and so `@font-face`
        // assets exist in `browserOutDir` before native critical-CSS inlining runs!
        await Promise.all(
          resolvedAssetFiles.map(async (asset) => {
            const destAbs = path.join(browserOutDir, asset.destination);
            await mkdir(path.dirname(destAbs), { recursive: true });
            await copyFile(asset.source, destAbs);
          }),
        );

        // Emit global styles (only hash injected `initial: true` style bundles; keep `inject: false`
        // entry names unhashed so runtime lazy theme loaders can reference `<bundleName>.css`!)
        const injectedStylesForHtml = [];
        const emittedStylesByAbsPath = new Map();
        const emittedCssMediaMap = new Map();
        for (let i = 0; i < appOptions.globalStyles.length; i++) {
          const styleBundle = appOptions.globalStyles[i];
          let css = compiledGlobalStyles[i];
          const shouldHashStyle = hashBundles && styleBundle.initial;
          const provisionalName = shouldHashStyle
            ? `${styleBundle.name}-00000000.css`
            : `${styleBundle.name}.css`;
          const loadedDirs = [...(styleContexts[i]?.loadedFiles || [])].map((f) =>
            path.dirname(f),
          );
          css = await rewriteAndCollectCssMediaAssets({
            css,
            targetCssFileName: provisionalName,
            candidateDirs: [...(styleContexts[i]?.entryDirs || []), ...loadedDirs, browserOutDir],
            appOptions,
            mediaSubdir: outputOptions.media,
            hashMedia,
            emittedMediaMap: emittedCssMediaMap,
          });
          const fileName = shouldHashStyle
            ? `${styleBundle.name}-${shortContentHash(css)}.css`
            : `${styleBundle.name}.css`;
          const outStylePath = path.join(browserOutDir, fileName);
          await mkdir(path.dirname(outStylePath), { recursive: true });
          await writeFile(outStylePath, css, 'utf8');
          emittedStylesByAbsPath.set(path.resolve(outStylePath), css);
          const size = Buffer.byteLength(css, 'utf8');
          budgetChunks.push({
            files: [fileName],
            names: [styleBundle.name],
            initial: styleBundle.initial,
          });
          budgetAssets.push({ name: fileName, size });
          statsFiles.push({
            path: fileName,
            contents: css,
            size,
            initial: styleBundle.initial,
            name: styleBundle.name,
          });
          if (styleBundle.initial) {
            injectedStylesForHtml.push({ href: fileName, content: css });
          }
        }

        for (const mediaRec of emittedCssMediaMap.values()) {
          const destAbs = path.join(browserOutDir, mediaRec.destRelPosix);
          await mkdir(path.dirname(destAbs), { recursive: true });
          await writeFile(destAbs, mediaRec.bytes);
          budgetAssets.push({ name: mediaRec.destRelPosix, size: mediaRec.size });
        }

        // Emit global scripts (only hash `initial: true` script bundles; keep `inject: false` unhashed)
        const injectedScriptsForHtml = [];
        for (let i = 0; i < appOptions.globalScripts.length; i++) {
          const scriptBundle = appOptions.globalScripts[i];
          const js = compiledGlobalScripts[i];
          const shouldHashScript = hashBundles && scriptBundle.initial;
          const fileName = shouldHashScript
            ? `${scriptBundle.name}-${shortContentHash(js)}.js`
            : `${scriptBundle.name}.js`;
          const outScriptPath = path.join(browserOutDir, fileName);
          await mkdir(path.dirname(outScriptPath), { recursive: true });
          await writeFile(outScriptPath, js, 'utf8');
          const size = Buffer.byteLength(js, 'utf8');
          budgetChunks.push({
            files: [fileName],
            names: [scriptBundle.name],
            initial: scriptBundle.initial,
          });
          budgetAssets.push({ name: fileName, size });
          statsFiles.push({
            path: fileName,
            contents: js,
            size,
            initial: scriptBundle.initial,
            name: scriptBundle.name,
          });
          if (scriptBundle.initial) {
            injectedScriptsForHtml.push({
              src: fileName,
              isModule: false,
              defer: true,
              content: js,
            });
          }
        }

        // Extract `3rdpartylicenses.txt` when `extractLicenses` is enabled (default in production)
        if (appOptions.extractLicenses) {
          const licenseInputs = [];
          for (const item of emittedOutputs) {
            if (item.type === 'chunk') {
              if (Array.isArray(item.moduleIds)) {
                licenseInputs.push(...item.moduleIds);
              } else if (item.modules && typeof item.modules === 'object') {
                licenseInputs.push(...Object.keys(item.modules));
              }
            }
          }
          for (const ctx of styleContexts) {
            for (const lf of ctx.loadedFiles) {
              licenseInputs.push(lf);
            }
          }
          const licensesText = await extractThirdPartyLicenses(
            licenseInputs,
            appOptions.workspaceRoot,
          );
          await mkdir(outputOptions.base, { recursive: true });
          await writeFile(path.join(outputOptions.base, '3rdpartylicenses.txt'), licensesText, 'utf8');
        }

        // Transform and write index.html
        if (appOptions.indexHtmlOptions && fs.existsSync(appOptions.indexHtmlOptions.input)) {
          const rawHtml = await readFile(appOptions.indexHtmlOptions.input, 'utf8');
          const htmlScripts = [...injectedScriptsForHtml];
          if (polyfillsBundleFile) {
            htmlScripts.push({
              src: polyfillsBundleFile,
              isModule: true,
              content: polyfillsContent,
            });
          }
          if (mainBundleFile) {
            htmlScripts.push({
              src: mainBundleFile,
              isModule: true,
              content: mainContent,
            });
          }

          const modulePreloads =
            appOptions.indexHtmlOptions.preloadInitial !== false &&
            appOptions.externalDependencies.length === 0
              ? collectInitialModulePreloads(emittedOutputs)
              : [];

          let finalHtml = transformIndexHtmlContent({
            html: rawHtml,
            baseHref: appOptions.baseHref,
            deployUrl: appOptions.deployUrl,
            crossOrigin: appOptions.crossOrigin,
            sri: appOptions.subresourceIntegrity,
            modulePreloads,
            styles: injectedStylesForHtml,
            scripts: htmlScripts,
          });

          if (Boolean(appOptions.optimization?.fonts?.inline)) {
            try {
              const fontRes = await inlineExternalFontsInHtml(finalHtml, {
                cacheDir: path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-fonts'),
                minify: Boolean(appOptions.optimization?.styles?.minify),
                fetchImpl: extensions?.fontFetchImpl,
              });
              finalHtml = fontRes.content;
              for (const warnMsg of fontRes.warnings) {
                logger.warn(warnMsg);
              }
            } catch (fontErr) {
              logger.warn(
                `Font inlining skipped: ${fontErr instanceof Error ? fontErr.message : String(fontErr)}`,
              );
            }
          }

          if (
            Boolean(appOptions.optimization?.styles?.inlineCritical) &&
            injectedStylesForHtml.length > 0
          ) {
            try {
              const stylesheets = {};
              for (const s of injectedStylesForHtml) {
                if (s?.href && typeof s.content === 'string') {
                  stylesheets[s.href] = s.content;
                }
              }
              const inlined = await inlineCriticalCssInHtml(finalHtml, {
                outputPath: browserOutDir,
                deployUrl: appOptions.deployUrl,
                minify: Boolean(appOptions.optimization?.styles?.minify),
                autoCsp: Boolean(appOptions.security?.autoCsp),
                stylesheets,
              });
              finalHtml = inlined.content;
              for (const warnMsg of inlined.warnings) {
                logger.warn(warnMsg);
              }
            } catch (critErr) {
              logger.warn(
                `Critical CSS inlining skipped due to error: ${critErr instanceof Error ? critErr.message : String(critErr)}`,
              );
            }
          }

          if (typeof extensions?.indexHtmlTransformer === 'function') {
            finalHtml = await extensions.indexHtmlTransformer(finalHtml);
          }

          const outHtmlPath = path.join(browserOutDir, appOptions.indexHtmlOptions.output);
          await mkdir(path.dirname(outHtmlPath), { recursive: true });
          await writeFile(outHtmlPath, finalHtml, 'utf8');
        }

        // Optional SSR server bundle when configured (`ssr`, `prerender`, `appShell`, or `outputMode: "server" | "static"`)
        const serverStats = [];
        const shouldBuildServer = Boolean(
          (appOptions.ssr ||
            appOptions.prerender ||
            appOptions.appShell ||
            appOptions.outputMode === 'server' ||
            appOptions.outputMode === 'static') &&
            (appOptions.serverEntry || appOptions.ssrEntry) &&
            fs.existsSync(appOptions.serverEntry || appOptions.ssrEntry),
        );
        if (shouldBuildServer) {
          await mkdir(outputOptions.serverDir, { recursive: true });
          // Build multi-entry server map (`main.server.mjs`, `server.mjs`, `app.routes.server.mjs`)
          const serverInputs = {};
          const primaryServer = appOptions.serverEntry || appOptions.ssrEntry;
          const primaryStem = path.basename(primaryServer).replace(/\.[cm]?[jt]sx?$/, '');
          serverInputs[primaryStem] = primaryServer;
          if (
            appOptions.ssrEntry &&
            appOptions.ssrEntry !== primaryServer &&
            fs.existsSync(appOptions.ssrEntry)
          ) {
            const ssrStem = path.basename(appOptions.ssrEntry).replace(/\.[cm]?[jt]sx?$/, '');
            serverInputs[ssrStem] = appOptions.ssrEntry;
          }
          if (appOptions.serverRoutesEntry && fs.existsSync(appOptions.serverRoutesEntry)) {
            serverInputs['app.routes.server'] = appOptions.serverRoutesEntry;
          }

          let serverBuildOut;
          if (useBunNativeBundler) {
            serverBuildOut = await executeBunNativeServerBuild({
              appOptions,
              serverOutDir: outputOptions.serverDir,
              serverInputs,
              defineMap,
              resolvedTsconfig,
              programOpts,
              recordDiagnostics,
              compilerErrors,
            });
          } else {
            const {
              viteBuild: srvViteBuild,
              isRolldownVite: srvIsRolldown,
              angular: srvAngular,
            } = await loadViteAndPlugin();
            const srvBundlerKey = srvIsRolldown ? 'rolldownOptions' : 'rollupOptions';

            serverBuildOut = await srvViteBuild({
              configFile: false,
              envDir: false,
              root: appOptions.workspaceRoot,
              mode: appOptions.optimization.scripts ? 'production' : 'development',
              logLevel: 'silent',
              publicDir: false,
              define: {
                ...defineMap,
                ngServerMode: 'true',
              },
              resolve: {
                preserveSymlinks: appOptions.preserveSymlinks,
                alias: appOptions.fileReplacements.map((r) => ({
                  find: r.replace,
                  replacement: r.with,
                })),
              },
              plugins: [
                createAngularSsrManifestPlugin(),
                ...srvAngular({
                  tsconfig: appOptions.tsconfigPath,
                  workspaceRoot: appOptions.workspaceRoot,
                  fileReplacements: appOptions.fileReplacements,
                  hmr: false,
                  sourceMap: appOptions.sourceMap.scripts,
                  inlineStyleLanguage: appOptions.inlineStyleLanguage,
                  stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
                  jit: !appOptions.aot,
                  useRolldown: srvIsRolldown,
                  optimizeForBundling: Boolean(
                    appOptions.optimization.scripts &&
                      appOptions.aot !== false &&
                      !isBundlingOptimizationDisabledByEnv(),
                  ),
                  suppressViteDiagnosticsLog: true,
                  onDiagnostics: recordDiagnostics,
                }),
              ],
              build: {
                ssr: true,
                outDir: outputOptions.serverDir,
                emptyOutDir: false,
                target: 'es2022',
                minify: false,
                sourcemap: appOptions.sourceMap.scripts,
                [srvBundlerKey]: {
                  input: serverInputs,
                  output: {
                    format: 'es',
                    entryFileNames: '[name].mjs',
                  },
                },
              },
            });
          }

          const srvResults = Array.isArray(serverBuildOut) ? serverBuildOut : [serverBuildOut];
          const srvClassified = classifyBundlerOutputs(
            srvResults.flatMap((r) => r.output || []),
          );
          for (const entry of srvClassified) {
            if (/\.(?:css|m?js)$/.test(entry.fileName)) {
              serverStats.push({
                initial: entry.initial,
                stats: [entry.fileName, entry.name, entry.size, '-'],
              });
            }
          }

          // Emit `@angular/ssr` 19-21 manifests (`angular-app-manifest.mjs`, `angular-app-engine-manifest.mjs`, `index.server.html`, `index.csr.html`)
          const bootstrapCandidate = fs.existsSync(
            path.join(outputOptions.serverDir, 'main.server.mjs'),
          )
            ? 'main.server.mjs'
            : `${primaryStem}.mjs`;
          const supportedLocalesMap = {};
          if (appOptions.i18n?.locales) {
            const srcLoc =
              typeof appOptions.i18n.sourceLocale === 'string'
                ? appOptions.i18n.sourceLocale
                : appOptions.i18n.sourceLocale?.code || 'en-US';
            supportedLocalesMap[srcLoc] = srcLoc;
            for (const locKey of Object.keys(appOptions.i18n.locales)) {
              supportedLocalesMap[locKey] = locKey;
            }
          } else {
            supportedLocalesMap['en-US'] = '';
          }
          await emitAngularSsrManifests({
            browserOutDir: outputOptions.browserDir,
            serverOutDir: outputOptions.serverDir,
            indexHtmlFile: appOptions.indexHtmlOptions?.output || 'index.html',
            baseHref: appOptions.baseHref || '/',
            inlineCriticalCss: Boolean(appOptions.optimization?.styles?.inlineCritical),
            bootstrapChunkFile: bootstrapCandidate,
            supportedLocales: supportedLocalesMap,
            allowedHosts: Array.isArray(appOptions.security?.allowedHosts)
              ? appOptions.security.allowedHosts
              : [],
          });

          // Optional SSG static/dynamic route prerendering & App Shell (`prerender` / `outputMode: "static"` / `appShell`)
          if (
            appOptions.prerender ||
            appOptions.outputMode === 'static' ||
            appOptions.appShell
          ) {
            await prerenderStaticRoutes({
              serverOutDir: outputOptions.serverDir,
              browserOutDir: outputOptions.browserDir,
              prerenderOption:
                appOptions.prerender || (appOptions.outputMode === 'static' ? true : false),
              appShellOption: appOptions.appShell,
              workspaceRoot: appOptions.workspaceRoot,
              sourceRoot: appOptions.projectSourceRoot,
              indexHtmlFile: appOptions.indexHtmlOptions?.output || 'index.html',
              logger,
            });
          }
        }

        // Optional Angular i18n multi-locale localization (`localize: true | ["vi", "en"]`)
        let localizedDirs = [outputOptions.browserDir];
        if (appOptions.localize && appOptions.i18n) {
          const i18nRes = await applyI18nLocalizeBuilds({
            browserOutDir: outputOptions.browserDir,
            i18nConfig: appOptions.i18n,
            localizeOption: appOptions.localize,
            workspaceRoot: appOptions.workspaceRoot,
            missingTranslation: appOptions.i18nMissingTranslation,
            duplicateTranslation: appOptions.i18nDuplicateTranslation,
            logger,
          });
          if (i18nRes.errors?.length) {
            for (const errMsg of i18nRes.errors) {
              compilerErrors.push(errMsg);
            }
          }
          if (i18nRes.localizedLocales.length > 0) {
            localizedDirs = i18nRes.localizedLocales.map((l) => l.outDir);
          }
        }

        // Optional PWA Service Worker (`serviceWorker: true | "ngsw-config.json"`)
        if (appOptions.serviceWorker) {
          for (const targetBrowserDir of localizedDirs) {
            await augmentAppWithServiceWorker({
              workspaceRoot: appOptions.workspaceRoot,
              projectRoot: appOptions.projectRoot,
              browserOutDir: targetBrowserDir,
              serviceWorkerConfigPath:
                typeof appOptions.serviceWorker === 'string' ? appOptions.serviceWorker : undefined,
              baseHref: appOptions.baseHref || '/',
            });
          }
        }

        // Add component stylesheets for `anyComponentStyle` budget checks
        for (const compStyle of collectedComponentStyles) {
          budgetAssets.push({
            name: path.relative(appOptions.workspaceRoot, compStyle.file),
            size: compStyle.size,
            componentStyle: true,
          });
        }

        const budgetResults = checkBudgets(appOptions.budgets, {
          chunks: budgetChunks,
          assets: budgetAssets,
        });

        const showTransferSizes = Boolean(
          appOptions.optimization.scripts || appOptions.optimization.styles.minify,
        );
        const estimatedTransferSizes = showTransferSizes
          ? await calculateEstimatedTransferSizes(statsFiles)
          : undefined;

        const browserStats = statsFiles.map((f) => ({
          initial: f.initial,
          stats: [
            f.path,
            f.name ?? '-',
            f.size,
            estimatedTransferSizes?.get(f.path) ?? '-',
          ],
        }));

        if (appOptions.statsJson) {
          await writeFile(
            path.join(outputOptions.base, 'stats.json'),
            JSON.stringify({ chunks: budgetChunks, assets: budgetAssets }, null, 2),
            'utf8',
          );
        }

        return {
          budgetChunks,
          budgetAssets,
          budgetResults,
          browserStats,
          serverStats,
          showTransferSizes,
        };
      },
    );
  } catch (err) {
    const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
    const rawMsg = err instanceof Error ? err.message : String(err);
    logger.info(`Application bundle generation failed. [${durationSec} seconds]\n`);
    const allErrors = compilerErrors.length > 0 ? compilerErrors : [rawMsg];
    if (compilerWarnings.length > 0) {
      logger.warn(compilerWarnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
    }
    logger.error(allErrors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
    return {
      success: false,
      outputPath: outputOptions.base,
      browserOutputPath: browserOutDir,
      errors: allErrors,
    };
  }

  const {
    budgetChunks,
    budgetAssets,
    budgetResults,
    browserStats,
    serverStats,
    showTransferSizes,
  } = executionOutcome;

  const warnings = [...compilerWarnings];
  const errors = [...compilerErrors];
  let hasBudgetError = false;
  for (const br of budgetResults) {
    if (br.severity === 'error') {
      hasBudgetError = true;
      errors.push(br.message);
    } else {
      warnings.push(br.message);
    }
  }

  const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
  const initialTotal = budgetChunks
    .filter((c) => c.initial)
    .flatMap((c) => c.files)
    .reduce((sum, f) => {
      const asset = budgetAssets.find((a) => a.name === f && !a.componentStyle);
      return sum + (asset?.size ?? 0);
    }, 0);

  const hasError = hasBudgetError || errors.length > 0;
  const tableText = hasError
    ? ''
    : generateEsbuildBuildStatsTable(
        [browserStats, serverStats],
        colors,
        true,
        showTransferSizes,
        budgetResults,
        appOptions.verbose,
      );

  const logs = [];
  if (tableText) {
    logs.push(tableText + '\n');
  }
  logs.push(
    `Application bundle generation ${hasError ? 'failed' : 'complete'}. [${durationSec} seconds]\n`,
  );
  logger.info(logs.join('\n'));

  if (warnings.length > 0) {
    logger.warn(warnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
  }
  if (errors.length > 0) {
    logger.error(errors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
  }

  if (appOptions.watch && !extensions?.rebuild && (appOptions.progress ?? true)) {
    logger.info('Watch mode enabled. Watching for file changes...');
  }

  if (!hasError && !extensions?.skipOutputLocationLog) {
    logger.info(`Output location: ${outputOptions.base}\n`);
  }

  return {
    success: !hasError,
    outputPath: outputOptions.base,
    browserOutputPath: browserOutDir,
    stats: {
      chunks: budgetChunks,
      assets: budgetAssets,
      initialTotalBytes: initialTotal,
    },
    budgetResults,
  };
}

/**
 * Architect-compatible `buildApplication` async generator (`@ngrs/build:application`,
 * `@ngrs/build:browser-esbuild`, `@ngrs/build:browser`).
 */
export async function* buildApplication(options = {}, context = {}, extensions) {
  const workspaceRoot = path.resolve(
    context?.workspaceRoot || context?.root || options?.workspaceRoot || process.cwd(),
  );
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose ?? context?.isVerbose));

  let projectName = context?.target?.project || context?.projectName || options?.project;
  let projectMetadata = {};
  let loadedWorkspace = null;

  if (context?.projectsConfigurations?.projects) {
    loadedWorkspace = {
      version: context.projectsConfigurations.version ?? 2,
      defaultProject: context.nxJsonConfiguration?.defaultProject,
      projects: context.projectsConfigurations.projects,
      nxJson: context.nxJsonConfiguration,
      _workspaceRoot: workspaceRoot,
    };
    projectName = resolveProjectName(loadedWorkspace, projectName);
    projectMetadata = loadedWorkspace.projects[projectName] || {};
  } else if (context?.getProjectMetadata && projectName) {
    projectMetadata = await context.getProjectMetadata(projectName);
  } else {
    try {
      const loaded = await loadWorkspace(workspaceRoot);
      loadedWorkspace = loaded.workspace;
      projectName = resolveProjectName(loaded.workspace, projectName);
      projectMetadata = loaded.workspace.projects[projectName] || {};
    } catch {
      projectName = projectName || 'app';
    }
  }

  let effectiveOptions = { ...(options || {}) };
  delete effectiveOptions.workspaceRoot;
  delete effectiveOptions.project;
  const requestedConfig =
    context?.target?.configuration || context?.configurationName || effectiveOptions.configuration;
  delete effectiveOptions.configuration;

  if (!effectiveOptions.tsConfig) {
    const targetName = context?.target?.target || context?.targetName || 'build';
    const targetSpec = {
      project: projectName,
      target: targetName,
      ...(requestedConfig ? { configuration: requestedConfig } : {}),
    };
    if (loadedWorkspace) {
      const targets =
        loadedWorkspace.projects?.[projectName]?.architect ||
        loadedWorkspace.projects?.[projectName]?.targets ||
        {};
      if (targets[targetName]) {
        const workspaceTargetOpts = resolveTargetOptions(loadedWorkspace, targetSpec, 'production');
        effectiveOptions = {
          ...workspaceTargetOpts,
          ...effectiveOptions,
        };
      }
    } else if (typeof context?.getTargetOptions === 'function') {
      try {
        const ctxTargetOpts = (await context.getTargetOptions(targetSpec)) || {};
        effectiveOptions = {
          ...ctxTargetOpts,
          ...effectiveOptions,
        };
      } catch {
        // Ignore missing target on custom mock contexts
      }
    }
  }

  effectiveOptions = interpolateNxTokens(effectiveOptions, {
    projectRoot: projectMetadata.root ?? '',
    projectName,
    workspaceRoot,
  });

  const normalized = normalizeApplicationOptions(
    effectiveOptions,
    projectMetadata,
    workspaceRoot,
    projectName,
  );

  const firstResult = await executeApplicationBuild(normalized, logger, extensions);
  yield firstResult;

  if (!normalized.watch) {
    return;
  }

  // Watch mode: watch sourceRoot for changes and trigger rebuilds until stopped
  let closed = false;
  let watcher;
  let resolveNext;

  const stopWatching = () => {
    closed = true;
    watcher?.close();
    resolveNext?.();
  };
  context?.addTeardown?.(stopWatching);

  const watchDir = fs.existsSync(normalized.projectSourceRoot)
    ? normalized.projectSourceRoot
    : normalized.projectRoot;

  let debounceTimer = null;
  watcher = fs.watch(watchDir, { recursive: true }, (_event, filename) => {
    if (!filename) return;
    const norm = toPosixPath(filename);
    if (norm.includes('node_modules/') || norm.startsWith('dist/')) return;
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      resolveNext?.();
    }, 100);
  });

  try {
    while (!closed) {
      await new Promise((resolve) => {
        resolveNext = resolve;
      });
      if (closed) break;
      if (normalized.clearScreen) {
        console.clear();
      }
      const nextResult = await executeApplicationBuild(
        {
          ...normalized,
          outputOptions: { ...normalized.outputOptions, clean: false },
        },
        logger,
        { ...(extensions || {}), rebuild: true },
      );
      yield nextResult;
    }
  } finally {
    stopWatching();
  }
}

export const applicationBuilder = createBuilder(buildApplication);
export default applicationBuilder;

async function loadNgrsBunHelpers() {
  try {
    return await import('@ngrs/bun');
  } catch {
    const fallbackUrl = new URL('../../../../bun/src/index.mjs', import.meta.url);
    return import(fallbackUrl.href);
  }
}

async function executeBunNativeBrowserBuild({
  appOptions,
  browserOutDir,
  hashBundles,
  hashMedia,
  outputOptions,
  defineMap,
  resolvedTsconfig,
  programOpts,
  prewarmedCompilerPromise,
  recordDiagnostics,
  compilerErrors,
}) {
  const [
    {
      loadTsconfigPathMappings,
      registerOptionalPeerFallbackOnLoad,
      resolveExternalSymlinkPeer,
      resolveTsconfigPathAlias,
    },
    opened,
  ] = await Promise.all([
    loadNgrsBunHelpers(),
    prewarmedCompilerPromise
      ? prewarmedCompilerPromise
      : Promise.resolve().then(() => NgrsProgram.open(resolvedTsconfig, programOpts)),
  ]);
  let realWorkspaceRoot = appOptions.workspaceRoot;
  try {
    realWorkspaceRoot = fs.realpathSync(appOptions.workspaceRoot);
  } catch {}

  const pathMappings = loadTsconfigPathMappings(resolvedTsconfig);
  const stageDir = path.join(
    appOptions.workspaceRoot,
    '.angular',
    'cache',
    'ngrs-bun-entries',
    appOptions.projectName || 'app',
  );
  await mkdir(stageDir, { recursive: true });

  const entrypoints = [];
  if (appOptions.polyfills.length > 0) {
    const polyPath = path.join(stageDir, 'polyfills.js');
    const polyLines = appOptions.polyfills.map(
      (spec) =>
        `import ${JSON.stringify(resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot))};`,
    );
    await writeFile(polyPath, `${polyLines.join('\n')}\n`, 'utf8');
    entrypoints.push(polyPath);
  }

  const mainPath = path.join(stageDir, 'main.js');
  await writeFile(
    mainPath,
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`,
    'utf8',
  );
  entrypoints.push(mainPath);

  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && appOptions.aot !== false,
  );
  const replacementMap = new Map(
    appOptions.fileReplacements.map((r) => [r.replace, r.with]),
  );

  const emittedCodeMap = new Map();
  for (const f of opened.getAllEmittedFiles()) {
    if (!f.js) continue;
    const abs = path.resolve(appOptions.workspaceRoot, f.path);
    const tsStem = abs.replace(/\.[cm]?js$/, '');
    for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
      emittedCodeMap.set(`${tsStem}${ext}`, f.js);
    }
    try {
      const realDir = fs.realpathSync(path.dirname(tsStem));
      const realStem = path.join(realDir, path.basename(tsStem));
      if (realStem !== tsStem) {
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          emittedCodeMap.set(`${realStem}${ext}`, f.js);
        }
      }
    } catch {}
  }

  const externalExactSet = new Set();
  const externalPrefixes = [];
  for (const ext of appOptions.externalDependencies || []) {
    if (ext.endsWith('/*')) externalPrefixes.push(ext.slice(0, -1));
    else externalExactSet.add(ext);
  }
  const isExternalSpec = (spec) =>
    externalExactSet.has(spec) || externalPrefixes.some((p) => spec.startsWith(p));
  let bunRes;
  let deferredDiags;
  try {
    bunRes = await globalThis.Bun.build({
      entrypoints,
      outdir: browserOutDir,
      target: 'browser',
      format: 'esm',
      splitting: true,
      minify: Boolean(appOptions.optimization.scripts),
      sourcemap: appOptions.sourceMap.scripts ? 'external' : 'none',
      define: defineMap,
      external: appOptions.externalDependencies || [],
      naming: {
        entry: hashBundles ? '[name]-[hash].[ext]' : '[name].[ext]',
        chunk: appOptions.namedChunks ? '[name]-[hash].[ext]' : 'chunk-[hash].[ext]',
        asset: hashMedia
          ? `${outputOptions.media}/[name]-[hash].[ext]`
          : `${outputOptions.media}/[name].[ext]`,
      },
      plugins: [
        {
          name: 'ngrs-bun-app-builder',
          setup(build) {
            registerOptionalPeerFallbackOnLoad(build);
            build.onResolve({ filter: /^[^./\\]/ }, (args) => {
              if (isExternalSpec(args.path)) {
                return { path: args.path, external: true };
              }
              if (pathMappings.length > 0) {
                const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
                if (aliased) {
                  return { path: replacementMap.get(aliased) || aliased };
                }
              }
              return resolveExternalSymlinkPeer(args, appOptions.workspaceRoot, realWorkspaceRoot);
            });
            if (replacementMap.size > 0) {
              build.onResolve({ filter: /\.[cm]?tsx?$|^\.\.?\// }, (args) => {
                const abs = path.isAbsolute(args.path)
                  ? args.path
                  : path.resolve(
                      args.importer ? path.dirname(args.importer) : appOptions.workspaceRoot,
                      args.path,
                    );
                for (const ext of ['', '.ts', '.mts', '.js', '.mjs']) {
                  const mapped = replacementMap.get(abs + ext);
                  if (mapped) return { path: mapped };
                }
                return undefined;
              });
            }
            build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
              if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
                return undefined;
              }
              let code =
                emittedCodeMap.get(args.path) ??
                opened.getEmittedModule?.(args.path)?.code ??
                opened.getEmittedCode?.(args.path);
              if (code === undefined || code === null) {
                try {
                  const real = fs.realpathSync(args.path);
                  if (real !== args.path) {
                    code =
                      emittedCodeMap.get(real) ??
                      opened.getEmittedModule?.(real)?.code ??
                      opened.getEmittedCode?.(real);
                  }
                } catch {}
              }
              if (code !== undefined && code !== null) {
                return { contents: code, loader: 'ts' };
              }
              return undefined;
            });
            // Links Partial-Ivy APF packages in `node_modules`, `file://` symlinks, and `dist/*` libs
            build.onLoad(
              { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
              async (args) => {
                if (args.path.startsWith(stageDir)) return undefined;
                const raw = await readFile(args.path, 'utf8');
                if (
                  !raw.includes('ɵɵngDeclare') &&
                  !raw.includes('\\u0275\\u0275ngDeclare') &&
                  !needsLinking(args.path, raw)
                ) {
                  return undefined;
                }
                const cacheKey = createHash('sha1')
                  .update(`${COMPILER_CACHE_VERSION}:${optimizeForBundling ? 1 : 0}:`)
                  .update(raw)
                  .digest('hex');
                if (typeof diskCacheGet === 'function') {
                  const hit = diskCacheGet(linkerCacheDir, 'linker', `${cacheKey}.js`);
                  if (typeof hit === 'string') {
                    return { contents: hit, loader: 'js' };
                  }
                }
                const linked =
                  typeof linkFileAsync === 'function'
                    ? await linkFileAsync(args.path, raw, {
                        sourceMapping: false,
                        optimizeForBundling,
                      })
                    : linkFile(args.path, raw, {
                        sourceMapping: false,
                        optimizeForBundling,
                      });
                if (typeof diskCacheSet === 'function') {
                  try {
                    diskCacheSet(linkerCacheDir, 'linker', `${cacheKey}.js`, linked.code);
                  } catch {}
                }
                return { contents: linked.code, loader: 'js' };
              },
            );
          },
        },
      ],
    });
    if (programOpts.deferTypecheck) {
      opened.startDeferredTypecheck?.();
      deferredDiags = await opened.finishDeferredTypecheckAsync();
    } else {
      deferredDiags = opened.getDiagnostics();
    }
  } catch (bunErr) {
    if (Array.isArray(bunErr?.errors) && bunErr.errors.length > 0) {
      for (const item of bunErr.errors) {
        compilerErrors.push(item?.message ? `${item.message} (${item.position?.file || ''})` : String(item));
      }
    }
    throw bunErr;
  } finally {
    await rm(stageDir, { recursive: true, force: true }).catch(() => {});
    try {
      fs.rmdirSync(path.dirname(stageDir));
    } catch {}
  }

  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }
  recordDiagnostics(deferredDiags);
  if (!bunRes.success) {
    for (const log of bunRes.logs || []) {
      compilerErrors.push(log.message || String(log));
    }
    throw new Error(compilerErrors.join('\n') || 'Bun.build() failed.');
  }
  if (compilerErrors.length > 0) {
    throw new Error(compilerErrors.join('\n'));
  }

  const output = [];
  for (const artifact of bunRes.outputs || []) {
    const relFileName = toPosixPath(path.relative(browserOutDir, artifact.path));
    if (relFileName.endsWith('.map')) {
      output.push({
        type: 'asset',
        fileName: relFileName,
        name: path.basename(relFileName),
        source: await artifact.text(),
      });
      continue;
    }
    if (artifact.kind === 'entry-point' || artifact.kind === 'chunk') {
      const code = await artifact.text();
      const baseStem = path
        .basename(relFileName, path.extname(relFileName))
        .replace(/-[0-9a-zA-Z]{6,}$/, '');
      output.push({
        type: 'chunk',
        fileName: relFileName,
        name: artifact.kind === 'entry-point' ? baseStem : baseStem.replace(/^chunk-/, ''),
        isEntry: artifact.kind === 'entry-point',
        isDynamicEntry: artifact.kind === 'chunk',
        code,
        moduleIds: [],
      });
    } else {
      const buf = Buffer.from(await artifact.arrayBuffer());
      output.push({
        type: 'asset',
        fileName: relFileName,
        name: path.basename(relFileName),
        source: buf,
      });
    }
  }

  return { output };
}

async function executeBunNativeServerBuild({
  appOptions,
  serverOutDir,
  serverInputs,
  defineMap,
  resolvedTsconfig,
  programOpts,
  recordDiagnostics,
  compilerErrors,
}) {
  const {
    loadTsconfigPathMappings,
    registerOptionalPeerFallbackOnLoad,
    resolveExternalSymlinkPeer,
    resolveTsconfigPathAlias,
  } = await loadNgrsBunHelpers();
  let realWorkspaceRoot = appOptions.workspaceRoot;
  try {
    realWorkspaceRoot = fs.realpathSync(appOptions.workspaceRoot);
  } catch {}
  const pathMappings = loadTsconfigPathMappings(resolvedTsconfig);
  const stageDir = path.join(
    appOptions.workspaceRoot,
    '.angular',
    'cache',
    'ngrs-bun-entries',
    `${appOptions.projectName || 'app'}-server`,
  );
  await mkdir(stageDir, { recursive: true });

  // Synthetic server tsconfig so `NgrsProgram` compiles `main.server.ts`, `server.ts`, and `app.routes.server.ts`
  // even when `tsconfig.app.json` has `"files": ["src/main.ts"]`.
  const synthServerTsconfig = path.join(stageDir, 'tsconfig.server.json');
  const allRootFiles = [
    ...new Set([appOptions.browserEntry, ...Object.values(serverInputs)].filter(Boolean)),
  ];
  await writeFile(
    synthServerTsconfig,
    JSON.stringify(
      {
        extends: toPosixPath(path.relative(stageDir, resolvedTsconfig)),
        files: allRootFiles.map((f) => toPosixPath(path.relative(stageDir, f))),
      },
      null,
      2,
    ),
    'utf8',
  );

  const serverProgram = await NgrsProgram.openAsync(synthServerTsconfig, {
    ...programOpts,
    deferTypecheck: false,
    oneShot: true,
  });

  const emittedCodeMap = new Map();
  for (const f of serverProgram.getAllEmittedFiles()) {
    if (!f.js) continue;
    const abs = path.resolve(appOptions.workspaceRoot, f.path);
    const tsStem = abs.replace(/\.[cm]?js$/, '');
    for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
      emittedCodeMap.set(`${tsStem}${ext}`, f.js);
    }
    try {
      const realDir = fs.realpathSync(path.dirname(tsStem));
      const realStem = path.join(realDir, path.basename(tsStem));
      if (realStem !== tsStem) {
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          emittedCodeMap.set(`${realStem}${ext}`, f.js);
        }
      }
    } catch {}
  }

  const entrypoints = [];
  for (const [stemName, absTarget] of Object.entries(serverInputs)) {
    const proxyEntry = path.join(stageDir, `${stemName}.ts`);
    await writeFile(
      proxyEntry,
      `export * from ${JSON.stringify(toPosixPath(absTarget))};\nimport * as __m from ${JSON.stringify(toPosixPath(absTarget))};\nexport default __m.default;\n`,
      'utf8',
    );
    entrypoints.push(proxyEntry);
  }

  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && appOptions.aot !== false,
  );
  const replacementMap = new Map(
    appOptions.fileReplacements.map((r) => [r.replace, r.with]),
  );

  let bunRes;
  try {
    bunRes = await globalThis.Bun.build({
    entrypoints,
    outdir: serverOutDir,
    target: 'node',
    format: 'esm',
    splitting: entrypoints.length > 1,
    minify: false,
    sourcemap: appOptions.sourceMap.scripts ? 'external' : 'none',
    define: {
      ...defineMap,
      ngServerMode: 'true',
    },
    external: [
      'express',
      ...(appOptions.externalDependencies || []),
    ],
    naming: {
      entry: '[name].mjs',
      chunk: 'chunk-[hash].mjs',
      asset: 'media/[name]-[hash].[ext]',
    },
    plugins: [
      {
        name: 'ngrs-bun-ssr-server-builder',
        setup(build) {
          registerOptionalPeerFallbackOnLoad(build);
          build.onResolve({ filter: /^(?:\.\/)?angular-app(?:-engine)?-manifest(?:\.mjs)?$/ }, (args) => {
            const clean = args.path.replace(/^\.\//, '').replace(/\.mjs$/, '');
            return { path: `./${clean}.mjs`, external: true };
          });
          build.onResolve({ filter: /^[^./\\]/ }, (args) => {
            if (pathMappings.length > 0) {
              const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
              if (aliased) {
                return { path: replacementMap.get(aliased) || aliased };
              }
            }
            return resolveExternalSymlinkPeer(args, appOptions.workspaceRoot, realWorkspaceRoot);
          });
          if (replacementMap.size > 0) {
            build.onResolve({ filter: /\.[cm]?tsx?$|^\.\.?\// }, (args) => {
              const abs = path.isAbsolute(args.path)
                ? args.path
                : path.resolve(
                    args.importer ? path.dirname(args.importer) : appOptions.workspaceRoot,
                    args.path,
                  );
              for (const ext of ['', '.ts', '.mts', '.js', '.mjs']) {
                const mapped = replacementMap.get(abs + ext);
                if (mapped) return { path: mapped };
              }
              return undefined;
            });
          }
          build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
            if (
              args.path.startsWith(stageDir) ||
              args.path.includes('/node_modules/') ||
              args.path.includes('\\node_modules\\')
            ) {
              return undefined;
            }
            let code =
              emittedCodeMap.get(args.path) ??
              serverProgram.getEmittedModule?.(args.path)?.code ??
              serverProgram.getEmittedCode?.(args.path);
            if (code === undefined || code === null) {
              try {
                const real = fs.realpathSync(args.path);
                if (real !== args.path) {
                  code =
                    emittedCodeMap.get(real) ??
                    serverProgram.getEmittedModule?.(real)?.code ??
                    serverProgram.getEmittedCode?.(real);
                }
              } catch {}
            }
            if (code !== undefined && code !== null) {
              return { contents: code, loader: 'ts' };
            }
            return undefined;
          });
          build.onLoad(
            { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
            async (args) => {
              if (args.path.startsWith(stageDir)) return undefined;
              const raw = await readFile(args.path, 'utf8');
              if (
                !raw.includes('ɵɵngDeclare') &&
                !raw.includes('\\u0275\\u0275ngDeclare') &&
                !needsLinking(args.path, raw)
              ) {
                return undefined;
              }
              const cacheKey = createHash('sha1')
                .update(`${COMPILER_CACHE_VERSION}:${optimizeForBundling ? 1 : 0}:`)
                .update(raw)
                .digest('hex');
              if (typeof diskCacheGet === 'function') {
                const hit = diskCacheGet(linkerCacheDir, 'linker', `${cacheKey}.js`);
                if (typeof hit === 'string') {
                  return { contents: hit, loader: 'js' };
                }
              }
              const linked =
                typeof linkFileAsync === 'function'
                  ? await linkFileAsync(args.path, raw, {
                      sourceMapping: false,
                      optimizeForBundling,
                    })
                  : linkFile(args.path, raw, {
                      sourceMapping: false,
                      optimizeForBundling,
                    });
              if (typeof diskCacheSet === 'function') {
                try {
                  diskCacheSet(linkerCacheDir, 'linker', `${cacheKey}.js`, linked.code);
                } catch {}
              }
              return { contents: linked.code, loader: 'js' };
            },
          );
        },
      },
    ],
  });
  } finally {
    await rm(stageDir, { recursive: true, force: true }).catch(() => {});
    try {
      fs.rmdirSync(path.dirname(stageDir));
    } catch {}
  }

  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }
  recordDiagnostics(serverProgram.getDiagnostics?.() || []);
  if (!bunRes.success) {
    for (const log of bunRes.logs || []) {
      compilerErrors.push(log.message || String(log));
    }
    throw new Error(compilerErrors.join('\n') || 'Bun.build() server SSR build failed.');
  }

  const output = [];
  for (const artifact of bunRes.outputs || []) {
    const relFileName = toPosixPath(path.relative(serverOutDir, artifact.path));
    if (relFileName.endsWith('.map')) continue;
    if (artifact.kind === 'entry-point' || artifact.kind === 'chunk') {
      const code = await artifact.text();
      output.push({
        type: 'chunk',
        fileName: relFileName,
        name: path.basename(relFileName, path.extname(relFileName)),
        isEntry: artifact.kind === 'entry-point',
        isDynamicEntry: artifact.kind === 'chunk',
        code,
        moduleIds: [],
      });
    }
  }
  return { output };
}
