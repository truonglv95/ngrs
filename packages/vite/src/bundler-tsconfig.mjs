import crypto from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';

const realpathNative =
  typeof fs.realpathSync.native === 'function' ? fs.realpathSync.native : fs.realpathSync;

function toPosixPath(p) {
  return p.replace(/\\/g, '/');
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

function pickPackageExportRuntimeRel(expNode) {
  if (typeof expNode === 'string') {
    return DTS_PATH_RE.test(expNode) ? null : expNode;
  }
  if (expNode && typeof expNode === 'object') {
    for (const key of ['es2022', 'esm2022', 'fesm2022', 'es2020', 'import', 'module', 'browser', 'default', 'require']) {
      const val = expNode[key];
      const picked = pickPackageExportRuntimeRel(val);
      if (picked) return picked;
    }
  }
  return null;
}

/**
 * Resolves a local (non-`node_modules`) Angular Package Format directory or `.d.ts` entry target
 * (such as `dist/my-lib`, `dist/my-lib/testing`, or `libs/widget/index.d.ts`) to its concrete
 * runtime FESM/ESM `.mjs`/`.js` module via `package.json` (`exports` / `fesm2022` / `module`).
 */
function resolveLocalApfRuntimeEntry(absTarget) {
  if (!absTarget || absTarget.includes('*')) return null;
  const posixTarget = toPosixPath(absTarget);
  if (posixTarget.includes('/node_modules/')) return null;

  let dir = null;
  try {
    if (fs.existsSync(absTarget) && fs.statSync(absTarget).isDirectory()) {
      dir = absTarget;
    } else if (
      DTS_PATH_RE.test(absTarget) ||
      ['.d.ts', '.d.mts', '.d.cts'].some((ext) => fs.existsSync(`${absTarget}${ext}`))
    ) {
      const candidateDir = path.dirname(absTarget);
      if (fs.existsSync(candidateDir) && fs.statSync(candidateDir).isDirectory()) {
        dir = candidateDir;
      }
    }
  } catch {
    return null;
  }
  if (!dir) return null;

  // 1. Check `package.json` directly inside `dir`
  const ownPkgPath = path.join(dir, 'package.json');
  if (fs.existsSync(ownPkgPath)) {
    try {
      const pkg = JSON.parse(fs.readFileSync(ownPkgPath, 'utf8'));
      const expRoot = pkg?.exports?.['.'] ?? pkg?.exports;
      const rel =
        pickPackageExportRuntimeRel(expRoot) ||
        pkg?.fesm2022 ||
        pkg?.es2022 ||
        pkg?.esm2022 ||
        pkg?.module ||
        pkg?.main;
      if (typeof rel === 'string' && !DTS_PATH_RE.test(rel)) {
        const resolved = path.resolve(dir, rel);
        if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
          return resolved;
        }
      }
    } catch {
      // Fall through to parent exports check
    }
  }

  // 2. Check parent package's `exports["./<subpath>"]` for APF secondary entry points (e.g. `dist/my-lib/testing`)
  let parentDir = dir;
  for (let depth = 0; depth < 3; depth++) {
    const nextParent = path.dirname(parentDir);
    if (!nextParent || nextParent === parentDir) break;
    parentDir = nextParent;
    const parentPkgPath = path.join(parentDir, 'package.json');
    if (!fs.existsSync(parentPkgPath)) continue;
    try {
      const pkg = JSON.parse(fs.readFileSync(parentPkgPath, 'utf8'));
      if (pkg?.exports && typeof pkg.exports === 'object') {
        const subKey = `./${toPosixPath(path.relative(parentDir, dir))}`;
        const rel = pickPackageExportRuntimeRel(pkg.exports[subKey]);
        if (typeof rel === 'string') {
          const resolved = path.resolve(parentDir, rel);
          if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
            return resolved;
          }
        }
      }
    } catch {
      // Continue
    }
  }

  return null;
}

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
      const rawAbsTarget = path.resolve(pathsBase, expanded);
      const localApfEntry = resolveLocalApfRuntimeEntry(rawAbsTarget);
      if (localApfEntry && localApfEntry !== rawAbsTarget) {
        strippedAny = true;
      }
      const absTarget = localApfEntry || rawAbsTarget;
      if (!localApfEntry && isDtsOnlyRuntimeTarget(absTarget)) {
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

export function loadTsconfigPathMappings(tsconfigFile, visited = new Set()) {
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
        .map((t) => {
          const abs = path.resolve(baseDir, t.replace(/\$\{configDir\}/g, configDir));
          return resolveLocalApfRuntimeEntry(abs) || abs;
        })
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
    const localApf = resolveLocalApfRuntimeEntry(absCandidate);
    if (localApf) {
      return toPosixPath(localApf);
    }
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

export function resolveViaTsconfigPaths(source, mappings) {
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

export function isInsideRealDirPrefixes(posixFilePath, dirPrefixes) {
  for (let i = 0; i < dirPrefixes.length; i++) {
    const p = dirPrefixes[i];
    if (posixFilePath === p || posixFilePath.startsWith(p + '/')) {
      return true;
    }
  }
  return false;
}
