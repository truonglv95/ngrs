import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { parse as parseJsonc } from 'jsonc-parser';
import {
  applyWorkspacePostCss,
  hasWorkspacePostCss,
  shouldProcessCssWithPostCss,
} from '@ngrs/compiler/shared/postcss.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

const {
  NgrsProgram,
  needsLinking,
  linkFile,
  linkFileAsync,
  linkFileCachedAsync,
  compileSass,
  diskCacheGet,
  diskCacheSet,
  purgeMemory,
} = napi;

const LINKER_CACHE_VERSION = 'ngrs-bun-ivy-v1';
const DTS_TARGET_RE = /\.d\.[cm]?ts$/i;

function isBunDtsOnlyTarget(absTarget) {
  if (DTS_TARGET_RE.test(absTarget)) return true;
  if (absTarget.includes('*')) return false;
  for (const ext of ['', '.ts', '.tsx', '.mts', '.mjs', '.js', '.cjs']) {
    const cand = ext ? `${absTarget}${ext}` : absTarget;
    try {
      if (!DTS_TARGET_RE.test(cand) && fs.existsSync(cand) && fs.statSync(cand).isFile()) {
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
  if (absTarget.replace(/\\/g, '/').includes('/node_modules/')) {
    try {
      if (fs.existsSync(absTarget) && fs.statSync(absTarget).isDirectory()) {
        if (!fs.existsSync(path.join(absTarget, 'package.json'))) {
          const hasIdx = ['index.mjs', 'index.js', 'index.cjs', 'index.ts', 'index.mts'].some((idx) =>
            fs.existsSync(path.join(absTarget, idx)),
          );
          if (!hasIdx) return true;
        }
      }
    } catch {}
  }
  return false;
}

/**
 * Walks the `tsconfig` `extends` chain (e.g. `tsconfig.app.json` -> `tsconfig.base.json`) and
 * extracts resolved `compilerOptions.paths` mappings for `Bun.build` / `Bun.plugin` `onResolve`.
 *
 * Follows TypeScript `extends` semantics (a child `compilerOptions.paths` replaces ancestor `paths`,
 * while inheriting `baseUrl` when omitted in the child) and strips `.d.ts`-only `node_modules`
 * overrides so runtime JS bundling resolves packages through `package.json` `exports`.
 */
export function loadTsconfigPathMappings(tsconfigPath) {
  /** @type {Array<{ dir: string, baseUrl?: string, paths?: Record<string, unknown> }>} */
  const chain = [];
  const seen = new Set();
  let cur = tsconfigPath ? path.resolve(tsconfigPath) : null;

  while (cur && !seen.has(cur) && fs.existsSync(cur)) {
    seen.add(cur);
    let parsed;
    try {
      parsed = parseJsonc(fs.readFileSync(cur, 'utf8'), [], { allowTrailingComma: true });
    } catch {
      break;
    }
    const curDir = path.dirname(cur);
    const opts = parsed?.compilerOptions || {};
    chain.push({
      dir: curDir,
      baseUrl: typeof opts.baseUrl === 'string' && opts.baseUrl.length > 0 ? opts.baseUrl : undefined,
      paths: opts.paths && typeof opts.paths === 'object' ? opts.paths : undefined,
    });

    const ext = parsed?.extends;
    const extSpec = Array.isArray(ext) ? ext[ext.length - 1] : ext;
    if (typeof extSpec === 'string' && extSpec.trim()) {
      const trimmed = extSpec.trim();
      if (trimmed.startsWith('.') || path.isAbsolute(trimmed)) {
        const cand = path.resolve(curDir, trimmed);
        cur = fs.existsSync(cand) && fs.statSync(cand).isFile()
          ? cand
          : fs.existsSync(`${cand}.json`)
            ? `${cand}.json`
            : fs.existsSync(path.join(cand, 'tsconfig.json'))
              ? path.join(cand, 'tsconfig.json')
              : null;
      } else {
        try {
          const req = createRequire(cur);
          cur = req.resolve(trimmed);
        } catch {
          const cand = path.resolve(curDir, trimmed.endsWith('.json') ? trimmed : `${trimmed}.json`);
          cur = fs.existsSync(cand) ? cand : null;
        }
      }
    } else {
      cur = null;
    }
  }

  // Evaluate from base -> leaf (`chain.reverse()`) so inherited `baseUrl` applies when a child
  // overrides `paths` without repeating `baseUrl`, and child `paths` replaces ancestor `paths`.
  chain.reverse();
  let effectiveBaseDir = chain.length > 0 ? chain[chain.length - 1].dir : process.cwd();
  let activePaths = null;
  let activePathsBaseDir = effectiveBaseDir;

  for (const item of chain) {
    if (item.baseUrl) {
      effectiveBaseDir = path.resolve(item.dir, item.baseUrl);
    }
    if (item.paths) {
      activePaths = item.paths;
      activePathsBaseDir = item.baseUrl ? path.resolve(item.dir, item.baseUrl) : effectiveBaseDir || item.dir;
    }
  }

  /** @type {Array<{ prefix: string, suffix: string, wildcard: boolean, targets: string[] }>} */
  const entries = [];
  if (!activePaths) {
    return entries;
  }

  const leafDir = chain.length > 0 ? chain[chain.length - 1].dir : activePathsBaseDir;
  for (const [pattern, rawTargets] of Object.entries(activePaths)) {
    if (!Array.isArray(rawTargets) || rawTargets.length === 0) continue;
    const resolvedTargets = rawTargets
      .filter((t) => typeof t === 'string')
      .map((t) => path.resolve(activePathsBaseDir, t.replace(/\$\{configDir\}/g, leafDir)))
      .filter((absTarget) => !isBunDtsOnlyTarget(absTarget));
    if (resolvedTargets.length === 0) continue;
    const starIdx = pattern.indexOf('*');
    const wildcard = starIdx !== -1;
    const prefix = wildcard ? pattern.slice(0, starIdx) : pattern;
    const suffix = wildcard ? pattern.slice(starIdx + 1) : '';
    entries.push({
      prefix,
      suffix,
      wildcard,
      targets: resolvedTargets,
    });
  }

  return entries;
}

function readUseDefineFromTsconfigChain(startTsconfigPath) {
  const seen = new Set();
  let cur = startTsconfigPath;
  while (cur && !seen.has(cur) && fs.existsSync(cur)) {
    seen.add(cur);
    let parsed;
    try {
      parsed = parseJsonc(fs.readFileSync(cur, 'utf8'), [], { allowTrailingComma: true });
    } catch {
      break;
    }
    if (typeof parsed?.compilerOptions?.useDefineForClassFields === 'boolean') {
      return parsed.compilerOptions.useDefineForClassFields;
    }
    const curDir = path.dirname(cur);
    const ext = parsed?.extends;
    if (typeof ext === 'string' && ext.trim()) {
      const cand = path.resolve(curDir, ext.trim());
      cur = fs.existsSync(cand)
        ? cand
        : fs.existsSync(`${cand}.json`)
          ? `${cand}.json`
          : null;
    } else {
      cur = null;
    }
  }
  return undefined;
}

/**
 * Resolves `compilerOptions.useDefineForClassFields` across the active `tsconfig` `extends` chain,
 * falling back to sibling `tsconfig.app.json` / `angular.json` build/test `tsConfig`s when a spec
 * tsconfig omits the flag that the application tsconfig sets (e.g. `useDefineForClassFields: false`).
 */
export function resolveTsconfigUseDefineForClassFields(tsconfigPath, workspaceRoot) {
  if (tsconfigPath) {
    const direct = readUseDefineFromTsconfigChain(tsconfigPath);
    if (typeof direct === 'boolean') {
      return direct;
    }
  }

  const candidateDirs = new Set();
  if (tsconfigPath) candidateDirs.add(path.dirname(tsconfigPath));
  if (workspaceRoot) candidateDirs.add(path.resolve(workspaceRoot));

  for (const dir of candidateDirs) {
    for (const sibling of ['tsconfig.spec.json', 'tsconfig.app.json', 'tsconfig.json', 'tsconfig.base.json']) {
      const p = path.join(dir, sibling);
      const val = readUseDefineFromTsconfigChain(p);
      if (typeof val === 'boolean') {
        return val;
      }
    }
  }

  if (workspaceRoot) {
    for (const cfgName of ['angular.json', 'workspace.json']) {
      const cfgPath = path.join(workspaceRoot, cfgName);
      if (!fs.existsSync(cfgPath)) continue;
      try {
        const parsed = parseJsonc(fs.readFileSync(cfgPath, 'utf8'), [], { allowTrailingComma: true });
        for (const proj of Object.values(parsed?.projects || {})) {
          const targets = proj?.architect || proj?.targets || {};
          for (const tName of ['test', 'build']) {
            const tsCfg = targets[tName]?.options?.tsConfig;
            if (typeof tsCfg === 'string' && tsCfg.trim()) {
              const val = readUseDefineFromTsconfigChain(path.resolve(workspaceRoot, tsCfg.trim()));
              if (typeof val === 'boolean') {
                return val;
              }
            }
          }
        }
      } catch {}
    }
  }

  return undefined;
}

function extractPackageExportTarget(exportVal) {
  if (!exportVal) return null;
  if (typeof exportVal === 'string') return exportVal;
  if (typeof exportVal === 'object') {
    for (const key of ['es2022', 'esm2022', 'fesm2022', 'module', 'import', 'browser', 'default']) {
      if (key in exportVal) {
        const inner = extractPackageExportTarget(exportVal[key]);
        if (inner) return inner;
      }
    }
  }
  return null;
}

function resolvePackageDirectoryEntry(dirPath, subpath = '.') {
  const pkgJsonPath = path.join(dirPath, 'package.json');
  try {
    if (!fs.existsSync(pkgJsonPath) || !fs.statSync(pkgJsonPath).isFile()) {
      return null;
    }
    const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
    if (pkg.exports && typeof pkg.exports === 'object') {
      const expTarget = extractPackageExportTarget(pkg.exports[subpath]);
      if (expTarget) {
        const resolved = path.resolve(dirPath, expTarget);
        if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
          return resolved;
        }
      }
    }
    if (subpath === '.') {
      for (const field of ['fesm2022', 'es2022', 'esm2022', 'module', 'browser', 'main']) {
        if (typeof pkg[field] === 'string' && pkg[field]) {
          const resolved = path.resolve(dirPath, pkg[field]);
          if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
            return resolved;
          }
        }
      }
    } else {
      const cleanSub = subpath.replace(/^\.\//, '');
      const subDir = path.join(dirPath, cleanSub);
      const subResolved = resolvePackageDirectoryEntry(subDir, '.');
      if (subResolved) return subResolved;
    }
  } catch {}
  return null;
}

const OPTIONAL_PEER_NAMESPACE = 'ngrs-optional-peer';
const importerOptionalDepsCache = new Map();

function extractBasePackageName(specifier) {
  if (!specifier || specifier.startsWith('.') || specifier.startsWith('/')) return null;
  if (specifier.startsWith('@')) {
    const parts = specifier.split('/');
    return parts.length >= 2 ? `${parts[0]}/${parts[1]}` : null;
  }
  return specifier.split('/')[0] || null;
}

function getImporterOptionalDeps(importerPath) {
  let dir = path.dirname(importerPath);
  const visited = [];
  while (dir && dir !== path.dirname(dir)) {
    if (importerOptionalDepsCache.has(dir)) {
      const cached = importerOptionalDepsCache.get(dir);
      for (const v of visited) importerOptionalDepsCache.set(v, cached);
      return cached;
    }
    visited.push(dir);
    const pkgPath = path.join(dir, 'package.json');
    if (fs.existsSync(pkgPath)) {
      const optSet = new Set();
      try {
        const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
        if (pkg?.optionalDependencies && typeof pkg.optionalDependencies === 'object') {
          for (const k of Object.keys(pkg.optionalDependencies)) optSet.add(k);
        }
        if (pkg?.peerDependenciesMeta && typeof pkg.peerDependenciesMeta === 'object') {
          for (const [k, meta] of Object.entries(pkg.peerDependenciesMeta)) {
            if (meta?.optional === true) optSet.add(k);
          }
        }
      } catch {}
      for (const v of visited) importerOptionalDepsCache.set(v, optSet);
      return optSet;
    }
    if (path.basename(dir) === 'node_modules') break;
    dir = path.dirname(dir);
  }
  const empty = new Set();
  for (const v of visited) importerOptionalDepsCache.set(v, empty);
  return empty;
}

function isPackageInstalledInWorkspace(basePkg, workspaceRoot, realWorkspaceRoot) {
  const relParts = basePkg.split('/');
  for (const root of [workspaceRoot, realWorkspaceRoot]) {
    if (!root) continue;
    let cur = root;
    while (cur && cur !== path.dirname(cur)) {
      if (fs.existsSync(path.join(cur, 'node_modules', ...relParts, 'package.json'))) {
        return true;
      }
      cur = path.dirname(cur);
    }
  }
  return false;
}

export function registerOptionalPeerFallbackOnLoad(build) {
  build.onLoad({ filter: /.*/, namespace: OPTIONAL_PEER_NAMESPACE }, () => ({
    contents: `const noop = new Proxy(function () {}, {
  get(_, prop) {
    if (prop === '__esModule') return true;
    if (prop === 'then' || typeof prop === 'symbol') return undefined;
    if (prop === 'prototype') return {};
    return noop;
  },
  apply() {
    return noop;
  },
  construct() {
    return noop;
  },
});
const mod = Object.create(noop);
Object.defineProperty(mod, '__esModule', { value: true });
module.exports = mod;\n`,
    loader: 'js',
  }));
}

export function resolveExternalSymlinkPeer(args, workspaceRoot, realWorkspaceRoot) {
  if (
    !args.importer ||
    args.path.startsWith('node:') ||
    args.path.startsWith('bun:') ||
    typeof globalThis.Bun?.resolveSync !== 'function'
  ) {
    return undefined;
  }

  // Generic npm `peerDependenciesMeta.*.optional` & `optionalDependencies` support for ALL packages:
  // if a `node_modules` (or symlinked) package imports an optional peer dependency that is NOT installed
  // in the workspace, resolve to an in-memory lazy Proxy stub instead of failing the build.
  const basePkg = extractBasePackageName(args.path);
  if (basePkg && !isPackageInstalledInWorkspace(basePkg, workspaceRoot, realWorkspaceRoot)) {
    const optionalSet = getImporterOptionalDeps(args.importer);
    if (optionalSet.has(basePkg)) {
      return { path: args.path, namespace: OPTIONAL_PEER_NAMESPACE };
    }
  }

  const imp = path.normalize(args.importer);
  if (
    imp.startsWith(workspaceRoot + path.sep) ||
    imp.startsWith(realWorkspaceRoot + path.sep)
  ) {
    return undefined;
  }
  // Resolve peerDependencies of external `file:../my-lib` symlinks from `workspaceRoot` FIRST so
  // `@angular/*` singletons are never duplicated or resolved from `~/.bun/install/cache`!
  try {
    const wsResolved = globalThis.Bun.resolveSync(args.path, workspaceRoot);
    if (!wsResolved.includes('/.bun/install/cache/') && !wsResolved.includes('\\.bun\\install\\cache\\')) {
      return { path: fs.realpathSync(wsResolved) };
    }
  } catch {}
  try {
    const localResolved = globalThis.Bun.resolveSync(args.path, path.dirname(args.importer));
    return { path: fs.realpathSync(localResolved) };
  } catch {
    return undefined;
  }
}

export function resolveTsconfigPathAlias(specifier, mappings) {
  if (!mappings || mappings.length === 0 || specifier.startsWith('.') || path.isAbsolute(specifier)) {
    return null;
  }
  for (const m of mappings) {
    if (!m.wildcard) {
      if (specifier === m.prefix) {
        for (const target of m.targets) {
          const found = probeResolvedFile(target);
          if (found) return found;
        }
      } else if (specifier.startsWith(`${m.prefix}/`)) {
        const sub = `./${specifier.slice(m.prefix.length + 1)}`;
        for (const target of m.targets) {
          const pkgSub = resolvePackageDirectoryEntry(target, sub);
          if (pkgSub) return pkgSub;
          const found = probeResolvedFile(path.join(target, specifier.slice(m.prefix.length + 1)));
          if (found) return found;
        }
      }
    } else if (
      specifier.startsWith(m.prefix) &&
      specifier.endsWith(m.suffix) &&
      specifier.length >= m.prefix.length + m.suffix.length
    ) {
      const captured = specifier.slice(m.prefix.length, specifier.length - m.suffix.length);
      for (const targetPattern of m.targets) {
        const expanded = targetPattern.replace('*', captured);
        const found = probeResolvedFile(expanded);
        if (found) return found;
      }
    }
  }
  return null;
}

function probeResolvedFile(candidateBase) {
  if (DTS_TARGET_RE.test(candidateBase)) {
    return null;
  }
  for (const cand of [
    candidateBase,
    `${candidateBase}.ts`,
    `${candidateBase}.mts`,
    `${candidateBase}.tsx`,
    `${candidateBase}.js`,
    `${candidateBase}.mjs`,
    path.join(candidateBase, 'index.ts'),
    path.join(candidateBase, 'index.mts'),
    path.join(candidateBase, 'index.js'),
    path.join(candidateBase, 'index.mjs'),
  ]) {
    try {
      if (!DTS_TARGET_RE.test(cand) && fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        return cand;
      }
    } catch {}
  }
  const pkgResolved = resolvePackageDirectoryEntry(candidateBase, '.');
  if (pkgResolved) return pkgResolved;
  return null;
}

/**
 * Links an Angular Partial-Ivy `.mjs`/`.js` module inside `node_modules` with persistent disk caching
 * under `.angular/cache/ngrs-linker`.
 */
export async function linkAngularPackageFile(filePath, rawCode, options = {}) {
  if (!rawCode) {
    return rawCode;
  }

  const cacheDir = options.cacheDir || null;
  const optimize = Boolean(options.optimizeForBundling);
  const linkerJitMode = Boolean(options.linkerJitMode);
  const linkerOpts = {
    sourceMapping: false,
    linkerJitMode,
    optimizeForBundling: optimize,
    enableCssVarNamespacing: false,
  };

  if (typeof linkFileCachedAsync === 'function') {
    const res = await linkFileCachedAsync(cacheDir || '', filePath || '', rawCode, linkerOpts);
    return res?.linked && res.code ? res.code : rawCode;
  }

  if (!rawCode.includes('ɵɵngDeclare') && !needsLinking(filePath, rawCode)) {
    return rawCode;
  }

  let cacheKey = null;

  if (cacheDir) {
    cacheKey = createHash('sha1')
      .update(LINKER_CACHE_VERSION)
      .update(optimize ? ':1:' : ':0:')
      .update(linkerJitMode ? 'j1:' : 'j0:')
      .update(rawCode)
      .digest('hex');
    if (typeof diskCacheGet === 'function') {
      const cached = diskCacheGet(cacheDir, 'linker', `${cacheKey}.js`);
      if (typeof cached === 'string') return cached;
    }
  }

  const res =
    typeof linkFileAsync === 'function'
      ? await linkFileAsync(filePath, rawCode, linkerOpts)
      : linkFile(filePath, rawCode, linkerOpts);

  if (cacheDir && cacheKey && res?.code && typeof diskCacheSet === 'function') {
    try {
      diskCacheSet(cacheDir, 'linker', `${cacheKey}.js`, res.code);
    } catch {}
  }

  return res?.code || rawCode;
}

/**
 * Creates a universal `BunPlugin` compatible with both `Bun.build()` and `Bun.plugin()` runtime loading.
 *
 * - Compiles TypeScript + Angular templates & component styles in Rust via `NgrsProgram`.
 * - Resolves multi-level `tsconfig.paths` aliases (`tsconfig.base.json` in Nx monorepos) & `fileReplacements`.
 * - Links `@angular/*` and third-party APF `fesm2022` Partial-Ivy libraries with disk caching.
 * - Compiles `.scss` / `.sass` imports natively via pure-Rust `grass_compiler`.
 */
export function angularBunPlugin(options = {}) {
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const tsconfigPath = path.resolve(
    workspaceRoot,
    options.tsconfig ||
      (fs.existsSync(path.join(workspaceRoot, 'tsconfig.app.json'))
        ? 'tsconfig.app.json'
        : 'tsconfig.json'),
  );
  const linkerCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = options.optimizeForBundling !== false;
  const styleIncludePaths = (options.styleIncludePaths || []).map((p) =>
    path.resolve(workspaceRoot, p),
  );
  const replacementMap = new Map();
  for (const rep of options.fileReplacements || []) {
    if (rep.replace && rep.with) {
      replacementMap.set(
        path.resolve(workspaceRoot, rep.replace),
        path.resolve(workspaceRoot, rep.with),
      );
    }
  }
  const pathMappings = loadTsconfigPathMappings(tsconfigPath);

  let activeProgram = options.program || null;

  return {
    name: 'ngrs-angular-bun',
    async setup(build) {
      if (!activeProgram) {
        activeProgram = await NgrsProgram.openAsync(tsconfigPath, {
          workspaceRoot,
          hmr: false,
          sourceMap: Boolean(options.sourceMap),
          emitDts: false,
          supportJitMode: Boolean(options.jit),
          deferTypecheck: false,
          oneShot: true,
          fileReplacements: options.fileReplacements,
          ...(styleIncludePaths.length > 0 ? { styleIncludePaths } : {}),
        });
      }

      const workspaceUsesPostCss = hasWorkspacePostCss(workspaceRoot, workspaceRoot);
      if (workspaceUsesPostCss) {
        const postCssOverrides = [];
        for (const rawRes of activeProgram.getAllResources?.() || []) {
          if (!/\.(?:css|scss|sass)$/i.test(rawRes)) continue;
          const absRes = path.resolve(workspaceRoot, rawRes);
          if (!fs.existsSync(absRes)) continue;
          const baseCss = /\.(?:scss|sass)$/i.test(absRes)
            ? activeProgram.getCompiledStyleCss?.(absRes) ?? fs.readFileSync(absRes, 'utf8')
            : fs.readFileSync(absRes, 'utf8');
          if (!shouldProcessCssWithPostCss(baseCss, workspaceRoot, workspaceRoot)) continue;
          const processed = await applyWorkspacePostCss(baseCss, absRes, {
            projectRoot: workspaceRoot,
            workspaceRoot,
          });
          if (processed !== baseCss) {
            postCssOverrides.push({ path: absRes, content: processed });
          }
        }
        if (postCssOverrides.length > 0) {
          activeProgram.setResourceOverrides(postCssOverrides);
          activeProgram.rebuild(postCssOverrides.map((o) => o.path));
        }
      }

      let realWorkspaceRoot = workspaceRoot;
      try {
        realWorkspaceRoot = fs.realpathSync(workspaceRoot);
      } catch {}

      registerOptionalPeerFallbackOnLoad(build);
      const externalSet = new Set(options.external || []);
      build.onResolve({ filter: /^[^./\\]/ }, (args) => {
        if (externalSet.has(args.path)) {
          return { path: args.path, external: true };
        }
        if (pathMappings.length > 0) {
          const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
          if (aliased) {
            return { path: replacementMap.get(aliased) || aliased };
          }
        }
        return resolveExternalSymlinkPeer(args, workspaceRoot, realWorkspaceRoot);
      });

      if (replacementMap.size > 0) {
        build.onResolve({ filter: /\.[cm]?tsx?$|^\.\.?\// }, (args) => {
          const base = path.isAbsolute(args.path)
            ? args.path
            : path.resolve(args.importer ? path.dirname(args.importer) : workspaceRoot, args.path);
          const resolved = probeResolvedFile(base) || base;
          const replaced = replacementMap.get(resolved);
          if (replaced) {
            return { path: replaced };
          }
          return undefined;
        });
      }

      const wantSourceMap = Boolean(options.sourceMap);
      const lookupEmitted = (filePath) =>
        wantSourceMap
          ? activeProgram.getEmittedJs?.(filePath) ?? activeProgram.getEmittedCode?.(filePath)
          : activeProgram.getEmittedCode?.(filePath) ?? activeProgram.getEmittedJs?.(filePath);

      // 1. Project TypeScript Angular components, directives, pipes, services
      build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
        if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
          return undefined;
        }
        let emitted = lookupEmitted(args.path);
        if (emitted === null || emitted === undefined) {
          try {
            const real = fs.realpathSync(args.path);
            if (real !== args.path) {
              emitted = lookupEmitted(real);
            }
          } catch {}
        }
        if (emitted !== null && emitted !== undefined) {
          return {
            contents: emitted,
            loader: 'ts',
          };
        }
        return undefined;
      });

      // 2. Partial-Ivy APF packages (`node_modules`, `file:../my-lib` symlinks, and `dist/my-lib` APF outputs)
      build.onLoad(
        { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
        async (args) => {
          if (typeof linkFileCachedAsync === 'function') {
            const res = await linkFileCachedAsync(linkerCacheDir, args.path, null, {
              sourceMapping: false,
              linkerJitMode: false,
              optimizeForBundling,
              enableCssVarNamespacing: false,
            });
            if (!res?.linked) {
              return undefined;
            }
            return {
              contents: res.code,
              loader: 'js',
            };
          }
          const raw = await readFile(args.path, 'utf8');
          if (
            !raw.includes('ɵɵngDeclare') &&
            !raw.includes('\\u0275\\u0275ngDeclare') &&
            !needsLinking(args.path, raw)
          ) {
            return undefined;
          }
          const linked = await linkAngularPackageFile(args.path, raw, {
            cacheDir: linkerCacheDir,
            optimizeForBundling,
          });
          return {
            contents: linked,
            loader: 'js',
          };
        },
      );

      // 3. Direct `.scss` / `.sass` (and PostCSS-processed `.css`) stylesheet imports
      build.onLoad({ filter: /\.(?:scss|sass)$/ }, async (args) => {
        let css = compileSass(args.path, styleIncludePaths, workspaceUsesPostCss ? false : optimizeForBundling);
        if (workspaceUsesPostCss) {
          css = await applyWorkspacePostCss(css, args.path, {
            projectRoot: workspaceRoot,
            workspaceRoot,
          });
        }
        return {
          contents: css,
          loader: 'css',
        };
      });
      if (workspaceUsesPostCss) {
        build.onLoad({ filter: /\.css$/ }, async (args) => {
          const rawCss = await readFile(args.path, 'utf8');
          if (!shouldProcessCssWithPostCss(rawCss, workspaceRoot, workspaceRoot)) {
            return undefined;
          }
          const processed = await applyWorkspacePostCss(rawCss, args.path, {
            projectRoot: workspaceRoot,
            workspaceRoot,
          });
          return { contents: processed, loader: 'css' };
        });
      }
    },
  };
}

/**
 * Standalone Ivy Linker `BunPlugin` for linking Partial-Ivy packages (`node_modules`, `file://` symlinks,
 * and `dist/*` APF libraries) in `Bun.build()`.
 */
export function angularLinkerBunPlugin(options = {}) {
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  let realWorkspaceRoot = workspaceRoot;
  try {
    realWorkspaceRoot = fs.realpathSync(workspaceRoot);
  } catch {}
  const linkerCacheDir =
    options.cacheDir || path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = options.optimizeForBundling !== false;

  return {
    name: 'ngrs-angular-linker-bun',
    setup(build) {
      registerOptionalPeerFallbackOnLoad(build);
      build.onResolve({ filter: /^[^./\\]/ }, (args) =>
        resolveExternalSymlinkPeer(args, workspaceRoot, realWorkspaceRoot),
      );
      build.onLoad(
        { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
        async (args) => {
          if (typeof linkFileCachedAsync === 'function') {
            const res = await linkFileCachedAsync(linkerCacheDir, args.path, null, {
              sourceMapping: false,
              linkerJitMode: false,
              optimizeForBundling,
              enableCssVarNamespacing: false,
            });
            if (!res?.linked) return undefined;
            return { contents: res.code, loader: 'js' };
          }
          const raw = await readFile(args.path, 'utf8');
          if (
            !raw.includes('ɵɵngDeclare') &&
            !raw.includes('\\u0275\\u0275ngDeclare') &&
            !needsLinking(args.path, raw)
          ) {
            return undefined;
          }
          const linked = await linkAngularPackageFile(args.path, raw, {
            cacheDir: linkerCacheDir,
            optimizeForBundling,
          });
          return { contents: linked, loader: 'js' };
        },
      );
    },
  };
}

/**
 * High-speed end-to-end Angular AOT + `Bun.build()` bundler pipeline.
 */
export async function buildAngularWithBun(options = {}) {
  if (typeof globalThis.Bun?.build !== 'function') {
    throw new Error(
      '[@ngrs/bun] buildAngularWithBun() requires the Bun runtime (Bun >= 1.2). Run with `bun` or `bun --bun`.',
    );
  }

  const t0 = performance.now();
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const tsconfigPath = path.resolve(
    workspaceRoot,
    options.tsconfig ||
      (fs.existsSync(path.join(workspaceRoot, 'tsconfig.app.json'))
        ? 'tsconfig.app.json'
        : 'tsconfig.json'),
  );
  const entrypoints = (options.entrypoints || [path.join(workspaceRoot, 'src/main.ts')]).map((e) =>
    path.resolve(workspaceRoot, e),
  );
  const outdir = path.resolve(workspaceRoot, options.outdir || 'dist/browser');
  const minify = options.minify !== false;
  const splitting = options.splitting !== false;
  const sourcemap = options.sourcemap ? 'external' : 'none';
  const external = options.external || [];
  const styleIncludePaths = (options.styleIncludePaths || []).map((p) =>
    path.resolve(workspaceRoot, p),
  );

  const program =
    options.program ||
    (await NgrsProgram.openAsync(tsconfigPath, {
      hmr: false,
      sourceMap: Boolean(options.sourcemap),
      emitDts: false,
      deferTypecheck: options.typeCheck !== false,
      oneShot: true,
      fileReplacements: options.fileReplacements,
      ...(styleIncludePaths.length > 0 ? { styleIncludePaths } : {}),
    }));

  const define = {
    ...(minify ? { ngDevMode: 'false', ngJitMode: 'false' } : { ngJitMode: 'false' }),
    ...(options.define || {}),
  };

  const pluginInstance = angularBunPlugin({
    workspaceRoot,
    tsconfig: tsconfigPath,
    program,
    fileReplacements: options.fileReplacements,
    styleIncludePaths,
    optimizeForBundling: minify,
    sourceMap: Boolean(options.sourcemap),
  });

  const bunBuildResult = await globalThis.Bun.build({
    entrypoints,
    outdir,
    target: options.target || 'browser',
    format: 'esm',
    splitting,
    minify,
    sourcemap,
    define,
    external,
    naming: options.naming || {
      entry: options.outputHashing ? '[name]-[hash].[ext]' : '[name].[ext]',
      chunk: 'chunk-[hash].[ext]',
      asset: options.outputHashing ? 'media/[name]-[hash].[ext]' : 'media/[name].[ext]',
    },
    plugins: [pluginInstance, ...(options.plugins || [])],
  });

  const deferredDiagnostics =
    options.program || options.typeCheck === false
      ? program.getDiagnostics?.() || []
      : await program.finishDeferredTypecheckAsync();

  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }

  const hasCompilerErrors = (deferredDiagnostics || []).some((d) => d.category === 'error');
  return {
    success: Boolean(bunBuildResult.success) && !hasCompilerErrors,
    outputs: bunBuildResult.outputs || [],
    logs: bunBuildResult.logs || [],
    diagnostics: deferredDiagnostics || [],
    outdir,
    durationMs: +(performance.now() - t0).toFixed(2),
  };
}

export { serveAngularWithBun } from './dev-server.mjs';
