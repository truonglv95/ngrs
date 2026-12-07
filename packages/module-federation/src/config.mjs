import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parse as parseJsonc } from 'jsonc-parser';

const localRequire = createRequire(import.meta.url);

export const DEFAULT_SKIP_LIST = [
  'rxjs/ajax',
  'rxjs/fetch',
  'rxjs/testing',
  'rxjs/webSocket',
  '@angular/common/locales',
  '@angular/common/upgrade',
  '@angular/core/testing',
  '@angular/common/testing',
  '@angular/router/testing',
  '@angular/forms/testing',
  '@angular/platform-browser/testing',
  '@angular/compiler',
  '@angular/compiler-cli',
  '@angular/cli',
  '@angular/build',
  '@angular-devkit/',
  '@schematics/',
  '@ngrs/',
  '@nx/',
  '@types/',
  'zone.js',
  'typescript',
  'vite',
  'vitest',
  'rolldown',
  'esbuild',
  'sass',
  'sass-embedded',
  'tailwindcss',
  'postcss',
  'autoprefixer',
  'happy-dom',
  'jsdom',
];

function isSkipped(pkgName, skipList) {
  for (const rule of skipList) {
    if (typeof rule === 'string') {
      if (pkgName === rule || pkgName.startsWith(rule.endsWith('/') ? rule : `${rule}/`)) {
        return true;
      }
    } else if (rule instanceof RegExp) {
      if (rule.test(pkgName)) return true;
    } else if (typeof rule === 'function') {
      if (rule(pkgName)) return true;
    }
  }
  return false;
}

function findPackageJsonPath(pkgName, searchDirs) {
  for (const dir of searchDirs) {
    if (!dir) continue;
    const candidate = path.join(dir, 'node_modules', ...pkgName.split('/'), 'package.json');
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }
  return null;
}

const STATIC_BARE_IMPORT_RE =
  /(?:^|[\n;])\s*(?:import|export)\s+(?:[^'"\n;]*?\s+from\s+)?['"]([^./'"\n][^'"\n]*)['"]/g;

function extractBareBasePkg(spec) {
  if (!spec || spec.startsWith('node:') || spec.startsWith('bun:')) return null;
  if (spec.startsWith('@')) {
    const parts = spec.split('/');
    return parts.length >= 2 ? `${parts[0]}/${parts[1]}` : null;
  }
  return spec.split('/')[0] || null;
}

function resolveExportEntryFile(packageRoot, pkgJson, subpathKey) {
  const exp = pkgJson?.exports?.[subpathKey];
  const pick = (val) => {
    if (!val) return null;
    if (typeof val === 'string') return val;
    if (typeof val === 'object') {
      for (const k of ['es2022', 'esm2022', 'fesm2022', 'module', 'import', 'browser', 'default']) {
        if (k in val) {
          const inner = pick(val[k]);
          if (inner) return inner;
        }
      }
    }
    return null;
  };
  const rel = pick(exp);
  if (!rel) return null;
  const abs = path.resolve(packageRoot, rel);
  return fs.existsSync(abs) && fs.statSync(abs).isFile() ? abs : null;
}

function hasMissingStaticExternalImports(entryFileAbs, searchDirs, installedCache) {
  if (!entryFileAbs) return false;
  let content;
  try {
    content = fs.readFileSync(entryFileAbs, 'utf8');
  } catch {
    return false;
  }
  STATIC_BARE_IMPORT_RE.lastIndex = 0;
  let m;
  while ((m = STATIC_BARE_IMPORT_RE.exec(content)) !== null) {
    const depPkg = extractBareBasePkg(m[1]);
    if (!depPkg) continue;
    let isInstalled = installedCache.get(depPkg);
    if (isInstalled === undefined) {
      isInstalled = Boolean(findPackageJsonPath(depPkg, searchDirs));
      installedCache.set(depPkg, isInstalled);
    }
    if (!isInstalled) {
      return true;
    }
  }
  return false;
}

/**
 * Discovers secondary entry points (e.g. `@angular/common/http`, `@angular/material/table`,
 * `rxjs/operators`) from a package's `exports` map in `package.json`.
 */
export function discoverSecondaryEntryPoints(pkgName, pkgJsonOrDir, skipList = DEFAULT_SKIP_LIST) {
  const secondaries = [];
  let pkgJson = pkgJsonOrDir;
  if (typeof pkgJsonOrDir === 'string') {
    const candidate = pkgJsonOrDir.endsWith('package.json')
      ? pkgJsonOrDir
      : path.join(pkgJsonOrDir, 'package.json');
    try {
      pkgJson = JSON.parse(fs.readFileSync(candidate, 'utf8'));
    } catch {
      return secondaries;
    }
  }
  const exportsField = pkgJson?.exports;
  if (!exportsField || typeof exportsField !== 'object') {
    return secondaries;
  }
  for (const [subpath, target] of Object.entries(exportsField)) {
    if (subpath === '.' || !subpath.startsWith('./')) continue;
    if (
      subpath.includes('*') ||
      subpath.endsWith('/') ||
      subpath.endsWith('package.json') ||
      subpath.endsWith('.json')
    ) {
      continue;
    }
    if (subpath.endsWith('.css') || subpath.endsWith('.scss') || subpath.endsWith('.sass') || subpath.endsWith('.min.js')) {
      continue;
    }
    // Check that target resolves to a JS/MJS entry (not pure CSS/JSON)
    const targetStr =
      typeof target === 'string'
        ? target
        : target?.default || target?.esm2022 || target?.es2022 || target?.import || target?.module;
    if (typeof targetStr === 'string' && /\.(?:css|scss|sass|json|d\.ts)$/i.test(targetStr)) {
      continue;
    }
    const fullSpec = `${pkgName}/${subpath.slice(2)}`;
    if (!isSkipped(fullSpec, skipList)) {
      secondaries.push(fullSpec);
    }
  }
  return secondaries;
}

/**
 * Helper matching `@angular-architects/native-federation`'s `shareAll(...)`:
 * marks all workspace `dependencies` (and optionally their secondary entry points) as shared.
 */
export function shareAll(config = {}) {
  return {
    __ngrsShareAll: true,
    singleton: config.singleton ?? true,
    strictVersion: config.strictVersion ?? true,
    requiredVersion: config.requiredVersion ?? 'auto',
    eager: Boolean(config.eager ?? false),
    transient: Boolean(config.transient ?? false),
    includeSecondaries: config.includeSecondaries ?? true,
  };
}

/**
 * Explicit shared packages helper matching `share({ ... })`.
 */
export function share(record = {}) {
  return { ...record };
}

function resolveSingleTsEntry(candidateBase) {
  const posixBase = candidateBase.replace(/\\/g, '/');
  if (posixBase.includes('/node_modules/') || /\.d\.[cm]?ts$/i.test(posixBase)) {
    return null;
  }
  const fileCandidates = [
    candidateBase,
    `${candidateBase}.ts`,
    `${candidateBase}.mts`,
    `${candidateBase}.tsx`,
    path.join(candidateBase, 'index.ts'),
    path.join(candidateBase, 'src', 'index.ts'),
  ];
  for (const f of fileCandidates) {
    if (!/\.d\.[cm]?ts$/i.test(f) && fs.existsSync(f) && fs.statSync(f).isFile()) {
      return f;
    }
  }
  return null;
}

function buildWorkspaceLibMeta(entryPath, workspaceRoot, foundTsconfig, opts) {
  let libRoot = path.dirname(entryPath);
  let libVersion = '0.0.0';
  let cur = path.dirname(entryPath);
  const resolvedWs = path.resolve(workspaceRoot);
  while (cur && cur.length > resolvedWs.length && cur.startsWith(resolvedWs)) {
    const libPkgJson = path.join(cur, 'package.json');
    const libProjectJson = path.join(cur, 'project.json');
    if (fs.existsSync(libPkgJson)) {
      libRoot = cur;
      try {
        const pkg = JSON.parse(fs.readFileSync(libPkgJson, 'utf8'));
        if (pkg?.version) libVersion = pkg.version;
      } catch {}
      break;
    }
    if (fs.existsSync(libProjectJson)) {
      libRoot = cur;
      break;
    }
    cur = path.dirname(cur);
  }
  return {
    singleton: opts.singleton ?? true,
    strictVersion: opts.strictVersion ?? false,
    requiredVersion: opts.requiredVersion || 'auto',
    eager: Boolean(opts.eager),
    version: libVersion,
    isWorkspaceLib: true,
    entryPath,
    libRoot,
    tsconfigPath: foundTsconfig,
  };
}

function matchRequestedPattern(alias, requestedPatterns) {
  if (!requestedPatterns) return true;
  for (const pat of requestedPatterns) {
    if (pat === alias) return true;
    if (pat.includes('*')) {
      const [pre, post = ''] = pat.split('*');
      if (alias.startsWith(pre) && alias.endsWith(post) && alias.length >= pre.length + post.length) {
        return true;
      }
    }
  }
  return false;
}

function expandWildcardPathMapping(aliasKey, rawTarget, baseDir, requestedPatterns) {
  const starIdx = aliasKey.indexOf('*');
  const targetStarIdx = rawTarget.indexOf('*');
  if (starIdx === -1 || targetStarIdx === -1) return [];

  const aliasPrefix = aliasKey.slice(0, starIdx);
  const aliasSuffix = aliasKey.slice(starIdx + 1);
  const targetPrefix = rawTarget.slice(0, targetStarIdx);
  const targetSuffix = rawTarget.slice(targetStarIdx + 1);

  // Fast path: if requestedPatterns only has exact aliases (no `*`), directly substitute without scanning disk!
  if (requestedPatterns && requestedPatterns.every((p) => !p.includes('*'))) {
    const results = [];
    for (const reqAlias of requestedPatterns) {
      if (
        reqAlias.startsWith(aliasPrefix) &&
        reqAlias.endsWith(aliasSuffix) &&
        reqAlias.length > aliasPrefix.length + aliasSuffix.length
      ) {
        const matched = reqAlias.slice(aliasPrefix.length, reqAlias.length - aliasSuffix.length);
        const candidateBase = path.resolve(baseDir, `${targetPrefix}${matched}${targetSuffix}`);
        const entryPath = resolveSingleTsEntry(candidateBase);
        if (entryPath) {
          results.push({ alias: reqAlias, entryPath });
        }
      }
    }
    return results;
  }

  // Directory scan for wildcard expansion (e.g. `"@myorg/*": ["libs/*/src/index.ts"]`)
  const scanBase = path.resolve(baseDir, targetPrefix);
  if (!fs.existsSync(scanBase) || !fs.statSync(scanBase).isDirectory()) {
    return [];
  }

  const results = [];
  let entries;
  try {
    entries = fs.readdirSync(scanBase, { withFileTypes: true });
  } catch {
    return [];
  }

  for (const ent of entries) {
    if (!ent.isDirectory() || ent.name.startsWith('.') || ent.name === 'node_modules') {
      continue;
    }
    const candidateAlias = `${aliasPrefix}${ent.name}${aliasSuffix}`;
    if (!matchRequestedPattern(candidateAlias, requestedPatterns)) {
      continue;
    }
    const candidateBase = path.resolve(baseDir, `${targetPrefix}${ent.name}${targetSuffix}`);
    const entryPath = resolveSingleTsEntry(candidateBase);
    if (entryPath) {
      results.push({ alias: candidateAlias, entryPath });
    }
  }
  return results;
}

/**
 * Discovers Nx / TypeScript workspace libraries declared in `tsconfig.base.json` (or `tsconfig.json`)
 * under `compilerOptions.paths` — supporting BOTH exact keys and wildcard `*` mappings
 * (e.g. `@myorg/<name>` -> `libs/<name>/src/index.ts`).
 *
 * When `sharedMappings` is an array of specific names (or patterns), ONLY those matching entries
 * are resolved (zero unnecessary disk scanning or bundling of unrelated workspace libraries).
 */
export function discoverTsconfigSharedMappings(
  workspaceRoot,
  { tsconfigPath, sharedMappings, skipList = DEFAULT_SKIP_LIST } = {},
) {
  if (!sharedMappings || !workspaceRoot) {
    return {};
  }

  let requestedPatterns = null;
  let customTsconfig = tsconfigPath || null;
  let defaultSingleton = true;
  let defaultStrictVersion = false;

  if (Array.isArray(sharedMappings)) {
    requestedPatterns = sharedMappings.filter((s) => typeof s === 'string' && s.length > 0);
    if (requestedPatterns.length === 0) return {};
  } else if (typeof sharedMappings === 'object') {
    if (Array.isArray(sharedMappings.paths)) {
      requestedPatterns = sharedMappings.paths.filter((s) => typeof s === 'string' && s.length > 0);
      if (requestedPatterns.length === 0) return {};
    }
    if (sharedMappings.tsconfig) {
      customTsconfig = sharedMappings.tsconfig;
    }
    if (sharedMappings.singleton !== undefined) {
      defaultSingleton = Boolean(sharedMappings.singleton);
    }
    if (sharedMappings.strictVersion !== undefined) {
      defaultStrictVersion = Boolean(sharedMappings.strictVersion);
    }
  }

  const tsconfigCandidates = customTsconfig
    ? [path.resolve(workspaceRoot, customTsconfig)]
    : [
        path.join(workspaceRoot, 'tsconfig.base.json'),
        path.join(workspaceRoot, 'tsconfig.json'),
      ];

  let foundTsconfig = null;
  for (const candidate of tsconfigCandidates) {
    if (fs.existsSync(candidate)) {
      foundTsconfig = candidate;
      break;
    }
  }
  if (!foundTsconfig) {
    return {};
  }

  // Walk `extends` chain from base -> leaf so passing `tsconfig.app.json` (or `tsconfig.app.ngrs.json`)
  // inherits `baseUrl` and `paths` from `tsconfig.base.json` while honoring child `paths` overrides.
  const chain = [];
  const seenCfg = new Set();
  let curCfg = foundTsconfig;
  while (curCfg && !seenCfg.has(curCfg) && fs.existsSync(curCfg)) {
    seenCfg.add(curCfg);
    let parsedCfg;
    try {
      parsedCfg = parseJsonc(fs.readFileSync(curCfg, 'utf8'));
    } catch {
      break;
    }
    const cfgDir = path.dirname(curCfg);
    const cOpts = parsedCfg?.compilerOptions || {};
    chain.push({
      file: curCfg,
      dir: cfgDir,
      baseUrl: typeof cOpts.baseUrl === 'string' && cOpts.baseUrl.length > 0 ? cOpts.baseUrl : undefined,
      paths: cOpts.paths && typeof cOpts.paths === 'object' ? cOpts.paths : undefined,
    });
    const ext = parsedCfg?.extends;
    const extSpec = Array.isArray(ext) ? ext[ext.length - 1] : ext;
    if (typeof extSpec === 'string' && extSpec.trim()) {
      const trimmed = extSpec.trim();
      const cand = path.resolve(cfgDir, trimmed);
      curCfg =
        fs.existsSync(cand) && fs.statSync(cand).isFile()
          ? cand
          : fs.existsSync(`${cand}.json`)
            ? `${cand}.json`
            : fs.existsSync(path.join(cand, 'tsconfig.json'))
              ? path.join(cand, 'tsconfig.json')
              : null;
    } else {
      curCfg = null;
    }
  }

  chain.reverse();
  let baseDir = path.dirname(foundTsconfig);
  let pathsMap = null;
  let pathsOwnerTsconfig = foundTsconfig;
  for (const item of chain) {
    if (item.baseUrl) {
      baseDir = path.resolve(item.dir, item.baseUrl);
    }
    if (item.paths) {
      pathsMap = item.paths;
      pathsOwnerTsconfig = item.file;
      if (item.baseUrl) {
        baseDir = path.resolve(item.dir, item.baseUrl);
      }
    }
  }
  if (!pathsMap || typeof pathsMap !== 'object') {
    return {};
  }
  foundTsconfig = pathsOwnerTsconfig;

  const resolvedMappings = {};
  const opts = { singleton: defaultSingleton, strictVersion: defaultStrictVersion };

  for (const [aliasKey, targets] of Object.entries(pathsMap)) {
    if (!aliasKey || !Array.isArray(targets) || targets.length === 0) {
      continue;
    }
    const rawTarget = targets[0];
    if (typeof rawTarget !== 'string') continue;

    if (aliasKey.includes('*')) {
      const expanded = expandWildcardPathMapping(aliasKey, rawTarget, baseDir, requestedPatterns);
      for (const { alias, entryPath } of expanded) {
        if (!isSkipped(alias, skipList)) {
          resolvedMappings[alias] = buildWorkspaceLibMeta(
            entryPath,
            workspaceRoot,
            foundTsconfig,
            opts,
          );
        }
      }
      continue;
    }

    if (!matchRequestedPattern(aliasKey, requestedPatterns)) {
      continue;
    }
    if (isSkipped(aliasKey, skipList)) {
      continue;
    }

    const entryPath = resolveSingleTsEntry(path.resolve(baseDir, rawTarget));
    if (!entryPath) continue;

    resolvedMappings[aliasKey] = buildWorkspaceLibMeta(
      entryPath,
      workspaceRoot,
      foundTsconfig,
      opts,
    );
  }

  return resolvedMappings;
}

/**
 * Defines a Native Federation configuration (`federation.config.mjs` / `federation.config.js`).
 */
export function withNativeFederation(config = {}) {
  const normalizedRemotes = [];
  if (Array.isArray(config.remotes)) {
    for (const r of config.remotes) {
      if (typeof r === 'string' && r) normalizedRemotes.push(r);
      else if (Array.isArray(r) && typeof r[0] === 'string' && r[0]) normalizedRemotes.push(r[0]);
    }
  } else if (config.remotes && typeof config.remotes === 'object') {
    normalizedRemotes.push(...Object.keys(config.remotes));
  }

  let mergedShared = config.shared ? { ...config.shared } : shareAll();
  if (Array.isArray(config.additionalShared)) {
    for (const item of config.additionalShared) {
      if (Array.isArray(item) && typeof item[0] === 'string') {
        mergedShared[item[0]] = item[1] || { singleton: true, requiredVersion: 'auto' };
      } else if (item && typeof item === 'object' && typeof item.libraryName === 'string') {
        mergedShared[item.libraryName] = item.sharedConfig || {
          singleton: true,
          requiredVersion: 'auto',
        };
      }
    }
  }

  return {
    name: config.name || '',
    remotes: normalizedRemotes,
    rawRemotes: config.remotes,
    exposes: { ...(config.exposes || {}) },
    shared: mergedShared,
    sharedMappings: config.sharedMappings ?? false,
    skip: [...DEFAULT_SKIP_LIST, ...(Array.isArray(config.skip) ? config.skip : [])],
    features: {
      ignoreUnusedDeps: Boolean(config.features?.ignoreUnusedDeps ?? false),
      ...(config.features || {}),
    },
  };
}

/**
 * Resolves `shared` config (expanding `shareAll(...)` against workspace `package.json` and
 * discovering Angular secondary entry points) into a normalized map:
 *   `pkgSpecifier -> { singleton, strictVersion, requiredVersion, version, packageInfo }`
 */
export function resolveSharedDependencies(
  federationConfig,
  { workspaceRoot, projectRoot, tsconfigPath } = {},
) {
  const skipList = Array.isArray(federationConfig?.skip)
    ? federationConfig.skip
    : DEFAULT_SKIP_LIST;
  const searchDirs = [projectRoot, workspaceRoot, process.cwd()].filter(Boolean);

  // Locate root package.json dependencies
  let rootDeps = {};
  for (const dir of [projectRoot, workspaceRoot]) {
    if (!dir) continue;
    const pkgPath = path.join(dir, 'package.json');
    if (fs.existsSync(pkgPath)) {
      try {
        const parsed = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
        rootDeps = { ...(parsed.dependencies || {}), ...rootDeps };
      } catch {
        // Ignore malformed package.json
      }
    }
  }

  /** @type {Record<string, { singleton: boolean, strictVersion: boolean, requiredVersion: string, version: string, entryPoint?: string, isSecondary?: boolean }>} */
  const resolved = {};
  const installedPkgCache = new Map();

  const addSharedEntry = (spec, opts, fallbackVersion) => {
    if (isSkipped(spec, skipList)) return;
    const parts = spec.startsWith('@') ? spec.split('/').slice(0, 2) : [spec.split('/')[0]];
    const basePkg = parts.join('/');
    const pkgJsonPath = findPackageJsonPath(basePkg, searchDirs);
    if (!pkgJsonPath) return;
    installedPkgCache.set(basePkg, true);

    let pkgJson;
    try {
      pkgJson = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
    } catch {
      return;
    }
    const packageRoot = path.dirname(pkgJsonPath);
    const installedVersion = pkgJson.version || '0.0.0';
    const requiredVersion =
      opts.requiredVersion && opts.requiredVersion !== 'auto'
        ? opts.requiredVersion
        : fallbackVersion || `^${installedVersion}`;

    resolved[spec] = {
      singleton: opts.singleton ?? true,
      strictVersion: opts.strictVersion ?? false,
      requiredVersion,
      eager: Boolean(opts.eager),
      version: installedVersion,
      packageRoot,
      pkgJson,
    };

    if (opts.includeSecondaries !== false && spec === basePkg) {
      const secondaries = discoverSecondaryEntryPoints(basePkg, pkgJson, skipList);
      for (const sec of secondaries) {
        if (resolved[sec]) continue;
        const subpathKey = `./${sec.slice(basePkg.length + 1)}`;
        const secEntryAbs = resolveExportEntryFile(packageRoot, pkgJson, subpathKey);
        if (hasMissingStaticExternalImports(secEntryAbs, searchDirs, installedPkgCache)) {
          continue;
        }
        resolved[sec] = {
          singleton: opts.singleton ?? true,
          strictVersion: opts.strictVersion ?? false,
          requiredVersion,
          eager: Boolean(opts.eager),
          version: installedVersion,
          packageRoot,
          pkgJson,
          isSecondary: true,
        };
      }
    }
  };

  const SHARE_ALL_META_KEYS = new Set([
    '__ngrsShareAll',
    'singleton',
    'strictVersion',
    'requiredVersion',
    'eager',
    'transient',
    'includeSecondaries',
  ]);

  const rawShared = federationConfig?.shared;
  /** @type {Array<{ spec: string, opts: any }>} */
  const explicitWorkspaceCandidates = [];

  if (rawShared && typeof rawShared === 'object') {
    if (rawShared.__ngrsShareAll) {
      for (const [pkgName, verRange] of Object.entries(rootDeps)) {
        addSharedEntry(pkgName, rawShared, verRange);
      }
    }
    for (const [spec, entryOpts] of Object.entries(rawShared)) {
      if (SHARE_ALL_META_KEYS.has(spec)) continue;
      if (entryOpts && typeof entryOpts === 'object') {
        const before = Boolean(resolved[spec]);
        if (!spec.includes('*')) {
          addSharedEntry(spec, entryOpts, rootDeps[spec]);
        }
        // If not found in node_modules (or contains wildcard `*`), resolve via tsconfig.base.json#paths!
        if (!resolved[spec] && !before) {
          explicitWorkspaceCandidates.push({ spec, opts: entryOpts });
        }
      }
    }
  }

  // Resolve ONLY explicitly listed Nx workspace libraries in `shared` via `tsconfig.base.json#paths`
  if (explicitWorkspaceCandidates.length > 0) {
    const requestedSpecs = explicitWorkspaceCandidates.map((c) => c.spec);
    const matchedLibs = discoverTsconfigSharedMappings(workspaceRoot, {
      tsconfigPath,
      sharedMappings: requestedSpecs,
      skipList,
    });
    for (const [alias, libInfo] of Object.entries(matchedLibs)) {
      const explicit = explicitWorkspaceCandidates.find(
        (c) => c.spec === alias || matchRequestedPattern(alias, [c.spec]),
      );
      resolved[alias] = {
        ...libInfo,
        ...(explicit?.opts?.singleton !== undefined ? { singleton: explicit.opts.singleton } : {}),
        ...(explicit?.opts?.strictVersion !== undefined
          ? { strictVersion: explicit.opts.strictVersion }
          : {}),
        ...(explicit?.opts?.requiredVersion ? { requiredVersion: explicit.opts.requiredVersion } : {}),
        ...(explicit?.opts?.eager !== undefined ? { eager: Boolean(explicit.opts.eager) } : {}),
      };
    }
  }

  // Optional `sharedMappings` (`['@myorg/auth', '@myorg/core/*']` or `true`)
  if (federationConfig?.sharedMappings) {
    const workspaceLibs = discoverTsconfigSharedMappings(workspaceRoot, {
      tsconfigPath,
      sharedMappings: federationConfig.sharedMappings,
      skipList,
    });
    for (const [alias, libInfo] of Object.entries(workspaceLibs)) {
      if (!resolved[alias]) {
        resolved[alias] = libInfo;
      }
    }
  }

  return resolved;
}

const IMPORT_SPEC_RE =
  /(?:(?:import|export)\s+(?:[^'"\n;]*?\s+from\s+)?|import\s*\(\s*)['"]([^'"\n]+)['"]/g;

function scanImportsInDir(rootDir, visitedDirs, outSpecs) {
  if (!rootDir || visitedDirs.has(rootDir) || !fs.existsSync(rootDir)) return;
  visitedDirs.add(rootDir);
  const walk = (dir) => {
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      if (
        ent.name === 'node_modules' ||
        ent.name === 'dist' ||
        ent.name.startsWith('.') ||
        ent.name.endsWith('.spec.ts') ||
        ent.name.endsWith('.test.ts')
      ) {
        continue;
      }
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        walk(full);
      } else if (ent.isFile() && /\.[cm]?[jt]sx?$/.test(ent.name)) {
        try {
          const text = fs.readFileSync(full, 'utf8');
          IMPORT_SPEC_RE.lastIndex = 0;
          let m;
          while ((m = IMPORT_SPEC_RE.exec(text)) !== null) {
            const spec = m[1];
            if (spec && !spec.startsWith('.') && !spec.startsWith('/')) {
              outSpecs.add(spec);
            }
          }
        } catch {}
      }
    }
  };
  walk(rootDir);
}

/**
 * Filters `sharedMap` down to only packages actually imported by the application (plus transitive
 * imports of used Nx workspace libraries and required `@angular/core/primitives/*` subpaths).
 */
export function filterUnusedSharedDependencies(sharedMap, sourceRoot) {
  const usedSpecs = new Set();
  const visitedDirs = new Set();
  scanImportsInDir(sourceRoot, visitedDirs, usedSpecs);

  // Transitively scan used Nx workspace libs AND used npm shared entry files so transitive shared
  // dependencies (e.g. `@backbase/accesscontrol-v3-http-ang` -> `@angular/common/http`) are retained!
  const scannedNpmEntries = new Set();
  let expanded = true;
  while (expanded) {
    expanded = false;
    for (const [spec, meta] of Object.entries(sharedMap)) {
      if (!usedSpecs.has(spec)) continue;
      if (meta?.isWorkspaceLib) {
        const libDir = meta.libRoot || path.dirname(meta.entryPath);
        if (!visitedDirs.has(libDir)) {
          scanImportsInDir(libDir, visitedDirs, usedSpecs);
          expanded = true;
        }
      } else if (meta?.packageRoot && meta?.pkgJson && !scannedNpmEntries.has(spec)) {
        scannedNpmEntries.add(spec);
        const basePkg = extractBareBasePkg(spec);
        const subpathKey =
          basePkg && spec.length > basePkg.length ? `./${spec.slice(basePkg.length + 1)}` : '.';
        const entryAbs = resolveExportEntryFile(meta.packageRoot, meta.pkgJson, subpathKey);
        if (entryAbs && fs.existsSync(entryAbs)) {
          try {
            const text = fs.readFileSync(entryAbs, 'utf8');
            IMPORT_SPEC_RE.lastIndex = 0;
            let m;
            while ((m = IMPORT_SPEC_RE.exec(text)) !== null) {
              const depSpec = m[1];
              if (depSpec && !depSpec.startsWith('.') && !depSpec.startsWith('/') && !usedSpecs.has(depSpec)) {
                usedSpecs.add(depSpec);
                expanded = true;
              }
            }
          } catch {}
        }
      }
    }
  }

  // Always retain `@angular/common` when any `@angular/common/*` secondary (e.g. `@angular/common/http`)
  // is used so `XhrFactory` and shared platform tokens stay paired!
  if ([...usedSpecs].some((s) => s.startsWith('@angular/common/')) && sharedMap['@angular/common']) {
    usedSpecs.add('@angular/common');
  }

  // Always retain Angular runtime primitives & tslib/rxjs when `@angular/core` is used
  if (usedSpecs.has('@angular/core')) {
    for (const spec of Object.keys(sharedMap)) {
      if (
        spec.startsWith('@angular/core/primitives/') ||
        spec === 'tslib' ||
        spec === 'rxjs' ||
        spec === 'rxjs/operators'
      ) {
        usedSpecs.add(spec);
      }
    }
  }

  const filtered = {};
  for (const [spec, meta] of Object.entries(sharedMap)) {
    if (usedSpecs.has(spec)) {
      filtered[spec] = meta;
    }
  }
  return filtered;
}

/**
 * Loads `federation.config.mjs` / `federation.config.js` / `federation.config.cjs`.
 */
export async function loadFederationConfig(workspaceRoot, projectRoot, configPath) {
  const candidates = [];
  if (configPath) {
    candidates.push(path.resolve(workspaceRoot, configPath));
    if (projectRoot) candidates.push(path.resolve(projectRoot, configPath));
  } else {
    for (const dir of [projectRoot, workspaceRoot].filter(Boolean)) {
      candidates.push(
        path.join(dir, 'federation.config.mjs'),
        path.join(dir, 'federation.config.js'),
        path.join(dir, 'federation.config.cjs'),
        path.join(dir, 'module-federation.config.ts'),
        path.join(dir, 'module-federation.config.mts'),
        path.join(dir, 'module-federation.config.mjs'),
        path.join(dir, 'module-federation.config.js'),
      );
    }
  }

  for (const absPath of candidates) {
    if (fs.existsSync(absPath)) {
      let mod;
      if (/\.[cm]?ts$/i.test(absPath)) {
        const { transformAngularFiles } = localRequire('@ngrs/compiler');
        const tsSource = fs.readFileSync(absPath, 'utf8');
        const transformed = transformAngularFiles([{ path: absPath, content: tsSource }], {
          compilationMode: 'experimental-local',
        });
        const jsCode = transformed?.files?.[0]?.js;
        if (jsCode) {
          const cacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-mf-cfg');
          fs.mkdirSync(cacheDir, { recursive: true });
          const tmpMjs = path.join(
            cacheDir,
            `${path.basename(absPath)}.${Date.now()}-${Math.random().toString(36).slice(2)}.mjs`,
          );
          fs.writeFileSync(tmpMjs, jsCode, 'utf8');
          try {
            mod = await import(pathToFileURL(tmpMjs).href);
          } finally {
            try {
              fs.unlinkSync(tmpMjs);
              fs.rmdirSync(cacheDir);
            } catch {}
          }
        } else {
          mod = await import(`${pathToFileURL(absPath).href}?t=${Date.now()}`);
        }
      } else {
        mod = await import(`${pathToFileURL(absPath).href}?t=${Date.now()}`);
      }
      const cfg = mod.default ?? mod;
      return { config: withNativeFederation(cfg), configPath: absPath };
    }
  }

  return { config: withNativeFederation({}), configPath: null };
}
