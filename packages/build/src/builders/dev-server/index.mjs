import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { readFile } from 'node:fs/promises';

const realpathNative =
  typeof fs.realpathSync.native === 'function' ? fs.realpathSync.native : fs.realpathSync;
import { createRequire } from 'node:module';
import path from 'node:path';
import * as ngrsCompiler from '@ngrs/compiler';
import {
  angular,
  discoverLocalLinkedPackages,
  formatEsbuildDiagnostics,
  prepareBundlerTsconfig,
} from '@ngrs/vite';

const { NgrsProgram, purgeMemory } = ngrsCompiler;

let createViteLogger = null;
let createServer = null;
let isRolldownVite = false;
let cachedSelfSignedTls = null;

function derLen(len) {
  if (len < 0x80) return Buffer.from([len]);
  const bytes = [];
  let n = len;
  while (n > 0) {
    bytes.unshift(n & 0xff);
    n >>= 8;
  }
  return Buffer.from([0x80 | bytes.length, ...bytes]);
}

function derNode(tag, ...children) {
  const body = Buffer.concat(children);
  return Buffer.concat([Buffer.from([tag]), derLen(body.length), body]);
}

function derOid(oidNums) {
  const out = [40 * oidNums[0] + oidNums[1]];
  for (let i = 2; i < oidNums.length; i++) {
    let val = oidNums[i];
    const stack = [val & 0x7f];
    val >>>= 7;
    while (val > 0) {
      stack.unshift((val & 0x7f) | 0x80);
      val >>>= 7;
    }
    out.push(...stack);
  }
  return derNode(0x06, Buffer.from(out));
}

function derUtcTime(date) {
  const pad = (n) => String(n).padStart(2, '0');
  const yy = pad(date.getUTCFullYear() % 100);
  const str = `${yy}${pad(date.getUTCMonth() + 1)}${pad(date.getUTCDate())}${pad(date.getUTCHours())}${pad(date.getUTCMinutes())}${pad(date.getUTCSeconds())}Z`;
  return derNode(0x17, Buffer.from(str, 'ascii'));
}

/**
 * Generates an ephemeral X.509v3 self-signed development TLS keypair (`localhost` / `127.0.0.1`)
 * using pure Node `node:crypto` (zero external dependencies, cross-platform Linux/macOS/Windows).
 */
async function getOrCreateSelfSignedTls() {
  if (cachedSelfSignedTls) return cachedSelfSignedTls;
  const cryptoMod = await import('node:crypto');
  const { privateKey, publicKey } = cryptoMod.generateKeyPairSync('rsa', {
    modulusLength: 2048,
  });
  const spkiDer = publicKey.export({ type: 'spki', format: 'der' });
  // sha256WithRSAEncryption: 1.2.840.113549.1.1.11
  const sigAlg = derNode(0x30, derOid([1, 2, 840, 113549, 1, 1, 11]), Buffer.from([0x05, 0x00]));
  // CN=localhost: 2.5.4.3
  const cnAttr = derNode(
    0x31,
    derNode(0x30, derOid([2, 5, 4, 3]), derNode(0x0c, Buffer.from('localhost', 'utf8'))),
  );
  const nameSeq = derNode(0x30, cnAttr);
  const now = new Date(Date.now() - 60_000);
  const until = new Date(Date.now() + 365 * 24 * 3600 * 1000);
  const validity = derNode(0x30, derUtcTime(now), derUtcTime(until));
  const version = derNode(0xa0, derNode(0x02, Buffer.from([0x02]))); // v3
  const serial = derNode(0x02, Buffer.from([0x01, ...cryptoMod.randomBytes(8)]));
  // SAN extension (2.5.29.17): DNS:localhost, IP:127.0.0.1
  const sanValue = derNode(
    0x30,
    derNode(0x82, Buffer.from('localhost', 'ascii')),
    derNode(0x87, Buffer.from([127, 0, 0, 1])),
  );
  const extensions = derNode(
    0xa3,
    derNode(0x30, derNode(0x30, derOid([2, 5, 29, 17]), derNode(0x04, sanValue))),
  );
  const tbs = derNode(0x30, version, serial, sigAlg, nameSeq, validity, nameSeq, spkiDer, extensions);
  const signature = cryptoMod.sign('sha256', tbs, privateKey);
  const sigBitString = derNode(0x03, Buffer.from([0x00]), signature);
  const certDer = derNode(0x30, tbs, sigAlg, sigBitString);
  const b64Lines = certDer.toString('base64').match(/.{1,64}/g)?.join('\n') || '';
  const certPem = `-----BEGIN CERTIFICATE-----\n${b64Lines}\n-----END CERTIFICATE-----\n`;
  const keyPem = privateKey.export({ type: 'pkcs8', format: 'pem' });
  cachedSelfSignedTls = { key: keyPem, cert: certPem };
  return cachedSelfSignedTls;
}

async function ensureViteRuntimeLoaded() {
  if (createServer) return;
  const viteMod = await import('vite');
  createViteLogger = viteMod.createLogger;
  createServer = viteMod.createServer;
  isRolldownVite = 'rolldownVersion' in viteMod && Boolean(viteMod.rolldownVersion);
}
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { getDevServerConditions } from '../../resolve-conditions.mjs';
import { transformIndexHtmlContent } from '../../index-html.mjs';
import { loadProxyConfiguration } from '../../proxy.mjs';
import {
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  getEntryPointName,
  isInteractiveLogger,
  resolveColorsOption,
  withProgress,
} from '../../stats-table.mjs';
import {
  interpolateNxTokens,
  loadWorkspace,
  normalizeApplicationOptions,
  normalizeDevServerOptions,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';
import {
  COMPILER_CACHE_VERSION,
  compileGlobalStyleBundle,
  loadDirectRolldown,
  resolvePolyfillImportSpecifier,
} from '../application/index.mjs';

const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
const RESOLVED_POLYFILLS_ID = '\0ngrs:dev-polyfills.js';
const RESOLVED_ENTRY_ID = '\0ngrs:dev-entry.js';

import {
  DEV_ASSET_OR_STYLE_EXT_RE,
  DEV_VITE_SPECIAL_QUERY_RE,
  DYNAMIC_IMPORT_RE,
  INLINE_MAP_TAIL_RE,
  STATIC_IMPORT_RE,
  canResolveBareSpecifier,
  getDevQueryAndHash,
  hashOrderedModules,
  isInsideDirPrefixes,
  isSpecExcludedFromPrebundle,
  loadDevServerTsconfigPathMappings,
  lookupMime,
  pathnameWithoutBasePath,
  resolveDevPolyfillSpecifier,
  resolveLocalModulePath,
  resolveNodeModulesPolyfillBytes,
  resolveProjectImportSpecifier,
  rewriteDevGlobalCssUrls,
  shortHash,
  stripDevQueryAndHash,
  toViteRootOrFsUrl,
  weakEtag,
} from './helpers.mjs';

/**
 * Computes dev-mode bundle statistics (`Initial chunk files` + `Lazy chunk files`) along with
 * deterministic SHA-1 chunk content hashes directly from `NgrsProgram`'s warm emitted JS graph +
 * global entries. When `statsOptions.cachedGlobalStyleStats` is provided, skips recompiling global
 * stylesheets so incremental `.ts` / `.html` diffing runs in ~0.5–1.5ms.
 */
async function collectDevServerInitialStats(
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
        : (compiler?.getEmittedModule?.(resolved)?.code ?? compiler?.getEmittedJs(resolved) ?? null);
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

  // Walk lazy entries (including nested dynamic imports inside lazy routes)
  const lazyQueue = [...discoveredLazyEntries];
  const lazySubgraphs = new Map();
  for (let idx = 0; idx < lazyQueue.length; idx++) {
    const lazyEntry = lazyQueue[idx];
    if (mainModules.has(lazyEntry) || lazySubgraphs.has(lazyEntry)) {
      continue;
    }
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

  // Identify modules shared across >=2 lazy entries (and not themselves a lazy entry)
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

  // Global styles (compiled in dev mode without minification, or reused from cache when unchanged)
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
          stats: [`${styleBundle.name}.css`, styleBundle.name, Buffer.byteLength(finalCss, 'utf8'), '-'],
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
      } catch {
        // Ignore missing file here
      }
    }
    browserStats.push({
      initial: scriptBundle.initial,
      stats: [`${scriptBundle.name}.js`, scriptBundle.name, scriptBytes, '-'],
      hash: scriptHasher.digest('hex'),
    });
  }

  // Shared lazy chunks (modules imported by >= 2 lazy routes)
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

  // Named lazy route chunks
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
      const chunkFile = `chunk-${shortHash(lazyEntry)}.js`;
      const chunkName = getEntryPointName(lazyEntry);
      browserStats.push({
        initial: false,
        stats: [chunkFile, chunkName, bytes, '-'],
        hash: hashOrderedModules(exclusiveMods, inspectModule),
      });
    }
  }

  return browserStats;
}

const ANSI_ESCAPE_RE = /\x1B\[[0-9;]*m/g;

function createAngularViteCustomLogger(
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
      if (!verbose && isInternalViteChatter(msg)) {
        return;
      }
      logger.info(sanitize(msg));
    },
    warn(msg) {
      base.hasWarned = true;
      logger.warn(sanitize(msg));
    },
    warnOnce(msg) {
      if (!verbose && isInternalViteChatter(msg)) {
        return;
      }
      base.hasWarned = true;
      logger.warn(sanitize(msg));
    },
    error(msg) {
      logger.error(sanitize(msg));
    },
    clearScreen(type) {
      if (clearScreen) {
        base.clearScreen(type);
      }
    },
  };
}

function createDevServerAppBundler({
  appOptions,
  serveOptions,
  defineMap,
  getTsconfigMappings,
  linkedPkgs,
}) {
  const enabled = Boolean(serveOptions.bundle ?? true) && isRolldownVite;
  const emptyReplacementMap = new Map();
  const nonTsReplacementMap = new Map();
  const aliasRecord = {};
  let hasAliasEntries = false;
  for (const r of appOptions.fileReplacements || []) {
    const repAbs = path.resolve(appOptions.workspaceRoot, r.replace);
    if (/\.[cm]?tsx?$/i.test(repAbs) && !/\.d\.[cm]?ts$/i.test(repAbs)) {
      // `.ts` `fileReplacements` are overlaid inside `NgrsProgram` under `repAbs`.
      continue;
    }
    const withAbs = path.resolve(appOptions.workspaceRoot, r.with);
    nonTsReplacementMap.set(repAbs, withAbs);
    aliasRecord[repAbs] = [withAbs];
    hasAliasEntries = true;
  }

  const devPolyfillImports = appOptions.polyfills.map((spec) =>
    resolveDevPolyfillSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport +
    devPolyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') +
    '\n';
  const mainEntryCode =
    (devPolyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  const entryInputs = {
    ...(devPolyfillImports.length > 0 ? { polyfills: VIRTUAL_POLYFILLS_ID } : {}),
    entry: VIRTUAL_ENTRY_ID,
  };
  const wantSourceMap = Boolean(appOptions.sourceMap.scripts ?? true);
  const resolvedTsconfig = path.resolve(
    appOptions.workspaceRoot,
    appOptions.tsconfigPath || 'tsconfig.app.json',
  );
  const linkedJsRealDirs = linkedPkgs?.jsRealDirs || [];

  /** @type {Map<string, { code: string, mapBuffer: Buffer | null }>} */
  let chunks = new Map();
  /** @type {Map<string, { initial: boolean, file: string, name: string, bytes: number, hash: string, isPolyfills: boolean }>} */
  let chunkMeta = new Map();
  /** @type {Map<string, string>} */
  let moduleToChunk = new Map();
  /** @type {Set<string>} */
  let discoveredBareImports = new Set();
  let dirty = false;
  let activeRebuildPromise = null;

  // Persistent resolve/fs caches across rebuilds (cleared on tsconfig reload) to eliminate
  // 30,000-50,000 redundant `fs.existsSync`/`fs.statSync`/`fs.realpathSync` syscalls per bundle!
  /** @type {Map<string, string>} */
  const realpathCache = new Map();
  /** @type {Map<string, boolean>} */
  const localJsBundleableCache = new Map();
  /** @type {Map<string, string | { id: string, external: true } | null>} */
  const bareResolveCache = new Map();
  /** @type {Map<string, string | null>} */
  const relPathResolveCache = new Map();

  const posixWsRoot = toPosixPath(path.resolve(appOptions.workspaceRoot)).replace(/\/+$/, '');
  let canonWsRoot = posixWsRoot;
  try {
    canonWsRoot = toPosixPath(realpathNative(appOptions.workspaceRoot)).replace(/\/+$/, '');
  } catch {
    // Ignore missing realpath
  }

  function cachedRealpathPosix(absPath) {
    const posix = toPosixPath(absPath);
    const hit = realpathCache.get(posix);
    if (hit !== undefined) return hit;
    let real = posix;
    try {
      real = toPosixPath(realpathNative(absPath));
    } catch {
      real = posix;
    }
    realpathCache.set(posix, real);
    return real;
  }

  function canBundleLocalJsFile(absJsPath) {
    const key = toPosixPath(absJsPath);
    const hit = localJsBundleableCache.get(key);
    if (hit !== undefined) return hit;
    let ok = false;
    try {
      const text = fs.readFileSync(absJsPath, 'utf8');
      ok = !text.includes('ɵɵngDeclare') && !text.includes('\\u0275\\u0275ngDeclare');
    } catch {
      ok = false;
    }
    localJsBundleableCache.set(key, ok);
    return ok;
  }

  function clearResolveCaches() {
    realpathCache.clear();
    localJsBundleableCache.clear();
    bareResolveCache.clear();
    relPathResolveCache.clear();
  }

  async function runRebuild(compiler) {
    if (!enabled || !compiler) {
      return false;
    }
    const rolldownMod = await loadDirectRolldown();
    if (!rolldownMod || typeof rolldownMod.rolldown !== 'function') {
      return false;
    }

    // Build an O(1) lookup set of emitted `.ts` source paths once per rebuild so `resolveId`
    // NEVER calls `compiler.getEmittedModule()` (which copies JS + SourceMap JSON across N-API!).
    const emittedSourceSet = new Set();
    const rawEmittedPaths =
      typeof compiler.getEmittedSourcePaths === 'function'
        ? compiler.getEmittedSourcePaths()
        : null;
    if (Array.isArray(rawEmittedPaths)) {
      for (let i = 0; i < rawEmittedPaths.length; i++) {
        const p = toPosixPath(rawEmittedPaths[i]);
        emittedSourceSet.add(p);
        if (canonWsRoot !== posixWsRoot) {
          if (p.startsWith(`${posixWsRoot}/`)) {
            emittedSourceSet.add(`${canonWsRoot}${p.slice(posixWsRoot.length)}`);
          } else if (p.startsWith(`${canonWsRoot}/`)) {
            emittedSourceSet.add(`${posixWsRoot}${p.slice(canonWsRoot.length)}`);
          }
        }
      }
    }
    const hasEmittedSource = (absPath) => {
      if (rawEmittedPaths === null) {
        return Boolean(compiler.getEmittedModule?.(absPath));
      }
      const p = toPosixPath(absPath);
      if (emittedSourceSet.has(p)) return true;
      const real = cachedRealpathPosix(absPath);
      return real !== p && emittedSourceSet.has(real);
    };

    const tsconfigMappings = getTsconfigMappings() || [];
    const nextBareImports = new Set();
    const recordBareImport = (spec) => {
      const clean = stripDevQueryAndHash(spec);
      if (
        clean &&
        !clean.startsWith('.') &&
        !clean.startsWith('/') &&
        !clean.startsWith('\0') &&
        !clean.startsWith('node:') &&
        !/^(?:https?:|data:|blob:)/i.test(clean)
      ) {
        nextBareImports.add(clean);
      }
    };

    const devConditions = getDevServerConditions({
      conditions: appOptions.conditions,
      optimization: false,
      ssr: appOptions.ssr,
    });

    let bundle = null;
    try {
      const bundlerTsconfig = fs.existsSync(resolvedTsconfig)
        ? prepareBundlerTsconfig(resolvedTsconfig)
        : undefined;
      bundle = await rolldownMod.rolldown({
        cwd: appOptions.workspaceRoot,
        input: entryInputs,
        platform: 'browser',
        tsconfig: bundlerTsconfig ?? false,
        treeshake: false,
        experimental: {
          incrementalBuild: true,
        },
        onLog(level, log, defaultHandler) {
          if (level === 'error') {
            defaultHandler(level, log);
          }
        },
        resolve: {
          symlinks: !appOptions.preserveSymlinks,
          tsconfigFilename: bundlerTsconfig,
          alias: hasAliasEntries ? aliasRecord : undefined,
          conditionNames: devConditions.browser,
          mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main'],
        },
        transform: {
          target: 'es2022',
          define: {
            ...defineMap,
            'process.env.NODE_ENV': '"development"',
          },
        },
        plugins: [
          {
            name: 'ngrs:dev-app-bundler',
            resolveId(source, importer) {
              if (!source) return null;
              if (source === VIRTUAL_POLYFILLS_ID || source === VIRTUAL_ENTRY_ID) {
                return source;
              }
              if (source.startsWith('\0') || /^(?:https?:|data:|blob:|node:)/i.test(source)) {
                return { id: source, external: true };
              }

              const cleanSource = stripDevQueryAndHash(source);
              const querySuffix = getDevQueryAndHash(source);
              const fromFile =
                importer && !importer.startsWith('/@ngrs/') && !importer.startsWith('\0')
                  ? stripDevQueryAndHash(importer)
                  : appOptions.browserEntry;

              // Delegate Vite special queries (`?worker`, `?raw`, `?url`, `?inline`) and static/CSS
              // imports as root/fs external URLs so Vite's native pipeline handles them on demand.
              if (
                (querySuffix && DEV_VITE_SPECIAL_QUERY_RE.test(querySuffix)) ||
                DEV_ASSET_OR_STYLE_EXT_RE.test(cleanSource)
              ) {
                if (cleanSource.startsWith('.')) {
                  const absTarget = path.resolve(path.dirname(fromFile), cleanSource);
                  return {
                    id: toViteRootOrFsUrl(absTarget, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                if (path.isAbsolute(cleanSource)) {
                  return {
                    id: toViteRootOrFsUrl(cleanSource, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                const mappedAsset = resolveProjectImportSpecifier(
                  fromFile,
                  cleanSource,
                  nonTsReplacementMap,
                  tsconfigMappings,
                );
                if (mappedAsset) {
                  return {
                    id: toViteRootOrFsUrl(mappedAsset, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                return { id: source, external: true };
              }

              const isRelativeOrAbs =
                cleanSource.startsWith('.') ||
                cleanSource.startsWith('/') ||
                path.isAbsolute(cleanSource);

              if (!isRelativeOrAbs) {
                if (
                  appOptions.externalDependencies?.length > 0 &&
                  isSpecExcludedFromPrebundle(cleanSource, appOptions.externalDependencies)
                ) {
                  return { id: source, external: true };
                }
                const cachedBare = bareResolveCache.get(source);
                if (cachedBare !== undefined) {
                  if (typeof cachedBare === 'object' && cachedBare?.external) {
                    recordBareImport(cleanSource);
                  }
                  return cachedBare;
                }
                // Check `tsconfig.paths` / `baseUrl` workspace TS/JSON/JS source files first.
                const mapped = resolveProjectImportSpecifier(
                  fromFile,
                  cleanSource,
                  emptyReplacementMap,
                  tsconfigMappings,
                );
                if (mapped) {
                  const posixMapped = toPosixPath(mapped);
                  const realMapped = cachedRealpathPosix(mapped);
                  if (
                    !posixMapped.includes('/node_modules/') &&
                    !realMapped.includes('/node_modules/') &&
                    !isInsideDirPrefixes(realMapped, linkedJsRealDirs)
                  ) {
                    if (/\.[cm]?tsx?$/i.test(mapped)) {
                      if (hasEmittedSource(mapped)) {
                        bareResolveCache.set(source, mapped);
                        return mapped;
                      }
                    } else if (/\.json$/i.test(mapped)) {
                      const targetJson = nonTsReplacementMap.get(mapped) ?? mapped;
                      bareResolveCache.set(source, targetJson);
                      return targetJson;
                    } else if (/\.[cm]?js$/i.test(mapped)) {
                      const effectiveJs = nonTsReplacementMap.get(mapped) ?? mapped;
                      if (canBundleLocalJsFile(effectiveJs)) {
                        bareResolveCache.set(source, effectiveJs);
                        return effectiveJs;
                      }
                    }
                  }
                }
                recordBareImport(cleanSource);
                const extRes = { id: source, external: true };
                bareResolveCache.set(source, extRes);
                return extRes;
              }

              let candidateAbs;
              if (cleanSource.startsWith('.')) {
                const relKey = `${path.dirname(fromFile)}\0${cleanSource}`;
                const cachedRel = relPathResolveCache.get(relKey);
                if (cachedRel !== undefined) {
                  candidateAbs = cachedRel ?? path.resolve(path.dirname(fromFile), cleanSource);
                } else {
                  const hit = resolveProjectImportSpecifier(
                    fromFile,
                    cleanSource,
                    emptyReplacementMap,
                    tsconfigMappings,
                  );
                  relPathResolveCache.set(relKey, hit);
                  candidateAbs = hit ?? path.resolve(path.dirname(fromFile), cleanSource);
                }
              } else {
                candidateAbs = path.resolve(cleanSource);
              }

              const posixCand = toPosixPath(candidateAbs);
              const realCand = cachedRealpathPosix(candidateAbs);

              if (
                posixCand.includes('/node_modules/') ||
                realCand.includes('/node_modules/') ||
                isInsideDirPrefixes(realCand, linkedJsRealDirs)
              ) {
                return {
                  id: `/@fs/${posixCand.replace(/^\/+/, '')}${querySuffix}`,
                  external: true,
                };
              }

              if (/\.[cm]?tsx?$/i.test(candidateAbs) && hasEmittedSource(candidateAbs)) {
                return candidateAbs;
              }
              if (/\.[cm]?js$/i.test(candidateAbs) && fs.existsSync(candidateAbs)) {
                const effectiveJs = nonTsReplacementMap.get(candidateAbs) ?? candidateAbs;
                if (!canBundleLocalJsFile(effectiveJs)) {
                  return {
                    id: toViteRootOrFsUrl(effectiveJs, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                return effectiveJs;
              }
              return null;
            },
            load: {
              filter: {
                id: {
                  include: /\.[cm]?tsx?(?:$|\?)|^\/@ngrs\/(?:polyfills|entry)\.js$/,
                  exclude: [/[\\/]node_modules[\\/]/, /\.d\.[cm]?ts$/],
                },
              },
              handler(id) {
                if (id === VIRTUAL_POLYFILLS_ID) {
                  return { code: polyfillCode, moduleType: 'js' };
                }
                if (id === VIRTUAL_ENTRY_ID) {
                  return { code: mainEntryCode, moduleType: 'js' };
                }
                if (id.startsWith('\0')) {
                  return null;
                }
                const cleanId = stripDevQueryAndHash(id);
                const posixId = toPosixPath(cleanId);
                if (posixId.includes('/node_modules/') || /\.d\.[cm]?ts$/i.test(posixId)) {
                  return null;
                }
                if (!/\.[cm]?tsx?$/i.test(posixId)) {
                  return null;
                }
                const mod = compiler.getEmittedModule?.(cleanId);
                if (!mod) {
                  return null;
                }
                return {
                  code: mod.code,
                  map: wantSourceMap && mod.map ? mod.map : null,
                };
              },
            },
          },
        ],
      });

      const generated = await bundle.generate({
        format: 'es',
        sourcemap: wantSourceMap ? 'hidden' : false,
        sourcemapPathTransform(relSourcePath, sourcemapPath) {
          return toPosixPath(path.resolve(path.dirname(sourcemapPath), relSourcePath));
        },
        entryFileNames: '[name].js',
        chunkFileNames: 'chunk-[hash].js',
      });

      const nextChunks = new Map();
      const nextChunkMeta = new Map();
      const nextModuleToChunk = new Map();
      const initialChunkFiles = new Set(['entry.js', 'polyfills.js']);
      for (const item of generated.output || []) {
        if (item.type !== 'chunk') continue;
        if (item.fileName === 'entry.js' || item.fileName === 'polyfills.js') {
          for (const imp of item.imports || []) {
            initialChunkFiles.add(imp);
          }
        }
      }
      for (const item of generated.output || []) {
        if (item.type !== 'chunk') continue;
        // Keep sourcemaps as raw UTF-8 Buffers served via external `GET /@ngrs/*.js.map` so V8
        // never JSON.parses tens of megabytes of sourcemaps and Vite never base64-inlines them.
        const mapBuffer =
          wantSourceMap && item.map
            ? Buffer.from(
                typeof item.map === 'string' ? item.map : item.map.toString(),
                'utf8',
              )
            : null;
        const codeWithMapUrl = mapBuffer
          ? `${item.code}\n//# sourceMappingURL=${item.fileName}.map\n`
          : item.code;
        const urlKey = `/@ngrs/${item.fileName}`;
        nextChunks.set(urlKey, {
          code: codeWithMapUrl,
          mapBuffer,
        });

        const isMain = item.fileName === 'entry.js';
        const isPolyfills = item.fileName === 'polyfills.js';
        const displayFile = isMain ? 'main.js' : item.fileName;
        const displayName = isMain
          ? 'main'
          : isPolyfills
            ? 'polyfills'
            : item.isDynamicEntry && item.facadeModuleId
              ? getEntryPointName(item.facadeModuleId)
              : '-';
        const rawBytes = Buffer.byteLength(item.code, 'utf8');
        const hash = createHash('sha1').update(item.code).digest('hex');
        nextChunkMeta.set(displayFile, {
          initial: initialChunkFiles.has(item.fileName),
          file: displayFile,
          name: displayName,
          bytes: rawBytes,
          hash,
          isPolyfills,
        });
        for (const modId of item.moduleIds || []) {
          if (modId && !modId.startsWith('\0')) {
            nextModuleToChunk.set(toPosixPath(stripDevQueryAndHash(modId)), displayFile);
          }
        }
      }

      if (nextChunks.size > 0) {
        chunks = nextChunks;
        chunkMeta = nextChunkMeta;
        moduleToChunk = nextModuleToChunk;
        discoveredBareImports = nextBareImports;
        dirty = false;
        return true;
      }
      return false;
    } catch (err) {
      if (process.env.NGRS_DEBUG_DEV_BUNDLE) {
        console.error('[ngrs:dev-app-bundler]', err);
      }
      // Keep serving previous chunks (or unbundled fallback on initial broken compile)
      return false;
    } finally {
      if (bundle) {
        await bundle.close().catch(() => {});
      }
    }
  }

  function invalidateGraph(graph) {
    if (!graph) return;
    const seen = new Set();
    const visitNode = (mod) => {
      if (!mod || seen.has(mod)) return;
      const idOrUrl = String(mod.id || mod.url || '');
      if (idOrUrl.startsWith('/@ngrs/') && !idOrUrl.startsWith('/@ngrs/scripts/')) {
        seen.add(mod);
        try {
          graph.invalidateModule(mod);
        } catch {
          // Ignore cross-environment ModuleNode mismatch
        }
      }
    };
    if (graph.idToModuleMap instanceof Map) {
      for (const mod of graph.idToModuleMap.values()) visitNode(mod);
    }
    if (graph.urlToModuleMap instanceof Map) {
      for (const mod of graph.urlToModuleMap.values()) visitNode(mod);
    }
  }

  return {
    enabled,
    get hasChunks() {
      return enabled && chunks.size > 0;
    },
    get chunks() {
      return chunks;
    },
    get discoveredBareImports() {
      return discoveredBareImports;
    },
    get dirty() {
      return dirty;
    },
    set dirty(val) {
      dirty = Boolean(val);
    },
    async rebuild(compiler) {
      if (!enabled || !compiler) return false;
      if (activeRebuildPromise) {
        await activeRebuildPromise;
      }
      const p = runRebuild(compiler);
      activeRebuildPromise = p;
      try {
        return await p;
      } finally {
        if (activeRebuildPromise === p) {
          activeRebuildPromise = null;
        }
      }
    },
    clear() {
      chunks = new Map();
      chunkMeta = new Map();
      moduleToChunk = new Map();
      dirty = false;
    },
    clearResolveCaches,
    getBundleChunkStats(appOpts, polyfillPkgBytesCache) {
      const out = [];
      let extraPolyBytes = 0;
      const seenPolyFiles = new Set();
      for (const spec of appOpts.polyfills || []) {
        if (spec.startsWith('.') || path.isAbsolute(spec)) continue;
        if (polyfillPkgBytesCache?.has(spec)) {
          extraPolyBytes += polyfillPkgBytesCache.get(spec);
        } else {
          const b = resolveNodeModulesPolyfillBytes(
            spec,
            appOpts.workspaceRoot,
            appOpts.projectRoot,
            seenPolyFiles,
          );
          if (polyfillPkgBytesCache && seenPolyFiles.size <= 1) {
            polyfillPkgBytesCache.set(spec, b);
          }
          extraPolyBytes += b;
        }
      }
      for (const meta of chunkMeta.values()) {
        const bytes = meta.isPolyfills ? meta.bytes + extraPolyBytes : meta.bytes;
        out.push({
          initial: meta.initial,
          stats: [meta.file, meta.name, bytes, '-'],
          hash: meta.hash,
        });
      }
      return out;
    },
    touchComponentChunkForHmr(compiler, changedResourceFile) {
      if (!compiler || !changedResourceFile || chunkMeta.size === 0) return;
      const owners = /\.[cm]?tsx?$/i.test(changedResourceFile)
        ? [changedResourceFile]
        : compiler.getAffectedComponentsForResource?.(changedResourceFile) || [];
      for (const owner of owners) {
        const normOwner = toPosixPath(path.resolve(appOptions.workspaceRoot, owner));
        let displayFile = moduleToChunk.get(normOwner) ?? moduleToChunk.get(toPosixPath(owner));
        if (!displayFile) {
          try {
            displayFile =
              moduleToChunk.get(toPosixPath(realpathNative(normOwner))) ??
              moduleToChunk.get(toPosixPath(fs.realpathSync(normOwner)));
          } catch {
            // Ignore missing realpath
          }
        }
        const meta = displayFile ? chunkMeta.get(displayFile) : chunkMeta.get('main.js');
        if (meta) {
          const updatedJs =
            compiler.getEmittedJs?.(owner) || compiler.getEmittedCode?.(owner) || '';
          const h = createHash('sha1').update(meta.hash).update('\0').update(updatedJs).digest('hex');
          meta.hash = h;
        }
      }
    },
    invalidateInVite(viteServer) {
      if (!viteServer) return;
      invalidateGraph(viteServer.moduleGraph);
      invalidateGraph(viteServer.environments?.client?.moduleGraph);
    },
  };
}

/**
 * Fast dev-server stats collector: when Rolldown has already bundled the app into `devBundleState`,
 * reads chunk sizes & hashes directly from Rolldown's output (0ms, zero 4,000-file JS graph walk!)
 * and merges global stylesheets & global scripts. Falls back to `collectDevServerInitialStats` only
 * when `bundle: false` or before initial chunks exist.
 */
async function collectFastDevServerStats(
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
          stats: [`${styleBundle.name}.css`, styleBundle.name, Buffer.byteLength(finalCss, 'utf8'), '-'],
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
      } catch {
        // Ignore missing file here
      }
    }
    browserStats.push({
      initial: scriptBundle.initial,
      stats: [`${scriptBundle.name}.js`, scriptBundle.name, scriptBytes, '-'],
      hash: scriptHasher.digest('hex'),
    });
  }

  return browserStats;
}

function createDevServerPlugin(
  serveOptions,
  appOptions,
  extensions = {},
  globalStyleState = null,
  devBundleState = null,
  getActiveCompiler = () => null,
) {
  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolveDevPolyfillSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport +
    polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') +
    '\n';
  const mainEntryCode =
    (polyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  /** @type {Map<string, string>} urlPathname -> sourceAbsPath */
  let assetRouteMap = new Map();
  let latestResolvedAssets = [];

  async function refreshAssetRoutes() {
    const entries = await resolveAssets(appOptions.assets, appOptions.workspaceRoot);
    latestResolvedAssets = entries;
    if (globalStyleState) {
      globalStyleState.resolvedAssets = entries;
    }
    const map = new Map();
    for (const item of entries) {
      const route = '/' + toPosixPath(item.destination).replace(/^\/+/, '');
      map.set(route, item.source);
    }
    assetRouteMap = map;
  }

  return {
    name: 'ngrs:dev-server-host',
    enforce: 'pre',

    async buildStart() {
      await refreshAssetRoutes();
    },

    resolveId(source, importer) {
      if (!source) return null;
      const cleanSource = stripDevQueryAndHash(source);
      if (devBundleState?.hasChunks) {
        if (
          cleanSource === VIRTUAL_POLYFILLS_ID ||
          cleanSource === VIRTUAL_ENTRY_ID ||
          cleanSource.startsWith('/@ngrs/chunk-')
        ) {
          return cleanSource;
        }
        if (importer && cleanSource.startsWith('./')) {
          const cleanImporter = stripDevQueryAndHash(importer);
          if (cleanImporter.startsWith('/@ngrs/')) {
            return `/@ngrs/${cleanSource.slice(2)}`;
          }
        }
      }
      if (cleanSource === VIRTUAL_POLYFILLS_ID) {
        return RESOLVED_POLYFILLS_ID;
      }
      if (cleanSource === VIRTUAL_ENTRY_ID) {
        return RESOLVED_ENTRY_ID;
      }
      return null;
    },

    async load(id) {
      if (!id) return null;
      const cleanId = stripDevQueryAndHash(id);
      if (
        devBundleState?.enabled &&
        cleanId.startsWith('/@ngrs/') &&
        !cleanId.startsWith('/@ngrs/scripts/')
      ) {
        if (devBundleState.dirty) {
          const comp = getActiveCompiler();
          if (comp) {
            await devBundleState.rebuild(comp);
          }
        }
        const chunk = devBundleState.chunks.get(cleanId);
        if (chunk) {
          // Return `map: null` so Vite never JSON.parses / combineSourcemaps / base64-inlines
          // multi-megabyte chunk sourcemaps into `/@ngrs/entry.js`; DevTools fetches `/@ngrs/*.js.map` on demand.
          return { code: chunk.code, map: null };
        }
      }
      if (id === RESOLVED_POLYFILLS_ID) {
        return polyfillCode;
      }
      if (id === RESOLVED_ENTRY_ID) {
        return mainEntryCode;
      }
      return null;
    },

    configureServer(server) {
      // 1. Custom HTTP response headers middleware (`serveOptions.headers`)
      if (serveOptions.headers && Object.keys(serveOptions.headers).length > 0) {
        server.middlewares.use((_req, res, next) => {
          for (const [headerName, headerValue] of Object.entries(serveOptions.headers)) {
            res.setHeader(headerName, headerValue);
          }
          next();
        });
      }

      // 2. Optional programmatic extension middlewares
      if (Array.isArray(extensions.middleware)) {
        for (const mw of extensions.middleware) {
          server.middlewares.use(mw);
        }
      }

      // 2b. External dev-bundle sourcemaps (`/@ngrs/entry.js.map`, `/@ngrs/polyfills.js.map`, `/@ngrs/chunk-*.js.map`)
      server.middlewares.use(async (req, res, next) => {
        if (
          !devBundleState?.enabled ||
          !req.url ||
          res.writableEnded ||
          (req.method !== 'GET' && req.method !== 'HEAD')
        ) {
          next();
          return;
        }
        const pathname = pathnameWithoutBasePath(req.url, server.config.base);
        if (
          pathname.startsWith('/@ngrs/') &&
          !pathname.startsWith('/@ngrs/scripts/') &&
          pathname.endsWith('.js.map')
        ) {
          if (devBundleState.dirty) {
            const comp = getActiveCompiler();
            if (comp) {
              await devBundleState.rebuild(comp);
            }
          }
          const jsKey = pathname.slice(0, -'.map'.length);
          const mapBuf = devBundleState.chunks.get(jsKey)?.mapBuffer;
          if (mapBuf) {
            res.statusCode = 200;
            res.setHeader('Content-Type', 'application/json; charset=utf-8');
            res.setHeader('Cache-Control', 'no-cache');
            res.end(req.method === 'HEAD' ? undefined : mapBuf);
            return;
          }
          res.statusCode = 404;
          res.end();
          return;
        }
        next();
      });

      // 3. Global non-module scripts (`/@ngrs/scripts/<bundleName>.js` & lazy `/<bundleName>.js`)
      //    and named / lazy (`inject: false`) global style bundles (`/<bundleName>.css`)
      server.middlewares.use(async (req, res, next) => {
        if (
          !req.url ||
          res.writableEnded ||
          (req.method !== 'GET' && req.method !== 'HEAD')
        ) {
          next();
          return;
        }
        const pathname = pathnameWithoutBasePath(req.url, server.config.base);
        if (pathname.startsWith('/@ngrs/media/')) {
          const mediaKey = decodeURIComponent(pathname.slice('/@ngrs/media/'.length));
          const absMedia = globalStyleState?.mediaRouteMap?.get(mediaKey);
          if (absMedia && fs.existsSync(absMedia)) {
            try {
              const data = await readFile(absMedia);
              res.statusCode = 200;
              res.setHeader('Content-Type', lookupMime(absMedia) || 'application/octet-stream');
              res.setHeader('Cache-Control', 'no-cache');
              res.end(req.method === 'HEAD' ? undefined : data);
              return;
            } catch (err) {
              next(err);
              return;
            }
          }
          res.statusCode = 404;
          res.end();
          return;
        }
        if (pathname.startsWith('/@ngrs/scripts/') || pathname.endsWith('.js')) {
          const isExplicitVirtual = pathname.startsWith('/@ngrs/scripts/');
          const candidateScriptName = isExplicitVirtual
            ? pathname.slice('/@ngrs/scripts/'.length, -'.js'.length)
            : pathname.slice(1, -'.js'.length);
          const scriptBundle = appOptions.globalScripts.find(
            (b) => b.name === candidateScriptName && (isExplicitVirtual || !b.initial),
          );
          if (scriptBundle) {
            try {
              const chunks = [];
              for (const rawFile of scriptBundle.files) {
                const abs = resolvePolyfillImportSpecifier(
                  rawFile,
                  appOptions.workspaceRoot,
                  appOptions.projectRoot,
                );
                chunks.push(await readFile(abs, 'utf8'));
              }
              const body = chunks.join('\n;\n');
              res.statusCode = 200;
              res.setHeader('Content-Type', 'application/javascript; charset=utf-8');
              res.setHeader('Cache-Control', 'no-cache');
              res.end(req.method === 'HEAD' ? undefined : body);
              return;
            } catch (err) {
              next(err);
              return;
            }
          }
          if (isExplicitVirtual) {
            res.statusCode = 404;
            res.end();
            return;
          }
        }

        if (pathname.endsWith('.css') && !pathname.startsWith('/@') && !pathname.startsWith('/src/')) {
          const candidateStyleName = pathname.slice(1, -'.css'.length);
          const styleBundle = appOptions.globalStyles.find((b) => b.name === candidateStyleName);
          if (styleBundle) {
            try {
              let css = globalStyleState?.getFreshCss(styleBundle.name) ?? null;
              if (css === null) {
                if (!latestResolvedAssets.length && appOptions.assets?.length) {
                  await refreshAssetRoutes();
                }
                const loadedFiles = new Set();
                const entryDirs = [];
                css = await compileGlobalStyleBundle(
                  styleBundle,
                  {
                    ...appOptions,
                    optimization: {
                      ...appOptions.optimization,
                      styles: { ...appOptions.optimization.styles, minify: false },
                    },
                  },
                  undefined,
                  {
                    loadedFiles,
                    entryDirs,
                    resolvedAssets: globalStyleState?.resolvedAssets ?? latestResolvedAssets,
                  },
                );
                css =
                  globalStyleState?.storeBundle(
                    styleBundle.name,
                    css,
                    loadedFiles,
                    server,
                    entryDirs,
                  ) ?? css;
              }
              res.statusCode = 200;
              res.setHeader('Content-Type', 'text/css; charset=utf-8');
              res.setHeader('Cache-Control', 'no-cache');
              res.end(req.method === 'HEAD' ? undefined : css);
              return;
            } catch (err) {
              next(err);
              return;
            }
          }
        }

        next();
      });

      // 4. Angular workspace `assets` middleware (`"public"`, `"src/assets"`, `{ glob, input, output }`)
      server.middlewares.use(async (req, res, next) => {
        if (!req.url || res.writableEnded || (req.method !== 'GET' && req.method !== 'HEAD')) {
          next();
          return;
        }
        const pathname = pathnameWithoutBasePath(req.url, server.config.base);
        if (
          pathname === '/' ||
          pathname === '/index.html' ||
          pathname.startsWith('/@') ||
          pathname.endsWith('/@ng/component') ||
          pathname.startsWith('/node_modules/')
        ) {
          next();
          return;
        }

        let assetSource = assetRouteMap.get(pathname);
        if (!assetSource) {
          await refreshAssetRoutes();
          assetSource = assetRouteMap.get(pathname);
        }

        if (!assetSource || !fs.existsSync(assetSource)) {
          next();
          return;
        }

        try {
          const buf = await readFile(assetSource);
          const etag = weakEtag(buf);
          if (req.headers['if-none-match'] === etag) {
            res.statusCode = 304;
            res.end();
            return;
          }
          const mime = lookupMime(assetSource);
          if (mime) {
            res.setHeader('Content-Type', mime);
          }
          res.setHeader('ETag', etag);
          res.setHeader('Cache-Control', 'no-cache');
          res.statusCode = 200;
          res.end(req.method === 'HEAD' ? undefined : buf);
        } catch (err) {
          next(err);
        }
      });

      // 5. Post-Vite SPA `index.html` transform & fallback middleware
      return () => {
        server.middlewares.use(async (req, res, next) => {
          if (
            !req.url ||
            res.writableEnded ||
            (req.method !== 'GET' && req.method !== 'HEAD')
          ) {
            next();
            return;
          }

          const pathname = pathnameWithoutBasePath(req.url, server.config.base);
          const isExplicitIndex = pathname === '/' || pathname === '/index.html';
          if (!isExplicitIndex) {
            if (lookupMime(pathname) || pathname.startsWith('/@')) {
              next();
              return;
            }
            const accept = req.headers.accept || '';
            if (
              accept &&
              !accept.includes('text/html') &&
              !accept.includes('text/*') &&
              !accept.includes('*/*')
            ) {
              next();
              return;
            }
          }

          if (!appOptions.indexHtmlOptions || !fs.existsSync(appOptions.indexHtmlOptions.input)) {
            next();
            return;
          }

          try {
            const rawHtml = await readFile(appOptions.indexHtmlOptions.input, 'utf8');
            const basePrefix = (server.config.base || '/').replace(/\/+$/, '');

            const styleLinks = [];
            for (const styleBundle of appOptions.globalStyles) {
              if (!styleBundle.initial) continue;
              styleLinks.push({
                href: `${styleBundle.name}.css`,
              });
            }

            const scriptTags = [];
            for (const scriptBundle of appOptions.globalScripts) {
              if (!scriptBundle.initial) continue;
              scriptTags.push({
                src: `${basePrefix}/@ngrs/scripts/${scriptBundle.name}.js`,
                isModule: false,
                defer: true,
              });
            }
            if (appOptions.polyfills.length > 0) {
              scriptTags.push({
                src: `${basePrefix}${VIRTUAL_POLYFILLS_ID}`,
                isModule: true,
              });
            }
            scriptTags.push({
              src: `${basePrefix}${VIRTUAL_ENTRY_ID}`,
              isModule: true,
            });

            let html = await server.transformIndexHtml(req.url, rawHtml, req.originalUrl);
            html = transformIndexHtmlContent({
              html,
              baseHref: appOptions.baseHref ?? serveOptions.servePath,
              deployUrl: appOptions.deployUrl,
              crossOrigin: appOptions.crossOrigin,
              sri: false,
              styles: styleLinks,
              scripts: scriptTags,
            });
            if (typeof extensions.indexHtmlTransformer === 'function') {
              html = await extensions.indexHtmlTransformer(html);
            }

            // Live SSR Dev-Server execution (`ssr: true | { entry }` + `server.ts` / `main.server.ts`)
            if (appOptions.ssr && appOptions.serverEntry && fs.existsSync(appOptions.serverEntry)) {
              try {
                const ssrMod = await server.ssrLoadModule(appOptions.serverEntry);
                const reqUrl = req.originalUrl || req.url || '/';
                let ssrHtml = null;
                if (typeof ssrMod?.renderRoute === 'function') {
                  ssrHtml = await ssrMod.renderRoute(reqUrl, html);
                } else if (typeof ssrMod?.default === 'function') {
                  if (ssrMod.default.length >= 2) {
                    ssrHtml = await ssrMod.default(reqUrl, html);
                  } else {
                    const ps = await server.ssrLoadModule('@angular/platform-server');
                    if (typeof ps?.renderApplication === 'function') {
                      ssrHtml = await ps.renderApplication(ssrMod.default, {
                        document: html,
                        url: reqUrl,
                      });
                    } else {
                      ssrHtml = await ssrMod.default(reqUrl, html);
                    }
                  }
                } else if (typeof ssrMod?.angularAppEngine?.handle === 'function') {
                  const hostHeader = req.headers?.host || 'localhost';
                  const abortCtrl = new AbortController();
                  const onClose = () => abortCtrl.abort();
                  req.on?.('close', onClose);
                  try {
                    const signal =
                      typeof AbortSignal.any === 'function' && typeof AbortSignal.timeout === 'function'
                        ? AbortSignal.any([abortCtrl.signal, AbortSignal.timeout(30_000)])
                        : abortCtrl.signal;
                    const ssrRes = await ssrMod.angularAppEngine.handle(
                      new Request(`http://${hostHeader}${reqUrl}`, { signal }),
                    );
                    if (ssrRes) {
                      ssrHtml = await ssrRes.text();
                    }
                  } finally {
                    req.off?.('close', onClose);
                  }
                }
                if (typeof ssrHtml === 'string' && ssrHtml.length > 0) {
                  html = ssrHtml;
                }
              } catch (ssrErr) {
                server.ssrFixStacktrace?.(ssrErr);
                console.warn(
                  `[ngrs:ssr] Dev SSR render warning on "${req.url}": ${ssrErr?.message || ssrErr}`,
                );
              }
            }

            res.statusCode = 200;
            res.setHeader('Content-Type', 'text/html; charset=utf-8');
            res.setHeader('Cache-Control', 'no-cache');
            res.end(req.method === 'HEAD' ? undefined : html);
          } catch (err) {
            next(err);
          }
        });
      };
    },
  };
}

/**
 * Starts a Vite 8 (Rolldown) development server configured 1:1 from `angular.json` `serve` + `build` options.
 *
 * @param {import('../../workspace.mjs').NormalizedDevServerOptions} serveOptions
 * @param {import('../../workspace.mjs').NormalizedApplicationOptions} appOptions
 * @param {object} [logger]
 * @param {object} [extensions]
 */
export async function startDevServer(
  serveOptions,
  appOptions,
  logger = createConsoleLogger(serveOptions.verbose),
  extensions = {},
) {
  const colors = resolveColorsOption(serveOptions.colors ?? appOptions.colors);
  const progressEnabled = serveOptions.progress ?? appOptions.progress ?? true;
  const clearScreen = Boolean(serveOptions.clearScreen ?? appOptions.clearScreen ?? false);
  const startTime = performance.now();

  if (
    appOptions.aot !== false &&
    serveOptions.liveReload !== false &&
    serveOptions.hmr !== false
  ) {
    logger.warn('Component HMR has been enabled, see https://angular.dev/hmr for more info.');
  }

  // Native Zero-Vite Bun Dev-Server path (`"bundler": "bun"` or `--bun`)
  if (
    (serveOptions.bundler === 'bun' || appOptions.bundler === 'bun') &&
    typeof globalThis.Bun !== 'undefined'
  ) {
    let serveAngularWithBun;
    try {
      ({ serveAngularWithBun } = await import('@ngrs/bun/dev-server'));
    } catch {
      const fallbackUrl = new URL('../../../../bun/src/dev-server.mjs', import.meta.url);
      ({ serveAngularWithBun } = await import(fallbackUrl.href));
    }

    const proxyEntries = serveOptions.proxyConfig
      ? await loadProxyConfiguration(serveOptions.proxyConfig, appOptions.workspaceRoot)
      : [];

    const mappedStyles = (appOptions.globalStyles || []).flatMap((b) =>
      (b.files || []).map((f) => ({
        input: f,
        bundleName: b.name,
        inject: b.initial !== false,
      })),
    );
    const mappedScripts = (appOptions.globalScripts || []).flatMap((b) =>
      (b.files || []).map((f) => ({
        input: f,
        bundleName: b.name,
        inject: b.initial !== false,
      })),
    );
    const resolvedIndexInput = appOptions.indexHtmlOptions?.input || appOptions.indexHtml;

    const bunStarted = await serveAngularWithBun({
      workspaceRoot: appOptions.workspaceRoot,
      projectRoot: appOptions.projectRoot,
      tsconfig: appOptions.tsconfigPath || appOptions.tsConfig,
      browser: appOptions.browserEntry || appOptions.browser,
      index: resolvedIndexInput ? { input: resolvedIndexInput } : false,
      polyfills: appOptions.polyfills,
      styles: mappedStyles,
      scripts: mappedScripts,
      assets: appOptions.assets,
      ssr: Boolean(appOptions.ssr || appOptions.outputMode === 'server'),
      serverEntry: appOptions.serverEntry || appOptions.ssrEntry,
      styleIncludePaths: appOptions.stylePreprocessorOptions?.includePaths,
      fileReplacements: appOptions.fileReplacements,
      externalDependencies: appOptions.externalDependencies,
      define: { ...(appOptions.define || {}), ...(serveOptions.define || {}) },
      headers: serveOptions.headers,
      port: serveOptions.port,
      host: serveOptions.host,
      ssl: serveOptions.ssl,
      sslKey: serveOptions.sslKey,
      sslCert: serveOptions.sslCert,
      servePath: serveOptions.servePath,
      baseHref: appOptions.baseHref,
      hmr: serveOptions.hmr,
      liveReload: serveOptions.liveReload,
      watch: serveOptions.watch,
      sourceMap: Boolean(appOptions.sourceMap?.scripts ?? appOptions.sourceMap ?? true),
      typeCheck: serveOptions.typeCheck,
      fast: serveOptions.fast ?? appOptions.fast,
      checkers: serveOptions.checkers ?? appOptions.checkers,
      maxMemory: serveOptions.maxMemory ?? appOptions.maxMemory,
      proxyEntries,
      externalAliasMap: extensions?.externalAliasMap,
      customFetch: extensions?.customFetch,
      transformIndexHtml: extensions?.transformIndexHtml,
      onWatchUpdate(evt) {
        if (evt.kind === 'hmr') {
          logger.info('Component update sent to client(s).');
        } else if (evt.kind === 'full-reload') {
          logger.info('Page reload sent to client(s).');
        }
        extensions?._onWatchBuildResult?.({
          success: evt.success,
          port: bunStarted.port,
          baseUrl: bunStarted.baseUrl,
        });
      },
    });

    if (bunStarted.diagnostics?.length) {
      const { warnings, errors } = formatEsbuildDiagnostics(bunStarted.diagnostics, {
        rootDir: appOptions.workspaceRoot,
        colors,
      });
      if (warnings.length > 0) logger.warn(warnings.join('\n'));
      if (errors.length > 0) logger.error(errors.join('\n'));
    }

    const elapsedSec = ((performance.now() - startTime) / 1000).toFixed(3);
    logger.info(`\nApplication bundle generation complete. [${elapsedSec} seconds]\n`);
    logger.info(`  ➜  Local (Bun):   ${bunStarted.baseUrl}`);

    return {
      success: bunStarted.success,
      port: bunStarted.port,
      baseUrl: bunStarted.baseUrl,
      server: bunStarted.server,
    };
  }

  await ensureViteRuntimeLoaded();

  let activeCompiler = null;
  let initialDiagnostics = [];
  let globalStyleDiagnostics = [];
  let serverReady = false;
  let serverAnnounced = false;
  let hadError = false;
  let resolvedServerUrl = '';
  let resolvedPort = serveOptions.port;
  let activeViteServer = null;

  const logFormattedDiagnostics = (diags) => {
    const { warnings, errors, firstError } = formatEsbuildDiagnostics(diags, {
      rootDir: appOptions.workspaceRoot,
      colors,
    });
    if (warnings.length > 0) {
      logger.warn(warnings.join('\n'));
    }
    if (errors.length > 0) {
      logger.error(errors.join('\n'));
    }
    return { warnings, errors, firstError };
  };

  const announceServerUrlsAndShortcuts = (srv) => {
    logger.info(
      'NOTE: Raw file sizes do not reflect development server per-request transformations.',
    );
    srv.printUrls();

    if (
      process.stdin.isTTY &&
      process.stdout.isTTY &&
      isInteractiveLogger(logger) &&
      typeof srv.bindCLIShortcuts === 'function'
    ) {
      srv.bindCLIShortcuts({
        print: true,
        customShortcuts: [
          {
            key: 'r',
            description: 'force reload browser',
            action(s) {
              s.ws.send({
                type: 'full-reload',
                path: '*',
              });
            },
          },
        ],
      });
    }
  };

  const recordGlobalStyleDiags = (diags) => {
    for (const d of diags || []) {
      globalStyleDiagnostics.push(d);
    }
  };

  let previousChunkHashes = new Map();
  let cachedGlobalStyleStats = null;
  const polyfillPkgBytesCache = new Map();
  let cachedTsconfigMappings = loadDevServerTsconfigPathMappings(
    appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
  );

  const globalStyleState = {
    /** @type {Map<string, { css: string, mtimes: Map<string, number> }>} */
    bundles: new Map(),
    /** @type {Map<string, string>} mediaKey -> absFilePath */
    mediaRouteMap: new Map(),
    /** @type {Set<string>} */
    watchedFiles: new Set(),
    /** @type {Array<{ destination: string, source: string }>} */
    resolvedAssets: [],
    storeBundle(bundleName, css, loadedFiles, srv = activeViteServer, entryDirs = []) {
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
        } catch {
          // Ignore transient stat race
        }
        const posixAbs = toPosixPath(abs);
        if (!this.watchedFiles.has(posixAbs)) {
          this.watchedFiles.add(posixAbs);
          filesToWatch.push(abs);
        }
        try {
          this.watchedFiles.add(toPosixPath(fs.realpathSync(abs)));
          this.watchedFiles.add(toPosixPath(realpathNative(abs)));
        } catch {
          // Ignore missing realpath
        }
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
          if (fs.statSync(abs).mtimeMs !== savedMtime) {
            return null;
          }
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

  const sendGlobalStyleHmrUpdate = () => {
    if (!activeViteServer?.ws) return;
    if (serveOptions.hmr !== false) {
      const timestamp = Date.now();
      const basePrefix = (activeViteServer.config.base || '/').replace(/\/+$/, '');
      const updates = appOptions.globalStyles
        .filter((b) => b.initial)
        .map((b) => {
          const cssPath = `${basePrefix}/${b.name}.css`;
          return {
            type: 'css-update',
            timestamp,
            path: cssPath,
            acceptedPath: cssPath,
          };
        });
      if (updates.length > 0) {
        activeViteServer.ws.send({ type: 'update', updates });
      }
    } else if (serveOptions.liveReload !== false) {
      activeViteServer.ws.send({ type: 'full-reload', path: '*' });
    }
  };

  const updateBaselineStats = (stats) => {
    previousChunkHashes = new Map(stats.map((s) => [s.stats[0], s.hash]));
    cachedGlobalStyleStats = stats.filter((s) => s.isGlobalStyle);
  };

  const diffStatsAgainstBaseline = (freshStats) => {
    const changedStats = [];
    let unchangedCount = 0;
    for (const item of freshStats) {
      const file = item.stats[0];
      const prevHash = previousChunkHashes.get(file);
      if (prevHash === undefined || prevHash !== item.hash) {
        changedStats.push(item);
      } else {
        unchangedCount += 1;
      }
    }
    let removedCount = 0;
    const freshFiles = new Set(freshStats.map((s) => s.stats[0]));
    for (const prevFile of previousChunkHashes.keys()) {
      if (!freshFiles.has(prevFile)) {
        removedCount += 1;
      }
    }
    updateBaselineStats(freshStats);
    return { changedStats, unchangedCount, removedCount };
  };

  const typeCheckEnabled = serveOptions.typeCheck !== false;
  const asyncTypeCheck = serveOptions.typeCheck === 'async';
  let finishDeferredTypecheck = null;

  const { server, browserStats } = await withProgress(
    'Building...',
    progressEnabled,
    colors,
    logger,
    async () => {
      const proxy = await loadProxyConfiguration(
        serveOptions.workspaceRoot,
        serveOptions.proxyConfig,
      );

      let httpsConfig;
      if (serveOptions.ssl) {
        if (serveOptions.sslKey && serveOptions.sslCert) {
          const [key, cert] = await Promise.all([
            readFile(serveOptions.sslKey),
            readFile(serveOptions.sslCert),
          ]);
          httpsConfig = { key, cert };
        } else {
          httpsConfig = await getOrCreateSelfSignedTls();
        }
      }

      const prebundleDisabled = serveOptions.prebundle === false;
      const prebundleInclude =
        typeof serveOptions.prebundle === 'object' && Array.isArray(serveOptions.prebundle.include)
          ? serveOptions.prebundle.include.filter((s) => typeof s === 'string' && s.length > 0)
          : [];
      const prebundleExclude = [
        ...appOptions.externalDependencies,
        ...(typeof serveOptions.prebundle === 'object' &&
        Array.isArray(serveOptions.prebundle.exclude)
          ? serveOptions.prebundle.exclude
          : []),
      ];

      const defineMap = {
        ...(appOptions.define || {}),
        ...(serveOptions.define || {}),
      };

      const baseServePath = serveOptions.servePath || appOptions.baseHref || '/';
      const normalizedBase = baseServePath.startsWith('/') ? baseServePath : `/${baseServePath}`;

      const linkedPkgs = discoverLocalLinkedPackages([
        appOptions.projectRoot,
        appOptions.workspaceRoot,
        process.cwd(),
      ]);

      const allowDirs = new Set([
        appOptions.workspaceRoot,
        appOptions.projectRoot,
        process.cwd(),
        ...linkedPkgs.allowDirs,
      ]);
      for (const d of [...allowDirs]) {
        try {
          allowDirs.add(fs.realpathSync(d));
          allowDirs.add(realpathNative(d));
        } catch {
          // Ignore missing realpath
        }
      }

      const devBundleState = createDevServerAppBundler({
        appOptions,
        serveOptions,
        defineMap,
        getTsconfigMappings: () => {
          cachedTsconfigMappings ??= loadDevServerTsconfigPathMappings(
            appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
          );
          return cachedTsconfigMappings;
        },
        linkedPkgs,
      });

      const hasCustomJsSass = Boolean(
        appOptions.stylePreprocessorOptions?.sass?.functions !== undefined ||
          appOptions.stylePreprocessorOptions?.sass?.importers !== undefined,
      );
      const resolvedDevTsconfig = path.resolve(
        appOptions.workspaceRoot,
        appOptions.tsconfigPath || 'tsconfig.app.json',
      );
      const silenceSassDeprecations = Array.isArray(
        appOptions.stylePreprocessorOptions?.sass?.silenceDeprecations,
      )
        ? appOptions.stylePreprocessorOptions.sass.silenceDeprecations.map(String)
        : undefined;

      const timingEnabled = process.env.NGRS_TIMING === '1';
      const tDevStart = timingEnabled ? performance.now() : 0;
      let tAfterOpen = tDevStart;
      let tAfterAppBundle = tDevStart;
      const useDeferredDevTypecheck =
        typeCheckEnabled &&
        typeof NgrsProgram?.prototype?.finishDeferredTypecheckAsync === 'function';
      let prewarmedCompilerPromise = null;
      let prebuildGlobalStylesPromise = null;
      let needsPostBuildStartRebundle = false;
      if (
        devBundleState.enabled &&
        !hasCustomJsSass &&
        typeof NgrsProgram?.openAsync === 'function' &&
        fs.existsSync(resolvedDevTsconfig)
      ) {
        const prewarmProgramOptions = {
          workspaceRoot: appOptions.workspaceRoot,
          fileReplacements: (appOptions.fileReplacements || []).map((entry) => ({
            replace: path.resolve(appOptions.workspaceRoot, entry.replace),
            with: path.resolve(appOptions.workspaceRoot, entry.with),
          })),
          hmr: serveOptions.hmr !== false,
          sourceMap: Boolean(appOptions.sourceMap.scripts ?? true),
          compilationMode: 'full',
          emitDts: false,
          deferTypecheck: useDeferredDevTypecheck,
          ...(typeCheckEnabled ? {} : { skipTypecheck: true }),
          ...(serveOptions.checkers ? { checkers: serveOptions.checkers } : {}),
          ...(serveOptions.maxMemory ? { maxMemory: serveOptions.maxMemory } : {}),
          ...(serveOptions.fast || appOptions.fast ? { fast: true } : {}),
          oneShot: false,
          trackResources: true,
          inlineStyleLanguage: appOptions.inlineStyleLanguage,
          styleIncludePaths: (appOptions.stylePreprocessorOptions?.includePaths || []).map((p) =>
            path.resolve(appOptions.workspaceRoot, p),
          ),
          disableNativeExternalSass: false,
          emitOnError: true,
          ...(silenceSassDeprecations ? { silenceSassDeprecations } : {}),
        };
        prewarmedCompilerPromise = NgrsProgram.openAsync(
          resolvedDevTsconfig,
          prewarmProgramOptions,
        );
        prewarmedCompilerPromise.catch(() => {});
        loadDirectRolldown().catch(() => {});
        // Compile global stylesheets (e.g. `@use '@angular/material' as mat`) concurrently with
        // `NgrsProgram.openAsync()` (and hit `.angular/cache/ngrs-global-sass-v1` on warm starts)!
        prebuildGlobalStylesPromise = (async () => {
          if (!appOptions.globalStyles.length) return [];
          const devAppOpts = {
            ...appOptions,
            optimization: {
              ...appOptions.optimization,
              scripts: false,
              styles: { ...appOptions.optimization.styles, minify: false },
            },
          };
          const resolvedAssets = await resolveAssets(appOptions.assets, appOptions.workspaceRoot);
          globalStyleState.resolvedAssets = resolvedAssets;
          const styleStats = [];
          for (const styleBundle of appOptions.globalStyles) {
            try {
              const loadedFiles = new Set();
              const entryDirs = [];
              const css = await compileGlobalStyleBundle(
                styleBundle,
                devAppOpts,
                recordGlobalStyleDiags,
                { loadedFiles, entryDirs, resolvedAssets },
              );
              const rewrittenCss = globalStyleState.storeBundle(
                styleBundle.name,
                css,
                loadedFiles,
                undefined,
                entryDirs,
              );
              styleStats.push({
                initial: styleBundle.initial,
                stats: [
                  `${styleBundle.name}.css`,
                  styleBundle.name,
                  Buffer.byteLength(rewrittenCss, 'utf8'),
                  '-',
                ],
                hash: createHash('sha256').update(rewrittenCss).digest('hex'),
                isGlobalStyle: true,
              });
            } catch (err) {
              recordGlobalStyleDiags([
                {
                  category: 'error',
                  code: 0,
                  message: err instanceof Error ? err.message : String(err),
                  plugin: 'angular-sass',
                },
              ]);
            }
          }
          return styleStats;
        })();
        prebuildGlobalStylesPromise.catch(() => {});
        try {
          const prewarmedOpened = await prewarmedCompilerPromise;
          if (timingEnabled) tAfterOpen = performance.now();
          const uncompiledFallbackScss =
            prewarmedOpened?.getUncompiledExternalSassFiles?.() || [];
          needsPostBuildStartRebundle = uncompiledFallbackScss.length > 0;
          if (prewarmedOpened) {
            await devBundleState.rebuild(prewarmedOpened);
            if (timingEnabled) tAfterAppBundle = performance.now();
            // Purge temporary native parser/SCSS/emit arenas BEFORE Vite `createServer()` /
            // `optimizeDeps` runs, and defer `tc_prog` type-checking until AFTER `optimizeDeps`
            // completes so their memory peaks never stack!
            if (typeof purgeMemory === 'function') {
              purgeMemory();
            }
          }
        } catch {
          prewarmedCompilerPromise = null;
        }
      }

      const bareSearchDirs = [appOptions.projectRoot, appOptions.workspaceRoot, process.cwd()];
      const aliasNames = linkedPkgs.missingNodeModulesAliases.map((a) => a.pkgName);
      const optimizeDepsIncludeSet = new Set();
      if (!prebundleDisabled) {
        for (const p of appOptions.polyfills) {
          if (
            !p.startsWith('.') &&
            !path.isAbsolute(p) &&
            !isSpecExcludedFromPrebundle(p, prebundleExclude) &&
            canResolveBareSpecifier(p, bareSearchDirs, aliasNames)
          ) {
            optimizeDepsIncludeSet.add(p);
          }
        }
        for (const inc of prebundleInclude) {
          if (!isSpecExcludedFromPrebundle(inc, prebundleExclude)) {
            optimizeDepsIncludeSet.add(inc);
          }
        }
        for (const pkg of linkedPkgs.jsPackageNames) {
          if (!isSpecExcludedFromPrebundle(pkg, prebundleExclude)) {
            optimizeDepsIncludeSet.add(pkg);
          }
        }
        for (const bareSpec of devBundleState.discoveredBareImports) {
          if (
            !isSpecExcludedFromPrebundle(bareSpec, prebundleExclude) &&
            canResolveBareSpecifier(bareSpec, bareSearchDirs, aliasNames)
          ) {
            optimizeDepsIncludeSet.add(bareSpec);
          }
        }
      }
      const optimizeDepsInclude = [...optimizeDepsIncludeSet];

      const customLogger = createAngularViteCustomLogger(
        logger,
        Boolean(serveOptions.verbose),
        clearScreen,
        colors,
      );

      const viteServer = await createServer({
        configFile: false,
        envDir: false,
        root: appOptions.workspaceRoot,
        base: normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`,
        mode: 'development',
        appType: 'custom',
        publicDir: false,
        ...(devBundleState.enabled ? { oxc: false } : {}),
        customLogger,
        clearScreen,
        cacheDir: path.join(
          appOptions.workspaceRoot,
          '.angular',
          'cache',
          'ngrs-vite-v1',
          serveOptions.projectName,
        ),
        define: Object.keys(defineMap).length > 0 ? defineMap : undefined,
        resolve: {
          preserveSymlinks: appOptions.preserveSymlinks,
          alias: [
            ...appOptions.fileReplacements.map((r) => ({
              find: r.replace,
              replacement: r.with,
            })),
            ...linkedPkgs.missingNodeModulesAliases.map((a) => ({
              find: a.pkgName,
              replacement: a.targetDir,
            })),
          ],
          conditions: getDevServerConditions(appOptions).browser,
        },
        ssr: {
          resolve: {
            conditions: getDevServerConditions(appOptions).server,
          },
        },
        ...(isRolldownVite
          ? {
              dev: {
                sourcemap: {
                  css: Boolean(appOptions.sourceMap.styles ?? true),
                },
              },
            }
          : {}),
        css: {
          ...(!isRolldownVite
            ? { devSourcemap: Boolean(appOptions.sourceMap.styles ?? true) }
            : {}),
          preprocessorOptions: {
            scss: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
            sass: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
          },
        },
        optimizeDeps: {
          noDiscovery: prebundleDisabled,
          entries: prebundleDisabled
            ? undefined
            : devBundleState.hasChunks
              ? []
              : [toPosixPath(appOptions.browserEntry)],
          include:
            prebundleDisabled || optimizeDepsInclude.length === 0
              ? undefined
              : optimizeDepsInclude,
          exclude: prebundleExclude.length > 0 ? prebundleExclude : undefined,
        },
        plugins: [
          createDevServerPlugin(
            serveOptions,
            appOptions,
            extensions,
            globalStyleState,
            devBundleState,
            () => activeCompiler,
          ),
          ...(extensions?.plugins || []),
          ...angular({
            tsconfig: appOptions.tsconfigPath,
            workspaceRoot: appOptions.workspaceRoot,
            fileReplacements: appOptions.fileReplacements,
            hmr: serveOptions.hmr,
            sourceMap: Boolean(appOptions.sourceMap.scripts ?? true),
            vendorSourceMap: Boolean(appOptions.sourceMap.vendor),
            typeCheck: typeCheckEnabled,
            deferTypecheck: useDeferredDevTypecheck,
            ...(serveOptions.checkers ? { checkers: serveOptions.checkers } : {}),
            ...(serveOptions.maxMemory ? { maxMemory: serveOptions.maxMemory } : {}),
            ...(serveOptions.fast || appOptions.fast ? { fast: true } : {}),
            inlineStyleLanguage: appOptions.inlineStyleLanguage,
            stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
            jit: !appOptions.aot,
            useRolldown: isRolldownVite,
            suppressViteDiagnosticsLog: true,
            devServerControlsReload: true,
            ...(prewarmedCompilerPromise
              ? { _prewarmedCompilerPromise: prewarmedCompilerPromise }
              : {}),
            onDeferredTypecheckReady(finishFn) {
              finishDeferredTypecheck = finishFn;
            },
            onCompilerReady(compiler) {
              activeCompiler = compiler;
            },
            onDiagnostics(diags) {
              if (!serverReady) {
                initialDiagnostics = diags || [];
              }
            },
            wrapDevServerRebuild(info, action) {
              if (!serverReady) {
                return action();
              }
              if (clearScreen) {
                console.clear();
              }
              if (serveOptions.verbose && info?.file) {
                logger.info(
                  `Changes detected in ${toPosixPath(path.relative(appOptions.workspaceRoot, info.file))}`,
                );
              }
              if (info?.kind === 'tsconfig') {
                cachedTsconfigMappings = null;
                devBundleState.clearResolveCaches();
              }
              return withProgress(
                'Changes detected. Rebuilding...',
                progressEnabled,
                colors,
                logger,
                action,
              );
            },
            async prepareDevServerUpdate(event) {
              if (!serverReady) {
                return null;
              }
              cachedTsconfigMappings ??= loadDevServerTsconfigPathMappings(
                appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
              );

              if (event.kind === 'style-update') {
                const nextGlobalDiags = [];
                const styleErrors = [];
                const freshStats = await collectFastDevServerStats(
                  devBundleState,
                  activeCompiler,
                  appOptions,
                  (ds) => {
                    for (const d of ds || []) nextGlobalDiags.push(d);
                  },
                  {
                    tsconfigMappings: cachedTsconfigMappings,
                    polyfillPkgBytesCache,
                    styleErrors,
                    globalStyleState,
                  },
                );
                if (styleErrors.length > 0) {
                  return {
                    hasErrors: true,
                    styleErrors,
                    diagnostics: nextGlobalDiags,
                  };
                }
                globalStyleDiagnostics = nextGlobalDiags;
                const compilerDiags = activeCompiler?.getDiagnostics?.() || [];
                if (compilerDiags.some((d) => d.category === 'error')) {
                  return {
                    hasErrors: true,
                    compilerDiags,
                  };
                }
                if (!serverAnnounced) {
                  if (devBundleState.enabled) {
                    await devBundleState.rebuild(activeCompiler);
                    devBundleState.invalidateInVite(activeViteServer);
                  }
                  const recoveredStats = await collectFastDevServerStats(
                    devBundleState,
                    activeCompiler,
                    appOptions,
                    undefined,
                    {
                      tsconfigMappings: cachedTsconfigMappings,
                      polyfillPkgBytesCache,
                      cachedGlobalStyleStats: freshStats.filter((s) => s.isGlobalStyle),
                      globalStyleState,
                    },
                  );
                  updateBaselineStats(recoveredStats);
                  return { hasErrors: false, freshStats: recoveredStats, compilerDiags };
                }
                return {
                  hasErrors: false,
                  ...diffStatsAgainstBaseline(freshStats),
                  compilerDiags,
                };
              }

              if (event.hasErrors) {
                return null;
              }

              if (event.kind === 'component-update') {
                // Lazy rebundle on next browser request; drop Vite's cached transform so `load()` runs again,
                // and bump only the affected component's chunk hash in O(1) without walking the graph.
                devBundleState.dirty = true;
                devBundleState.invalidateInVite(activeViteServer);
                devBundleState.touchComponentChunkForHmr(activeCompiler, event.file);
              } else if (devBundleState.enabled) {
                await devBundleState.rebuild(activeCompiler);
                devBundleState.invalidateInVite(activeViteServer);
              }

              const touchesGlobalStyles =
                Boolean(event.alsoUpdatedGlobalStyles) || globalStyleState.touchesFile(event.file);
              if (touchesGlobalStyles) {
                event.alsoUpdatedGlobalStyles = true;
              }
              const needFreshGlobalStyles =
                !serverAnnounced || touchesGlobalStyles || !cachedGlobalStyleStats;
              if (needFreshGlobalStyles) {
                globalStyleDiagnostics = [];
              }
              const freshStats = await collectFastDevServerStats(
                devBundleState,
                activeCompiler,
                appOptions,
                needFreshGlobalStyles ? recordGlobalStyleDiags : undefined,
                {
                  tsconfigMappings: cachedTsconfigMappings,
                  polyfillPkgBytesCache,
                  cachedGlobalStyleStats: needFreshGlobalStyles ? null : cachedGlobalStyleStats,
                  globalStyleState,
                },
              );
              if (!serverAnnounced) {
                updateBaselineStats(freshStats);
                return { freshStats };
              }
              return diffStatsAgainstBaseline(freshStats);
            },
            onDevServerUpdate(event, prepared) {
              if (!serverReady) return;
              const rebuildSec = ((event.durationMs ?? 0) / 1000).toFixed(3);

              // First clean build after an initial failed startup (`!serverAnnounced && !hasErrors`)
              const recoveredFromUnannounced =
                !serverAnnounced &&
                !event.hasErrors &&
                event.kind !== 'error' &&
                !prepared?.hasErrors;
              if (recoveredFromUnannounced) {
                hadError = false;
                serverAnnounced = true;
                activeViteServer?.ws?.send({ type: 'update', updates: [] });
                const freshStats = prepared?.freshStats || [];
                const allCleanDiags = [
                  ...(event.diagnostics ||
                    prepared?.compilerDiags ||
                    activeCompiler?.getDiagnostics?.() ||
                    []),
                  ...globalStyleDiagnostics,
                ];
                const tableStr = generateEsbuildBuildStatsTable(
                  [freshStats, []],
                  colors,
                  true,
                  false,
                  undefined,
                  serveOptions.verbose,
                );
                const logsOut = [];
                if (tableStr) {
                  logsOut.push(tableStr + '\n');
                }
                logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
                logger.info(logsOut.join('\n'));
                logFormattedDiagnostics(allCleanDiags);
                if (activeViteServer) {
                  announceServerUrlsAndShortcuts(activeViteServer);
                  if (serveOptions.liveReload !== false) {
                    activeViteServer.ws?.send({ type: 'full-reload', path: '*' });
                  }
                }
                extensions?._onWatchBuildResult?.({
                  success: true,
                  port: resolvedPort,
                  baseUrl: resolvedServerUrl,
                });
                return;
              }

              if (event.kind === 'component-update') {
                const changedStats = prepared?.changedStats || [];
                const unchangedCount = prepared?.unchangedCount ?? 0;
                const logsOut = [];
                if (changedStats.length > 0) {
                  const tableStr = generateEsbuildBuildStatsTable(
                    [changedStats, []],
                    colors,
                    unchangedCount === 0,
                    false,
                    undefined,
                    serveOptions.verbose,
                  );
                  if (tableStr) {
                    logsOut.push(tableStr + '\n');
                  }
                } else if (event.isStylesheetResource) {
                  logsOut.push('\nComponent stylesheet(s) changed.\n');
                }
                logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
                logger.info(logsOut.join('\n'));
                logFormattedDiagnostics([
                  ...(event.diagnostics || []),
                  ...globalStyleDiagnostics,
                ]);
                if (hadError && activeViteServer?.ws) {
                  hadError = false;
                  activeViteServer.ws.send({ type: 'update', updates: [] });
                }
                logger.info('Component update sent to client(s).');
                if (event.alsoUpdatedGlobalStyles) {
                  sendGlobalStyleHmrUpdate();
                  logger.info('Stylesheet update sent to client(s).');
                }
                extensions?._onWatchBuildResult?.({
                  success: true,
                  port: resolvedPort,
                  baseUrl: resolvedServerUrl,
                });
              } else if (event.kind === 'style-update') {
                if (prepared?.hasErrors) {
                  hadError = true;
                  logger.info(`Application bundle generation failed. [${rebuildSec} seconds]\n`);
                  if (prepared.compilerDiags) {
                    logFormattedDiagnostics([
                      ...prepared.compilerDiags,
                      ...globalStyleDiagnostics,
                    ]);
                  } else {
                    if (prepared.diagnostics?.length) {
                      logFormattedDiagnostics(prepared.diagnostics);
                    }
                    const errText = (prepared.styleErrors || [])
                      .map((m) => formatBuildMessage(m, 'error', colors))
                      .join('\n');
                    if (errText) {
                      logger.error(errText);
                    }
                    activeViteServer?.ws?.send({
                      type: 'error',
                      err: {
                        message: errText || 'Stylesheet compilation failed.',
                        stack: '',
                        id: event.file,
                        plugin: 'angular-sass',
                      },
                    });
                  }
                  extensions?._onWatchBuildResult?.({
                    success: false,
                    port: resolvedPort,
                    baseUrl: serverAnnounced ? resolvedServerUrl : '',
                  });
                  return;
                }

                const changedStats = prepared?.changedStats || [];
                const unchangedCount = prepared?.unchangedCount ?? 0;
                const logsOut = [];
                if (changedStats.length > 0) {
                  const tableStr = generateEsbuildBuildStatsTable(
                    [changedStats, []],
                    colors,
                    unchangedCount === 0,
                    false,
                    undefined,
                    serveOptions.verbose,
                  );
                  if (tableStr) {
                    logsOut.push(tableStr + '\n');
                  }
                } else {
                  logsOut.push('\nNo output file changes.\n');
                }
                logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
                logger.info(logsOut.join('\n'));
                logFormattedDiagnostics([
                  ...(prepared?.compilerDiags || activeCompiler?.getDiagnostics?.() || []),
                  ...globalStyleDiagnostics,
                ]);
                if (hadError && activeViteServer?.ws) {
                  hadError = false;
                  activeViteServer.ws.send({ type: 'update', updates: [] });
                }
                sendGlobalStyleHmrUpdate();
                logger.info('Stylesheet update sent to client(s).');
                extensions?._onWatchBuildResult?.({
                  success: true,
                  port: resolvedPort,
                  baseUrl: resolvedServerUrl,
                });
              } else if (event.kind === 'reload') {
                const rebuildDiags = [
                  ...(event.diagnostics || activeCompiler?.getDiagnostics?.() || []),
                  ...globalStyleDiagnostics,
                ];
                if (event.hasErrors) {
                  hadError = true;
                  logger.info(`Application bundle generation failed. [${rebuildSec} seconds]\n`);
                  logFormattedDiagnostics(rebuildDiags);
                  extensions?._onWatchBuildResult?.({
                    success: false,
                    port: resolvedPort,
                    baseUrl: serverAnnounced ? resolvedServerUrl : '',
                  });
                } else {
                  const wasInErrorState = hadError;
                  const changedStats = prepared?.changedStats || [];
                  const unchangedCount = prepared?.unchangedCount ?? 0;
                  const removedCount = prepared?.removedCount ?? 0;
                  const hasOutputChanges = changedStats.length > 0 || removedCount > 0;
                  const logsOut = [];
                  if (changedStats.length > 0) {
                    const tableStr = generateEsbuildBuildStatsTable(
                      [changedStats, []],
                      colors,
                      unchangedCount === 0,
                      false,
                      undefined,
                      serveOptions.verbose,
                    );
                    if (tableStr) {
                      logsOut.push(tableStr + '\n');
                    }
                  } else {
                    logsOut.push('\nNo output file changes.\n');
                  }
                  logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
                  logger.info(logsOut.join('\n'));
                  logFormattedDiagnostics(rebuildDiags);
                  if (wasInErrorState && activeViteServer?.ws) {
                    hadError = false;
                    activeViteServer.ws.send({ type: 'update', updates: [] });
                  }
                  if ((wasInErrorState || hasOutputChanges) && serveOptions.liveReload !== false) {
                    activeViteServer?.ws?.send({ type: 'full-reload', path: '*' });
                    logger.info('Page reload sent to client(s).');
                  }
                  extensions?._onWatchBuildResult?.({
                    success: true,
                    port: resolvedPort,
                    baseUrl: resolvedServerUrl,
                  });
                }
              } else if (event.kind === 'error' && event.message) {
                hadError = true;
                logger.info(`Application bundle generation failed. [${rebuildSec} seconds]\n`);
                logger.error(formatBuildMessage(event.message, 'error', colors));
                extensions?._onWatchBuildResult?.({
                  success: false,
                  port: resolvedPort,
                  baseUrl: serverAnnounced ? resolvedServerUrl : '',
                });
              }
            },
          }),
        ],
        server: {
          port: serveOptions.port,
          strictPort: serveOptions.strictPort,
          host: serveOptions.host,
          open: serveOptions.open,
          https: httpsConfig,
          proxy,
          headers: serveOptions.headers,
          allowedHosts:
            Array.isArray(serveOptions.allowedHosts) && serveOptions.allowedHosts.length === 0
              ? undefined
              : serveOptions.allowedHosts,
          hmr: serveOptions.hmr ? true : false,
          ws: !serveOptions.hmr && !serveOptions.liveReload ? false : undefined,
          watch:
            serveOptions.watch === false
              ? null
              : (() => {
                  const isWin = process.platform === 'win32';
                  const normCmp = (s) => (isWin ? s.toLowerCase() : s);
                  const wsPrefix = normCmp(
                    `${toPosixPath(path.resolve(appOptions.workspaceRoot)).replace(/\/+$/, '')}/`,
                  );
                  let wsCanonPrefix = wsPrefix;
                  try {
                    wsCanonPrefix = normCmp(
                      `${toPosixPath(realpathNative(appOptions.workspaceRoot)).replace(/\/+$/, '')}/`,
                    );
                  } catch {
                    // Ignore missing realpath
                  }
                  const WS_IGNORED_SEG_RE = /(?:^|\/)(?:\.angular|\.nx|dist|out-tsc|coverage|tmp)(?:\/|$)/;
                  return {
                    ignored: [
                      '**/node_modules/**',
                      '**/.git/**',
                      '**/.angular/**',
                      '**/.nx/**',
                      (watchedPath) => {
                        const posix = toPosixPath(String(watchedPath));
                        const cmp = normCmp(posix);
                        let rel = '';
                        if (cmp.startsWith(wsPrefix)) {
                          rel = posix.slice(wsPrefix.length);
                        } else if (cmp.startsWith(wsCanonPrefix)) {
                          rel = posix.slice(wsCanonPrefix.length);
                        } else {
                          return false;
                        }
                        return WS_IGNORED_SEG_RE.test(rel);
                      },
                    ],
                    ...(serveOptions.poll ? { usePolling: true, interval: serveOptions.poll } : {}),
                  };
                })(),
          fs: {
            allow: [...allowDirs],
          },
        },
      });

      await viteServer.listen();
      activeViteServer = viteServer;

      // Ensure source/resource directories outside `workspaceRoot` (e.g. monorepo `libs/` or external
      // `stylePreprocessorOptions.includePaths`) are watched by chokidar even when `/@ngrs/entry.js`
      // bundles `.ts` modules without per-file Vite `transform()` requests.
      if (serveOptions.watch !== false && typeof viteServer.watcher?.add === 'function') {
        const isLinuxInotify = process.platform === 'linux';
        const posixWsRoot = toPosixPath(path.resolve(appOptions.workspaceRoot)).replace(/\/+$/, '');
        const extraWatchDirs = new Set();
        const maybeWatchDir = (rawPath) => {
          if (!rawPath) return;
          const abs = path.resolve(appOptions.workspaceRoot, rawPath);
          const posixAbs = toPosixPath(abs);
          if (
            posixAbs.includes('/node_modules/') ||
            (!isLinuxInotify &&
              (posixAbs === posixWsRoot || posixAbs.startsWith(`${posixWsRoot}/`)))
          ) {
            return;
          }
          const dir =
            fs.existsSync(abs) && fs.statSync(abs).isDirectory() ? abs : path.dirname(abs);
          const posixDir = toPosixPath(dir);
          if (
            !posixDir.includes('/node_modules/') &&
            (isLinuxInotify ||
              (posixDir !== posixWsRoot && !posixDir.startsWith(`${posixWsRoot}/`))) &&
            fs.existsSync(dir)
          ) {
            extraWatchDirs.add(dir);
          }
        };
        if (isLinuxInotify && appOptions.projectSourceRoot) {
          maybeWatchDir(appOptions.projectSourceRoot);
          maybeWatchDir(appOptions.browserEntry);
        }
        for (const incDir of appOptions.stylePreprocessorOptions?.includePaths || []) {
          maybeWatchDir(incDir);
        }
        for (const resPath of activeCompiler?.getAllResources?.() || []) {
          maybeWatchDir(resPath);
        }
        for (const emPath of activeCompiler?.getEmittedSourcePaths?.() || []) {
          maybeWatchDir(emPath);
        }
        if (extraWatchDirs.size > 0) {
          viteServer.watcher.add([...extraWatchDirs]);
          if (isLinuxInotify && typeof viteServer.watcher.once === 'function') {
            await Promise.race([
              new Promise((resolve) => viteServer.watcher.once('ready', resolve)),
              new Promise((resolve) => setTimeout(resolve, 120)),
            ]);
          }
        }
      }

      if (
        devBundleState.enabled &&
        activeCompiler &&
        (!devBundleState.hasChunks || needsPostBuildStartRebundle || hasCustomJsSass)
      ) {
        await devBundleState.rebuild(activeCompiler);
      }

      if (typeof purgeMemory === 'function') {
        purgeMemory();
      }
      // Run `tc_prog` typecheck AFTER `viteServer.listen()` / `optimizeDeps` so their peak memory
      // footprints never overlap. In `typeCheck: "async"` mode, defer it completely until after
      // the dev server is announced so startup finishes in ~1.5-2.5s!
      const tBeforeStatsTc = timingEnabled ? performance.now() : 0;
      const prebuiltGlobalStyleStats = prebuildGlobalStylesPromise
        ? await prebuildGlobalStylesPromise
        : null;
      const tAfterGlobalStyles = timingEnabled ? performance.now() : 0;
      const [stats] = await Promise.all([
        collectFastDevServerStats(
          devBundleState,
          activeCompiler,
          appOptions,
          prebuiltGlobalStyleStats ? undefined : recordGlobalStyleDiags,
          {
            tsconfigMappings: cachedTsconfigMappings,
            polyfillPkgBytesCache,
            globalStyleState,
            ...(prebuiltGlobalStyleStats ? { cachedGlobalStyleStats: prebuiltGlobalStyleStats } : {}),
          },
        ),
        !asyncTypeCheck && typeof finishDeferredTypecheck === 'function'
          ? finishDeferredTypecheck()
          : Promise.resolve(),
      ]);
      if (timingEnabled) {
        const tDone = performance.now();
        console.error(
          `[ngrs:timing:serve] open=${Math.round(tAfterOpen - tDevStart)}ms appBundle=${Math.round(tAfterAppBundle - tAfterOpen)}ms viteListen=${Math.round(tBeforeStatsTc - tAfterAppBundle)}ms globalStylesWait=${Math.round(tAfterGlobalStyles - tBeforeStatsTc)}ms typecheckAndStats=${Math.round(tDone - tAfterGlobalStyles)}ms rss=${Math.round(process.memoryUsage().rss / 1048576)}MiB`,
        );
      }

      const hasInitError = (initialDiagnostics || []).some((d) => d.category === 'error');
      if (hasInitError && devBundleState.enabled) {
        devBundleState.clear();
        devBundleState.invalidateInVite(viteServer);
      }
      if (typeof purgeMemory === 'function') {
        purgeMemory();
      }
      return { server: viteServer, browserStats: hasInitError ? [] : stats };
    },
  );

  activeViteServer = server;
  serverReady = true;

  // Browser client logging & HMR invalidation handlers (1:1 with `@angular/build` `dev-server/vite/index.ts`)
  server.hot?.on('angular:log', (data) => {
    if (typeof data?.text !== 'string') {
      logger.warn('Development server client sent invalid internal log event.');
      return;
    }
    switch (data.kind) {
      case 'error':
        logger.error(`[CLIENT ERROR]: ${data.text}`);
        break;
      case 'warning':
        logger.warn(`[CLIENT WARNING]: ${data.text}`);
        break;
      default:
        logger.info(`[CLIENT INFO]: ${data.text}`);
        break;
    }
  });

  server.hot?.on('angular:invalidate', (data) => {
    if (data?.error) {
      logger.error(
        `Component update failed${data.message ? `: ${data.message}` : '.'}` +
          '\nPlease consider reporting the error at https://github.com/angular/angular-cli/issues',
      );
    } else {
      logger.warn(`Component update unsupported${data?.message ? `: ${data.message}` : '.'}`);
    }
    server.ws?.send({ type: 'full-reload', path: '*' });
    logger.info('Page reload sent to client(s).');
  });

  const baseServePath = serveOptions.servePath || appOptions.baseHref || '/';
  const normalizedBase = baseServePath.startsWith('/') ? baseServePath : `/${baseServePath}`;
  const addressInfo = server.httpServer?.address();
  const actualPort =
    typeof addressInfo === 'object' && addressInfo !== null
      ? addressInfo.port
      : serveOptions.port;
  const protocol = serveOptions.ssl ? 'https' : 'http';
  const displayHost =
    serveOptions.host === '0.0.0.0' || serveOptions.host === '::'
      ? 'localhost'
      : serveOptions.host;
  const resolvedLocal = server.resolvedUrls?.local?.[0];
  const baseUrl =
    resolvedLocal ||
    `${protocol}://${displayHost}:${actualPort}${
      normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`
    }`;
  resolvedPort = actualPort;
  resolvedServerUrl = baseUrl;

  const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
  const mergedInitDiagnostics = [...initialDiagnostics, ...globalStyleDiagnostics];
  const { warnings: initWarnings, errors: initErrors, firstError } = formatEsbuildDiagnostics(
    mergedInitDiagnostics,
    {
      rootDir: appOptions.workspaceRoot,
      colors,
    },
  );
  const hasError = initErrors.length > 0;
  hadError = hasError;

  if (hasError) {
    serverAnnounced = false;
    logger.info(`Application bundle generation failed. [${durationSec} seconds]\n`);
    if (initWarnings.length > 0) {
      logger.warn(initWarnings.join('\n'));
    }
    logger.error(initErrors.join('\n'));
    if (serveOptions.watch !== false && progressEnabled) {
      logger.info('Watch mode enabled. Watching for file changes...');
    }
    if (server.ws) {
      server.ws.send({
        type: 'error',
        err: {
          message: initErrors.join('\n'),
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
    return {
      server,
      port: actualPort,
      baseUrl: '',
      success: false,
    };
  }

  serverAnnounced = true;
  updateBaselineStats(browserStats);
  const tableText = generateEsbuildBuildStatsTable(
    [browserStats, []],
    colors,
    true,
    false,
    undefined,
    serveOptions.verbose,
  );

  const logs = [];
  if (tableText) {
    logs.push(tableText + '\n');
  }
  logs.push(`Application bundle generation complete. [${durationSec} seconds]\n`);
  logger.info(logs.join('\n'));

  if (initWarnings.length > 0) {
    logger.warn(initWarnings.join('\n'));
  }

  if (serveOptions.watch !== false && progressEnabled) {
    logger.info('Watch mode enabled. Watching for file changes...');
  }
  announceServerUrlsAndShortcuts(server);

  if (asyncTypeCheck && typeof finishDeferredTypecheck === 'function') {
    const bgFinish = finishDeferredTypecheck;
    finishDeferredTypecheck = null;
    bgFinish()
      .then(() => {
        const bgDiags = [...(initialDiagnostics || []), ...globalStyleDiagnostics];
        const formattedBg = formatEsbuildDiagnostics(bgDiags, {
          rootDir: appOptions.workspaceRoot,
          colors,
        });
        if (formattedBg.warnings.length > 0) {
          logger.warn(formattedBg.warnings.join('\n'));
        }
        if (formattedBg.errors.length > 0) {
          hadError = true;
          logger.error(formattedBg.errors.join('\n'));
          server.ws?.send({
            type: 'error',
            err: {
              message: formattedBg.firstError?.message || formattedBg.errors[0],
              stack: '',
              plugin: formattedBg.firstError?.plugin || 'angular-compiler',
              id: formattedBg.firstError?.file,
              loc: formattedBg.firstError?.loc,
            },
          });
        }
        if (typeof purgeMemory === 'function') {
          purgeMemory();
        }
      })
      .catch(() => {});
  }

  return {
    server,
    port: actualPort,
    baseUrl,
    success: true,
  };
}

/**
 * Architect-compatible `executeDevServerBuilder` / `serveApplication` async generator
 * (`@ngrs/build:dev-server`).
 */
export async function* executeDevServerBuilder(options = {}, context = {}, extensions) {
  const workspaceRoot = path.resolve(
    context?.workspaceRoot || context?.root || options?.workspaceRoot || process.cwd(),
  );
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose ?? context?.isVerbose));

  const loaded = context?.projectsConfigurations?.projects
    ? {
        workspaceRoot,
        workspace: {
          version: context.projectsConfigurations.version ?? 2,
          defaultProject: context.nxJsonConfiguration?.defaultProject,
          projects: context.projectsConfigurations.projects,
          nxJson: context.nxJsonConfiguration,
          _workspaceRoot: workspaceRoot,
        },
      }
    : await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(
    loaded.workspace,
    context?.target?.project || context?.projectName || options?.project,
  );
  const projectMetadata = loaded.workspace.projects[projectName] || {};
  const targets = projectMetadata.architect || projectMetadata.targets || {};

  const overrides = { ...(options || {}) };
  delete overrides.workspaceRoot;
  delete overrides.project;
  const requestedConfig =
    context?.target?.configuration || context?.configurationName || overrides.configuration;
  delete overrides.configuration;

  let baseServeOpts = {};
  const targetName = context?.target?.target || context?.targetName || 'serve';
  if (targets[targetName]) {
    const serveConfigs = targets[targetName].configurations || {};
    if (requestedConfig && !serveConfigs[requestedConfig]) {
      baseServeOpts = {
        ...resolveTargetOptions(
          loaded.workspace,
          { project: projectName, target: targetName },
          'development',
        ),
        buildTarget: `${projectName}:build:${requestedConfig}`,
      };
    } else {
      baseServeOpts = resolveTargetOptions(
        loaded.workspace,
        {
          project: projectName,
          target: targetName,
          ...(requestedConfig ? { configuration: requestedConfig } : {}),
        },
        'development',
      );
    }
  } else if (requestedConfig) {
    baseServeOpts = {
      buildTarget: `${projectName}:build:${requestedConfig}`,
    };
  }

  const mergedServeOpts = interpolateNxTokens(
    {
      ...baseServeOpts,
      ...overrides,
    },
    {
      projectRoot: projectMetadata.root ?? '',
      projectName,
      workspaceRoot: loaded.workspaceRoot,
    },
  );

  const normalizedServe = normalizeDevServerOptions(
    mergedServeOpts,
    loaded.workspace,
    projectName,
    loaded.workspaceRoot,
  );

  // Merge target build options (ensuring dev-friendly defaults when unconfigured)
  const devBuildRaw = {
    optimization: false,
    sourceMap: true,
    outputHashing: 'none',
    ...normalizedServe.buildTargetOptions,
  };
  const targetProjectMeta =
    loaded.workspace.projects[normalizedServe.buildTarget.project] || projectMetadata;
  const normalizedApp = normalizeApplicationOptions(
    devBuildRaw,
    targetProjectMeta,
    loaded.workspaceRoot,
    normalizedServe.buildTarget.project,
  );
  if (Array.isArray(extensions?.externalDependencies) && extensions.externalDependencies.length > 0) {
    normalizedApp.externalDependencies = [
      ...new Set([...(normalizedApp.externalDependencies || []), ...extensions.externalDependencies]),
    ];
  }

  const watchQueue = [];
  let watchWake = null;
  const pushWatchResult = (res) => {
    watchQueue.push(res);
    if (watchWake) {
      const wake = watchWake;
      watchWake = null;
      wake();
    }
  };

  const started = await startDevServer(normalizedServe, normalizedApp, logger, {
    ...(extensions || {}),
    _onWatchBuildResult: pushWatchResult,
  });

  let closed = false;
  const closeServer = async () => {
    if (closed) {
      return;
    }
    closed = true;
    await started.server.close();
    if (watchWake) {
      const wake = watchWake;
      watchWake = null;
      wake();
    }
  };

  context?.addTeardown?.(closeServer);
  started.server.httpServer?.once('close', () => {
    closed = true;
    if (watchWake) {
      const wake = watchWake;
      watchWake = null;
      wake();
    }
  });

  const decorateYieldOutput = (raw) => {
    const output = {
      success: Boolean(raw.success),
      port: raw.port,
      baseUrl: raw.baseUrl ?? '',
    };
    // Define `server` and `close` as non-enumerable so `@angular-devkit/architect`'s JSON schema
    // validator does not recursively traverse Vite's cyclic `ViteDevServer` object graph!
    Object.defineProperties(output, {
      server: { value: started.server, enumerable: false, configurable: true },
      close: { value: closeServer, enumerable: false, configurable: true },
    });
    return output;
  };

  try {
    yield decorateYieldOutput(started);

    if (normalizedServe.watch === false) {
      return;
    }

    while (!closed) {
      if (watchQueue.length === 0) {
        await new Promise((resolve) => {
          watchWake = resolve;
        });
      }
      while (watchQueue.length > 0 && !closed) {
        yield decorateYieldOutput(watchQueue.shift());
      }
    }
  } finally {
    await closeServer();
  }
}

export const devServerBuilder = createBuilder(executeDevServerBuilder);
export {
  executeDevServerBuilder as executeDevServer,
  executeDevServerBuilder as serveApplication,
};
export default devServerBuilder;
