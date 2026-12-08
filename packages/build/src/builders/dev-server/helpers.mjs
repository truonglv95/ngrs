import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { parse as parseJsonc } from 'jsonc-parser';
import { lookup as lookupMimeType } from 'mrmime';
import { toPosixPath } from '../../workspace.mjs';

export const STATIC_IMPORT_RE =
  /(?:^|[\n;])\s*(?:import|export)\s+(?:[^'"\n;]*?\s+from\s+)?['"]([^'"]+)['"]/g;
export const DYNAMIC_IMPORT_RE = /\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)/g;
export const INLINE_MAP_TAIL_RE =
  /\n?\/\/# sourceMappingURL=data:application\/json;(?:charset=utf-8;)?base64,[A-Za-z0-9+/=]+\s*$/;
const IGNORED_BASEURL_DIRS = new Set(['node_modules', 'dist', 'out-tsc', 'coverage', '.git']);
export const DEV_VITE_SPECIAL_QUERY_RE = /[?&](?:worker|sharedworker|raw|url|inline)\b/;
export const DEV_ASSET_OR_STYLE_EXT_RE =
  /\.(?:css|scss|sass|less|styl|svg|png|jpe?g|gif|webp|avif|ico|woff2?|ttf|eot|otf|wasm|mp3|mp4|webm|ogg|wav|pdf|txt|html?)$/i;

export function stripDevQueryAndHash(id) {
  const qIdx = id.search(/[?#]/);
  return qIdx === -1 ? id : id.slice(0, qIdx);
}

export function getDevQueryAndHash(id) {
  const qIdx = id.search(/[?#]/);
  return qIdx === -1 ? '' : id.slice(qIdx);
}

export function isInsideDirPrefixes(posixPath, dirPrefixes) {
  for (let i = 0; i < dirPrefixes.length; i++) {
    const p = dirPrefixes[i];
    if (posixPath === p || posixPath.startsWith(p + '/')) {
      return true;
    }
  }
  return false;
}

export function resolveDevPolyfillSpecifier(specifier, workspaceRoot, projectRoot) {
  const candidateWorkspace = path.resolve(workspaceRoot, specifier);
  if (
    !/[\\/]node_modules[\\/]/.test(candidateWorkspace) &&
    fs.existsSync(candidateWorkspace) &&
    fs.statSync(candidateWorkspace).isFile()
  ) {
    return toPosixPath(candidateWorkspace);
  }
  if (projectRoot) {
    const candidateProject = path.resolve(projectRoot, specifier);
    if (
      !/[\\/]node_modules[\\/]/.test(candidateProject) &&
      fs.existsSync(candidateProject) &&
      fs.statSync(candidateProject).isFile()
    ) {
      return toPosixPath(candidateProject);
    }
  }
  return specifier;
}

export function isSpecExcludedFromPrebundle(specifier, excludeList) {
  for (let i = 0; i < excludeList.length; i++) {
    const ex = excludeList[i];
    if (specifier === ex || specifier.startsWith(`${ex}/`)) {
      return true;
    }
  }
  return false;
}

export function canResolveBareSpecifier(specifier, searchDirs, aliasPrefixes = []) {
  if (!specifier || specifier.startsWith('node:') || /^(?:https?:|data:|blob:)/i.test(specifier)) {
    return false;
  }
  for (let i = 0; i < aliasPrefixes.length; i++) {
    const p = aliasPrefixes[i];
    if (specifier === p || specifier.startsWith(`${p}/`)) {
      return true;
    }
  }
  for (let i = 0; i < searchDirs.length; i++) {
    const dir = searchDirs[i];
    if (!dir) continue;
    try {
      const req = createRequire(path.join(dir, 'package.json'));
      req.resolve(specifier);
      return true;
    } catch {
      // Try next base directory
    }
  }
  return false;
}

export function toViteRootOrFsUrl(absFile, workspaceRoot, suffix = '') {
  const posixAbs = toPosixPath(path.resolve(absFile));
  const posixRoot = toPosixPath(path.resolve(workspaceRoot)).replace(/\/+$/, '');
  if (posixAbs.startsWith(`${posixRoot}/`) && !posixAbs.includes('/node_modules/')) {
    return posixAbs.slice(posixRoot.length) + suffix;
  }
  return `/@fs/${posixAbs.replace(/^\/+/, '')}${suffix}`;
}

export function shortHash(text) {
  return createHash('sha256').update(text).digest('hex').slice(0, 8).toUpperCase();
}

export function rewriteDevGlobalCssUrls(css, entryDirs, loadedFiles, appOptions, mediaRouteMap) {
  if (!css || !css.includes('url(') || !mediaRouteMap) {
    return css;
  }
  const searchDirSet = new Set();
  const addDir = (d) => {
    if (d && typeof d === 'string') {
      searchDirSet.add(path.resolve(appOptions.workspaceRoot, d));
    }
  };
  for (const d of entryDirs || []) addDir(d);
  for (const f of loadedFiles || []) {
    if (f && typeof f === 'string') {
      addDir(path.dirname(f));
    }
  }
  for (const inc of appOptions.stylePreprocessorOptions?.includePaths || []) addDir(inc);
  addDir(appOptions.projectSourceRoot);
  addDir(appOptions.projectRoot);
  addDir(appOptions.workspaceRoot);
  const searchDirs = [...searchDirSet];

  const resolveMediaFile = (cleanRel) => {
    const stripped = cleanRel.startsWith('~') ? cleanRel.slice(1) : cleanRel;
    for (const dir of searchDirs) {
      const candidate = path.resolve(dir, stripped);
      try {
        if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
          return candidate;
        }
      } catch {
        // Ignore stat error
      }
    }
    if (!stripped.startsWith('.') && !path.isAbsolute(stripped)) {
      for (const root of [appOptions.projectRoot, appOptions.workspaceRoot]) {
        if (!root) continue;
        const nmCandidate = path.resolve(root, 'node_modules', stripped);
        try {
          if (fs.existsSync(nmCandidate) && fs.statSync(nmCandidate).isFile()) {
            return nmCandidate;
          }
        } catch {
          // Ignore stat error
        }
      }
    }
    return null;
  };

  return css.replace(
    /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)'"\s]+))\s*\)/gi,
    (full, dq, sq, bare) => {
      const rawUrl = (dq ?? sq ?? bare ?? '').trim();
      if (
        !rawUrl ||
        /^(?:data:|https?:|\/\/|#|\/|var\()/i.test(rawUrl)
      ) {
        return full;
      }
      const qIdx = rawUrl.search(/[?#]/);
      const cleanRel = qIdx === -1 ? rawUrl : rawUrl.slice(0, qIdx);
      const suffix = qIdx === -1 ? '' : rawUrl.slice(qIdx);
      if (!cleanRel) return full;
      const absFile = resolveMediaFile(cleanRel);
      if (!absFile) return full;
      const mediaKey = `${shortHash(toPosixPath(absFile))}-${path.basename(absFile)}`;
      mediaRouteMap.set(mediaKey, absFile);
      const quote = dq !== undefined ? '"' : sq !== undefined ? "'" : '"';
      return `url(${quote}/@ngrs/media/${encodeURIComponent(mediaKey)}${suffix}${quote})`;
    },
  );
}

function resolveExtendedTsconfigFile(fromConfigPath, extendsSpec) {
  if (!extendsSpec || typeof extendsSpec !== 'string') return null;
  const fromDir = path.dirname(fromConfigPath);
  if (extendsSpec.startsWith('.') || path.isAbsolute(extendsSpec)) {
    const base = path.resolve(fromDir, extendsSpec);
    for (const candidate of [base, `${base}.json`, path.join(base, 'tsconfig.json')]) {
      if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
        return candidate;
      }
    }
    return null;
  }
  try {
    const req = createRequire(fromConfigPath);
    return req.resolve(extendsSpec);
  } catch {
    return null;
  }
}

export function loadDevServerTsconfigPathMappings(tsconfigFile, visited = new Set()) {
  if (!tsconfigFile) return [];
  const absConfig = path.resolve(tsconfigFile);
  if (visited.has(absConfig) || !fs.existsSync(absConfig)) {
    return [];
  }
  visited.add(absConfig);

  let parsed;
  try {
    parsed = parseJsonc(fs.readFileSync(absConfig, 'utf8'));
  } catch {
    return [];
  }
  if (!parsed || typeof parsed !== 'object') {
    return [];
  }

  let inherited = [];
  if (typeof parsed.extends === 'string') {
    const parent = resolveExtendedTsconfigFile(absConfig, parsed.extends);
    if (parent) inherited = loadDevServerTsconfigPathMappings(parent, visited);
  } else if (Array.isArray(parsed.extends)) {
    for (const ext of parsed.extends) {
      const parent = resolveExtendedTsconfigFile(absConfig, ext);
      if (parent) inherited.push(...loadDevServerTsconfigPathMappings(parent, visited));
    }
  }

  const configDir = path.dirname(absConfig);
  const opts = parsed.compilerOptions || {};
  const hasExplicitBaseUrl = typeof opts.baseUrl === 'string' && opts.baseUrl.length > 0;
  const rawPaths = opts.paths;
  if ((!rawPaths || typeof rawPaths !== 'object') && !hasExplicitBaseUrl) {
    return inherited;
  }

  const baseDir = hasExplicitBaseUrl ? path.resolve(configDir, opts.baseUrl) : configDir;
  const own = [];
  if (rawPaths && typeof rawPaths === 'object') {
    for (const [pattern, targets] of Object.entries(rawPaths)) {
      if (!Array.isArray(targets) || targets.length === 0) continue;
      const starIdx = pattern.indexOf('*');
      own.push({
        pattern,
        hasWildcard: starIdx !== -1,
        prefix: starIdx === -1 ? pattern : pattern.slice(0, starIdx),
        suffix: starIdx === -1 ? '' : pattern.slice(starIdx + 1),
        targets: targets
          .filter((t) => typeof t === 'string')
          .map((t) => path.resolve(baseDir, t)),
      });
    }
  }

  if (hasExplicitBaseUrl && fs.existsSync(baseDir)) {
    try {
      for (const dirent of fs.readdirSync(baseDir, { withFileTypes: true })) {
        if (!dirent.isDirectory()) continue;
        const dirName = dirent.name;
        if (dirName.startsWith('.') || IGNORED_BASEURL_DIRS.has(dirName)) continue;
        own.push({
          pattern: `${dirName}/*`,
          hasWildcard: true,
          prefix: `${dirName}/`,
          suffix: '',
          targets: [path.resolve(baseDir, dirName, '*')],
        });
      }
    } catch {
      // Ignore unreadable baseUrl directory
    }
  }

  return [...own, ...inherited];
}

function resolveCandidateTargetFile(absCandidate, replacementMap) {
  const candidates = [absCandidate];
  if (/\.[cm]?js$/.test(absCandidate)) {
    candidates.push(absCandidate.replace(/\.[cm]?js$/, '.ts'));
    candidates.push(absCandidate.replace(/\.[cm]?js$/, '.mts'));
  } else if (!path.extname(absCandidate) || !/\.[cm]?[jt]sx?$/.test(absCandidate)) {
    candidates.push(
      `${absCandidate}.ts`,
      `${absCandidate}.tsx`,
      `${absCandidate}.mts`,
      `${absCandidate}.js`,
      `${absCandidate}.mjs`,
      path.join(absCandidate, 'index.ts'),
      path.join(absCandidate, 'index.js'),
    );
  }
  for (const cand of candidates) {
    if (/\.d\.[cm]?ts$/i.test(cand)) continue;
    const replaced = replacementMap.get(cand) ?? cand;
    if (!/\.d\.[cm]?ts$/i.test(replaced) && fs.existsSync(replaced) && fs.statSync(replaced).isFile()) {
      return replaced;
    }
  }
  return null;
}

export function resolveProjectImportSpecifier(fromFile, specifier, replacementMap, tsconfigMappings) {
  if (!specifier || specifier.startsWith('\0')) {
    return null;
  }
  if (specifier.startsWith('.')) {
    return resolveCandidateTargetFile(
      path.resolve(path.dirname(fromFile), specifier),
      replacementMap,
    );
  }
  for (const entry of tsconfigMappings) {
    if (!entry.hasWildcard) {
      if (specifier !== entry.pattern) continue;
      for (const targetAbs of entry.targets) {
        const hit = resolveCandidateTargetFile(targetAbs, replacementMap);
        if (hit) return hit;
      }
    } else if (
      specifier.startsWith(entry.prefix) &&
      specifier.endsWith(entry.suffix) &&
      specifier.length >= entry.prefix.length + entry.suffix.length
    ) {
      const matchedWildcard = specifier.slice(
        entry.prefix.length,
        specifier.length - entry.suffix.length,
      );
      for (const targetPattern of entry.targets) {
        const substituted = targetPattern.replace('*', matchedWildcard);
        const hit = resolveCandidateTargetFile(substituted, replacementMap);
        if (hit) return hit;
      }
    }
  }
  return null;
}

export function resolveNodeModulesPolyfillBytes(specifier, workspaceRoot, projectRoot, seenFiles) {
  const anchorFiles = [
    projectRoot ? path.join(projectRoot, 'package.json') : null,
    path.join(workspaceRoot, 'package.json'),
  ].filter((p) => p && fs.existsSync(p));

  for (const anchor of anchorFiles) {
    try {
      const req = createRequire(anchor);
      const resolved = req.resolve(specifier);
      if (resolved && fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
        if (seenFiles.has(resolved)) {
          return 0;
        }
        seenFiles.add(resolved);
        return fs.statSync(resolved).size;
      }
    } catch {
      // Try next anchor
    }
  }
  return 0;
}

export function pathnameWithoutBasePath(rawUrl, basePath) {
  const parsed = new URL(rawUrl, 'http://localhost');
  const pathname = decodeURIComponent(parsed.pathname);
  if (basePath && basePath !== '/' && pathname.startsWith(basePath)) {
    return '/' + pathname.slice(basePath.length).replace(/^\/+/, '');
  }
  return pathname;
}

export function lookupMime(filePathOrUrl) {
  const clean = filePathOrUrl.split('?')[0];
  const ext = path.extname(clean).toLowerCase();
  if (ext === '.ico') {
    return 'image/x-icon';
  }
  return (ext && lookupMimeType(ext)) || undefined;
}

export function weakEtag(buf) {
  const hash = createHash('sha1').update(buf).digest('hex').slice(0, 16);
  return `W/"${buf.byteLength}-${hash}"`;
}

export function resolveLocalModulePath(fromFile, specifier, replacementMap) {
  const base = path.resolve(path.dirname(fromFile), specifier);
  const candidates = [base];
  if (/\.[cm]?js$/.test(base)) {
    candidates.push(base.replace(/\.[cm]?js$/, '.ts'));
    candidates.push(base.replace(/\.[cm]?js$/, '.mts'));
  } else if (!path.extname(base) || !/\.[cm]?[jt]sx?$/.test(base)) {
    candidates.push(
      `${base}.ts`,
      `${base}.tsx`,
      `${base}.mts`,
      `${base}.js`,
      `${base}.mjs`,
      path.join(base, 'index.ts'),
      path.join(base, 'index.js'),
    );
  }

  for (const cand of candidates) {
    if (/\.d\.[cm]?ts$/i.test(cand)) continue;
    const replaced = replacementMap.get(cand) ?? cand;
    if (!/\.d\.[cm]?ts$/i.test(replaced) && fs.existsSync(replaced) && fs.statSync(replaced).isFile()) {
      return replaced;
    }
  }
  return null;
}

export function hashOrderedModules(modules, inspectModule) {
  const hasher = createHash('sha1');
  const sorted = [...modules].sort();
  for (let i = 0; i < sorted.length; i++) {
    const mod = sorted[i];
    hasher.update(mod).update('\0').update(inspectModule(mod).hash).update('\n');
  }
  return hasher.digest('hex');
}
