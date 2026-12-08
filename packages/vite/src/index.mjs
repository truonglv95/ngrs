import crypto from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';

const realpathNative =
  typeof fs.realpathSync.native === 'function' ? fs.realpathSync.native : fs.realpathSync;
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import * as viteNamespace from 'vite';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

const {
  NgrsProgram,
  transformAngularFiles,
  needsLinking,
  linkFile,
  linkFileAsync,
  linkFilesAsync,
  compileSassWithDeps,
  compileSassSourceWithDeps,
  diskCacheGet,
  diskCacheSetBatch,
  version: getCompilerVersion,
} = napi;

const COMPILER_CACHE_VERSION =
  typeof getCompilerVersion === 'function' ? getCompilerVersion() : '0.2.0';
// Format-stable Ivy Linker cache version so patch releases do not wipe `.angular/cache/ngrs-linker`
// or Vite's `optimizeDeps` pre-bundle cache unless the linker output format itself changes.
const LINKER_CACHE_FORMAT_VERSION = 'ngrs-ivy-v1';

/** @type {Map<string, boolean>} */
const cssVarNamespacingSupportCache = new Map();

/**
 * Detects whether the workspace's installed `@angular/platform-browser` runtime supports Angular
 * 22+ `%NS%` CSS custom property namespacing (`provideCssVarNamespacing` / `CSS_VAR_NAMESPACE`).
 * Returns `false` on all Angular `<= 21` projects.
 *
 * @param {string} startDir
 * @returns {boolean}
 */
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

/**
 * Coalesces concurrent `transform()` calls arriving within the same JS microtask tick into a single
 * multi-core Rayon `linkFilesAsync` batch so all CPU cores link `@angular/*` bundles in parallel
 * without being throttled by Node's 4-thread libuv pool.
 */
const pendingLinkerBatches = new Map();

function enqueueLinkFileRayon(filePath, source, opts) {
  if (typeof linkFilesAsync !== 'function') {
    return typeof linkFileAsync === 'function'
      ? linkFileAsync(filePath, source, opts)
      : Promise.resolve(linkFile(filePath, source, opts));
  }
  const optsKey = `${opts?.sourceMapping ? 1 : 0}:${opts?.linkerJitMode ? 1 : 0}:${opts?.unknownDeclarationVersionHandling ?? ''}:${opts?.optimizeForBundling ? 1 : 0}:${opts?.enableCssVarNamespacing === undefined ? '' : opts.enableCssVarNamespacing ? 1 : 0}`;
  let batch = pendingLinkerBatches.get(optsKey);
  if (!batch) {
    batch = { opts, items: [] };
    pendingLinkerBatches.set(optsKey, batch);
    queueMicrotask(() => {
      pendingLinkerBatches.delete(optsKey);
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

const linkFileAsyncFn = enqueueLinkFileRayon;

/**
 * True when running under Vite 8+ powered by native Rust Rolldown (`'rolldownVersion' in vite`).
 */
export const isRolldownVite =
  'rolldownVersion' in viteNamespace && Boolean(viteNamespace.rolldownVersion);

const INLINE_SOURCEMAP_RE =
  /\n?\/\/# sourceMappingURL=data:application\/json;(?:charset=utf-8;)?base64,([A-Za-z0-9+/=]+)\s*$/;
const supportsEnvironmentHotUpdate = 'DevEnvironment' in viteNamespace;
const TS_FILE_RE = /\.[cm]?tsx?$/;
const DTS_FILE_RE = /\.d\.[cm]?ts$/;
const JS_MODULE_RE = /\.[cm]?js$/;
const RESOURCE_FILE_RE = /\.(?:html?|svg|css|scss|sass|less)$/i;
const SASS_FILE_RE = /\.(?:scss|sass)$/i;
const VITE_SASS_LANG_RE = /\.(scss|sass)(?:$|\?)/i;
const VITE_CSS_MODULE_SASS_RE = /\.module\.(?:scss|sass)(?:$|\?)/i;
const VITE_CSS_SKIP_QUERY_RE = /(?:^|[?&])(?:raw|url|worker|sharedworker|commonjs-proxy)(?:&|=|$)/;
const NGRS_SASS_WRAPPED = Symbol.for('ngrs:vite-css-sass-wrapped');
const VITE_SPECIAL_QUERY_RE = /(?:^|&)(?:raw|url|worker|sharedworker|inline|commonjs-proxy)(?:&|=|$)/;
const ANGULAR_HMR_COMPONENT_PATH = '/@ng/component';

function stripQueryAndHash(id) {
  const qIdx = id.indexOf('?');
  const withoutQuery = qIdx === -1 ? id : id.slice(0, qIdx);
  const hIdx = withoutQuery.indexOf('#');
  return hIdx === -1 ? withoutQuery : withoutQuery.slice(0, hIdx);
}

function getQueryString(id) {
  const qIdx = id.indexOf('?');
  return qIdx === -1 ? '' : id.slice(qIdx + 1);
}

function toPosixPath(p) {
  return p.replace(/\\/g, '/');
}

function resolveDefaultTsconfig(rootDir, explicitTsconfig, isTestMode = false) {
  if (explicitTsconfig) {
    return path.resolve(rootDir, explicitTsconfig);
  }
  if (isTestMode) {
    const specTsconfig = path.resolve(rootDir, 'tsconfig.spec.json');
    if (fs.existsSync(specTsconfig)) {
      return specTsconfig;
    }
  }
  const appTsconfig = path.resolve(rootDir, 'tsconfig.app.json');
  if (fs.existsSync(appTsconfig)) {
    return appTsconfig;
  }
  return path.resolve(rootDir, 'tsconfig.json');
}

// String-aware JSONC stripper for `tsconfig*.json` that preserves `/*`, `//`, and `,` inside
// `"..."` string literals while stripping line comments, block comments, and trailing commas.
export function stripJsoncForTsconfig(text) {
  const len = text.length;
  let out = '';
  let i = 0;
  let inString = false;

  while (i < len) {
    const ch = text[i];
    if (inString) {
      out += ch;
      if (ch === '\\' && i + 1 < len) {
        out += text[i + 1];
        i += 2;
        continue;
      }
      if (ch === '"') {
        inString = false;
      }
      i += 1;
      continue;
    }

    if (ch === '"') {
      inString = true;
      out += ch;
      i += 1;
      continue;
    }

    if (ch === '/' && i + 1 < len) {
      const next = text[i + 1];
      if (next === '/') {
        i += 2;
        while (i < len && text[i] !== '\n') {
          i += 1;
        }
        continue;
      }
      if (next === '*') {
        i += 2;
        while (i < len) {
          if (text[i] === '*' && i + 1 < len && text[i + 1] === '/') {
            i += 2;
            break;
          }
          if (text[i] === '\n') {
            out += '\n';
          }
          i += 1;
        }
        continue;
      }
    }

    if (ch === ',') {
      let look = i + 1;
      while (look < len) {
        const ws = text[look];
        if (ws === ' ' || ws === '\t' || ws === '\r' || ws === '\n') {
          look += 1;
          continue;
        }
        if (ws === '/' && look + 1 < len && text[look + 1] === '/') {
          look += 2;
          while (look < len && text[look] !== '\n') {
            look += 1;
          }
          continue;
        }
        if (ws === '/' && look + 1 < len && text[look + 1] === '*') {
          look += 2;
          while (look < len && !(text[look] === '*' && look + 1 < len && text[look + 1] === '/')) {
            look += 1;
          }
          if (look < len) {
            look += 2;
          }
          continue;
        }
        break;
      }
      if (look < len && (text[look] === '}' || text[look] === ']')) {
        i += 1;
        continue;
      }
    }

    out += ch;
    i += 1;
  }

  return out;
}

function resolveExtendedTsconfigPath(fromConfigFile, extendsSpec) {
  if (!extendsSpec || typeof extendsSpec !== 'string') {
    return null;
  }
  const configDir = path.dirname(fromConfigFile);
  if (extendsSpec.startsWith('.') || path.isAbsolute(extendsSpec)) {
    const base = path.resolve(configDir, extendsSpec);
    for (const candidate of [base, `${base}.json`, path.join(base, 'tsconfig.json')]) {
      if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
        return candidate;
      }
    }
    return null;
  }
  try {
    const req = createRequire(fromConfigFile);
    return req.resolve(extendsSpec);
  } catch {
    const fallback = extendsSpec.endsWith('.json')
      ? path.resolve(configDir, extendsSpec)
      : path.resolve(configDir, `${extendsSpec}.json`);
    return fs.existsSync(fallback) ? fallback : null;
  }
}

const IGNORED_BASEURL_DIRS = new Set([
  'node_modules',
  'dist',
  'coverage',
  'out-tsc',
  'tmp',
  'e2e',
]);

const DTS_PATH_RE = /\.d\.[cm]?ts$/i;

function isDtsOnlyRuntimeTarget(absTarget) {
  if (DTS_PATH_RE.test(absTarget)) {
    return true;
  }
  if (absTarget.includes('*')) {
    return false;
  }
  // Reject extensionless targets that only exist as `.d.ts` on disk (no `.ts`/`.js`/`.mjs` counterpart)
  const runtimeExts = ['', '.ts', '.tsx', '.mts', '.mjs', '.js', '.cjs'];
  for (const ext of runtimeExts) {
    const cand = ext ? `${absTarget}${ext}` : absTarget;
    try {
      if (!DTS_PATH_RE.test(cand) && fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        return false;
      }
    } catch {}
  }
  for (const dtsExt of ['.d.ts', '.d.mts', '.d.cts']) {
    try {
      if (fs.existsSync(`${absTarget}${dtsExt}`) && fs.statSync(`${absTarget}${dtsExt}`).isFile()) {
        return true;
      }
    } catch {}
  }
  // Reject `node_modules/<pkg>/<subpath>` directory targets that have neither `package.json` nor `index.{js,mjs,ts}`
  // so modern APF `exports`-only subpaths (like `ngx-bootstrap/datepicker`) fall through to `package.json` `exports`.
  const posixTarget = toPosixPath(absTarget);
  if (posixTarget.includes('/node_modules/')) {
    try {
      if (fs.existsSync(absTarget) && fs.statSync(absTarget).isDirectory()) {
        if (!fs.existsSync(path.join(absTarget, 'package.json'))) {
          const hasIdx = ['index.mjs', 'index.js', 'index.cjs', 'index.ts', 'index.mts'].some((idx) =>
            fs.existsSync(path.join(absTarget, idx)),
          );
          if (!hasIdx) {
            return true;
          }
        }
      }
    } catch {}
  }
  return false;
}

/** @type {Map<string, { sig: string, outPath: string }>} */
const bundlerTsconfigCache = new Map();

/**
 * Returns a Rolldown/bundler-safe `tsconfig.json` path for `tsconfigFile`.
 *
 * Legacy enterprise `tsconfig.base.json` files (authored for `moduleResolution: "node"`) often map
 * npm secondary entry points (`@angular/common/http`, `@angular/core/rxjs-interop`,
 * `ngx-bootstrap/datepicker`, `@ng-bootstrap/ng-bootstrap/*`) in `compilerOptions.paths` directly
 * to `.d.ts` files inside `node_modules`. Passing such a `tsconfig` directly to Rolldown's
 * `oxc_resolver` causes runtime JS imports to resolve to `.d.ts` declaration files instead of the
 * package's runtime `fesm2022/*.mjs` exports.
 *
 * When no `.d.ts` `paths` targets exist in the `extends` chain, returns `absTsconfig` unchanged.
 * Otherwise, writes a deterministic flattened `tsconfig` in `os.tmpdir()` with `.d.ts`-only `paths`
 * targets stripped while keeping all workspace library `.ts` `paths` mappings intact.
 *
 * @param {string | undefined | null} tsconfigFile
 * @returns {string | undefined}
 */
export function prepareBundlerTsconfig(tsconfigFile) {
  if (!tsconfigFile) return undefined;
  const absRoot = path.resolve(tsconfigFile);
  if (!fs.existsSync(absRoot)) return undefined;

  /** @type {Array<{ file: string, dir: string, mtimeMs: number, size: number, compilerOptions: Record<string, any> }>} */
  const chain = [];
  const visited = new Set();

  const collectChain = (cfgPath) => {
    const abs = path.resolve(cfgPath);
    if (visited.has(abs) || !fs.existsSync(abs)) return;
    visited.add(abs);
    let st;
    let parsed;
    try {
      st = fs.statSync(abs);
      const rawText = fs.readFileSync(abs, 'utf8').replace(/^\uFEFF/, '');
      parsed = JSON.parse(stripJsoncForTsconfig(rawText));
    } catch {
      return;
    }
    if (parsed?.extends) {
      const extList = Array.isArray(parsed.extends) ? parsed.extends : [parsed.extends];
      for (const ext of extList) {
        if (typeof ext !== 'string') continue;
        const extCand = resolveExtendedTsconfigPath(abs, ext);
        if (extCand) {
          collectChain(extCand);
        }
      }
    }
    chain.push({
      file: abs,
      dir: path.dirname(abs),
      mtimeMs: st.mtimeMs,
      size: st.size,
      compilerOptions:
        parsed?.compilerOptions && typeof parsed.compilerOptions === 'object'
          ? parsed.compilerOptions
          : {},
    });
  };

  collectChain(absRoot);
  if (chain.length === 0) return absRoot;

  const sig = chain.map((c) => `${c.file}:${c.mtimeMs}:${c.size}`).join('|');
  const cached = bundlerTsconfigCache.get(absRoot);
  if (cached && cached.sig === sig && (cached.outPath === absRoot || fs.existsSync(cached.outPath))) {
    return cached.outPath;
  }

  // Merge `compilerOptions` from base -> leaf following TypeScript `extends` semantics
  const mergedOpts = {};
  let effectiveBaseDir = chain[chain.length - 1].dir;
  let pathsOwnerBaseDir = null;
  let effectiveRawPaths = null;

  for (const item of chain) {
    const opts = item.compilerOptions;
    for (const [k, v] of Object.entries(opts)) {
      if (k === 'baseUrl' || k === 'paths' || k === 'outDir' || k === 'rootDir' || k === 'rootDirs' || k === 'typeRoots') {
        continue;
      }
      mergedOpts[k] = v;
    }
    if (typeof opts.baseUrl === 'string' && opts.baseUrl.length > 0) {
      effectiveBaseDir = path.resolve(item.dir, opts.baseUrl);
    }
    if (opts.paths && typeof opts.paths === 'object') {
      effectiveRawPaths = opts.paths;
      pathsOwnerBaseDir =
        typeof opts.baseUrl === 'string' && opts.baseUrl.length > 0
          ? path.resolve(item.dir, opts.baseUrl)
          : effectiveBaseDir || item.dir;
    }
  }

  if (!effectiveRawPaths) {
    bundlerTsconfigCache.set(absRoot, { sig, outPath: absRoot });
    return absRoot;
  }

  const pathsBase = pathsOwnerBaseDir || effectiveBaseDir;
  const sanitizedPaths = {};
  let strippedAny = false;

  for (const [pattern, rawTargets] of Object.entries(effectiveRawPaths)) {
    if (!Array.isArray(rawTargets)) continue;
    const keptTargets = [];
    for (const rawTarget of rawTargets) {
      if (typeof rawTarget !== 'string') continue;
      const expanded = rawTarget.replace(/\$\{configDir\}/g, chain[chain.length - 1].dir);
      const absTarget = path.resolve(pathsBase, expanded);
      if (isDtsOnlyRuntimeTarget(absTarget)) {
        strippedAny = true;
        continue;
      }
      let rel = toPosixPath(path.relative(effectiveBaseDir, absTarget));
      if (!rel.startsWith('.') && !path.isAbsolute(rel)) {
        rel = `./${rel}`;
      }
      keptTargets.push(rel);
    }
    if (keptTargets.length > 0) {
      sanitizedPaths[pattern] = keptTargets;
    } else if (rawTargets.length > 0) {
      strippedAny = true;
    }
  }

  if (!strippedAny) {
    bundlerTsconfigCache.set(absRoot, { sig, outPath: absRoot });
    return absRoot;
  }

  const rawModRes = String(mergedOpts.moduleResolution || '').toLowerCase();
  if (!rawModRes || rawModRes === 'node' || rawModRes === 'node10' || rawModRes === 'classic') {
    mergedOpts.moduleResolution = 'bundler';
  }

  const sanitizedJson = JSON.stringify(
    {
      compilerOptions: {
        ...mergedOpts,
        baseUrl: toPosixPath(effectiveBaseDir),
        paths: sanitizedPaths,
      },
    },
    null,
    2,
  );

  const hash = crypto
    .createHash('sha1')
    .update(absRoot)
    .update('\0')
    .update(sanitizedJson)
    .digest('hex')
    .slice(0, 16);
  const outDir = path.join(os.tmpdir(), 'ngrs-bundler-tsconfig');
  const outPath = path.join(outDir, `tsconfig-${hash}.json`);
  try {
    fs.mkdirSync(outDir, { recursive: true });
    if (!fs.existsSync(outPath)) {
      fs.writeFileSync(outPath, sanitizedJson, 'utf8');
    }
    bundlerTsconfigCache.set(absRoot, { sig, outPath });
    return outPath;
  } catch {
    return absRoot;
  }
}

function loadTsconfigPathMappings(tsconfigFile, visited = new Set()) {
  const absFile = path.resolve(tsconfigFile);
  if (visited.has(absFile) || !fs.existsSync(absFile)) {
    return [];
  }
  visited.add(absFile);

  let parsed;
  try {
    const rawText = fs.readFileSync(absFile, 'utf8').replace(/^\uFEFF/, '');
    parsed = JSON.parse(stripJsoncForTsconfig(rawText));
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    console.warn(`[ngrs] Warning: Failed to parse tsconfig "${absFile}": ${msg}`);
    return [];
  }

  const configDir = path.dirname(absFile);
  let inherited = [];
  if (parsed?.extends) {
    const extList = Array.isArray(parsed.extends) ? parsed.extends : [parsed.extends];
    for (const ext of extList) {
      if (typeof ext !== 'string') continue;
      const extCand = resolveExtendedTsconfigPath(absFile, ext);
      if (extCand) {
        inherited = [...inherited, ...loadTsconfigPathMappings(extCand, visited)];
      }
    }
  }

  const opts = parsed?.compilerOptions || {};
  const rawPaths = opts.paths;
  const hasExplicitBaseUrl = typeof opts.baseUrl === 'string' && opts.baseUrl.length > 0;
  if ((!rawPaths || typeof rawPaths !== 'object') && !hasExplicitBaseUrl) {
    return inherited;
  }

  const baseDir = hasExplicitBaseUrl ? path.resolve(configDir, opts.baseUrl) : configDir;
  const ownPaths = [];
  if (rawPaths && typeof rawPaths === 'object') {
    for (const [pattern, targets] of Object.entries(rawPaths)) {
      if (!Array.isArray(targets) || targets.length === 0) continue;
      const resolvedTargets = targets
        .filter((t) => typeof t === 'string')
        .map((t) => path.resolve(baseDir, t.replace(/\$\{configDir\}/g, configDir)))
        .filter((absTarget) => !isDtsOnlyRuntimeTarget(absTarget));
      if (resolvedTargets.length === 0) continue;
      const starIdx = pattern.indexOf('*');
      ownPaths.push({
        pattern,
        hasWildcard: starIdx !== -1,
        isBaseUrlFallback: false,
        prefix: starIdx === -1 ? pattern : pattern.slice(0, starIdx),
        suffix: starIdx === -1 ? '' : pattern.slice(starIdx + 1),
        targets: resolvedTargets,
      });
    }
  }

  const ownBaseUrlDirs = [];
  if (hasExplicitBaseUrl && fs.existsSync(baseDir)) {
    try {
      for (const dirent of fs.readdirSync(baseDir, { withFileTypes: true })) {
        if (!dirent.isDirectory()) continue;
        const dirName = dirent.name;
        if (dirName.startsWith('.') || IGNORED_BASEURL_DIRS.has(dirName)) continue;
        ownBaseUrlDirs.push({
          pattern: `${dirName}/*`,
          hasWildcard: true,
          isBaseUrlFallback: true,
          prefix: `${dirName}/`,
          suffix: '',
          targets: [path.resolve(baseDir, dirName, '*')],
        });
      }
    } catch {
      // Ignore unreadable baseUrl directory
    }
  }

  // Explicit `paths` (own first, then inherited when child did not override `paths`) must take
  // priority ahead of synthetic `baseUrl` directory fallbacks!
  const effectiveExplicitPaths =
    rawPaths && typeof rawPaths === 'object'
      ? ownPaths
      : inherited.filter((e) => !e.isBaseUrlFallback);
  const inheritedFallbacks = inherited.filter((e) => e.isBaseUrlFallback);

  return [...effectiveExplicitPaths, ...ownBaseUrlDirs, ...inheritedFallbacks];
}

function resolveCandidateModuleTarget(absCandidate) {
  if (DTS_PATH_RE.test(absCandidate)) {
    return null;
  }
  const fileExts = ['', '.ts', '.tsx', '.mts', '.mjs', '.js'];
  for (const ext of fileExts) {
    const withExt = ext ? `${absCandidate}${ext}` : absCandidate;
    if (!DTS_PATH_RE.test(withExt) && fs.existsSync(withExt) && fs.statSync(withExt).isFile()) {
      return toPosixPath(withExt);
    }
  }

  if (fs.existsSync(absCandidate) && fs.statSync(absCandidate).isDirectory()) {
    const pkgJsonPath = path.join(absCandidate, 'package.json');
    if (fs.existsSync(pkgJsonPath)) {
      try {
        const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
        const entryRel =
          pkg?.exports?.['.']?.es2022 ||
          pkg?.exports?.['.']?.esm2022 ||
          pkg?.exports?.['.']?.import ||
          pkg?.exports?.['.']?.default ||
          pkg?.fesm2022 ||
          pkg?.es2022 ||
          pkg?.module ||
          pkg?.main;
        if (typeof entryRel === 'string') {
          const resolvedPkgEntry = path.resolve(absCandidate, entryRel);
          if (fs.existsSync(resolvedPkgEntry)) {
            return toPosixPath(resolvedPkgEntry);
          }
        }
      } catch {
        // Fall through to index lookup
      }
    }
    for (const idx of ['index.ts', 'index.mts', 'index.mjs', 'index.js', 'src/index.ts']) {
      const candIdx = path.join(absCandidate, idx);
      if (fs.existsSync(candIdx) && fs.statSync(candIdx).isFile()) {
        return toPosixPath(candIdx);
      }
    }
  }
  return null;
}

function resolveViaTsconfigPaths(source, mappings) {
  // 1. Exact matches first (matching TypeScript's `matchPatternOrExact`)
  for (const entry of mappings) {
    if (!entry.hasWildcard && source === entry.pattern) {
      for (const targetAbs of entry.targets) {
        const hit = resolveCandidateModuleTarget(targetAbs);
        if (hit) return hit;
      }
    }
  }

  // 2. Wildcard matches ordered by explicit `paths` before `baseUrl` fallbacks, then longest prefix
  const wildcardMatches = [];
  for (const entry of mappings) {
    if (
      entry.hasWildcard &&
      source.startsWith(entry.prefix) &&
      source.endsWith(entry.suffix) &&
      source.length >= entry.prefix.length + entry.suffix.length
    ) {
      wildcardMatches.push(entry);
    }
  }
  wildcardMatches.sort((a, b) => {
    if (Boolean(a.isBaseUrlFallback) !== Boolean(b.isBaseUrlFallback)) {
      return a.isBaseUrlFallback ? 1 : -1;
    }
    return b.prefix.length - a.prefix.length;
  });

  for (const entry of wildcardMatches) {
    const matchedWildcard = source.slice(
      entry.prefix.length,
      source.length - entry.suffix.length,
    );
    for (const targetPattern of entry.targets) {
      const substituted = targetPattern.replaceAll('*', matchedWildcard);
      const hit = resolveCandidateModuleTarget(substituted);
      if (hit) return hit;
    }
  }
  return null;
}

const REMOTE_DEP_SPEC_RE = /^(?:npm|git(?:\+https?|\+ssh)?|https?|github|gitlab|bitbucket|workspace|jsr):/i;

function isJsLinkedPackageDir(absDir) {
  const pkgJsonPath = path.join(absDir, 'package.json');
  if (fs.existsSync(pkgJsonPath)) {
    try {
      const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
      const candidates = [];
      for (const field of ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main']) {
        if (typeof pkg[field] === 'string') {
          candidates.push(pkg[field]);
        }
      }
      if (typeof pkg.exports === 'string') {
        candidates.push(pkg.exports);
      } else if (pkg.exports && typeof pkg.exports === 'object') {
        const rootExp = pkg.exports['.'] ?? pkg.exports;
        if (typeof rootExp === 'string') {
          candidates.push(rootExp);
        } else if (rootExp && typeof rootExp === 'object') {
          for (const key of ['es2022', 'es2020', 'import', 'module', 'browser', 'default', 'require']) {
            if (typeof rootExp[key] === 'string') {
              candidates.push(rootExp[key]);
            }
          }
        }
      }
      if (candidates.length > 0) {
        return candidates.some((c) => /\.[cm]?js$/i.test(c)) && !candidates.every((c) => /\.[cm]?tsx?$/i.test(c));
      }
    } catch {
      // Fall through to directory check
    }
  }
  return (
    fs.existsSync(path.join(absDir, 'index.js')) ||
    fs.existsSync(path.join(absDir, 'index.mjs')) ||
    fs.existsSync(path.join(absDir, 'index.cjs')) ||
    fs.existsSync(path.join(absDir, 'build'))
  );
}

function collectExportedJsSubpaths(pkgName, absDir) {
  const out = [];
  const pkgJsonPath = path.join(absDir, 'package.json');
  if (!fs.existsSync(pkgJsonPath)) return out;
  try {
    const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
    if (pkg.exports && typeof pkg.exports === 'object' && !Array.isArray(pkg.exports)) {
      for (const key of Object.keys(pkg.exports)) {
        if (key === '.' || key === './package.json' || key.includes('*')) continue;
        if (key.startsWith('./')) {
          out.push(`${pkgName}/${key.slice(2)}`);
        }
      }
    }
  } catch {
    // Ignore invalid package.json
  }
  return out;
}

/**
 * Discovers local folder-linked packages declared in `package.json` (`"pkg": "packages/ckeditor"`,
 * `"file:..."`, `"link:..."`, `"portal:..."`) or symlinked inside `node_modules/` to directories
 * outside `node_modules/`.
 *
 * @param {string[]} searchDirs
 */
export function discoverLocalLinkedPackages(searchDirs = []) {
  const allowDirs = new Set();
  const jsPackageNames = new Set();
  const jsRealDirs = new Set();
  /** @type {Array<{ pkgName: string, targetDir: string }>} */
  const missingNodeModulesAliases = [];
  const seenBaseDirs = new Set();

  const registerLinkedDir = (pkgName, rawDir, checkMissingNmFromDir) => {
    let stat;
    try {
      stat = fs.statSync(rawDir);
    } catch {
      return;
    }
    if (!stat.isDirectory()) return;
    allowDirs.add(rawDir);
    let realDir = rawDir;
    try {
      allowDirs.add(fs.realpathSync(rawDir));
      realDir = realpathNative(rawDir);
      allowDirs.add(realDir);
    } catch {
      // Keep rawDir
    }
    const posixReal = toPosixPath(realDir).replace(/\/+$/, '');
    if (checkMissingNmFromDir) {
      const nmCandidate = path.join(checkMissingNmFromDir, 'node_modules', ...pkgName.split('/'));
      if (!fs.existsSync(nmCandidate)) {
        missingNodeModulesAliases.push({ pkgName, targetDir: realDir });
      }
    }
    if (
      !pkgName.startsWith('@ngrs/') &&
      !posixReal.includes('/node_modules/') &&
      isJsLinkedPackageDir(realDir)
    ) {
      jsPackageNames.add(pkgName);
      jsRealDirs.add(posixReal);
      for (const sub of collectExportedJsSubpaths(pkgName, realDir)) {
        jsPackageNames.add(sub);
      }
    }
  };

  for (const rawBase of searchDirs) {
    if (!rawBase) continue;
    const baseDir = path.resolve(rawBase);
    if (seenBaseDirs.has(baseDir)) continue;
    seenBaseDirs.add(baseDir);

    const pkgJsonPath = path.join(baseDir, 'package.json');
    if (fs.existsSync(pkgJsonPath)) {
      try {
        const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
        for (const section of ['dependencies', 'devDependencies', 'optionalDependencies']) {
          const deps = pkg?.[section];
          if (!deps || typeof deps !== 'object') continue;
          for (const [pkgName, spec] of Object.entries(deps)) {
            if (typeof spec !== 'string') continue;
            const trimmed = spec.trim();
            if (!trimmed || REMOTE_DEP_SPEC_RE.test(trimmed)) continue;
            const hasLocalPrefix = /^(?:file|link|portal):/i.test(trimmed);
            const looksLikePath =
              hasLocalPrefix ||
              trimmed.startsWith('./') ||
              trimmed.startsWith('../') ||
              trimmed.startsWith('/') ||
              trimmed.includes('/');
            if (!looksLikePath) continue;
            const relPath = trimmed.replace(/^(?:file|link|portal):/i, '');
            if (!relPath || /\.(?:tgz|tar\.gz)$/i.test(relPath)) continue;
            registerLinkedDir(pkgName, path.resolve(baseDir, relPath), baseDir);
          }
        }
      } catch {
        // Ignore unreadable package.json
      }
    }

    const nmDir = path.join(baseDir, 'node_modules');
    if (fs.existsSync(nmDir)) {
      try {
        for (const entry of fs.readdirSync(nmDir, { withFileTypes: true })) {
          if (entry.name.startsWith('.')) continue;
          const entryPath = path.join(nmDir, entry.name);
          if (entry.isSymbolicLink()) {
            registerLinkedDir(entry.name, entryPath, null);
          } else if (entry.name.startsWith('@') && entry.isDirectory()) {
            for (const scoped of fs.readdirSync(entryPath, { withFileTypes: true })) {
              if (scoped.isSymbolicLink()) {
                registerLinkedDir(`${entry.name}/${scoped.name}`, path.join(entryPath, scoped.name), null);
              }
            }
          }
        }
      } catch {
        // Ignore unreadable node_modules
      }
    }
  }

  return {
    allowDirs: [...allowDirs],
    jsPackageNames: [...jsPackageNames],
    jsRealDirs: [...jsRealDirs],
    missingNodeModulesAliases,
  };
}

function isInsideRealDirPrefixes(posixFilePath, dirPrefixes) {
  for (let i = 0; i < dirPrefixes.length; i++) {
    const p = dirPrefixes[i];
    if (posixFilePath === p || posixFilePath.startsWith(p + '/')) {
      return true;
    }
  }
  return false;
}

function compileUnimportedTsForCoverage(cleanId, wantSourceMap, includePaths = []) {
  if (typeof transformAngularFiles !== 'function' || !fs.existsSync(cleanId)) {
    return null;
  }
  let rawTs;
  try {
    rawTs = fs.readFileSync(cleanId, 'utf8');
  } catch {
    return null;
  }
  const dir = path.dirname(cleanId);
  const additionalFiles = [];
  const relUrlRe = /(?:templateUrl|styleUrl)\s*:\s*['"](\.[^'"]+)['"]/g;
  let m;
  while ((m = relUrlRe.exec(rawTs)) !== null) {
    const absRes = path.resolve(dir, m[1]);
    if (fs.existsSync(absRes) && fs.statSync(absRes).isFile()) {
      try {
        let content = fs.readFileSync(absRes, 'utf8');
        if (SASS_FILE_RE.test(absRes) && typeof compileSassWithDeps === 'function') {
          content = compileSassWithDeps(absRes, includePaths, false).css;
        }
        additionalFiles.push({ path: toPosixPath(absRes), content });
      } catch {
        // Ignore unreadable sibling resource in coverage fallback
      }
    }
  }
  const styleUrlsRe = /styleUrls\s*:\s*\[([^\]]*)\]/g;
  while ((m = styleUrlsRe.exec(rawTs)) !== null) {
    const itemRe = /['"](\.[^'"]+)['"]/g;
    let item;
    while ((item = itemRe.exec(m[1])) !== null) {
      const absRes = path.resolve(dir, item[1]);
      if (fs.existsSync(absRes) && fs.statSync(absRes).isFile()) {
        try {
          let content = fs.readFileSync(absRes, 'utf8');
          if (SASS_FILE_RE.test(absRes) && typeof compileSassWithDeps === 'function') {
            content = compileSassWithDeps(absRes, includePaths, false).css;
          }
          additionalFiles.push({ path: toPosixPath(absRes), content });
        } catch {
          // Ignore unreadable sibling resource in coverage fallback
        }
      }
    }
  }
  try {
    const res = transformAngularFiles(
      [{ path: toPosixPath(cleanId), content: rawTs }],
      {
        compilationMode: 'experimental-local',
        sourceMap: Boolean(wantSourceMap),
        strictTemplates: false,
        additionalFiles: additionalFiles.length > 0 ? additionalFiles : undefined,
      },
    );
    if (!res?.files?.length) {
      return null;
    }
    const emittedJs = res.files[0].js;
    return wantSourceMap ? extractInlineSourceMap(emittedJs) : { code: emittedJs, map: null };
  } catch {
    return null;
  }
}

function normalizeCompilerSourceMapSources(map, cleanId) {
  if (!map || typeof map !== 'object' || !Array.isArray(map.sources)) {
    return map;
  }
  const baseDir = path.dirname(cleanId);
  map.sources = map.sources.map((src) => {
    if (!src || typeof src !== 'string') {
      return src;
    }
    return path.isAbsolute(src) ? toPosixPath(src) : toPosixPath(path.resolve(baseDir, src));
  });
  return map;
}

function loadEmittedModuleFromCompiler(
  compilerInstance,
  cleanId,
  wantSourceMap,
  fallbackCache = null,
  includePaths = [],
) {
  if (typeof compilerInstance.getEmittedModule === 'function') {
    const mod = compilerInstance.getEmittedModule(cleanId);
    if (mod) {
      if (!wantSourceMap || !mod.map) {
        return { code: mod.code, map: null };
      }
      try {
        return {
          code: mod.code,
          map: normalizeCompilerSourceMapSources(JSON.parse(mod.map), cleanId),
        };
      } catch {
        return { code: mod.code, map: null };
      }
    }
  } else {
    const emittedJs = compilerInstance.getEmittedJs(cleanId);
    if (emittedJs !== null && emittedJs !== undefined) {
      if (!wantSourceMap) {
        return { code: emittedJs, map: null };
      }
      const extracted = extractInlineSourceMap(emittedJs);
      return {
        code: extracted.code,
        map: normalizeCompilerSourceMapSources(extracted.map, cleanId),
      };
    }
  }

  if (fallbackCache) {
    if (fallbackCache.has(cleanId)) {
      return fallbackCache.get(cleanId);
    }
    const compiled = compileUnimportedTsForCoverage(cleanId, wantSourceMap, includePaths);
    if (compiled?.map) {
      normalizeCompilerSourceMapSources(compiled.map, cleanId);
    }
    fallbackCache.set(cleanId, compiled);
    return compiled;
  }

  return null;
}

/** @type {Map<string, { code: string, sourceMap: string | null }>} */
const linkerMemoryCacheMap = new Map();
const LINKER_MEMORY_CACHE_MAX_BYTES = Number(process.env.NGRS_LINKER_CACHE_MB || 16) * 1024 * 1024;
let linkerMemoryCacheBytes = 0;

// Size-bounded LRU: the on-disk cache (`.angular/cache/ngrs-linker`) is the source of truth, so the
// in-memory layer only keeps the hottest entries instead of every linked `node_modules` file.
const linkerMemoryCache = {
  get(key) {
    const entry = linkerMemoryCacheMap.get(key);
    if (entry) {
      linkerMemoryCacheMap.delete(key);
      linkerMemoryCacheMap.set(key, entry);
    }
    return entry;
  },
  set(key, entry) {
    const prev = linkerMemoryCacheMap.get(key);
    if (prev) {
      linkerMemoryCacheBytes -= prev.code.length + (prev.sourceMap?.length || 0);
      linkerMemoryCacheMap.delete(key);
    }
    const size = entry.code.length + (entry.sourceMap?.length || 0);
    if (size > LINKER_MEMORY_CACHE_MAX_BYTES / 4) {
      return;
    }
    linkerMemoryCacheMap.set(key, entry);
    linkerMemoryCacheBytes += size;
    for (const oldKey of linkerMemoryCacheMap.keys()) {
      if (linkerMemoryCacheBytes <= LINKER_MEMORY_CACHE_MAX_BYTES) break;
      const old = linkerMemoryCacheMap.get(oldKey);
      linkerMemoryCacheMap.delete(oldKey);
      linkerMemoryCacheBytes -= old.code.length + (old.sourceMap?.length || 0);
    }
  },
};

const fastSha1Hex =
  typeof crypto.hash === 'function'
    ? (prefix, source) => crypto.hash('sha1', prefix + source, 'hex')
    : (prefix, source) => crypto.createHash('sha1').update(prefix).update(source).digest('hex');

function computeLinkerCacheKey(source, { sourceMapping, linkerJitMode, unknownDeclarationVersionHandling, optimizeForBundling, enableCssVarNamespacing }) {
  const prefix = `${LINKER_CACHE_FORMAT_VERSION}|${sourceMapping ? 1 : 0}|${linkerJitMode ? 1 : 0}|${unknownDeclarationVersionHandling || 'error'}|${optimizeForBundling ? 1 : 0}|${enableCssVarNamespacing ? 1 : 0}|`;
  return fastSha1Hex(prefix, source);
}

function readLinkerCacheSync(cacheDir, key, sourceMapping) {
  const mem = linkerMemoryCache.get(key);
  if (mem) {
    return mem;
  }
  if (!cacheDir || typeof diskCacheGet !== 'function') {
    return null;
  }
  try {
    if (!sourceMapping) {
      const code = diskCacheGet(cacheDir, 'linker', `${key}.js`);
      if (typeof code === 'string') {
        const entry = { code, sourceMap: null };
        linkerMemoryCache.set(key, entry);
        return entry;
      }
      return null;
    }
    const raw = diskCacheGet(cacheDir, 'linker', `${key}.json`);
    if (typeof raw === 'string') {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed.code === 'string') {
        linkerMemoryCache.set(key, parsed);
        return parsed;
      }
    }
  } catch {
    // Cache miss
  }
  return null;
}

async function readLinkerCache(cacheDir, key, sourceMapping) {
  return readLinkerCacheSync(cacheDir, key, sourceMapping);
}

async function flushLinkerCacheWrites(cacheDir, pendingWrites) {
  if (!cacheDir || pendingWrites.length === 0 || typeof diskCacheSetBatch !== 'function') {
    return;
  }
  try {
    diskCacheSetBatch(
      cacheDir,
      'linker',
      pendingWrites.map(({ key, entry, sourceMapping }) => ({
        key: sourceMapping ? `${key}.json` : `${key}.js`,
        value: sourceMapping ? JSON.stringify(entry) : entry.code,
      })),
    );
  } catch {
    // Ignore disk cache write errors on read-only filesystems
  }
}

function extractInlineSourceMap(jsCode) {
  const match = INLINE_SOURCEMAP_RE.exec(jsCode);
  if (!match) {
    return { code: jsCode, map: null };
  }
  const stripped = jsCode.slice(0, match.index) + '\n';
  try {
    const decoded = Buffer.from(match[1], 'base64').toString('utf8');
    return { code: stripped, map: JSON.parse(decoded) };
  } catch {
    return { code: jsCode, map: null };
  }
}

let cachedSassModule;
async function loadSassPreprocessor(fromRoot) {
  if (cachedSassModule !== undefined) {
    return cachedSassModule;
  }
  const candidates = [
    () => {
      const rootReq = createRequire(path.join(fromRoot, 'package.json'));
      return Promise.resolve(rootReq('sass-embedded'));
    },
    () => {
      const rootReq = createRequire(path.join(fromRoot, 'package.json'));
      return Promise.resolve(rootReq('sass'));
    },
    () => import('sass-embedded'),
    () => import('sass'),
  ];
  for (const loader of candidates) {
    try {
      const mod = await loader();
      cachedSassModule = typeof mod?.compile === 'function' ? mod : (mod?.default ?? mod);
      return cachedSassModule;
    } catch {
      // Try next candidate
    }
  }
  cachedSassModule = null;
  return null;
}

function toCssLangId(id) {
  return id.replace(/\.(?:scss|sass)(?=$|\?)/i, '.css');
}

function normalizeNativeSassError(err, fallbackFile) {
  const rawMsg = err instanceof Error ? err.message : String(err);
  const cleaned = rawMsg.replace(/^Error:\s*/i, '');
  const wrapped = new Error(`[sass] ${cleaned}`);
  const lines = rawMsg.trim().split(/\r?\n/);
  const lastLine = lines[lines.length - 1] || '';
  const locMatch = /^(?:\.\/+)?(.+):(\d+):(\d+)\s*$/.exec(lastLine);
  if (locMatch) {
    let errFile = locMatch[1];
    if (!path.isAbsolute(errFile) && fallbackFile) {
      errFile = path.resolve(path.dirname(fallbackFile), errFile);
    }
    const line = Number.parseInt(locMatch[2], 10);
    const column = Number.parseInt(locMatch[3], 10);
    wrapped.id = errFile;
    wrapped.loc = { file: errFile, line, column };
    wrapped.frame = cleaned;
  } else if (fallbackFile) {
    wrapped.id = fallbackFile;
  }
  return wrapped;
}

function wrapVitePluginTransform(plugin, wrapFn) {
  if (!plugin || plugin[NGRS_SASS_WRAPPED]) {
    return;
  }
  if (typeof plugin.transform === 'function') {
    plugin.transform = wrapFn(plugin.transform);
    plugin[NGRS_SASS_WRAPPED] = true;
  } else if (
    plugin.transform &&
    typeof plugin.transform === 'object' &&
    typeof plugin.transform.handler === 'function'
  ) {
    plugin.transform = {
      ...plugin.transform,
      handler: wrapFn(plugin.transform.handler),
    };
    plugin[NGRS_SASS_WRAPPED] = true;
  }
}

function installNativeViteSassInterceptor(config, getContextOptions) {
  if (!Array.isArray(config?.plugins)) {
    return;
  }
  const cssPlugin = config.plugins.find((p) => p && p.name === 'vite:css');
  if (!cssPlugin || cssPlugin[NGRS_SASS_WRAPPED]) {
    return;
  }
  const cssPostPlugin = config.plugins.find((p) => p && p.name === 'vite:css-post');
  const nativeCssModuleIds = new Set();

  wrapVitePluginTransform(cssPlugin, (origCssTransform) => {
    return async function ngrsViteCssTransform(raw, id, ...rest) {
      const sassMatch = typeof id === 'string' ? VITE_SASS_LANG_RE.exec(id) : null;
      if (!sassMatch) {
        return origCssTransform.call(this, raw, id, ...rest);
      }
      const query = getQueryString(id);
      if (query && VITE_CSS_SKIP_QUERY_RE.test(query)) {
        return origCssTransform.call(this, raw, id, ...rest);
      }

      const lang = sassMatch[1].toLowerCase();
      const { workspaceRoot, includePaths, ngSassOptions } = getContextOptions();
      const viteLangOpts = config.css?.preprocessorOptions?.[lang];
      const hasCustomJsSass = Boolean(
        ngSassOptions?.functions !== undefined ||
          ngSassOptions?.importers !== undefined ||
          viteLangOpts?.functions !== undefined ||
          viteLangOpts?.importer !== undefined ||
          (Array.isArray(viteLangOpts?.importers)
            ? viteLangOpts.importers.length > 0
            : viteLangOpts?.importers !== undefined),
      );

      const canCompileNatively =
        !hasCustomJsSass &&
        (typeof compileSassSourceWithDeps === 'function' ||
          typeof compileSassWithDeps === 'function');
      if (!canCompileNatively) {
        return origCssTransform.call(this, raw, id, ...rest);
      }

      const cleanFilename = stripQueryAndHash(id);
      let sourceToCompile = raw;
      const additionalData = viteLangOpts?.additionalData;
      if (additionalData) {
        if (typeof additionalData === 'function') {
          const updated = await additionalData(raw, cleanFilename);
          sourceToCompile =
            typeof updated === 'string' ? updated : (updated?.content ?? raw);
        } else if (typeof additionalData === 'string') {
          sourceToCompile =
            lang === 'sass' ? `${additionalData}\n${raw}` : `${additionalData}${raw}`;
        }
      }

      const mergedLoadPaths = [...includePaths];
      const extraVitePaths = [
        ...(Array.isArray(viteLangOpts?.loadPaths) ? viteLangOpts.loadPaths : []),
        ...(Array.isArray(viteLangOpts?.includePaths) ? viteLangOpts.includePaths : []),
      ];
      for (const p of extraVitePaths) {
        if (typeof p === 'string' && p.length > 0) {
          const absP = path.resolve(workspaceRoot, p);
          if (!mergedLoadPaths.includes(absP)) {
            mergedLoadPaths.push(absP);
          }
        }
      }
      if (!mergedLoadPaths.includes(workspaceRoot)) {
        mergedLoadPaths.push(workspaceRoot);
      }

      let compiled;
      try {
        compiled =
          typeof compileSassSourceWithDeps === 'function'
            ? compileSassSourceWithDeps(
                sourceToCompile,
                cleanFilename,
                mergedLoadPaths,
                false,
                lang === 'sass',
              )
            : compileSassWithDeps(cleanFilename, mergedLoadPaths, false);
      } catch (nativeErr) {
        const jsSass = await loadSassPreprocessor(workspaceRoot);
        if (jsSass) {
          return origCssTransform.call(this, raw, id, ...rest);
        }
        throw normalizeNativeSassError(nativeErr, cleanFilename);
      }

      const normSelf = toPosixPath(cleanFilename);
      let canonSelf = normSelf;
      try {
        canonSelf = toPosixPath(realpathNative(cleanFilename));
      } catch {
        // Ignore virtual or non-existent entry paths (e.g. inline <style lang="scss">)
      }
      if (typeof this?.addWatchFile === 'function') {
        for (const dep of compiled.loadedFiles || []) {
          const normDep = toPosixPath(dep);
          if (normDep !== normSelf && normDep !== canonSelf) {
            this.addWatchFile(dep);
          }
        }
      }

      const cssLangId = toCssLangId(id);
      if (VITE_CSS_MODULE_SASS_RE.test(id)) {
        nativeCssModuleIds.add(id);
      }
      return origCssTransform.call(this, compiled.css, cssLangId, ...rest);
    };
  });

  if (cssPostPlugin) {
    wrapVitePluginTransform(cssPostPlugin, (origPostTransform) => {
      return async function ngrsViteCssPostTransform(css, id, ...rest) {
        if (!nativeCssModuleIds.has(id)) {
          return origPostTransform.call(this, css, id, ...rest);
        }
        const cssLangId = toCssLangId(id);
        if (config.command === 'serve') {
          const res = await origPostTransform.call(this, css, cssLangId, ...rest);
          if (res && typeof res === 'object' && typeof res.code === 'string') {
            return {
              ...res,
              code: res.code.replace(JSON.stringify(cssLangId), JSON.stringify(id)),
            };
          }
          return res;
        }
        const res = await origPostTransform.call(this, css, cssLangId, ...rest);
        if (!/[?&]inline\b/.test(id)) {
          await origPostTransform.call(this, css, id, ...rest);
        }
        return res;
      };
    });
  }
}

async function compileSassResource(filePath, includePaths, sassOptions, workspaceRoot) {
  const hasJsSassCallbacks =
    sassOptions &&
    (sassOptions.functions !== undefined || sassOptions.importers !== undefined);

  let nativeError = null;
  if (!hasJsSassCallbacks && typeof compileSassWithDeps === 'function') {
    try {
      const nativeRes = compileSassWithDeps(filePath, includePaths, false);
      return {
        css: nativeRes.css,
        loadedFiles: (nativeRes.loadedFiles || []).map((p) => toPosixPath(p)),
        warnings: nativeRes.warnings || [],
      };
    } catch (err) {
      nativeError = err;
    }
  }

  const sass = await loadSassPreprocessor(workspaceRoot);
  if (!sass) {
    if (nativeError) {
      throw nativeError;
    }
    if (hasJsSassCallbacks) {
      throw new Error(
        `Custom JavaScript Sass functions/importers for "${filePath}" require installing the "sass" package (e.g. npm i -D sass).`,
      );
    }
    throw new Error(
      `Component stylesheet "${filePath}" uses Sass/SCSS, and native compilation is unavailable.`,
    );
  }
  const isIndented = filePath.toLowerCase().endsWith('.sass');
  const jsSassWarnings = [];
  const userLogger = sassOptions?.logger;
  const result = sass.compile(filePath, {
    loadPaths: includePaths,
    syntax: isIndented ? 'indented' : 'scss',
    style: 'expanded',
    quietDeps: true,
    ...(sassOptions || {}),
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
          file: warnFile || toPosixPath(filePath),
          length: 1,
          line: span?.start ? span.start.line + 1 : undefined,
          column: span?.start ? span.start.column + 1 : undefined,
          character: span?.start ? span.start.column : undefined,
          lineText: typeof span?.context === 'string' ? span.context.replace(/\r?\n$/, '') : undefined,
          source: 'sass',
          plugin: 'angular-sass',
          relatedInformation: notes.length > 0 ? notes : undefined,
        });
      },
    },
  });

  const loadedFiles = [];
  if (Array.isArray(result.loadedUrls)) {
    for (const u of result.loadedUrls) {
      if (u && u.protocol === 'file:') {
        try {
          loadedFiles.push(toPosixPath(fileURLToPath(u)));
        } catch {
          // Ignore non-file URLs
        }
      }
    }
  }

  return {
    css: result.css,
    loadedFiles,
    warnings: jsSassWarnings,
  };
}

function relativizeDiagnosticPath(rawFile, rootDir) {
  if (!rawFile) return '';
  const rel = path.isAbsolute(rawFile) ? path.relative(rootDir, rawFile) : rawFile;
  const display = rel.startsWith('..') ? rawFile : rel;
  return toPosixPath(display);
}

function resolveDiagnosticLineText(file, line1, providedLineText) {
  if (typeof providedLineText === 'string') {
    return providedLineText.replace(/\r?\n$/, '');
  }
  if (!file || !line1 || line1 < 1) {
    return null;
  }
  try {
    const raw = fs.readFileSync(file, 'utf8');
    const lines = raw.split(/\r?\n/);
    return line1 <= lines.length ? lines[line1 - 1] : null;
  } catch {
    return null;
  }
}

function renderEsbuildCodeFrame(rawLineText, line1, rawCol0, rawLen, kind, colors) {
  let expandedLine = '';
  let adjCol0 = Math.max(0, rawCol0 || 0);
  let adjLen = Math.max(0, rawLen ?? 1);
  const rawChars = String(rawLineText);

  for (let i = 0; i < rawChars.length; i++) {
    if (rawChars[i] === '\t') {
      expandedLine += '  ';
      if (i < rawCol0) {
        adjCol0 += 1;
      } else if (i < rawCol0 + (rawLen ?? 1)) {
        adjLen += 1;
      }
    } else {
      expandedLine += rawChars[i];
    }
  }

  const maxLineWidth = 70;
  let visibleLine = expandedLine;
  let visCol = Math.min(adjCol0, expandedLine.length);
  let visLen = adjLen;

  if (expandedLine.length > maxLineWidth) {
    let sliceStart = Math.max(0, visCol - 24);
    let sliceEnd = Math.min(expandedLine.length, sliceStart + maxLineWidth);
    if (sliceEnd - sliceStart < maxLineWidth) {
      sliceStart = Math.max(0, sliceEnd - maxLineWidth);
    }
    const prefixDots = sliceStart > 0 ? '...' : '';
    const suffixDots = sliceEnd < expandedLine.length ? '...' : '';
    visibleLine = prefixDots + expandedLine.slice(sliceStart, sliceEnd) + suffixDots;
    visCol = visCol - sliceStart + prefixDots.length;
    const maxVisLen = Math.max(1, sliceEnd - sliceStart - (visCol - prefixDots.length));
    visLen = Math.min(visLen, maxVisLen);
  } else if (visCol + visLen > visibleLine.length) {
    visLen = Math.max(1, visibleLine.length - visCol);
  }

  const lineNumStr = String(line1);
  const codeIndent = '      ';
  const barIndent = ' '.repeat(codeIndent.length + lineNumStr.length);
  const underlineStr = visLen <= 1 ? '^' : '~'.repeat(visLen);
  const padSpaces = ' '.repeat(Math.max(0, visCol));

  if (!colors) {
    return (
      `${codeIndent}${lineNumStr} │ ${visibleLine}\n` +
      `${barIndent} ╵ ${padSpaces}${underlineStr}`
    );
  }

  const underlineColor =
    kind === 'error' ? '\x1b[31m' : kind === 'warning' ? '\x1b[33m' : '\x1b[32m';
  const beforeSpan = visibleLine.slice(0, visCol);
  const spanSlice = visibleLine.slice(visCol, visCol + Math.max(1, visLen));
  const afterSpan = visibleLine.slice(visCol + Math.max(1, visLen));
  return (
    `\x1b[37m${codeIndent}${lineNumStr} │ ${beforeSpan}\x1b[0m${underlineColor}${spanSlice}\x1b[37m${afterSpan}\x1b[0m\n` +
    `\x1b[37m${barIndent} ╵ \x1b[0m${padSpaces}${underlineColor}${underlineStr}\x1b[0m`
  );
}

function formatSingleEsbuildDiagnostic(diag, kind, rootDir, colors) {
  const isSass = diag.plugin === 'angular-sass' || diag.source === 'sass';
  const pluginName = diag.plugin || (isSass ? 'angular-sass' : 'angular-compiler');

  let headlineText;
  if (isSass) {
    headlineText = String(diag.message || 'Warning').trimEnd();
  } else {
    let codeLabel = '';
    if (diag.source === 'ngtsc' && typeof diag.code === 'number' && diag.code < 0) {
      codeLabel = `NG${String(diag.code).slice(3)}`;
    } else if (typeof diag.code === 'number' && diag.code !== 0) {
      codeLabel = `TS${diag.code}`;
    }
    const cleanMsg = String(diag.message || '').trimEnd();
    headlineText = codeLabel ? `${codeLabel}: ${cleanMsg}` : cleanMsg;
  }

  const isError = kind === 'error';
  let headerLine;
  if (colors) {
    const badge = isError
      ? '\x1b[31m✘ \x1b[41;31m[\x1b[41;97mERROR\x1b[41;31m]\x1b[0m'
      : '\x1b[33m▲ \x1b[43;33m[\x1b[43;30mWARNING\x1b[43;33m]\x1b[0m';
    headerLine = `${badge} \x1b[1m${headlineText}\x1b[0m \x1b[35m[plugin ${pluginName}]\x1b[0m`;
  } else {
    const badge = isError ? '✘ [ERROR]' : '▲ [WARNING]';
    headerLine = `${badge} ${headlineText} [plugin ${pluginName}]`;
  }

  const outLines = [headerLine];

  if (diag.file) {
    const displayFile = relativizeDiagnosticPath(diag.file, rootDir);
    const col0 =
      diag.character ??
      (typeof diag.column === 'number' ? Math.max(0, diag.column - 1) : undefined);
    outLines.push('');
    if (diag.line !== undefined && col0 !== undefined) {
      outLines.push(`    ${displayFile}:${diag.line}:${col0}:`);
      const lineStr = resolveDiagnosticLineText(
        diag.file,
        diag.line,
        diag.lineText ?? diag.line_text,
      );
      if (lineStr !== null) {
        outLines.push(
          renderEsbuildCodeFrame(lineStr, diag.line, col0, diag.length ?? 1, kind, colors),
        );
      }
    } else {
      outLines.push(`    ${displayFile}:`);
    }
  }

  const related = diag.relatedInformation ?? diag.related_information;
  if (Array.isArray(related) && related.length > 0) {
    for (const rel of related) {
      const relMsg = String(rel.message || '').replace(/\r\n/g, '\n').trimEnd();
      if (rel.file && rel.line !== undefined) {
        outLines.push('');
        for (const msgLine of relMsg.split('\n')) {
          outLines.push(colors ? `  ${msgLine}` : `  ${msgLine}`);
        }
        const relDisplay = relativizeDiagnosticPath(rel.file, rootDir);
        const relCol0 =
          rel.character ??
          (typeof rel.column === 'number' ? Math.max(0, rel.column - 1) : 0);
        outLines.push('');
        outLines.push(`    ${relDisplay}:${rel.line}:${relCol0}:`);
        const relLineStr = resolveDiagnosticLineText(
          rel.file,
          rel.line,
          rel.lineText ?? rel.line_text,
        );
        if (relLineStr !== null) {
          outLines.push(
            renderEsbuildCodeFrame(
              relLineStr,
              rel.line,
              relCol0,
              rel.length ?? 1,
              'note',
              colors,
            ),
          );
        }
      } else if (relMsg.length > 0) {
        outLines.push('');
        if (isSass) {
          outLines.push('');
        }
        for (const msgLine of relMsg.split('\n')) {
          outLines.push(msgLine.length > 0 ? `  ${msgLine}` : '  ');
        }
      }
    }
  }

  return outLines.join('\n') + '\n';
}

/**
 * Formats `@ngrs/compiler` diagnostics in 1:1 `@angular/build` / `esbuild.formatMessages` style
 * with `▲ [WARNING]` / `✘ [ERROR]` badges, `[plugin angular-compiler]` / `[plugin angular-sass]`,
 * code frames (`line │ ...` + `╵ ~~~` / `^`), and `relatedInformation` notes.
 *
 * @param {import('@ngrs/compiler').NgrsDiagnostic[]} diagnostics
 * @param {{ rootDir?: string, colors?: boolean }} [opts]
 * @returns {{ warnings: string[], errors: string[], firstError?: import('@ngrs/compiler').NgrsDiagnostic }}
 */
export function formatEsbuildDiagnostics(diagnostics, opts = {}) {
  const rootDir = opts.rootDir || process.cwd();
  const colors = Boolean(opts.colors);
  const warnings = [];
  const errors = [];
  let firstError;

  for (const diag of diagnostics || []) {
    if (diag.code === 5101 || diag.code === 5107) {
      continue;
    }
    if (diag.category === 'error') {
      errors.push(formatSingleEsbuildDiagnostic(diag, 'error', rootDir, colors));
      if (!firstError) {
        firstError = diag;
      }
    } else {
      warnings.push(formatSingleEsbuildDiagnostic(diag, 'warning', rootDir, colors));
    }
  }

  return { warnings, errors, firstError };
}

/**
 * Formats an array of `@ngrs/compiler` diagnostics into human-readable compiler messages.
 *
 * @param {import('@ngrs/compiler').NgrsDiagnostic[]} diagnostics
 * @param {string} [rootDir]
 * @returns {{ warnings: string[], errors: string[], firstError?: import('@ngrs/compiler').NgrsDiagnostic }}
 */
export function formatDiagnostics(diagnostics, rootDir = process.cwd()) {
  const warnings = [];
  const errors = [];
  let firstError;

  for (const diag of diagnostics || []) {
    // Ignore TypeScript 6 config deprecation diagnostics (`baseUrl` TS5101 / TS5107) on standard
    // Angular & Nx `tsconfig.base.json` files authored for TypeScript 5.x.
    if (diag.code === 5101 || diag.code === 5107) {
      continue;
    }
    const codePrefix =
      diag.code < 0 ? `NG${Math.abs(diag.code)}` : diag.code > 0 ? `TS${diag.code}` : 'NGRS';
    let location = '';
    if (diag.file) {
      const rel = path.isAbsolute(diag.file) ? path.relative(rootDir, diag.file) : diag.file;
      const displayFile = rel.startsWith('..') ? diag.file : rel;
      if (diag.line && diag.column) {
        location = `${toPosixPath(displayFile)}:${diag.line}:${diag.column} - `;
      } else {
        location = `${toPosixPath(displayFile)} - `;
      }
    }
    const formatted = `${location}${diag.category} ${codePrefix}: ${diag.message}`;
    if (diag.category === 'error') {
      errors.push(formatted);
      if (!firstError) {
        firstError = diag;
      }
    } else {
      warnings.push(formatted);
    }
  }

  return { warnings, errors, firstError };
}

/**
 * Creates a native Rolldown plugin for Vite 8+ `optimizeDeps.rolldownOptions.plugins` that runs
 * the native Rust Angular Ivy Linker (`@ngrs/compiler` `needsLinking` + `linkFile`) on partially
 * compiled Angular packages inside `node_modules`.
 *
 * @param {import('./index.js').AngularLinkerOptions} [options]
 */
export function createRolldownLinkerPlugin(options = {}) {
  const sourceMapping = options.sourceMapping ?? false;
  const linkerJitMode = options.linkerJitMode ?? false;
  const unknownDeclarationVersionHandling =
    options.unknownDeclarationVersionHandling ?? 'ignore';
  const enableCssVarNamespacing = options.enableCssVarNamespacing;
  const cacheDir = options.cacheDir ?? '';
  const useAsyncRayon = Boolean(options.async) && typeof linkFileAsyncFn === 'function';
  const linkedJsRealDirs = Array.isArray(options.linkedJsRealDirs) ? options.linkedJsRealDirs : [];

  const syncTransform = (code, id) => {
    if (!id || id.startsWith('\0')) {
      return null;
    }
    const cleanId = stripQueryAndHash(id);
    const normalizedPath = toPosixPath(cleanId);
    if (!JS_MODULE_RE.test(normalizedPath)) {
      return null;
    }
    if (!needsLinking(cleanId, code) && !code.includes('\\u0275')) {
      return null;
    }
    const linkOpts = {
      sourceMapping,
      linkerJitMode,
      unknownDeclarationVersionHandling,
      optimizeForBundling: false,
      enableCssVarNamespacing,
    };
    const isNodeModules =
      normalizedPath.includes('/node_modules/') ||
      isInsideRealDirPrefixes(normalizedPath, linkedJsRealDirs);
    const cacheKey = isNodeModules && cacheDir ? computeLinkerCacheKey(code, linkOpts) : '';
    if (cacheKey) {
      const cached = readLinkerCacheSync(cacheDir, cacheKey, sourceMapping);
      if (cached) {
        let map = null;
        if (sourceMapping && cached.sourceMap) {
          try {
            map = JSON.parse(cached.sourceMap);
          } catch {
            map = null;
          }
        }
        return { code: cached.code, map };
      }
    }
    const linked = linkFile(cleanId, code, {
      sourceMapping,
      linkerJitMode,
      unknownDeclarationVersionHandling,
      ...(enableCssVarNamespacing !== undefined ? { enableCssVarNamespacing } : {}),
    });
    if (!linked.linked) {
      return null;
    }
    if (cacheKey && (!linked.diagnostics || linked.diagnostics.length === 0)) {
      flushLinkerCacheWrites(cacheDir, [
        {
          key: cacheKey,
          entry: {
            code: linked.code,
            sourceMap: sourceMapping ? (linked.sourceMap ?? null) : null,
          },
          sourceMapping,
        },
      ]);
    }
    let map = null;
    if (sourceMapping && linked.sourceMap) {
      try {
        map = JSON.parse(linked.sourceMap);
      } catch {
        map = null;
      }
    }
    return {
      code: linked.code,
      map,
    };
  };

  if (!useAsyncRayon) {
    return {
      name: 'ngrs:rolldown-ivy-linker',
      version: `${LINKER_CACHE_FORMAT_VERSION}:${enableCssVarNamespacing ? 1 : 0}`,
      transform: syncTransform,
    };
  }

  return {
    name: 'ngrs:rolldown-ivy-linker',
    version: `${LINKER_CACHE_FORMAT_VERSION}:${enableCssVarNamespacing ? 1 : 0}`,
    transform: {
      filter: {
        id: /\.[cm]?js(?:$|\?)/,
        code: /(?:ngDeclare|\\u0275)/,
      },
      async handler(code, id) {
        if (!id || id.startsWith('\0')) {
          return null;
        }
        const cleanId = stripQueryAndHash(id);
        const normalizedPath = toPosixPath(cleanId);
        if (!JS_MODULE_RE.test(normalizedPath)) {
          return null;
        }
        if (!needsLinking(cleanId, code) && !code.includes('\\u0275')) {
          return null;
        }
        const linkOpts = {
          sourceMapping,
          linkerJitMode,
          unknownDeclarationVersionHandling,
          optimizeForBundling: false,
          enableCssVarNamespacing,
        };
        const isNodeModules =
          normalizedPath.includes('/node_modules/') ||
          isInsideRealDirPrefixes(normalizedPath, linkedJsRealDirs);
        const cacheKey = isNodeModules && cacheDir ? computeLinkerCacheKey(code, linkOpts) : '';
        if (cacheKey) {
          const cached = await readLinkerCache(cacheDir, cacheKey, sourceMapping);
          if (cached) {
            let map = null;
            if (sourceMapping && cached.sourceMap) {
              try {
                map = JSON.parse(cached.sourceMap);
              } catch {
                map = null;
              }
            }
            return { code: cached.code, map };
          }
        }
        const linked = await linkFileAsyncFn(cleanId, code, linkOpts);
        if (!linked.linked) {
          return null;
        }
        if (cacheKey && (!linked.diagnostics || linked.diagnostics.length === 0)) {
          const entry = {
            code: linked.code,
            sourceMap: sourceMapping ? (linked.sourceMap ?? null) : null,
          };
          linkerMemoryCache.set(cacheKey, entry);
          flushLinkerCacheWrites(cacheDir, [{ key: cacheKey, entry, sourceMapping }]);
        }
        let map = null;
        if (sourceMapping && linked.sourceMap) {
          try {
            map = JSON.parse(linked.sourceMap);
          } catch {
            map = null;
          }
        }
        return {
          code: linked.code,
          map,
        };
      },
    },
  };
}

/**
 * Creates a legacy esbuild plugin for Vite 6/7 `optimizeDeps.esbuildOptions.plugins` fallback that
 * runs the native Rust Angular Ivy Linker (`@ngrs/compiler` `needsLinking` + `linkFile`) on partially
 * compiled Angular packages inside `node_modules`.
 *
 * @param {import('./index.js').AngularLinkerOptions} [options]
 */
export function createEsbuildLinkerPlugin(options = {}) {
  const sourceMapping = options.sourceMapping ?? false;
  const linkerJitMode = options.linkerJitMode ?? false;
  const unknownDeclarationVersionHandling =
    options.unknownDeclarationVersionHandling ?? 'ignore';
  const enableCssVarNamespacing = options.enableCssVarNamespacing;
  const cacheDir = options.cacheDir ?? '';

  return {
    name: 'ngrs-esbuild-ivy-linker',
    version: `${COMPILER_CACHE_VERSION}:${enableCssVarNamespacing ? 1 : 0}`,
    setup(build) {
      build.onLoad({ filter: /\.[cm]?js$/ }, async (args) => {
        const normalizedPath = toPosixPath(args.path);
        if (!normalizedPath.includes('/node_modules/')) {
          return undefined;
        }
        let source;
        try {
          source = await readFile(args.path, 'utf8');
        } catch {
          return undefined;
        }
        if (!needsLinking(args.path, source) && !source.includes('\\u0275')) {
          return undefined;
        }
        const linkOpts = {
          sourceMapping,
          linkerJitMode,
          unknownDeclarationVersionHandling,
          optimizeForBundling: false,
          enableCssVarNamespacing,
        };
        const cacheKey = cacheDir ? computeLinkerCacheKey(source, linkOpts) : '';
        if (cacheKey) {
          const cached = await readLinkerCache(cacheDir, cacheKey, sourceMapping);
          if (cached) {
            let contents = cached.code;
            if (sourceMapping && cached.sourceMap) {
              const b64 = Buffer.from(cached.sourceMap, 'utf8').toString('base64');
              contents += `\n//# sourceMappingURL=data:application/json;base64,${b64}\n`;
            }
            return { contents, loader: 'js' };
          }
        }
        const linked = linkFile(args.path, source, {
          sourceMapping,
          linkerJitMode,
          unknownDeclarationVersionHandling,
          ...(enableCssVarNamespacing !== undefined ? { enableCssVarNamespacing } : {}),
        });
        if (!linked.linked) {
          return undefined;
        }
        if (cacheKey && (!linked.diagnostics || linked.diagnostics.length === 0)) {
          flushLinkerCacheWrites(cacheDir, [
            {
              key: cacheKey,
              entry: {
                code: linked.code,
                sourceMap: sourceMapping ? (linked.sourceMap ?? null) : null,
              },
              sourceMapping,
            },
          ]);
        }
        let contents = linked.code;
        if (sourceMapping && linked.sourceMap) {
          const b64 = Buffer.from(linked.sourceMap, 'utf8').toString('base64');
          contents += `\n//# sourceMappingURL=data:application/json;base64,${b64}\n`;
        }
        return {
          contents,
          loader: 'js',
        };
      });
    },
  };
}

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
  let resolvedConfig;
  let workspaceRoot = options.workspaceRoot ? path.resolve(options.workspaceRoot) : process.cwd();
  let tsconfigPath = '';
  let compiler = null;
  let enableHmr = true;
  let enableSourceMap = true;
  let activeIsRolldown = options.useRolldown ?? isRolldownVite;
  let includePaths = [];
  let normalizedReplacements = [];
  /** @type {Map<string, { code: string, map: object | null } | null>} */
  const coverageFallbackCache = new Map();
  let tsconfigPathMappings = [];
  /** @type {Set<string>} */
  let tsconfigExactPatterns = new Set();
  /** @type {string[]} */
  let tsconfigWildcardPrefixes = [];
  /** @type {Map<string, string | null>} */
  const tsconfigResolveCache = new Map();

  function refreshTsconfigMappings(cfgPath) {
    tsconfigPathMappings = loadTsconfigPathMappings(cfgPath);
    tsconfigResolveCache.clear();
    tsconfigExactPatterns = new Set();
    const prefixes = new Set();
    for (const m of tsconfigPathMappings) {
      if (m.hasWildcard) {
        prefixes.add(m.prefix);
      } else {
        tsconfigExactPatterns.add(m.pattern);
      }
    }
    tsconfigWildcardPrefixes = [...prefixes];
  }

  /** @type {Map<string, Set<string>>} partialPath -> Set<componentScssPath> */
  const partialToComponentStyles = new Map();
  /** @type {Map<string, Set<string>>} componentScssPath -> Set<partialPath> */
  const componentStyleToPartials = new Map();
  /** @type {Map<string, import('@ngrs/compiler').NgrsDiagnostic[]>} normStylePath -> JS Sass warnings */
  const jsFallbackSassWarnings = new Map();
  let hadDevServerErrorOverlay = false;
  const compiledComponentStyleCss = new Map();
  const compiledComponentStyleSet = new Set();
  /** @type {Map<string, string>} encodedHmrId -> active HMR update ESM module */
  const activeHmrUpdates = new Map();
  /** @type {Map<string, { hash: string, mtimeMs: number, size: number }>} normalizedAbsFilePath -> last compiled disk snapshot */
  const fileContentSnapshots = new Map();

  const initialIsTestMode = Boolean(options.test || process.env.VITEST);
  const initialTsconfigCandidate = resolveDefaultTsconfig(
    workspaceRoot,
    options.tsconfig,
    initialIsTestMode,
  );
  const initialMappings = options._skipBuildTransform
    ? loadTsconfigPathMappings(initialTsconfigCandidate)
    : null;
  const initialSkipResolveId =
    Boolean(options._skipBuildTransform) && initialMappings !== null && initialMappings.length === 0;

  /** @type {Set<string>} clean paths already served via `load` during one-shot build */
  const servedViaLoad = new Set();
  let compilerReadyPromise = null;
  let pendingPrewarmedCompilerPromise = options._prewarmedCompilerPromise ?? null;
  let pendingDeferredTypecheck = false;
  let pendingHandledComponentHtmlCount = 0;
  let hasSeenHotUpdate = false;
  let compilerOpenStartMs = 0;
  let compilerMutex = Promise.resolve();

  function withCompilerLock(fn) {
    const next = compilerMutex.then(fn, fn);
    compilerMutex = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  }

  function resolveWorkspaceFileCandidates(rawFilePath) {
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
      const realRoot = realpathNative(workspaceRoot);
      if (realRoot !== workspaceRoot) {
        if (realAbs.startsWith(realRoot + path.sep)) {
          pushUnique(path.join(workspaceRoot, realAbs.slice(realRoot.length)));
        } else if (abs.startsWith(workspaceRoot + path.sep)) {
          pushUnique(path.join(realRoot, abs.slice(workspaceRoot.length)));
        }
      }
    } catch {
      // Ignore missing realpath
    }
    return out;
  }

  function isOneShotBuild() {
    return resolvedConfig?.command === 'build' && !resolvedConfig?.build?.watch;
  }

  function isTestEnvironment() {
    return Boolean(
      options.test || process.env.VITEST || resolvedConfig?.mode === 'test' || resolvedConfig?.test,
    );
  }

  function isOneShotTestRun() {
    return isTestEnvironment() && resolvedConfig?.test?.watch === false;
  }

  function isOneShotExecution() {
    return isOneShotBuild() || isOneShotTestRun();
  }

  function readDiskTextSafe(absPath) {
    try {
      return fs.readFileSync(absPath, 'utf8');
    } catch {
      return null;
    }
  }

  // Snapshots store `{ hash, mtimeMs, size }` (not the full file text) so large workspaces with
  // thousands of `.ts`/`.html`/`.scss` files neither retain a second copy of every source in V8
  // nor re-read untouched files on initial browser `transform()` bursts when `mtimeMs` matches.
  function hashSnapshotText(text) {
    return crypto.createHash('sha1').update(text).digest('base64');
  }

  function recordSnapshot(absPath, onlyIfMissing = false) {
    const norm = toPosixPath(path.resolve(workspaceRoot, absPath));
    if (onlyIfMissing && fileContentSnapshots.has(norm)) {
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
      fileContentSnapshots.set(norm, snap);
      try {
        const realNorm = toPosixPath(fs.realpathSync(norm));
        if (realNorm !== norm) {
          fileContentSnapshots.set(realNorm, snap);
        }
        const nativeNorm = toPosixPath(realpathNative(norm));
        if (nativeNorm !== norm && nativeNorm !== realNorm) {
          fileContentSnapshots.set(nativeNorm, snap);
        }
      } catch {
        // Ignore missing realpath
      }
    }
  }

  function hasSnapshotFileChanged(normPath) {
    const snap = fileContentSnapshots.get(normPath);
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
  }

  function collectChangedDepsOnDisk(tsAbsPath) {
    if (!compiler) {
      return { changedTs: false, changedResources: [] };
    }
    const normTs = toPosixPath(path.resolve(workspaceRoot, tsAbsPath));
    const changedTs = hasSnapshotFileChanged(normTs);

    const changedResources = [];
    const deps = compiler.getResourceDependencies(tsAbsPath) || [];
    for (const dep of deps) {
      const normDep = toPosixPath(path.resolve(workspaceRoot, dep));
      if (hasSnapshotFileChanged(normDep)) {
        changedResources.push(normDep);
        continue;
      }
      const partials = componentStyleToPartials.get(normDep);
      if (partials) {
        for (const p of partials) {
          if (hasSnapshotFileChanged(p)) {
            changedResources.push(normDep);
            break;
          }
        }
      }
    }
    return { changedTs, changedResources };
  }

  async function syncOnDiskChangesForTs(tsAbsPath, server) {
    return withCompilerLock(async () => {
      const { changedTs, changedResources } = collectChangedDepsOnDisk(tsAbsPath);
      if (!changedTs && changedResources.length === 0) {
        return false;
      }

      const scssTargets = changedResources.filter((r) => SASS_FILE_RE.test(r));
      if (scssTargets.length > 0) {
        const overrides = await preprocessComponentStyles(scssTargets);
        if (overrides.length > 0) {
          compiler.setResourceOverrides(overrides);
        }
      }

      const rebuildTargets = [...(changedTs ? [tsAbsPath] : []), ...changedResources];
      const rebuildResult = compiler.rebuild(rebuildTargets);
      surfaceDiagnostics(rebuildResult.diagnostics, null, server);

      recordSnapshot(tsAbsPath);
      for (const r of changedResources) {
        recordSnapshot(r);
        const partials = componentStyleToPartials.get(r);
        if (partials) {
          for (const p of partials) {
            recordSnapshot(p);
          }
        }
      }

      for (const hmrId of compiler.getHmrIdsForFile(tsAbsPath)) {
        const updateCode = compiler.getHmrUpdateModule(hmrId);
        if (updateCode) {
          activeHmrUpdates.set(hmrId, updateCode);
        }
      }

      if (server) {
        invalidateOwnerModules(server, [tsAbsPath]);
      }
      return true;
    });
  }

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

  async function preprocessComponentStyles(stylePaths) {
    const scssPaths = stylePaths.filter((p) => SASS_FILE_RE.test(p));
    if (scssPaths.length === 0) {
      return [];
    }

    const overrides = [];
    for (const rawStylePath of scssPaths) {
      const absStylePath = path.resolve(workspaceRoot, rawStylePath);
      if (!fs.existsSync(absStylePath)) {
        continue;
      }
      const normStylePath = toPosixPath(absStylePath);

      // Clear previous partial reverse-edges for this component stylesheet
      const prevPartials = componentStyleToPartials.get(normStylePath);
      if (prevPartials) {
        for (const p of prevPartials) {
          partialToComponentStyles.get(p)?.delete(normStylePath);
        }
      }

      const { css, loadedFiles, warnings: styleWarnings } = await compileSassResource(
        absStylePath,
        includePaths,
        options.stylePreprocessorOptions?.sass,
        workspaceRoot,
      );
      if (Array.isArray(styleWarnings) && styleWarnings.length > 0) {
        jsFallbackSassWarnings.set(normStylePath, styleWarnings);
      } else {
        jsFallbackSassWarnings.delete(normStylePath);
      }

      const nextPartials = new Set();
      for (const loaded of loadedFiles) {
        if (loaded !== normStylePath) {
          nextPartials.add(loaded);
          recordSnapshot(loaded);
          let dependents = partialToComponentStyles.get(loaded);
          if (!dependents) {
            dependents = new Set();
            partialToComponentStyles.set(loaded, dependents);
          }
          dependents.add(normStylePath);
        }
      }
      componentStyleToPartials.set(normStylePath, nextPartials);
      compiledComponentStyleSet.add(normStylePath);
      if (typeof options.onComponentStylesCollected === 'function') {
        compiledComponentStyleCss.set(normStylePath, css);
      }
      recordSnapshot(normStylePath);
      overrides.push({ path: absStylePath, content: css });
    }

    return overrides;
  }

  function collectComponentStylesForBudgets() {
    if (typeof options.onComponentStylesCollected !== 'function' || !compiler) {
      return;
    }
    const collected = [];
    for (const resPath of compiler.getAllResources()) {
      if (!/\.(?:css|scss|sass|less)$/i.test(resPath)) {
        continue;
      }
      const absRes = path.resolve(workspaceRoot, resPath);
      const norm = toPosixPath(absRes);
      const cssText =
        compiledComponentStyleCss.get(norm) ?? compiler.getCompiledStyleCss?.(absRes) ?? undefined;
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
        collected.push({
          file: norm,
          css: '',
          size,
        });
      }
    }
    options.onComponentStylesCollected(collected);
  }

  function mergeWithJsSassWarnings(diagnostics) {
    if (jsFallbackSassWarnings.size === 0) {
      return diagnostics || [];
    }
    const extra = [];
    for (const list of jsFallbackSassWarnings.values()) {
      extra.push(...list);
    }
    return [...(diagnostics || []), ...extra];
  }

  function surfaceDiagnostics(rawDiagnostics, pluginContext, viteServer) {
    const diagnostics = mergeWithJsSassWarnings(rawDiagnostics);
    options.onDiagnostics?.(diagnostics);
    const { warnings, errors, firstError } = formatEsbuildDiagnostics(diagnostics, {
      rootDir: workspaceRoot,
      colors: false,
    });
    const logger = resolvedConfig?.logger ?? console;
    const suppressLog = Boolean(options.suppressViteDiagnosticsLog);

    if (!suppressLog && warnings.length > 0) {
      logger.warn(warnings.join('\n'));
    }

    if (errors.length > 0) {
      const combined = errors.join('\n');
      if (resolvedConfig?.command === 'build' && !options.ignoreDiagnostics && pluginContext) {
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
          hadDevServerErrorOverlay = true;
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
    } else if (hadDevServerErrorOverlay && viteServer?.ws) {
      hadDevServerErrorOverlay = false;
      viteServer.ws.send({
        type: 'update',
        updates: [],
      });
    }
    return { warnings, errors };
  }

  function invalidateOwnerModules(server, ownerFiles) {
    const invalidated = [];
    const seen = new Set();

    // Invalidate across both Vite's top-level moduleGraph and Vite 8 per-environment moduleGraphs
    const graphs = [];
    if (server?.moduleGraph) {
      graphs.push(server.moduleGraph);
    }
    if (server?.environments && typeof server.environments === 'object') {
      for (const env of Object.values(server.environments)) {
        if (env?.moduleGraph && !graphs.includes(env.moduleGraph)) {
          graphs.push(env.moduleGraph);
        }
      }
    }

    for (const owner of ownerFiles) {
      const candidateSet = new Set([owner, toPosixPath(owner)]);
      try {
        const realOwner = fs.realpathSync(owner);
        candidateSet.add(realOwner);
        candidateSet.add(toPosixPath(realOwner));
        const nativeOwner = realpathNative(owner);
        candidateSet.add(nativeOwner);
        candidateSet.add(toPosixPath(nativeOwner));
      } catch {
        // Ignore missing realpath
      }
      for (const graph of graphs) {
        for (const cand of candidateSet) {
          const mods = graph.getModulesByFile(cand);
          if (!mods) continue;
          for (const mod of mods) {
            if (!seen.has(mod)) {
              seen.add(mod);
              graph.invalidateModule(mod);
              if (graph === server.moduleGraph) {
                invalidated.push(mod);
              }
            }
          }
        }
      }
    }
    return invalidated;
  }

  function resolveRequestToProjectTsFile(rawUrl) {
    const parsed = new URL(rawUrl, 'http://localhost');
    let pathname = decodeURIComponent(parsed.pathname);
    const base = resolvedConfig?.base || '/';
    if (base !== '/' && pathname.startsWith(base)) {
      pathname = '/' + pathname.slice(base.length).replace(/^\/+/, '');
    }
    if (pathname.startsWith('/@fs/')) {
      const fsPath = pathname.slice('/@fs'.length);
      return fs.existsSync(fsPath) ? fsPath : fsPath.replace(/^\/([A-Za-z]:\/)/, '$1');
    }
    if (!pathname.startsWith('/') || pathname.startsWith('/@') || pathname.includes('/node_modules/')) {
      return null;
    }
    return path.resolve(workspaceRoot, pathname.slice(1));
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
        activeIsRolldown = Boolean(this.meta.rolldownVersion);
      }
      const rootDir = path.resolve(
        options.workspaceRoot || userConfig.root || process.cwd(),
      );
      const resolvedIncPaths = resolveIncludePaths(rootDir);
      const resolvedReplacements = resolveFileReplacements(rootDir);
      const linkedPkgs = discoverLocalLinkedPackages([rootDir, process.cwd()]);

      /** @type {import('vite').UserConfig} */
      const patch = {};

      const aliases = [
        ...resolvedReplacements.map((r) => ({
          find: r.replace,
          replacement: r.with,
        })),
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
            scss: {
              loadPaths: resolvedIncPaths,
            },
            sass: {
              loadPaths: resolvedIncPaths,
            },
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
          } catch {
            // Ignore missing realpath
          }
          try {
            if (typeof fs.realpathSync.native === 'function') {
              allowDirs.add(fs.realpathSync.native(d));
            }
          } catch {
            // Ignore missing native realpath
          }
        }
        const existingHotUpdateEnvs = userConfig?.server?.hotUpdateEnvironments;
        patch.server = {
          fs: {
            allow: [...allowDirs],
          },
          ...(supportsEnvironmentHotUpdate
            ? {
                async hotUpdateEnvironments(srv, hmr) {
                  if (pendingHandledComponentHtmlCount > 0) {
                    pendingHandledComponentHtmlCount--;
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
      }

      return patch;
    },

    configResolved(config) {
      resolvedConfig = config;
      workspaceRoot = path.resolve(options.workspaceRoot || config.root || process.cwd());
      const isTestMode = Boolean(
        options.test || process.env.VITEST || config.mode === 'test' || config.test,
      );
      tsconfigPath = resolveDefaultTsconfig(workspaceRoot, options.tsconfig, isTestMode);
      if (initialMappings !== null && tsconfigPath === initialTsconfigCandidate) {
        tsconfigPathMappings = initialMappings;
        tsconfigResolveCache.clear();
        tsconfigExactPatterns = new Set();
        const prefixes = new Set();
        for (const m of tsconfigPathMappings) {
          if (m.hasWildcard) {
            prefixes.add(m.prefix);
          } else {
            tsconfigExactPatterns.add(m.pattern);
          }
        }
        tsconfigWildcardPrefixes = [...prefixes];
      } else {
        refreshTsconfigMappings(tsconfigPath);
      }
      includePaths = resolveIncludePaths(workspaceRoot, config);
      normalizedReplacements = resolveFileReplacements(workspaceRoot);
      enableHmr = isTestMode
        ? false
        : (options.hmr ?? (config.command === 'serve' && config.server?.hmr !== false));
      enableSourceMap =
        options.sourceMap ??
        (config.command === 'serve' || isTestMode ? true : Boolean(config.build?.sourcemap));

      installNativeViteSassInterceptor(config, () => ({
        workspaceRoot,
        includePaths,
        ngSassOptions: options.stylePreprocessorOptions?.sass,
      }));
    },

    configureServer(server) {
      // Pre-transform middleware: serves `/@ng/component` HMR updates and ensures immediate
      // incremental rebuild + cache invalidation if a component's `.html`/`.scss`/`.css`/`.ts`
      // was just modified on disk before OS file-watcher events fire.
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
            activeHmrUpdates.get(encoded) ??
            activeHmrUpdates.get(compId) ??
            'export default null;\n';
          res.statusCode = 200;
          res.setHeader('Content-Type', 'text/javascript; charset=utf-8');
          res.setHeader('Cache-Control', 'no-cache');
          res.end(code);
          return;
        }

        if (compiler && (req.method === 'GET' || req.method === 'HEAD')) {
          const candidateTs = resolveRequestToProjectTsFile(req.url);
          if (
            candidateTs &&
            TS_FILE_RE.test(candidateTs) &&
            !DTS_FILE_RE.test(candidateTs) &&
            fs.existsSync(candidateTs)
          ) {
            try {
              await syncOnDiskChangesForTs(candidateTs, server);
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
        activeIsRolldown = Boolean(this.meta.rolldownVersion);
      }
      activeHmrUpdates.clear();
      coverageFallbackCache.clear();
      partialToComponentStyles.clear();
      componentStyleToPartials.clear();
      compiledComponentStyleCss.clear();
      compiledComponentStyleSet.clear();
      jsFallbackSassWarnings.clear();
      hadDevServerErrorOverlay = false;
      fileContentSnapshots.clear();
      servedViaLoad.clear();
      compiler = null;
      compilerReadyPromise = null;
      pendingDeferredTypecheck = false;
      pendingHandledComponentHtmlCount = 0;
      hasSeenHotUpdate = false;

      const pluginCtx = this;
      const oneShot = isOneShotBuild();
      const oneShotExec = isOneShotExecution();
      const isTestMode = isTestEnvironment();
      const modeName = options.compilationMode ?? 'full';
      const isProdOptimized = oneShot && !isTestMode && resolvedConfig?.define?.ngDevMode === 'false';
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
        workspaceRoot,
        fileReplacements: normalizedReplacements,
        hmr: enableHmr,
        sourceMap: enableSourceMap,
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
        oneShot: oneShotExec && !isTestMode,
        trackResources: !oneShotExec || needCollectedComponentStyles || hasCustomJsSass,
        inlineStyleLanguage: options.inlineStyleLanguage,
        styleIncludePaths: includePaths,
        disableNativeExternalSass: hasCustomJsSass,
        emitOnError: !oneShotExec,
        ...(silenceSassDeprecations ? { silenceSassDeprecations } : {}),
        ...(options.enableCssVarNamespacing !== undefined
          ? { enableCssVarNamespacing: options.enableCssVarNamespacing }
          : {}),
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

      compilerOpenStartMs = Date.now();
      const prewarmed = pendingPrewarmedCompilerPromise;
      pendingPrewarmedCompilerPromise = null;
      const openPromise =
        prewarmed ??
        (typeof NgrsProgram.openAsync === 'function'
          ? NgrsProgram.openAsync(tsconfigPath, programOptions)
          : Promise.resolve().then(() => NgrsProgram.open(tsconfigPath, programOptions)));

      compilerReadyPromise = (async () => {
        const opened = await openPromise;
        const fallbackScss = canUseNativeExternalSass
          ? opened.getUncompiledExternalSassFiles()
          : [];
        const needAllResources =
          !oneShotExec || needCollectedComponentStyles || !canUseNativeExternalSass;
        const allResources = needAllResources ? opened.getAllResources() : [];

        if (!oneShotExec) {
          recordSnapshot(tsconfigPath);
          recordSnapshot(path.join(workspaceRoot, 'tsconfig.json'), true);
          for (const res of allResources) {
            recordSnapshot(res, true);
          }
          const emittedSourcePaths =
            typeof opened.getEmittedSourcePaths === 'function'
              ? opened.getEmittedSourcePaths()
              : (opened.getAllEmittedFiles?.() || []).map((em) => em?.path).filter(Boolean);
          for (const emPath of emittedSourcePaths) {
            recordSnapshot(emPath, true);
            const candidateTs = emPath.replace(/\.(?:m?js|cjs)$/i, '.ts');
            if (candidateTs !== emPath) {
              recordSnapshot(candidateTs, true);
            }
          }
        }

        if (canUseNativeExternalSass) {
          if (!oneShotExec || needCollectedComponentStyles) {
            const fallbackNormSet = new Set(
              fallbackScss.map((f) => toPosixPath(path.resolve(workspaceRoot, f))),
            );
            for (const rawRes of allResources) {
              if (!SASS_FILE_RE.test(rawRes)) continue;
              const absRes = path.resolve(workspaceRoot, rawRes);
              const normStylePath = toPosixPath(absRes);
              if (!fallbackNormSet.has(normStylePath)) {
                compiledComponentStyleSet.add(normStylePath);
              }
              if (needCollectedComponentStyles) {
                const compiledCss = opened.getCompiledStyleCss(absRes);
                if (compiledCss !== null && compiledCss !== undefined) {
                  compiledComponentStyleCss.set(normStylePath, compiledCss);
                }
              }
              if (!oneShotExec) {
                const partials = opened.getSassPartialsForStyle(absRes) || [];
                const nextPartials = new Set();
                for (const loaded of partials) {
                  const normLoaded = toPosixPath(loaded);
                  if (normLoaded !== normStylePath) {
                    nextPartials.add(normLoaded);
                    recordSnapshot(normLoaded, true);
                    let dependents = partialToComponentStyles.get(normLoaded);
                    if (!dependents) {
                      dependents = new Set();
                      partialToComponentStyles.set(normLoaded, dependents);
                    }
                    dependents.add(normStylePath);
                  }
                }
                componentStyleToPartials.set(normStylePath, nextPartials);
              }
            }
          }

          if (fallbackScss.length > 0) {
            const sassOverrides = await preprocessComponentStyles(fallbackScss);
            if (sassOverrides.length > 0) {
              opened.setResourceOverrides(sassOverrides);
              opened.rebuild(sassOverrides.map((o) => o.path));
            }
          }
        } else {
          const sassOverrides = await preprocessComponentStyles(allResources);
          if (sassOverrides.length > 0) {
            opened.setResourceOverrides(sassOverrides);
            opened.rebuild(sassOverrides.map((o) => o.path));
          }
        }

        compiler = opened;
        if (needCollectedComponentStyles) {
          collectComponentStylesForBudgets();
        }
        if (useDeferredTypecheck) {
          const hasWarmLinkerCache = Boolean(
            options.linkerCache !== false &&
              fs.existsSync(path.join(workspaceRoot, '.angular', 'cache', 'ngrs-cache.bin')),
          );
          if (!oneShot || isTestMode || hasWarmLinkerCache) {
            opened.startDeferredTypecheck();
          }
          pendingDeferredTypecheck = true;
          options.onDeferredTypecheckReady?.(async () => {
            if (!compiler || !pendingDeferredTypecheck) {
              return { warnings: [], errors: [] };
            }
            pendingDeferredTypecheck = false;
            const diags = await compiler.finishDeferredTypecheckAsync();
            return surfaceDiagnostics(diags, null, null);
          });
        } else {
          surfaceDiagnostics(opened.getDiagnostics(), pluginCtx, null);
        }
        options.onCompilerReady?.(opened);
        return opened;
      })();

      if (options._deferCompilerOpen && oneShotExec && !isTestMode) {
        compilerReadyPromise.catch(() => {});
        return;
      }
      await compilerReadyPromise;
    },

    renderStart() {
      if (compiler && pendingDeferredTypecheck) {
        compiler.startDeferredTypecheck();
      }
    },

    async generateBundle() {
      if (!compiler && compilerReadyPromise) {
        await compilerReadyPromise;
      }
      if (compiler && pendingDeferredTypecheck) {
        pendingDeferredTypecheck = false;
        const diags = await compiler.finishDeferredTypecheckAsync();
        surfaceDiagnostics(diags, this, null);
      }
    },

    async buildEnd(err) {
      if (!compiler && compilerReadyPromise) {
        if (err) {
          await compilerReadyPromise.catch(() => {});
        } else {
          await compilerReadyPromise;
        }
      }
      if (compiler && pendingDeferredTypecheck) {
        if (err) {
          pendingDeferredTypecheck = false;
          await compiler.finishDeferredTypecheckAsync().catch(() => {});
        } else if (isOneShotTestRun()) {
          pendingDeferredTypecheck = false;
          const diags = await compiler.finishDeferredTypecheckAsync();
          surfaceDiagnostics(diags, this, null);
        }
      }
    },

    ...(initialSkipResolveId
      ? {}
      : {
          resolveId: {
            filter: {
              id: {
                exclude: /^(?:\.\.?\/|\/|\0)/,
              },
            },
            handler(source) {
              if (
                !tsconfigPathMappings.length ||
                !source ||
                source.startsWith('.') ||
                source.startsWith('/') ||
                source.startsWith('\0')
              ) {
                return null;
              }
              if (tsconfigResolveCache.has(source)) {
                return tsconfigResolveCache.get(source);
              }
              let mayMatch = tsconfigExactPatterns.has(source);
              if (!mayMatch) {
                for (let i = 0; i < tsconfigWildcardPrefixes.length; i++) {
                  if (source.startsWith(tsconfigWildcardPrefixes[i])) {
                    mayMatch = true;
                    break;
                  }
                }
              }
              if (!mayMatch) {
                tsconfigResolveCache.set(source, null);
                return null;
              }
              const resolved = resolveViaTsconfigPaths(source, tsconfigPathMappings);
              tsconfigResolveCache.set(source, resolved);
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
        if ((!compiler && !compilerReadyPromise) || !isOneShotExecution() || id.startsWith('\0')) {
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
        const testFallback = isTestEnvironment() ? coverageFallbackCache : null;
        if (compiler) {
          const out = loadEmittedModuleFromCompiler(
            compiler,
            cleanId,
            enableSourceMap,
            testFallback,
            includePaths,
          );
          if (!out) {
            return null;
          }
          servedViaLoad.add(cleanId);
          return activeIsRolldown ? { ...out, moduleType: 'js' } : out;
        }
        return compilerReadyPromise.then((readyCompiler) => {
          const out = loadEmittedModuleFromCompiler(
            readyCompiler,
            cleanId,
            enableSourceMap,
            testFallback,
            includePaths,
          );
          if (!out) {
            return null;
          }
          servedViaLoad.add(cleanId);
          return activeIsRolldown ? { ...out, moduleType: 'js' } : out;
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
            async handler(_code, id) {
              if ((!compiler && !compilerReadyPromise) || id.startsWith('\0')) {
                return null;
              }
              const query = getQueryString(id);
              if (query && VITE_SPECIAL_QUERY_RE.test(query)) {
                return null;
              }
              const cleanId = stripQueryAndHash(id);
              if (servedViaLoad.has(cleanId)) {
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

              const activeCompiler = compiler || (await compilerReadyPromise);
              if (!activeCompiler) {
                return null;
              }

              if (resolvedConfig?.command === 'serve' && (!isTestEnvironment() || hasSeenHotUpdate)) {
                await syncOnDiskChangesForTs(cleanId, null);
              }

              const modOut = loadEmittedModuleFromCompiler(
                activeCompiler,
                cleanId,
                enableSourceMap,
                isTestEnvironment() ? coverageFallbackCache : null,
                includePaths,
              );
              if (!modOut) {
                return null;
              }

              if (!isOneShotExecution()) {
                recordSnapshot(cleanId, true);
                const resourceDeps = activeCompiler.getResourceDependencies(cleanId);
                for (const dep of resourceDeps) {
                  recordSnapshot(dep, true);
                  this.addWatchFile(dep);
                  const normDep = toPosixPath(path.resolve(workspaceRoot, dep));
                  const partials = componentStyleToPartials.get(normDep);
                  if (partials) {
                    for (const partialPath of partials) {
                      recordSnapshot(partialPath, true);
                      this.addWatchFile(partialPath);
                    }
                  }
                }
              }

              return activeIsRolldown ? { ...modOut, moduleType: 'js' } : modOut;
            },
          },
        }),

    ...(supportsEnvironmentHotUpdate
      ? {
          async hotUpdate(ctx) {
            if (this.environment && this.environment.name !== 'client') {
              return undefined;
            }
            return processHotUpdate(ctx);
          },
        }
      : {
          async handleHotUpdate(ctx) {
            return processHotUpdate(ctx);
          },
        }),
  };

  async function runWithDevServerRebuild(info, action) {
    if (typeof options.wrapDevServerRebuild === 'function') {
      return options.wrapDevServerRebuild(info, action);
    }
    return action();
  }

  function isUnchangedOrStaleStartupFile(normTarget) {
    const snap = fileContentSnapshots.get(normTarget);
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
    if (compilerOpenStartMs > 0) {
      try {
        if (fs.statSync(normTarget).mtimeMs <= compilerOpenStartMs) {
          recordSnapshot(normTarget);
          return true;
        }
      } catch {
        // Ignore stat race
      }
    }
    return false;
  }

  async function processHotUpdate(ctx) {
    return withCompilerLock(() => processHotUpdateUnlocked(ctx));
  }

  async function processHotUpdateUnlocked(ctx) {
    if (!compiler && compilerReadyPromise) {
      await compilerReadyPromise;
    }
    if (!compiler || ctx.type === 'delete') {
      return undefined;
    }
    hasSeenHotUpdate = true;
    const cleanFile = stripQueryAndHash(ctx.file);
    const candidates = resolveWorkspaceFileCandidates(cleanFile);
    const normFile = toPosixPath(path.resolve(cleanFile));
    if (normFile.includes('/node_modules/') || DTS_FILE_RE.test(normFile)) {
      return undefined;
    }

    const isTsChange = TS_FILE_RE.test(normFile);
    const isResourceChange = RESOURCE_FILE_RE.test(normFile);
    const isTsconfigChange =
      normFile.endsWith('/tsconfig.json') || /tsconfig.*\.json$/i.test(path.basename(normFile));

    if (!isTsChange && !isResourceChange && !isTsconfigChange) {
      return undefined;
    }

    // 1. Handle external component resource (.html / .css / .scss / .sass + SCSS partials)
    if (isResourceChange && !isTsChange) {
      let matchedResourceFile = cleanFile;
      let directOwners = [];
      for (const cand of candidates) {
        const owners = compiler.getAffectedComponentsForResource(cand);
        if (owners.length > 0) {
          directOwners = owners;
          matchedResourceFile = cand;
          break;
        }
      }
      const matchedNormFile = toPosixPath(path.resolve(workspaceRoot, matchedResourceFile));
      const affectedStylePaths = new Set();

      if (SASS_FILE_RE.test(normFile)) {
        if (directOwners.length > 0) {
          affectedStylePaths.add(matchedNormFile);
        }
        for (const cand of candidates) {
          const dependentStyles = partialToComponentStyles.get(toPosixPath(cand));
          if (dependentStyles) {
            for (const depStyle of dependentStyles) {
              affectedStylePaths.add(depStyle);
            }
          }
        }
      }

      const rebuildTargets =
        affectedStylePaths.size > 0
          ? [...affectedStylePaths]
          : directOwners.length > 0
            ? [matchedResourceFile]
            : [];

      if (rebuildTargets.length === 0) {
        // Global stylesheet or unrelated static HTML file
        if (/\.(?:css|scss|sass|less)$/i.test(normFile)) {
          if (isUnchangedOrStaleStartupFile(normFile)) {
            return undefined;
          }
          recordSnapshot(cleanFile);
          const { styleEvent, prepared } = await runWithDevServerRebuild(
            { file: cleanFile, kind: 'style' },
            async () => {
              const styleStart = performance.now();
              const ev = {
                kind: 'style-update',
                file: cleanFile,
                durationMs: 0,
                hasErrors: false,
              };
              const prep = await options.prepareDevServerUpdate?.(ev);
              ev.durationMs = performance.now() - styleStart;
              if (prep && typeof prep === 'object' && 'hasErrors' in prep) {
                ev.hasErrors = Boolean(prep.hasErrors);
              }
              return { styleEvent: ev, prepared: prep };
            },
          );
          await options.onDevServerUpdate?.(styleEvent, prepared);
          if (styleEvent.hasErrors || options.devServerControlsReload) {
            return [];
          }
        }
        return undefined;
      }

      // Preserve only genuine Vite global CSS pipeline modules (e.g. `styles.scss?direct` with
      // `type === 'css'` / `isSelfAccepting`). When a Sass partial (`type === 'asset'`) is shared
      // between BOTH a global stylesheet (`styles.scss?direct`) AND Angular component `.ts` files
      // (`this.addWatchFile`), expand it ONLY to its self-accepting / CSS importers rather than
      // returning the shared `asset` node (whose non-self-accepting `.ts` importers would cause
      // Vite's `propagateUpdate` to trigger a full-page reload!).
      const isStylesheetFile = /\.(?:css|scss|sass|less)$/i.test(normFile);
      const isHtmlTemplateFile = /\.html?$/i.test(normFile);
      const passthroughCssSet = new Set();
      if (isStylesheetFile) {
        for (const m of ctx.modules || []) {
          if (m.type === 'css' || Boolean(m.isSelfAccepting)) {
            passthroughCssSet.add(m);
          } else if (m.type === 'asset' && m.importers) {
            let hasGlobalCssImporter = false;
            for (const imp of m.importers) {
              if (imp.type === 'css' || Boolean(imp.isSelfAccepting)) {
                passthroughCssSet.add(imp);
                hasGlobalCssImporter = true;
              }
            }
            if (hasGlobalCssImporter) {
              try {
                ctx.server?.moduleGraph?.invalidateModule?.(m);
              } catch {
                // Ignore environment-specific ModuleNode mismatch
              }
              try {
                ctx.server?.environments?.client?.moduleGraph?.invalidateModule?.(m);
              } catch {
                // Ignore environment-specific ModuleNode mismatch
              }
            }
          }
        }
      }
      const passthroughCssMods = [...passthroughCssSet];

      // Deduplicate duplicate or buffered OS watcher events (e.g. macOS FSEvents firing for files
      // written right before server startup or for both symlinked `/var/folders/...` and canonical
      // `/private/var/folders/...`) when content on disk is unchanged.
      if (isUnchangedOrStaleStartupFile(matchedNormFile)) {
        if (supportsEnvironmentHotUpdate && isHtmlTemplateFile && passthroughCssMods.length === 0) {
          pendingHandledComponentHtmlCount++;
        }
        return passthroughCssMods;
      }

      const resourceOutcome = await runWithDevServerRebuild(
        { file: matchedResourceFile, kind: 'resource' },
        async () => {
          const resourceRebuildStart = performance.now();
          if (affectedStylePaths.size > 0) {
            try {
              const overrides = await preprocessComponentStyles([...affectedStylePaths]);
              if (overrides.length > 0) {
                compiler.setResourceOverrides(overrides);
              }
            } catch (err) {
              const msg = err instanceof Error ? err.message : String(err);
              return {
                sassErrorMsg: msg,
                durationMs: performance.now() - resourceRebuildStart,
              };
            }
          }

          const rebuildResult = compiler.rebuild(rebuildTargets);
          for (const target of rebuildTargets) {
            recordSnapshot(target);
          }
          recordSnapshot(matchedResourceFile);
          recordSnapshot(cleanFile);

          const allOwners = new Set(directOwners);
          for (const target of rebuildTargets) {
            for (const owner of compiler.getAffectedComponentsForResource(target)) {
              allOwners.add(owner);
            }
          }
          const ownerList = [...allOwners];
          const canSendLiveHmr =
            enableHmr &&
            rebuildResult.exitCode === 0 &&
            ownerList.some((owner) => compiler.getHmrIdsForFile(owner).length > 0);
          const mergedResourceDiags = mergeWithJsSassWarnings(rebuildResult.diagnostics);
          const draftEvent = {
            kind: canSendLiveHmr ? 'component-update' : 'reload',
            file: canSendLiveHmr ? matchedResourceFile : cleanFile,
            durationMs: performance.now() - resourceRebuildStart,
            hasErrors: rebuildResult.exitCode !== 0,
            diagnostics: mergedResourceDiags,
            isStylesheetResource: isStylesheetFile,
            alsoUpdatedGlobalStyles: passthroughCssMods.length > 0,
          };
          const prepared = await options.prepareDevServerUpdate?.(draftEvent);
          draftEvent.durationMs = performance.now() - resourceRebuildStart;
          return {
            rebuildResult,
            ownerList,
            draftEvent,
            prepared,
          };
        },
      );

      if (resourceOutcome.sassErrorMsg) {
        const msg = resourceOutcome.sassErrorMsg;
        if (!options.suppressViteDiagnosticsLog) {
          resolvedConfig?.logger?.error(msg);
        }
        hadDevServerErrorOverlay = true;
        ctx.server.ws.send({
          type: 'error',
          err: { message: msg, stack: '', id: cleanFile, plugin: 'angular-sass' },
        });
        await options.onDevServerUpdate?.({
          kind: 'error',
          file: cleanFile,
          durationMs: resourceOutcome.durationMs,
          hasErrors: true,
          message: msg,
        });
        if (supportsEnvironmentHotUpdate && isHtmlTemplateFile) {
          pendingHandledComponentHtmlCount++;
        }
        return [];
      }

      const { rebuildResult, ownerList, draftEvent, prepared } = resourceOutcome;
      surfaceDiagnostics(rebuildResult.diagnostics, null, ctx.server);
      const invalidatedOwnerMods = invalidateOwnerModules(ctx.server, ownerList);

      if (enableHmr && rebuildResult.exitCode === 0) {
        let sentLiveHmr = false;
        const timestamp = Date.now();
        for (const owner of ownerList) {
          const hmrIds = compiler.getHmrIdsForFile(owner);
          for (const hmrId of hmrIds) {
            const updateCode = compiler.getHmrUpdateModule(hmrId);
            if (updateCode) {
              activeHmrUpdates.set(hmrId, updateCode);
              ctx.server.ws.send({
                type: 'custom',
                event: 'angular:component-update',
                data: { id: hmrId, timestamp },
              });
              sentLiveHmr = true;
            }
          }
        }
        if (sentLiveHmr) {
          await options.onDevServerUpdate?.(draftEvent, prepared);
          if (supportsEnvironmentHotUpdate && isHtmlTemplateFile && passthroughCssMods.length === 0) {
            pendingHandledComponentHtmlCount++;
          }
          return passthroughCssMods;
        }
      }

      const resourceHasErrors = rebuildResult.exitCode !== 0;
      draftEvent.kind = 'reload';
      draftEvent.file = cleanFile;
      draftEvent.hasErrors = resourceHasErrors;
      await options.onDevServerUpdate?.(draftEvent, prepared);

      if (resourceHasErrors) {
        // Keep browser error overlay intact; do not trigger a full-page reload on top of it!
        if (supportsEnvironmentHotUpdate && isHtmlTemplateFile) {
          pendingHandledComponentHtmlCount++;
        }
        return [];
      }

      if (options.devServerControlsReload) {
        if (supportsEnvironmentHotUpdate && isHtmlTemplateFile && passthroughCssMods.length === 0) {
          pendingHandledComponentHtmlCount++;
        }
        return passthroughCssMods;
      }

      if (invalidatedOwnerMods.length > 0) {
        return [...invalidatedOwnerMods, ...passthroughCssMods];
      }
      ctx.server.ws.send({ type: 'full-reload', path: '*' });
      if (supportsEnvironmentHotUpdate && isHtmlTemplateFile) {
        pendingHandledComponentHtmlCount++;
      }
      return [];
    }

    // 2. Handle .ts / fileReplacements / tsconfig.json changes
    const matchedTsFile =
      candidates.find((c) => compiler.getEmittedModule?.(c) || compiler.getEmittedJs?.(c)) ||
      cleanFile;
    const normSnapshotTarget = toPosixPath(
      path.resolve(workspaceRoot, isTsconfigChange ? cleanFile : matchedTsFile),
    );
    if (isUnchangedOrStaleStartupFile(normSnapshotTarget)) {
      return [];
    }

    const { currentDiags, tsEvent, prepared, canSendInlineHmr } = await runWithDevServerRebuild(
      { file: matchedTsFile, kind: isTsconfigChange ? 'tsconfig' : 'ts' },
      async () => {
        if (isTsconfigChange) {
          refreshTsconfigMappings(tsconfigPath);
        }
        const prevJs =
          !isTsconfigChange && enableHmr
            ? (compiler.getEmittedJs?.(matchedTsFile) ??
              compiler.getEmittedModule?.(matchedTsFile)?.code ??
              '')
            : '';
        const prevIds =
          !isTsconfigChange && enableHmr ? compiler.getHmrIdsForFile(matchedTsFile) || [] : [];

        const tsRebuildStart = performance.now();
        compiler.rebuild([matchedTsFile]);
        recordSnapshot(matchedTsFile);
        recordSnapshot(cleanFile);

        // Check if newly added/edited component introduced new .scss resources
        const hasJsCustomSass = Boolean(
          options.stylePreprocessorOptions?.sass?.functions !== undefined ||
            options.stylePreprocessorOptions?.sass?.importers !== undefined,
        );
        const postResources = compiler.getAllResources();
        const uncompiledScss = postResources.filter((r) => {
          if (!SASS_FILE_RE.test(r)) return false;
          const absR = path.resolve(workspaceRoot, r);
          const norm = toPosixPath(absR);
          if (compiledComponentStyleSet.has(norm)) return false;
          if (!hasJsCustomSass && compiler.getCompiledStyleCss?.(absR) != null) {
            compiledComponentStyleSet.add(norm);
            return false;
          }
          return true;
        });
        if (uncompiledScss.length > 0) {
          const extraOverrides = await preprocessComponentStyles(uncompiledScss);
          if (extraOverrides.length > 0) {
            compiler.setResourceOverrides(extraOverrides);
            compiler.rebuild(extraOverrides.map((o) => o.path));
          }
        }

        const diags = compiler.getDiagnostics();
        const mergedTsDiags = mergeWithJsSassWarnings(diags);
        const hasErrors = mergedTsDiags.some((d) => d.category === 'error');
        const nextJs =
          !isTsconfigChange && enableHmr && !hasErrors
            ? (compiler.getEmittedJs?.(matchedTsFile) ??
              compiler.getEmittedModule?.(matchedTsFile)?.code ??
              '')
            : '';
        const nextIds =
          !isTsconfigChange && enableHmr && !hasErrors
            ? compiler.getHmrIdsForFile(matchedTsFile) || []
            : [];
        const inlineHmrOk =
          !isTsconfigChange &&
          enableHmr &&
          !hasErrors &&
          isInlineComponentHmrCompatible(prevJs, nextJs, prevIds, nextIds);

        const ev = {
          kind: inlineHmrOk ? 'component-update' : 'reload',
          file: matchedTsFile,
          durationMs: performance.now() - tsRebuildStart,
          hasErrors,
          diagnostics: mergedTsDiags,
        };
        const prep = await options.prepareDevServerUpdate?.(ev);
        ev.durationMs = performance.now() - tsRebuildStart;
        return {
          currentDiags: diags,
          tsEvent: ev,
          prepared: prep,
          canSendInlineHmr: inlineHmrOk,
        };
      },
    );

    surfaceDiagnostics(currentDiags, null, ctx.server);

    // Refresh HMR cache for modified .ts components if applicable and invalidate Vite moduleGraph
    const changedTsPaths = [matchedTsFile];
    for (const rep of normalizedReplacements) {
      if (candidates.some((c) => toPosixPath(rep.with) === toPosixPath(c))) {
        changedTsPaths.push(rep.replace);
      }
    }
    const timestamp = Date.now();
    let sentInlineLiveHmr = false;
    for (const tsPath of changedTsPaths) {
      for (const hmrId of compiler.getHmrIdsForFile(tsPath)) {
        const updateCode = compiler.getHmrUpdateModule(hmrId);
        if (updateCode) {
          activeHmrUpdates.set(hmrId, updateCode);
          if (canSendInlineHmr) {
            ctx.server.ws.send({
              type: 'custom',
              event: 'angular:component-update',
              data: { id: hmrId, timestamp },
            });
            sentInlineLiveHmr = true;
          }
        }
      }
    }

    const invalidated = invalidateOwnerModules(ctx.server, changedTsPaths);
    if (canSendInlineHmr && sentInlineLiveHmr) {
      await options.onDevServerUpdate?.(tsEvent, prepared);
      return [];
    }
    tsEvent.kind = 'reload';
    await options.onDevServerUpdate?.(tsEvent, prepared);

    if (tsEvent.hasErrors) {
      return [];
    }
    if (options.devServerControlsReload) {
      return [];
    }
    if (invalidated.length > 0) {
      return invalidated;
    }
    return ctx.modules;
  }
}

/**
 * Plugin 2: `ngrs:ivy-linker`
 *
 * 100% native Rust Angular Ivy Linker (`@ngrs/compiler` `needsLinking` + `linkFile` — zero `@babel/core`)
 * running both during Vite dependency pre-bundling (`optimizeDeps.rolldownOptions.plugins` on Vite 8
 * Rolldown, with `optimizeDeps.esbuildOptions.plugins` fallback on Vite 6/7) and on any un-prebundled
 * `node_modules` `.js`/`.mjs` modules during `vite serve` and `vite build`.
 *
 * @param {import('./index.js').AngularVitePluginOptions} [options]
 * @returns {import('vite').Plugin}
 */
export function angularLinkerPlugin(options = {}) {
  let resolvedConfig;
  let sourceMapping = true;
  let linkerCacheDir = '';
  let enableCssVarNamespacing = options.enableCssVarNamespacing ?? false;
  /** @type {Array<{ key: string, entry: { code: string, sourceMap: string | null }, sourceMapping: boolean }>} */
  let pendingLinkerCacheWrites = [];
  let linkedJsRealDirs = [];
  const linkerJitMode = options.linkerJitMode ?? options.jit ?? Boolean(options.test);
  const unknownDeclarationVersionHandling =
    options.unknownDeclarationVersionHandling ?? 'error';

  return {
    name: 'ngrs:ivy-linker',
    enforce: 'pre',

    config(userConfig, env) {
      const configRoot = path.resolve(options.workspaceRoot || userConfig.root || process.cwd());
      const linkedPkgs = discoverLocalLinkedPackages([configRoot, process.cwd()]);
      linkedJsRealDirs = linkedPkgs.jsRealDirs;
      const existingExclude = new Set(
        Array.isArray(userConfig.optimizeDeps?.exclude) ? userConfig.optimizeDeps.exclude : [],
      );
      const autoLinkedIncludes =
        options.test || userConfig.optimizeDeps?.noDiscovery
          ? []
          : linkedPkgs.jsPackageNames.filter((name) => !existingExclude.has(name));
      const prebundleCacheDir =
        options.linkerCache === false
          ? ''
          : path.join(configRoot, '.angular', 'cache', 'ngrs-linker');
      const resolvedPrebundleNs =
        options.enableCssVarNamespacing ?? detectWorkspaceCssVarNamespacing(configRoot);
      const prebundleSourceMap =
        options.vendorSourceMap ??
        (env.command === 'serve' ? false : (options.sourceMap ?? Boolean(userConfig.build?.sourcemap)));
      const hasPluginMeta =
        Boolean(this?.meta) &&
        ('rolldownVersion' in this.meta || 'rollupVersion' in this.meta || 'viteVersion' in this.meta);
      const runtimeRolldown = hasPluginMeta ? Boolean(this.meta.rolldownVersion) : isRolldownVite;
      const useRolldown = options.useRolldown ?? runtimeRolldown;

      if (useRolldown) {
        const rolldownLinker = createRolldownLinkerPlugin({
          sourceMapping: prebundleSourceMap,
          linkerJitMode,
          unknownDeclarationVersionHandling: 'ignore',
          enableCssVarNamespacing: resolvedPrebundleNs,
          cacheDir: prebundleCacheDir,
          async: true,
          linkedJsRealDirs: linkedPkgs.jsRealDirs,
        });
        const existingPlugins = userConfig.optimizeDeps?.rolldownOptions?.plugins;
        const normalizedExisting = Array.isArray(existingPlugins)
          ? existingPlugins
          : existingPlugins
            ? [existingPlugins]
            : [];
        return {
          optimizeDeps: {
            ...(autoLinkedIncludes.length > 0 ? { include: autoLinkedIncludes } : {}),
            rolldownOptions: {
              plugins: [...normalizedExisting, rolldownLinker],
            },
          },
        };
      }

      const esbuildLinker = createEsbuildLinkerPlugin({
        sourceMapping: prebundleSourceMap,
        linkerJitMode,
        unknownDeclarationVersionHandling: 'ignore',
        enableCssVarNamespacing: resolvedPrebundleNs,
        cacheDir: prebundleCacheDir,
      });
      const existingPlugins = userConfig.optimizeDeps?.esbuildOptions?.plugins || [];
      return {
        optimizeDeps: {
          ...(autoLinkedIncludes.length > 0 ? { include: autoLinkedIncludes } : {}),
          esbuildOptions: {
            plugins: [...existingPlugins, esbuildLinker],
          },
        },
      };
    },

    configResolved(config) {
      resolvedConfig = config;
      sourceMapping =
        options.vendorSourceMap ??
        (config.command === 'serve' ? false : (options.sourceMap ?? Boolean(config.build?.sourcemap)));
      const rootDir = path.resolve(options.workspaceRoot || config.root || process.cwd());
      if (linkedJsRealDirs.length === 0) {
        linkedJsRealDirs = discoverLocalLinkedPackages([rootDir, process.cwd()]).jsRealDirs;
      }
      enableCssVarNamespacing =
        options.enableCssVarNamespacing ?? detectWorkspaceCssVarNamespacing(rootDir);
      linkerCacheDir =
        options.linkerCache === false
          ? ''
          : path.join(rootDir, '.angular', 'cache', 'ngrs-linker');
    },

    buildStart() {},

    transform: {
      filter: {
        id: /\.[cm]?js(?:$|\?)/,
        ...((options.useRolldown ?? isRolldownVite)
          ? {
              code: /(?:ngDeclare|setClassMetadata|setClassDebugInfo|static\s+ɵ|InjectionToken|\\u0275)/,
            }
          : {}),
      },
      handler(code, id) {
        if (id.startsWith('\0')) {
          return null;
        }
        const cleanId = stripQueryAndHash(id);
        const posixId = toPosixPath(cleanId);
        if (!JS_MODULE_RE.test(posixId)) {
          return null;
        }
        const isNodeModules =
          posixId.includes('/node_modules/') ||
          isInsideRealDirPrefixes(posixId, linkedJsRealDirs);
        const isOneShot = resolvedConfig?.command === 'build' && !resolvedConfig?.build?.watch;

        const optimizeForBundling =
          options.optimizeForBundling ??
          (isOneShot && resolvedConfig?.define?.ngDevMode === 'false' && !linkerJitMode);

        const canOptimizeWithoutLinking =
          isNodeModules &&
          optimizeForBundling &&
          (posixId.includes('/node_modules/@angular/') ||
            code.includes('setClassMetadata') ||
            code.includes('setClassDebugInfo') ||
            code.includes('static ɵ') ||
            code.includes('InjectionToken'));

        if (!canOptimizeWithoutLinking && !needsLinking(cleanId, code) && !code.includes('\\u0275')) {
          return null;
        }

        const linkOpts = {
          sourceMapping,
          linkerJitMode,
          unknownDeclarationVersionHandling,
          optimizeForBundling,
          enableCssVarNamespacing,
        };
        const cacheKey = isNodeModules ? computeLinkerCacheKey(code, linkOpts) : '';
        if (cacheKey && isOneShot) {
          const cached = readLinkerCacheSync(linkerCacheDir, cacheKey, sourceMapping);
          if (cached) {
            let map = null;
            if (sourceMapping && cached.sourceMap) {
              try {
                map = JSON.parse(cached.sourceMap);
              } catch {
                map = null;
              }
            }
            return { code: cached.code, map };
          }
        }

        const pluginContext = this;
        return (async () => {
          if (cacheKey && !isOneShot) {
            const cached = await readLinkerCache(linkerCacheDir, cacheKey, sourceMapping);
            if (cached) {
              let map = null;
              if (sourceMapping && cached.sourceMap) {
                try {
                  map = JSON.parse(cached.sourceMap);
                } catch {
                  map = null;
                }
              }
              return { code: cached.code, map };
            }
          }

          const result = await linkFileAsyncFn(cleanId, code, linkOpts);

          if (result.diagnostics?.length) {
            const { warnings, errors } = formatDiagnostics(
              result.diagnostics,
              resolvedConfig?.root ?? process.cwd(),
            );
            const logger = resolvedConfig?.logger ?? console;
            for (const warn of warnings) {
              logger.warn(warn);
            }
            if (errors.length > 0) {
              const msg = errors.join('\n');
              if (resolvedConfig?.command === 'build') {
                pluginContext.error(msg);
              } else {
                logger.error(msg);
              }
            }
          }

          if (!result.linked) {
            return null;
          }

          if (cacheKey && (!result.diagnostics || result.diagnostics.length === 0)) {
            const entry = {
              code: result.code,
              sourceMap: sourceMapping ? (result.sourceMap ?? null) : null,
            };
            if (isOneShot || !linkerCacheDir) {
              linkerMemoryCache.set(cacheKey, entry);
            }
            if (linkerCacheDir) {
              if (resolvedConfig?.command === 'build') {
                pendingLinkerCacheWrites.push({ key: cacheKey, entry, sourceMapping });
              } else {
                flushLinkerCacheWrites(linkerCacheDir, [{ key: cacheKey, entry, sourceMapping }]);
              }
            }
          }

          let map = null;
          if (sourceMapping && result.sourceMap) {
            try {
              map = JSON.parse(result.sourceMap);
            } catch {
              map = null;
            }
          }

          return {
            code: result.code,
            map,
          };
        })();
      },
    },

    async closeBundle() {
      if (pendingLinkerCacheWrites.length > 0) {
        const batch = pendingLinkerCacheWrites;
        pendingLinkerCacheWrites = [];
        await flushLinkerCacheWrites(linkerCacheDir, batch);
      }
    },
  };
}

/**
 * Returns the `@ngrs/vite` Vite plugin array (`[ngrs:angular-compiler, ngrs:ivy-linker]`).
 *
 * @param {import('./index.js').AngularVitePluginOptions} [options]
 * @returns {import('vite').Plugin[]}
 */
export function angular(options = {}) {
  const linkerOpts =
    options.linkerSourceMap !== undefined
      ? { ...options, sourceMap: options.linkerSourceMap }
      : options;
  return [angularCompilerPlugin(options), angularLinkerPlugin(linkerOpts)];
}

function advanceBracketBalance(text, startIdx, endIdx, initialDepth = 0) {
  let depth = initialDepth;
  let quote = '';
  for (let i = startIdx; i < endIdx; i++) {
    const ch = text[i];
    if (quote) {
      if (ch === '\\') {
        i++;
      } else if (ch === quote) {
        quote = '';
      }
      continue;
    }
    if (ch === "'" || ch === '"' || ch === '`') {
      quote = ch;
    } else if (ch === '{' || ch === '(' || ch === '[') {
      depth++;
    } else if (ch === '}' || ch === ')' || ch === ']') {
      depth--;
    }
  }
  return depth;
}

function extractBalancedDefineComponents(jsCode) {
  const blocks = [];
  const needle = 'ɵɵdefineComponent(';
  let searchFrom = 0;
  while (true) {
    const idx = jsCode.indexOf(needle, searchFrom);
    if (idx === -1) break;
    const openParen = idx + needle.length - 1;
    let depth = 0;
    let quote = '';
    let endParen = -1;
    for (let i = openParen; i < jsCode.length; i++) {
      const ch = jsCode[i];
      if (quote) {
        if (ch === '\\') i++;
        else if (ch === quote) quote = '';
        continue;
      }
      if (ch === "'" || ch === '"' || ch === '`') {
        quote = ch;
      } else if (ch === '(' || ch === '{' || ch === '[') {
        depth++;
      } else if (ch === ')' || ch === '}' || ch === ']') {
        depth--;
        if (depth === 0) {
          endParen = i;
          break;
        }
      }
    }
    if (endParen === -1) break;
    blocks.push(jsCode.slice(openParen + 1, endParen));
    searchFrom = endParen + 1;
  }
  return blocks;
}

export function getComponentStructuralSignature(jsCode) {
  if (!jsCode) return null;
  const lines = jsCode.split(/\r?\n/);
  const keptLines = [];
  let skipDepth = 0;
  let skippingBlock = false;

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('//# sourceMappingURL=')) continue;
    if (/^import\s+\*\s+as\s+i\d+\s+from\s+/.test(trimmed)) continue;

    if (skippingBlock) {
      skipDepth = advanceBracketBalance(line, 0, line.length, skipDepth);
      if (skipDepth <= 0) {
        skippingBlock = false;
        skipDepth = 0;
      }
      continue;
    }

    if (
      /^const\s+_c\d+\s*=/.test(trimmed) ||
      /^(?:static\s+|\w+\.)ɵ(?:fac|cmp|dir|pipe|mod|inj)\s*=/.test(trimmed) ||
      /^\(\(\)\s*=>\s*\{\s*(?:const\s+id\s*=|\(?typeof\s+ngDevMode)/.test(trimmed) ||
      /^if\s*\(\s*typeof\s+ngDevMode/.test(trimmed)
    ) {
      skipDepth = advanceBracketBalance(line, 0, line.length, 0);
      if (skipDepth > 0) {
        skippingBlock = true;
      }
      continue;
    }

    keptLines.push(line);
  }

  const cmpMetaSigs = extractBalancedDefineComponents(jsCode).map((body) => {
    const sel = body.match(/\bselectors:\s*(\[\[[\s\S]*?\]\])/)?.[1] || '';
    const inp = body.match(/\binputs:\s*(\{[\s\S]*?\})/)?.[1] || '';
    const out = body.match(/\boutputs:\s*(\{[\s\S]*?\})/)?.[1] || '';
    const enc = body.match(/\bencapsulation:\s*(\d+)/)?.[1] || '0';
    const cd = body.match(/\bchangeDetection:\s*(\d+)/)?.[1] || '1';
    const sa = body.match(/\bstandalone:\s*(true|false)/)?.[1] || 'true';
    const sig = body.match(/\bsignals:\s*(true|false)/)?.[1] || 'false';
    const hostA = body.match(/\bhostAttrs:\s*(\[[\s\S]*?\])/)?.[1] || '';
    const hostV = body.match(/\bhostVars:\s*(\d+)/)?.[1] || '';
    const feat = body.match(/\bfeatures:\s*(\[[\s\S]*?\])/)?.[1] || '';
    return JSON.stringify({ sel, inp, out, enc, cd, sa, sig, hostA, hostV, feat });
  });

  return `${keptLines.join('\n')}\n@@META@@\n${cmpMetaSigs.join('\n')}`;
}

export function isInlineComponentHmrCompatible(prevJs, nextJs, prevIds, nextIds) {
  if (!prevJs || !nextJs) return false;
  const cleanPrev = prevJs.replace(/\/\/#\s*sourceMappingURL=.*$/gm, '').trim();
  const cleanNext = nextJs.replace(/\/\/#\s*sourceMappingURL=.*$/gm, '').trim();
  if (cleanPrev === cleanNext) return false;
  if (!Array.isArray(prevIds) || !Array.isArray(nextIds) || prevIds.length === 0) return false;
  if (prevIds.length !== nextIds.length) return false;
  for (let i = 0; i < prevIds.length; i++) {
    if (prevIds[i] !== nextIds[i]) return false;
  }
  const prevSig = getComponentStructuralSignature(prevJs);
  const nextSig = getComponentStructuralSignature(nextJs);
  return prevSig !== null && prevSig === nextSig;
}

export default angular;
