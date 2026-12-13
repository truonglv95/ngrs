import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { realpathNative, SASS_FILE_RE, toPosixPath } from './sass-interceptor.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');
const { transformAngularFiles, compileSassWithDeps } = napi;

const INLINE_SOURCEMAP_RE =
  /\n?\/\/# sourceMappingURL=data:application\/json;(?:charset=utf-8;)?base64,([A-Za-z0-9+/=]+)\s*$/;
const NON_RUNTIME_ANGULAR_TOOL_RE =
  /^(?:@angular\/(?:compiler-cli|build|cli|devkit)|@angular-devkit\/|@ngrs\/)/;

function escapeRegExp(str) {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function discoverPartialIvySsrNoExternal(searchRoots) {
  const patterns = [/^@angular\//];
  const seenPkg = new Set();

  const inspectPkg = (pkgDir, fallbackName) => {
    const pkgJsonPath = path.join(pkgDir, 'package.json');
    if (!fs.existsSync(pkgJsonPath)) return;
    let pkg;
    try {
      pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
    } catch {
      return;
    }
    const pkgName = typeof pkg?.name === 'string' ? pkg.name : fallbackName;
    if (!pkgName || pkgName.startsWith('@angular/') || seenPkg.has(pkgName)) return;
    if (NON_RUNTIME_ANGULAR_TOOL_RE.test(pkgName)) return;

    const hasAngularCorePeerOrDep = Boolean(
      pkg?.peerDependencies?.['@angular/core'] || pkg?.dependencies?.['@angular/core'],
    );
    const hasFesm =
      fs.existsSync(path.join(pkgDir, 'fesm2022')) ||
      fs.existsSync(path.join(pkgDir, 'fesm2020')) ||
      (typeof pkg?.module === 'string' && pkg.module.includes('fesm20'));
    if (!hasAngularCorePeerOrDep && !hasFesm) return;

    seenPkg.add(pkgName);
    patterns.push(new RegExp(`^${escapeRegExp(pkgName)}(?:/|$)`));
  };

  for (const root of searchRoots) {
    if (!root) continue;
    const nmDir = path.join(path.resolve(root), 'node_modules');
    if (!fs.existsSync(nmDir)) continue;
    let entries;
    try {
      entries = fs.readdirSync(nmDir, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const entry of entries) {
      if (entry.name.startsWith('.')) continue;
      const fullPath = path.join(nmDir, entry.name);
      if (entry.name.startsWith('@')) {
        let scopedEntries;
        try {
          scopedEntries = fs.readdirSync(fullPath, { withFileTypes: true });
        } catch {
          continue;
        }
        for (const sub of scopedEntries) {
          if (sub.name.startsWith('.')) continue;
          inspectPkg(path.join(fullPath, sub.name), `${entry.name}/${sub.name}`);
        }
      } else {
        inspectPkg(fullPath, entry.name);
      }
    }
  }
  return patterns;
}

export function resolveDefaultTsconfig(rootDir, explicitTsconfig, isTestMode = false) {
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

export function extractInlineSourceMap(jsCode) {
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

/** @type {WeakMap<object, { withMaps: boolean, map: Map<string, { code: string, map: string | null }> }>} */
const compilerBatchEmittedCache = new WeakMap();

export function invalidateCompilerBatchCache(compilerInstance) {
  if (compilerInstance && typeof compilerInstance === 'object') {
    compilerBatchEmittedCache.delete(compilerInstance);
  }
}

function getBatchModuleFromCompiler(compilerInstance, cleanId, wantSourceMap) {
  if (typeof compilerInstance.getAllEmittedModules !== 'function') {
    return null;
  }
  let entry = compilerBatchEmittedCache.get(compilerInstance);
  if (!entry || (wantSourceMap && !entry.withMaps)) {
    const bulk = compilerInstance.getAllEmittedModules(Boolean(wantSourceMap));
    const map = new Map();
    for (let i = 0; i < bulk.length; i++) {
      const m = bulk[i];
      map.set(m.path, m);
      const posix = toPosixPath(m.path);
      if (posix !== m.path) {
        map.set(posix, m);
      }
    }
    entry = { withMaps: Boolean(wantSourceMap), map };
    compilerBatchEmittedCache.set(compilerInstance, entry);
  }
  return entry.map.get(cleanId) ?? entry.map.get(toPosixPath(cleanId)) ?? null;
}

export function loadEmittedModuleFromCompiler(
  compilerInstance,
  cleanId,
  wantSourceMap,
  fallbackCache = null,
  includePaths = [],
) {
  const batchHit = getBatchModuleFromCompiler(compilerInstance, cleanId, wantSourceMap);
  if (batchHit || typeof compilerInstance.getEmittedModule === 'function') {
    const mod = batchHit ?? compilerInstance.getEmittedModule(cleanId);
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

export function invalidateOwnerModules(server, ownerFiles) {
  const invalidated = [];
  const seen = new Set();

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
