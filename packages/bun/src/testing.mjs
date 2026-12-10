import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, stat, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parse as parseJsonc } from 'jsonc-parser';
import {
  linkAngularPackageFile,
  loadTsconfigPathMappings,
  resolveTsconfigPathAlias,
  resolveTsconfigUseDefineForClassFields,
} from './index.mjs';
import {
  installTurboCompilerFacade,
  installTurboTestBed,
  shallowComponent,
} from './turbo-testbed.mjs';

export { installTurboCompilerFacade, installTurboTestBed, shallowComponent };

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

const {
  NgrsProgram,
  transformAngularFiles,
  compileSass,
  diskCacheGet,
  diskCacheSet,
  readSnapshotEmittedJs,
} = napi;
const COMPILER_VERSION = typeof napi.version === 'function' ? napi.version() : '0.3.20';

const EXTERNAL_TEMPLATE_URL_RE = /\btemplateUrl\s*:\s*(['"`])([^'"`]+)\1/g;
const EXTERNAL_STYLE_URL_RE = /\bstyleUrl\s*:\s*(['"`])([^'"`]+)\1/g;
const EXTERNAL_STYLE_URLS_RE = /\bstyleUrls\s*:\s*\[([^\]]*)\]/g;

const SPEC_FILE_RE = /\.(?:spec|test)\.[cm]?[jt]sx?$/;
const SPEC_HOOK_IDENTIFIERS = [
  'describe',
  'fdescribe',
  'xdescribe',
  'it',
  'fit',
  'xit',
  'test',
  'xtest',
  'beforeEach',
  'afterEach',
  'beforeAll',
  'afterAll',
];

function findBalancedCallEnd(code, openParenIdx) {
  let depth = 0;
  let i = openParenIdx;
  const len = code.length;
  while (i < len) {
    const ch = code[i];
    if (ch === "'" || ch === '"' || ch === '`') {
      const quote = ch;
      i += 1;
      while (i < len) {
        if (code[i] === '\\') {
          i += 2;
          continue;
        }
        if (quote === '`' && code[i] === '$' && code[i + 1] === '{') {
          i += 2;
          let tplDepth = 1;
          while (i < len && tplDepth > 0) {
            if (code[i] === '\\') {
              i += 2;
              continue;
            }
            if (code[i] === '{') tplDepth += 1;
            else if (code[i] === '}') tplDepth -= 1;
            i += 1;
          }
          continue;
        }
        if (code[i] === quote) {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (ch === '/' && code[i + 1] === '/') {
      i += 2;
      while (i < len && code[i] !== '\n') i += 1;
      continue;
    }
    if (ch === '/' && code[i + 1] === '*') {
      i += 2;
      while (i + 1 < len && !(code[i] === '*' && code[i + 1] === '/')) i += 1;
      i += 2;
      continue;
    }
    if (ch === '(') depth += 1;
    else if (ch === ')') {
      depth -= 1;
      if (depth === 0) return i;
    }
    i += 1;
  }
  return -1;
}

function rewriteStaticImportClauseToAwait(clause, specLiteral, uid) {
  const trimmed = clause.trim();
  if (!trimmed) {
    return `await import(${specLiteral});`;
  }
  if (trimmed.startsWith('*')) {
    const asMatch = /^\*\s+as\s+([A-Za-z_$][\w$]*)$/.exec(trimmed);
    if (asMatch) {
      return `const ${asMatch[1]} = await import(${specLiteral});`;
    }
  }
  if (trimmed.startsWith('{') && trimmed.endsWith('}')) {
    const body = trimmed
      .slice(1, -1)
      .replace(/\b([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)\b/g, '$1: $2');
    return `const { ${body} } = await import(${specLiteral});`;
  }
  const commaIdx = trimmed.indexOf(',');
  if (commaIdx === -1) {
    return `const { default: ${trimmed} } = await import(${specLiteral});`;
  }
  const defIdent = trimmed.slice(0, commaIdx).trim();
  const rest = trimmed.slice(commaIdx + 1).trim();
  if (rest.startsWith('*')) {
    const asMatch = /^\*\s+as\s+([A-Za-z_$][\w$]*)$/.exec(rest);
    if (asMatch) {
      return `const ${asMatch[1]} = await import(${specLiteral}), ${defIdent} = ${asMatch[1]}.default;`;
    }
  }
  if (rest.startsWith('{') && rest.endsWith('}')) {
    const body = rest
      .slice(1, -1)
      .replace(/\b([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)\b/g, '$1: $2');
    const tmpVar = `__ngrsMod_${uid}`;
    return `const ${tmpVar} = await import(${specLiteral}), ${defIdent} = ${tmpVar}.default, { ${body} } = ${tmpVar};`;
  }
  return `await import(${specLiteral});`;
}

/**
 * Hoists top-level `vi.hoisted(...)` and `vi.mock(spec, factory)` / `jest.mock(spec, factory)` calls
 * in `.spec.ts` files above static `import` statements (rewriting static imports into dynamic
 * `await import(...)` bindings) so factory functions — including `async (importOriginal) => ...` —
 * execute BEFORE the subject modules under test are evaluated!
 */
function hoistViMocksInSpecJs(filePath, code) {
  if (
    !SPEC_FILE_RE.test(filePath) ||
    (!code.includes('vi.mock') && !code.includes('jest.mock'))
  ) {
    return code;
  }

  /** @type {Array<{ start: number, end: number, replacement: string }>} */
  const extracted = [];
  let braceDepth = 0;
  let parenDepth = 0;
  let i = 0;
  const len = code.length;

  while (i < len) {
    const ch = code[i];
    if (ch === "'" || ch === '"' || ch === '`') {
      const q = ch;
      i += 1;
      while (i < len) {
        if (code[i] === '\\') {
          i += 2;
          continue;
        }
        if (code[i] === q) {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (ch === '/' && code[i + 1] === '/') {
      i += 2;
      while (i < len && code[i] !== '\n') i += 1;
      continue;
    }
    if (ch === '/' && code[i + 1] === '*') {
      i += 2;
      while (i + 1 < len && !(code[i] === '*' && code[i + 1] === '/')) i += 1;
      i += 2;
      continue;
    }
    if (ch === '{') {
      braceDepth += 1;
      i += 1;
      continue;
    }
    if (ch === '}') {
      braceDepth = Math.max(0, braceDepth - 1);
      i += 1;
      continue;
    }
    if (ch === '(') {
      parenDepth += 1;
      i += 1;
      continue;
    }
    if (ch === ')') {
      parenDepth = Math.max(0, parenDepth - 1);
      i += 1;
      continue;
    }

    if (braceDepth === 0 && parenDepth === 0) {
      const rest = code.slice(i);
      const hoistedMatch =
        /^(?:(?:const|let|var)\s+[^=;]+=\s*)?(?:vi|jest)\.hoisted\s*\(/.exec(rest);
      if (hoistedMatch && (i === 0 || /[\s;{}]/.test(code[i - 1]))) {
        const openIdx = i + hoistedMatch[0].length - 1;
        const closeIdx = findBalancedCallEnd(code, openIdx);
        if (closeIdx !== -1) {
          let endIdx = closeIdx + 1;
          while (endIdx < len && (code[endIdx] === ' ' || code[endIdx] === '\t')) endIdx += 1;
          if (code[endIdx] === ';') endIdx += 1;
          const rawStmt = code
            .slice(i, closeIdx + 1)
            .replace(/\b(?:vi|jest)\.hoisted\s*\(/, '((__fn) => __fn())(');
          extracted.push({
            start: i,
            end: endIdx,
            replacement: `${rawStmt};`,
          });
          i = endIdx;
          continue;
        }
      }

      const mockMatch = /^(?:await\s+)?(?:vi|jest)\.mock\s*\(/.exec(rest);
      if (mockMatch && (i === 0 || /[\s;{}]/.test(code[i - 1]))) {
        const openIdx = i + mockMatch[0].length - 1;
        const closeIdx = findBalancedCallEnd(code, openIdx);
        if (closeIdx !== -1) {
          let innerArgs = code.slice(openIdx + 1, closeIdx);
          // Support Vitest 4 `vi.mock(import('./foo'), ...)` by unwrapping `import(<spec>)` -> `<spec>`
          const dynImpMatch = /^\s*import\s*\(\s*(['"][^'"\r\n]+['"])\s*\)/.exec(innerArgs);
          if (dynImpMatch) {
            innerArgs = dynImpMatch[1] + innerArgs.slice(dynImpMatch[0].length);
          }
          let endIdx = closeIdx + 1;
          while (endIdx < len && (code[endIdx] === ' ' || code[endIdx] === '\t')) endIdx += 1;
          if (code[endIdx] === ';') endIdx += 1;
          extracted.push({
            start: i,
            end: endIdx,
            replacement: `await globalThis.__ngrsViMock(import.meta.dir, ${innerArgs});`,
          });
          i = endIdx;
          continue;
        }
      }
    }
    i += 1;
  }

  if (extracted.length === 0 || !extracted.some((e) => e.replacement.includes('__ngrsViMock'))) {
    return code;
  }

  let stripped = '';
  let cursor = 0;
  for (const item of extracted) {
    stripped += code.slice(cursor, item.start);
    cursor = item.end;
  }
  stripped += code.slice(cursor);

  const hoistedBlock = extracted.map((e) => e.replacement).join('\n');
  const runnerImports = [];
  let uid = 0;

  // Scan top-level static `import` statements outside strings, templates, and comments
  const rewrittenChunks = [];
  let scanIdx = 0;
  let copyStart = 0;
  let sDepth = 0;
  const sLen = stripped.length;

  while (scanIdx < sLen) {
    const ch = stripped[scanIdx];
    if (ch === "'" || ch === '"' || ch === '`') {
      const q = ch;
      scanIdx += 1;
      while (scanIdx < sLen) {
        if (stripped[scanIdx] === '\\') {
          scanIdx += 2;
          continue;
        }
        if (q === '`' && stripped[scanIdx] === '$' && stripped[scanIdx + 1] === '{') {
          scanIdx += 2;
          let td = 1;
          while (scanIdx < sLen && td > 0) {
            if (stripped[scanIdx] === '\\') {
              scanIdx += 2;
              continue;
            }
            if (stripped[scanIdx] === '{') td += 1;
            else if (stripped[scanIdx] === '}') td -= 1;
            scanIdx += 1;
          }
          continue;
        }
        if (stripped[scanIdx] === q) {
          scanIdx += 1;
          break;
        }
        scanIdx += 1;
      }
      continue;
    }
    if (ch === '/' && stripped[scanIdx + 1] === '/') {
      scanIdx += 2;
      while (scanIdx < sLen && stripped[scanIdx] !== '\n') scanIdx += 1;
      continue;
    }
    if (ch === '/' && stripped[scanIdx + 1] === '*') {
      scanIdx += 2;
      while (scanIdx + 1 < sLen && !(stripped[scanIdx] === '*' && stripped[scanIdx + 1] === '/')) {
        scanIdx += 1;
      }
      scanIdx += 2;
      continue;
    }
    if (ch === '{') {
      sDepth += 1;
      scanIdx += 1;
      continue;
    }
    if (ch === '}') {
      sDepth = Math.max(0, sDepth - 1);
      scanIdx += 1;
      continue;
    }

    if (
      sDepth === 0 &&
      stripped.startsWith('import', scanIdx) &&
      (scanIdx === 0 || /[\s;{}]/.test(stripped[scanIdx - 1])) &&
      /[\s{*'"/]/.test(stripped[scanIdx + 6] || '')
    ) {
      const sliceFrom = stripped.slice(scanIdx);
      const sideEffectMatch = /^import\s*(['"][^'"\n]+['"])\s*;?/.exec(sliceFrom);
      const fromImpMatch = !sideEffectMatch
        ? /^import\s+([^;]+?)\s+from\s+(['"][^'"\n]+['"])\s*;?/.exec(sliceFrom)
        : null;
      const impMatch = sideEffectMatch || fromImpMatch;
      if (impMatch) {
        const clause = sideEffectMatch ? '' : fromImpMatch[1];
        const specLit = sideEffectMatch ? sideEffectMatch[1] : fromImpMatch[2];
        const rawSpec = specLit.slice(1, -1);
        const stmt = rewriteStaticImportClauseToAwait(clause, specLit, uid++);
        rewrittenChunks.push(stripped.slice(copyStart, scanIdx));
        if (rawSpec === 'vitest' || rawSpec === 'bun:test') {
          runnerImports.push(stmt);
        } else {
          rewrittenChunks.push(stmt);
        }
        scanIdx += impMatch[0].length;
        copyStart = scanIdx;
        continue;
      }
    }
    scanIdx += 1;
  }
  rewrittenChunks.push(stripped.slice(copyStart));
  const bodyRewritten = rewrittenChunks.join('');

  const hoistedWithHelpers = [];
  let remainingBody = bodyRewritten;
  const helperRe = /^\s*(?:var|let|const)\s+__(?:awaiter|generator|decorate|param|metadata|spreadArray|assign|rest|values|read|importStar|importDefault)\b/;
  if (helperRe.test(remainingBody)) {
    const bodyLines = remainingBody.split('\n');
    let idx = 0;
    while (idx < bodyLines.length) {
      const line = bodyLines[idx];
      if (!line.trim()) {
        idx += 1;
        continue;
      }
      if (!helperRe.test(line)) break;
      let depth = 0;
      const startIdx = idx;
      while (idx < bodyLines.length) {
        const cur = bodyLines[idx];
        for (let k = 0; k < cur.length; k++) {
          if (cur[k] === '{') depth += 1;
          else if (cur[k] === '}') depth -= 1;
        }
        idx += 1;
        if (depth <= 0 && cur.trimEnd().endsWith(';')) break;
      }
      hoistedWithHelpers.push(bodyLines.slice(startIdx, idx).join('\n'));
    }
    if (hoistedWithHelpers.length > 0) {
      remainingBody = bodyLines.slice(idx).join('\n');
    }
  }

  return `${runnerImports.join('\n')}\n${hoistedWithHelpers.join('\n')}\n${hoistedBlock}\n${remainingBody}`;
}

/**
 * Bun's `bun test` transpiler injects lexical C++ `bun:test` bindings (`it = [native code]`) into
 * `.spec.ts` files when those identifiers are undeclared, bypassing `globalThis.it` (`ProxyZone`
 * wrapped by `zone.js/testing`). Binding undeclared test hooks from `globalThis` on line 1 keeps
 * line numbers 1:1 while routing `describe`/`it`/`beforeEach` through `ProxyZone`!
 */
function rewriteTsconfigPathImports(code, pathMappings) {
  if (!pathMappings || pathMappings.length === 0) return code;
  let hasAnyPrefix = false;
  for (let i = 0; i < pathMappings.length; i++) {
    if (code.includes(pathMappings[i].prefix)) {
      hasAnyPrefix = true;
      break;
    }
  }
  if (!hasAnyPrefix) return code;

  return code.replace(
    /(\bfrom\s+|\bimport\s*\(\s*|\bimport\s+)(['"])([^'"\r\n]+)\2/g,
    (full, kw, quote, spec) => {
      if (!spec || spec.startsWith('.') || spec.startsWith('/')) return full;
      const resolved = resolveTsconfigPathAlias(spec, pathMappings);
      if (!resolved) return full;
      return `${kw}${quote}${resolved.replace(/\\/g, '/')}${quote}`;
    },
  );
}

const bunTsTranspilers = new Map();
function transpileTsForBun(source, loader) {
  if (loader !== 'ts' && loader !== 'tsx') return { contents: source, loader };
  const TranspilerCtor = globalThis.Bun?.Transpiler;
  if (typeof TranspilerCtor !== 'function') return { contents: source, loader };
  try {
    let t = bunTsTranspilers.get(loader);
    if (!t) {
      t = new TranspilerCtor({ loader, target: 'bun' });
      bunTsTranspilers.set(loader, t);
    }
    return { contents: t.transformSync(source), loader: 'js' };
  } catch {
    return { contents: source, loader };
  }
}

function injectSpecGlobalBindings(filePath, code) {
  const pathMappings = globalThis.__ngrsBunPathMappings;
  let aliasRewritten =
    pathMappings && pathMappings.length > 0 ? rewriteTsconfigPathImports(code, pathMappings) : code;
  if (!SPEC_FILE_RE.test(filePath)) return aliasRewritten;
  if (aliasRewritten.includes('node:fs') || aliasRewritten.includes("'fs'") || aliasRewritten.includes('"fs"')) {
    aliasRewritten = aliasRewritten
      .replace(/\bimport\s*\(\s*(['"])(?:node:)?fs\/promises\1\s*\)/g, 'Promise.resolve(globalThis.__ngrsWrappedNodeFs.promises)')
      .replace(/\bimport\s*\(\s*(['"])(?:node:)?fs\1\s*\)/g, 'Promise.resolve(globalThis.__ngrsWrappedNodeFs)')
      .replace(/(\bfrom\s*)(['"])(?:node:)?fs\2/g, '$1"ngrs-node-fs"');
  }
  // Bun's native C++ `'vitest'` module exports `describe` but omits `suite`: rewrite `suite`
  // inside `import { ... } from 'vitest'` to `describe as suite` so zero resolution shims fail!
  if (aliasRewritten.includes('vitest') && /\bsuite\b/.test(aliasRewritten)) {
    aliasRewritten = aliasRewritten.replace(
      /(\bimport\s*\{[^}]*?)\bsuite\b(?:\s+as\s+([A-Za-z_$][\w$]*))?([^}]*\}\s*from\s*['"]vitest['"])/g,
      (_m, pre, alias, post) => `${pre}describe as ${alias || 'suite'}${post}`,
    );
  }
  const needed = SPEC_HOOK_IDENTIFIERS.filter((id) => {
    const declRe = new RegExp(
      `\\b(?:import\\s*\\{[^}]*\\b${id}\\b|(?:const|let|var|function)\\s+${id}\\b)`,
    );
    return !declRe.test(aliasRewritten);
  });
  const transformed = hoistViMocksInSpecJs(filePath, aliasRewritten);
  if (needed.length === 0) return transformed;
  return `var { ${needed.join(', ')} } = globalThis; ${transformed}`;
}

let registeredPlugin = false;

/**
 * Process-wide in-memory transform cache shared across all isolated test contexts in a Bun worker.
 * Avoids re-running `transformAngularFiles` + `compileSass` when hundreds of `.spec.ts` files
 * import shared modules/components under `bun test --parallel --isolate`.
 */
const inMemoryTransformCache = new Map();
const inMemoryLinkerCache = new Map();
const angularPackageDirCache = new Map();
/** @type {{ win: any, WindowCtor: any, baselineEnumKeys: Set<string>, baselineOwnKeys: Set<string>, baselineOwnKeyCount: number } | null} */
let workerSharedWindowState = null;
/** @type {{ Zone: any, rootZone: any, zoneGlobals: Record<string, any> } | null} */
let cachedWorkerZoneSnapshot = null;
/** @type {{ testBed: any, coreTesting: any } | null} */
let cachedWorkerTestBed = null;

const KNOWN_NON_ANGULAR_PACKAGES = new Set([
  'happy-dom',
  'jsdom',
  'rxjs',
  'tslib',
  'zone.js',
  'vitest',
  'vite',
  'rolldown',
  'picomatch',
  'jsonc-parser',
  'lodash-es',
  'date-fns',
  'zod',
  'immer',
  'uuid',
  '@angular/compiler',
  '@angular/compiler-cli',
]);

function isPotentialAngularPackageFile(filePath) {
  const posix = filePath.replace(/\\/g, '/');
  const nmMarker = '/node_modules/';
  const lastNm = posix.lastIndexOf(nmMarker);
  if (lastNm === -1) {
    return true;
  }
  const afterNm = posix.slice(lastNm + nmMarker.length);
  const segs = afterNm.split('/');
  let pkgName;
  let relPkgEnd;
  if (segs[0]?.startsWith('@') && segs.length >= 2) {
    pkgName = `${segs[0]}/${segs[1]}`;
    relPkgEnd = segs[0].length + 1 + segs[1].length;
  } else {
    pkgName = segs[0] || '';
    relPkgEnd = pkgName.length;
  }
  if (!pkgName) return true;
  if (
    KNOWN_NON_ANGULAR_PACKAGES.has(pkgName) ||
    pkgName.startsWith('@vitest/') ||
    pkgName.startsWith('@ngrs/')
  ) {
    return false;
  }
  if (pkgName.startsWith('@angular/')) {
    return true;
  }
  const pkgDir = filePath.slice(0, lastNm + nmMarker.length + relPkgEnd);
  const cached = angularPackageDirCache.get(pkgDir);
  if (cached !== undefined) {
    return cached;
  }
  let mayContainIvy = true;
  try {
    const pkgJsonPath = path.join(pkgDir, 'package.json');
    if (fs.existsSync(pkgJsonPath)) {
      const raw = fs.readFileSync(pkgJsonPath, 'utf8');
      const parsed = JSON.parse(raw);
      const hasDeclaredDeps =
        (parsed?.dependencies && Object.keys(parsed.dependencies).length > 0) ||
        (parsed?.peerDependencies && Object.keys(parsed.peerDependencies).length > 0);
      if (hasDeclaredDeps) {
        mayContainIvy =
          raw.includes('"@angular/') ||
          Boolean(
            parsed.fesm2022 ||
              parsed.esm2022 ||
              parsed.fesm2020 ||
              parsed.fesm2015 ||
              parsed.ngPackage,
          );
      }
    }
  } catch {
    mayContainIvy = true;
  }
  angularPackageDirCache.set(pkgDir, mayContainIvy);
  return mayContainIvy;
}

function resolveWorkspaceDep(specifier, workspaceRoot) {
  for (const dir of [workspaceRoot, process.cwd()]) {
    try {
      const wsReq = createRequire(path.join(dir, 'package.json'));
      return wsReq.resolve(specifier);
    } catch {}
  }
  if (specifier === 'happy-dom' || specifier === 'jsdom') {
    try {
      return require.resolve(specifier);
    } catch {}
  }
  return null;
}

function readActiveBunfigPreloadFiles(dirs) {
  const resolvedSet = new Set();
  for (const dir of dirs) {
    if (!dir) continue;
    const bunfigPath = path.join(dir, 'bunfig.toml');
    if (!fs.existsSync(bunfigPath)) continue;
    try {
      const raw = fs.readFileSync(bunfigPath, 'utf8');
      const headerMatch = /^[ \t]*\[test\][ \t]*(?:#.*)?$/m.exec(raw);
      if (!headerMatch) continue;
      const after = raw.slice(headerMatch.index + headerMatch[0].length);
      const nextSec = /^[ \t]*\[[^\]]+\][ \t]*(?:#.*)?$/m.exec(after);
      const body = nextSec ? after.slice(0, nextSec.index) : after;
      const arrMatch = /^[ \t]*preload[ \t]*=[ \t]*\[([\s\S]*?)\]/m.exec(body);
      const rawItems = [];
      if (arrMatch) {
        for (const m of arrMatch[1].matchAll(/(['"])([^'"\r\n]+)\1/g)) rawItems.push(m[2]);
      } else {
        const strMatch = /^[ \t]*preload[ \t]*=[ \t]*(['"])([^'"\r\n]+)\1/m.exec(body);
        if (strMatch) rawItems.push(strMatch[2]);
      }
      for (const item of rawItems) {
        resolvedSet.add(item);
        if (item.startsWith('.') || path.isAbsolute(item)) {
          const abs = path.resolve(dir, item);
          resolvedSet.add(abs);
          try {
            resolvedSet.add(fs.realpathSync(abs));
          } catch {}
        }
      }
    } catch {}
  }
  for (let i = 0; i < process.argv.length; i++) {
    const arg = process.argv[i];
    let val = null;
    if (arg === '--preload' && i + 1 < process.argv.length) {
      val = process.argv[++i];
    } else if (arg.startsWith('--preload=')) {
      val = arg.slice('--preload='.length);
    }
    if (val) {
      resolvedSet.add(val);
      const abs = path.resolve(process.cwd(), val);
      resolvedSet.add(abs);
      try {
        resolvedSet.add(fs.realpathSync(abs));
      } catch {}
    }
  }
  return resolvedSet;
}

function discoverWorkspaceTestingConfig(workspaceRoot) {
  const sassPaths = new Set();
  const setupFiles = [];
  const seenSetup = new Set();
  const fileReplacements = [];
  let providersFile = null;
  let teardown = true;
  let tsConfig = null;
  let buildTsConfig = null;
  let sawExplicitEmptyPolyfills = false;
  let sawZonePolyfill = false;

  for (const cfgName of ['angular.json', 'workspace.json']) {
    const cfgPath = path.join(workspaceRoot, cfgName);
    if (!fs.existsSync(cfgPath)) continue;
    try {
      const parsed = parseJsonc(fs.readFileSync(cfgPath, 'utf8'), [], { allowTrailingComma: true });
      for (const proj of Object.values(parsed?.projects || {})) {
        const targets = proj?.architect || proj?.targets || {};
        for (const [targetName, t] of Object.entries(targets)) {
          const opts = t?.options;
          const inc = opts?.stylePreprocessorOptions?.includePaths;
          if (Array.isArray(inc)) {
            for (const p of inc) {
              if (typeof p === 'string' && p.trim()) {
                sassPaths.add(path.resolve(workspaceRoot, p.trim()));
              }
            }
          }
          if (Array.isArray(opts?.polyfills)) {
            if (opts.polyfills.some((p) => typeof p === 'string' && p.includes('zone.js'))) {
              sawZonePolyfill = true;
            } else if (opts.polyfills.length === 0) {
              sawExplicitEmptyPolyfills = true;
            }
          }
          if (targetName === 'build') {
            if (!buildTsConfig && typeof opts?.tsConfig === 'string' && opts.tsConfig.trim()) {
              const cand = path.resolve(workspaceRoot, opts.tsConfig.trim());
              if (fs.existsSync(cand)) buildTsConfig = cand;
            }
            const devReps = t?.configurations?.development?.fileReplacements || opts?.fileReplacements;
            if (Array.isArray(devReps) && fileReplacements.length === 0) {
              for (const r of devReps) {
                const rep = r?.replace ? path.resolve(workspaceRoot, r.replace) : null;
                const w = (r?.with ?? r?.replaceWith)
                  ? path.resolve(workspaceRoot, r.with ?? r.replaceWith)
                  : null;
                if (rep && w) fileReplacements.push({ replace: rep, with: w });
              }
            }
          }
          if (targetName === 'test' && opts) {
            if (!tsConfig && typeof opts.tsConfig === 'string' && opts.tsConfig.trim()) {
              const cand = path.resolve(workspaceRoot, opts.tsConfig.trim());
              if (fs.existsSync(cand)) tsConfig = cand;
            }
            if (!providersFile && typeof opts.providersFile === 'string') {
              providersFile = path.resolve(workspaceRoot, opts.providersFile);
            }
            if (typeof opts.teardown === 'boolean') {
              teardown = opts.teardown;
            }
            for (const list of [opts.preload, opts.setupFiles]) {
              if (Array.isArray(list)) {
                for (const sf of list) {
                  if (typeof sf === 'string' && sf.trim()) {
                    const absSf = path.resolve(workspaceRoot, sf.trim());
                    if (!seenSetup.has(absSf) && fs.existsSync(absSf)) {
                      seenSetup.add(absSf);
                      setupFiles.push(absSf);
                    }
                  }
                }
              }
            }
          }
        }
      }
    } catch {}
  }

  const ngPkgPath = path.join(workspaceRoot, 'ng-package.json');
  if (fs.existsSync(ngPkgPath)) {
    try {
      const ngPkg = parseJsonc(fs.readFileSync(ngPkgPath, 'utf8'), [], { allowTrailingComma: true });
      for (const p of ngPkg?.lib?.styleIncludePaths || []) {
        if (typeof p === 'string' && p.trim()) {
          sassPaths.add(path.resolve(workspaceRoot, p.trim()));
        }
      }
    } catch {}
  }

  // Fallback: inspect `vitest.config.*` / `vitest-base.config.*` for `setupFiles` when none
  // were declared in `angular.json` / `workspace.json`
  if (setupFiles.length === 0) {
    for (const vCfgName of [
      'vitest.config.ts',
      'vitest.config.mts',
      'vitest.config.mjs',
      'vitest.config.js',
      'vitest-base.config.ts',
      'vitest-base.config.mts',
    ]) {
      const vCfgPath = path.join(workspaceRoot, vCfgName);
      if (!fs.existsSync(vCfgPath)) continue;
      try {
        const vRaw = fs.readFileSync(vCfgPath, 'utf8');
        const sfMatch = /\bsetupFiles\s*:\s*(\[[\s\S]*?\]|['"][^'"\r\n]+['"])/.exec(vRaw);
        if (sfMatch) {
          for (const lit of sfMatch[1].matchAll(/(['"])([^'"\r\n]+)\1/g)) {
            const absSf = path.resolve(workspaceRoot, lit[2].trim());
            if (!seenSetup.has(absSf) && fs.existsSync(absSf)) {
              seenSetup.add(absSf);
              setupFiles.push(absSf);
            }
          }
        }
      } catch {}
      if (setupFiles.length > 0) break;
    }
  }

  let setupFilesUseZoneless = false;
  for (const sf of setupFiles) {
    try {
      const sfSrc = fs.readFileSync(sf, 'utf8');
      if (
        sfSrc.includes('provideZonelessChangeDetection') ||
        sfSrc.includes('provideExperimentalZonelessChangeDetection') ||
        sfSrc.includes('setupZonelessTestEnv')
      ) {
        setupFilesUseZoneless = true;
        break;
      }
    } catch {}
  }

  return {
    sassIncludePaths: [...sassPaths],
    providersFile,
    teardown,
    tsConfig: tsConfig || buildTsConfig,
    fileReplacements,
    setupFiles,
    zoneless: setupFilesUseZoneless || (sawExplicitEmptyPolyfills && !sawZonePolyfill),
  };
}

function collectCompanionResources(tsPath, tsSource, extraSassPaths, stripStyles = false) {
  const dir = path.dirname(tsPath);
  const additionalFiles = [];
  const companionStats = [];
  const loadPaths = [dir, ...(extraSassPaths || [])];

  for (const m of tsSource.matchAll(EXTERNAL_TEMPLATE_URL_RE)) {
    const absTpl = path.resolve(dir, m[2]);
    if (fs.existsSync(absTpl)) {
      const st = fs.statSync(absTpl);
      companionStats.push(`${absTpl}:${st.mtimeMs}:${st.size}`);
      additionalFiles.push({ path: absTpl, content: fs.readFileSync(absTpl, 'utf8') });
    }
  }

  if (stripStyles) {
    return { additionalFiles, companionSig: companionStats.join('|') };
  }

  const addStylePath = (rel) => {
    const absStyle = path.resolve(dir, rel);
    if (!fs.existsSync(absStyle)) return;
    const st = fs.statSync(absStyle);
    companionStats.push(`${absStyle}:${st.mtimeMs}:${st.size}`);
    if (/\.(?:scss|sass)$/i.test(absStyle)) {
      const css = compileSass(absStyle, loadPaths, false);
      additionalFiles.push({ path: absStyle, content: css });
    } else {
      additionalFiles.push({ path: absStyle, content: fs.readFileSync(absStyle, 'utf8') });
    }
  };

  for (const m of tsSource.matchAll(EXTERNAL_STYLE_URL_RE)) {
    addStylePath(m[2]);
  }
  for (const m of tsSource.matchAll(EXTERNAL_STYLE_URLS_RE)) {
    for (const lit of m[1].matchAll(/(['"`])([^'"`]+)\1/g)) {
      addStylePath(lit[2]);
    }
  }

  return { additionalFiles, companionSig: companionStats.join('|') };
}

function inspectCompanionStatSigOnly(tsPath, tsSource, stripStyles = false) {
  const dir = path.dirname(tsPath);
  const parts = [];
  for (const m of tsSource.matchAll(EXTERNAL_TEMPLATE_URL_RE)) {
    const absTpl = path.resolve(dir, m[2]);
    try {
      const st = fs.statSync(absTpl);
      parts.push(`${absTpl}:${st.mtimeMs}:${st.size}`);
    } catch {}
  }
  if (stripStyles) {
    return parts.join('|');
  }
  for (const m of tsSource.matchAll(EXTERNAL_STYLE_URL_RE)) {
    const absStyle = path.resolve(dir, m[2]);
    try {
      const st = fs.statSync(absStyle);
      parts.push(`${absStyle}:${st.mtimeMs}:${st.size}`);
    } catch {}
  }
  for (const m of tsSource.matchAll(EXTERNAL_STYLE_URLS_RE)) {
    for (const lit of m[1].matchAll(/(['"`])([^'"`]+)\1/g)) {
      const absStyle = path.resolve(dir, lit[2]);
      try {
        const st = fs.statSync(absStyle);
        parts.push(`${absStyle}:${st.mtimeMs}:${st.size}`);
      } catch {}
    }
  }
  return parts.join('|');
}

function computeTransformDiskCacheKey(
  filePath,
  source,
  additionalFiles,
  useDefineForClassFields,
  stripStyles = false,
) {
  const h = createHash('sha256');
  h.update(COMPILER_VERSION);
  h.update('\0');
  h.update(useDefineForClassFields === false ? 'udfcf:0' : 'udfcf:1');
  h.update('\0');
  h.update(stripStyles ? 'strip:1' : 'strip:0');
  h.update('\0');
  h.update(filePath);
  h.update('\0');
  h.update(source);
  for (const f of additionalFiles) {
    h.update('\0');
    h.update(f.path);
    h.update('\0');
    h.update(f.content);
  }
  return h.digest('hex');
}

/**
 * Registers the native Rust Angular runtime compiler (with RAM + disk transform cache),
 * Ivy Linker, and `tsconfig.paths` resolver inside `bun test` via `Bun.plugin()`.
 */
export function registerAngularBunTestPlugin(options = {}) {
  if (registeredPlugin) return;
  if (typeof globalThis.Bun?.plugin !== 'function') {
    throw new Error('[@ngrs/bun/testing] registerAngularBunTestPlugin() requires the Bun runtime.');
  }
  registeredPlugin = true;

  let workspaceRoot = path.resolve(
    options.workspaceRoot || process.env.NGRS_BUN_TEST_WORKSPACE_ROOT || process.cwd(),
  );
  try {
    workspaceRoot = fs.realpathSync(workspaceRoot);
  } catch {}
  const linkerCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const transformCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-bun-test');

  const isWatchMode = process.argv.includes('--watch') || process.env.NGRS_BUN_WATCH === '1';
  const isIsolatedPerFileRealm =
    process.argv.includes('--isolate') ||
    (process.argv.some((a) => a === '--parallel' || a.startsWith('--parallel=') || a === '--test-worker') &&
      !process.argv.includes('--no-isolate'));
  // In non-isolated realms (`bun test` or `bun test --parallel=N --no-isolate`), a single JSC realm
  // executes dozens/hundreds of spec files, so opening `NgrsProgram` once (~6ms warm) compiles all
  // `.ts`/`.html`/`.scss` files up front. In `--isolate` per-file realms, each realm runs only 1 file,
  // so per-file `ngrs-cache.bin` lookup (~0.2ms) avoids opening a full workspace program N times!
  const useBatchProgram =
    options.aot !== undefined
      ? Boolean(options.aot)
      : isIsolatedPerFileRealm
        ? false
        : process.env.NGRS_BUN_TEST_AOT !== undefined
          ? process.env.NGRS_BUN_TEST_AOT === '1'
          : !isWatchMode;
  const effectiveCompilationMode =
    options.compilationMode ||
    process.env.NGRS_BUN_COMPILATION_MODE ||
    (options.aot === true ? 'full' : 'experimental-local');
  const stripStyles = Boolean(
    options.stripStyles ?? process.env.NGRS_BUN_STRIP_STYLES === '1',
  );
  const wantSourceMap = Boolean(
    options.sourceMap ?? (process.argv.includes('--coverage') || process.env.NGRS_BUN_COVERAGE === '1'),
  );
  let envStyleIncludePaths = [];
  if (process.env.NGRS_BUN_STYLE_INCLUDE_PATHS) {
    try {
      const parsed = JSON.parse(process.env.NGRS_BUN_STYLE_INCLUDE_PATHS);
      if (Array.isArray(parsed)) envStyleIncludePaths = parsed;
    } catch {}
  }
  let envFileReplacements = [];
  if (process.env.NGRS_BUN_FILE_REPLACEMENTS) {
    try {
      const parsed = JSON.parse(process.env.NGRS_BUN_FILE_REPLACEMENTS);
      if (Array.isArray(parsed)) envFileReplacements = parsed;
    } catch {}
  }

  const wsCfg = discoverWorkspaceTestingConfig(workspaceRoot);
  if (envFileReplacements.length === 0 && wsCfg.fileReplacements.length > 0) {
    envFileReplacements = wsCfg.fileReplacements;
  }
  const sassIncludePaths = [
    ...new Set([
      ...wsCfg.sassIncludePaths,
      ...envStyleIncludePaths.map((p) => path.resolve(workspaceRoot, p)),
      ...(options.styleIncludePaths || []).map((p) => path.resolve(workspaceRoot, p)),
    ]),
  ];

  const tsCand =
    options.tsconfig ||
    process.env.NGRS_BUN_TEST_TSCONFIG ||
    (fs.existsSync(path.join(workspaceRoot, 'tsconfig.spec.json'))
      ? 'tsconfig.spec.json'
      : wsCfg.tsConfig
        ? wsCfg.tsConfig
        : fs.existsSync(path.join(workspaceRoot, 'tsconfig.app.json'))
          ? 'tsconfig.app.json'
          : fs.existsSync(path.join(workspaceRoot, 'tsconfig.json'))
            ? 'tsconfig.json'
            : fs.existsSync(path.join(workspaceRoot, 'tsconfig.base.json'))
              ? 'tsconfig.base.json'
              : null);
  let resolvedTsCand = tsCand ? path.resolve(workspaceRoot, tsCand) : null;
  if (resolvedTsCand) {
    try {
      resolvedTsCand = fs.realpathSync(resolvedTsCand);
    } catch {}
  }
  const pathMappings = resolvedTsCand ? loadTsconfigPathMappings(resolvedTsCand) : [];
  const useDefineForClassFields =
    typeof options.useDefineForClassFields === 'boolean'
      ? options.useDefineForClassFields
      : resolveTsconfigUseDefineForClassFields(resolvedTsCand, workspaceRoot);
  globalThis.__ngrsBunPathMappings = pathMappings;

  // When the parent builder pre-warmed `ngrs-cache.bin`, load the validated `NGRSNAP2` snapshot
  // directly in ~1ms per non-isolated worker (zero tsconfig scanning or TS compiler initialization!).
  // For per-file `--isolate` realms, skip loading the full-workspace map to keep per-worker RAM O(spec).
  /** @type {Map<string, string> | null} */
  let snapshotEmittedMap = null;
  const envCacheKey = process.env.NGRS_BUN_PROGRAM_CACHE_KEY;
  if (
    envCacheKey &&
    !isWatchMode &&
    !isIsolatedPerFileRealm &&
    typeof readSnapshotEmittedJs === 'function'
  ) {
    try {
      const snapRoot = process.env.NGRS_BUN_CACHE_ROOT || workspaceRoot;
      const entries = readSnapshotEmittedJs(snapRoot, envCacheKey);
      if (Array.isArray(entries) && entries.length > 0) {
        snapshotEmittedMap = new Map();
        for (let i = 0; i < entries.length; i++) {
          const entry = entries[i];
          if (!entry?.path || typeof entry.js !== 'string') continue;
          const normPath = entry.path.replaceAll('\\', '/');
          snapshotEmittedMap.set(normPath, entry.js);
          snapshotEmittedMap.set(path.resolve(entry.path), entry.js);
        }
      }
    } catch {
      snapshotEmittedMap = null;
    }
  }

  let aotProgram = null;
  if (!snapshotEmittedMap && useBatchProgram && resolvedTsCand && fs.existsSync(resolvedTsCand)) {
    try {
      aotProgram = NgrsProgram.open(resolvedTsCand, {
        workspaceRoot,
        compilationMode: effectiveCompilationMode,
        hmr: false,
        sourceMap: wantSourceMap,
        emitDts: false,
        supportTestBed: true,
        skipTypecheck: true,
        emitOnError: true,
        oneShot: !isWatchMode,
        ...(stripStyles ? { stripStyles: true } : {}),
        ...(envFileReplacements.length > 0 ? { fileReplacements: envFileReplacements } : {}),
        ...(typeof useDefineForClassFields === 'boolean' ? { useDefineForClassFields } : {}),
        ...(sassIncludePaths.length > 0 ? { styleIncludePaths: sassIncludePaths } : {}),
      });
    } catch {
      aotProgram = null;
    }
  }

  globalThis.Bun.plugin({
    name: 'ngrs-angular-bun-test',
    setup(build) {
      build.onResolve({ filter: /^vitest$/ }, () => ({
        path: 'vitest',
        namespace: 'ngrs-vitest-shim',
      }));
      build.onLoad({ filter: /.*/, namespace: 'ngrs-vitest-shim' }, () => ({
        contents: `
export const vi = globalThis.vi;
export const describe = globalThis.describe;
export const suite = globalThis.describe;
export const fdescribe = globalThis.fdescribe;
export const xdescribe = globalThis.xdescribe;
export const it = globalThis.it;
export const fit = globalThis.fit;
export const xit = globalThis.xit;
export const test = globalThis.test;
export const xtest = globalThis.xtest;
export const expect = globalThis.expect;
export const beforeEach = globalThis.beforeEach;
export const afterEach = globalThis.afterEach;
export const beforeAll = globalThis.beforeAll;
export const afterAll = globalThis.afterAll;
export const onTestFinished = globalThis.onTestFinished || ((fn) => globalThis.afterEach?.(fn));
export const expectTypeOf = globalThis.expectTypeOf;
export default { vi, describe, suite, it, test, expect, beforeEach, afterEach, beforeAll, afterAll };
`,
        loader: 'js',
      }));

      build.onResolve({ filter: /^(?:(?:node:)?fs|ngrs-node-fs)$/ }, (args) => {
        if (
          args.namespace === 'ngrs-node-fs' ||
          (args.importer && args.importer.includes('node_modules'))
        ) {
          return undefined;
        }
        return { path: 'ngrs-node-fs', namespace: 'ngrs-node-fs' };
      });
      build.onLoad({ filter: /.*/, namespace: 'ngrs-node-fs' }, () => {
        const fsObj = globalThis.__ngrsWrappedNodeFs || fs;
        const keys = Object.keys(fsObj).filter(
          (k) => /^[A-Za-z_$][\w$]*$/.test(k) && k !== 'default',
        );
        const exportsCode = keys
          .map((k) => `export const ${k} = __fs[${JSON.stringify(k)}];`)
          .join('\n');
        return {
          contents: `const __fs = globalThis.__ngrsWrappedNodeFs;\n${exportsCode}\nexport default __fs;\n`,
          loader: 'js',
        };
      });

      build.onResolve({ filter: /\?(?:raw|inline|url)$/ }, (args) => {
        const qIdx = args.path.indexOf('?');
        const rawBase = qIdx >= 0 ? args.path.slice(0, qIdx) : args.path;
        const query = qIdx >= 0 ? args.path.slice(qIdx) : '';
        const baseDir = args.importer ? path.dirname(args.importer) : args.resolveDir || process.cwd();
        const absBase = path.isAbsolute(rawBase) ? rawBase : path.resolve(baseDir, rawBase);
        return { path: `${absBase}${query}`, namespace: 'ngrs-asset-query' };
      });
      build.onLoad({ filter: /.*/, namespace: 'ngrs-asset-query' }, async (args) => {
        const qIdx = args.path.indexOf('?');
        const absBase = qIdx >= 0 ? args.path.slice(0, qIdx) : args.path;
        const query = qIdx >= 0 ? args.path.slice(qIdx) : '';
        if (query === '?url') {
          return { contents: `export default ${JSON.stringify(absBase)};`, loader: 'js' };
        }
        let text = '';
        try {
          if (query === '?inline' && /\.(?:scss|sass)$/i.test(absBase)) {
            text = compileSass(absBase, [path.dirname(absBase), ...sassIncludePaths], false);
          } else {
            text = await readFile(absBase, 'utf8');
          }
        } catch {}
        return { contents: `export default ${JSON.stringify(text)};`, loader: 'js' };
      });

      // Handle direct CSS/SCSS/Less and static asset imports in workspace specs/components
      build.onLoad({ filter: /\.(?:css|scss|sass|less)$/ }, () => ({
        contents: 'export default "";',
        loader: 'js',
      }));
      build.onLoad(
        { filter: /\.(?:svg|png|jpe?g|gif|webp|avif|ico|woff2?|ttf|eot)$/ },
        (args) => ({
          contents: `export default ${JSON.stringify(args.path)};`,
          loader: 'js',
        }),
      );

      if (pathMappings.length > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) => {
          const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
          return aliased ? { path: aliased } : undefined;
        });
      }

      // 1. Compile workspace Angular `.ts` files (native C++ filter skips `node_modules` completely)
      build.onLoad({ filter: /^(?!.*[\\/]node_modules[\\/]).*\.[cm]?tsx?$/ }, async (args) => {
        const defaultLoader = args.path.endsWith('.tsx') ? 'tsx' : 'ts';
        if (snapshotEmittedMap) {
          const snapJs = snapshotEmittedMap.get(args.path);
          if (typeof snapJs === 'string') {
            return { contents: injectSpecGlobalBindings(args.path, snapJs), loader: 'js' };
          }
        }
        if (aotProgram) {
          const emitted = aotProgram.getEmittedJs(args.path);
          if (emitted !== null && emitted !== undefined) {
            return { contents: injectSpecGlobalBindings(args.path, emitted), loader: 'js' };
          }
        }

        const fileStat = await stat(args.path);
        const memHit = inMemoryTransformCache.get(args.path);
        if (memHit && memHit.mtimeMs === fileStat.mtimeMs && memHit.size === fileStat.size) {
          if (!memHit.isAngular) {
            const out = transpileTsForBun(memHit.source, defaultLoader);
            return {
              contents: injectSpecGlobalBindings(args.path, out.contents),
              loader: out.loader,
            };
          }
          const currentCompSig = memHit.hasCompanions
            ? inspectCompanionStatSigOnly(args.path, memHit.source, stripStyles)
            : '';
          if (currentCompSig === memHit.companionSig) {
            return { contents: injectSpecGlobalBindings(args.path, memHit.js), loader: 'js' };
          }
        }

        const source = await readFile(args.path, 'utf8');
        const hasAngularImport = source.includes('@') && source.includes('@angular/');
        const needsLegacyClassFields =
          useDefineForClassFields === false && /\bclass\s+/.test(source);
        const hasHoistedViMock =
          SPEC_FILE_RE.test(args.path) &&
          (source.includes('vi.mock') || source.includes('jest.mock'));

        if (!hasAngularImport && !needsLegacyClassFields && !hasHoistedViMock) {
          inMemoryTransformCache.set(args.path, {
            mtimeMs: fileStat.mtimeMs,
            size: fileStat.size,
            isAngular: false,
            source,
          });
          const out = transpileTsForBun(source, defaultLoader);
          return { contents: injectSpecGlobalBindings(args.path, out.contents), loader: out.loader };
        }

        const { additionalFiles, companionSig } = hasAngularImport
          ? collectCompanionResources(args.path, source, sassIncludePaths, stripStyles)
          : { additionalFiles: [], companionSig: '' };

        const diskKey = computeTransformDiskCacheKey(
          args.path,
          source,
          additionalFiles,
          useDefineForClassFields,
          stripStyles,
        );
        if (typeof diskCacheGet === 'function') {
          try {
            const cachedJs = diskCacheGet(transformCacheDir, 'bun-test', `${diskKey}.js`);
            if (typeof cachedJs === 'string') {
              inMemoryTransformCache.set(args.path, {
                mtimeMs: fileStat.mtimeMs,
                size: fileStat.size,
                isAngular: true,
                hasCompanions: additionalFiles.length > 0,
                companionSig,
                source,
                js: cachedJs,
              });
              return { contents: injectSpecGlobalBindings(args.path, cachedJs), loader: 'js' };
            }
          } catch {}
        }

        const transformed = transformAngularFiles([{ path: args.path, content: source }], {
          compilationMode: 'experimental-local',
          ...(stripStyles ? { stripStyles: true } : {}),
          additionalFiles: additionalFiles.length > 0 ? additionalFiles : undefined,
          ...(typeof useDefineForClassFields === 'boolean' ? { useDefineForClassFields } : {}),
        });
        const js = transformed?.files?.[0]?.js;
        if (js) {
          inMemoryTransformCache.set(args.path, {
            mtimeMs: fileStat.mtimeMs,
            size: fileStat.size,
            isAngular: true,
            hasCompanions: additionalFiles.length > 0,
            companionSig,
            source,
            js,
          });
          if (typeof diskCacheSet === 'function') {
            try {
              diskCacheSet(transformCacheDir, 'bun-test', `${diskKey}.js`, js);
            } catch {}
          }
          return { contents: injectSpecGlobalBindings(args.path, js), loader: 'js' };
        }
        const out = transpileTsForBun(source, defaultLoader);
        return { contents: injectSpecGlobalBindings(args.path, out.contents), loader: out.loader };
      });

      // 2. Link `@angular/*`, `file://` symlinks, and `dist/*` APF `fesm2022` Partial-Ivy `.mjs` runtime modules on demand.
      // Native C++ regex filter bypasses non-Angular runtime packages (`happy-dom`, `jsdom`, `rxjs`, `zone.js`, `@angular/compiler`, etc.) before crossing into JS!
      build.onLoad(
        {
          filter:
            /^(?!.*[\\/]node_modules[\\/](?:happy-dom|jsdom|rxjs|tslib|zone\.js|vitest|@vitest|vite|rolldown|picomatch|jsonc-parser|lodash-es|date-fns|zod|immer|uuid|@ngrs|@angular[\\/]compiler(?:-cli)?)[\\/]).*(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js)$/,
        },
        async (args) => {
          const cachedMem = inMemoryLinkerCache.get(args.path);
          if (typeof cachedMem === 'string') {
            return { contents: cachedMem, loader: 'js' };
          }
          const raw = await readFile(args.path, 'utf8');
          if (
            !isPotentialAngularPackageFile(args.path) ||
            (!raw.includes('ɵɵngDeclare') && !raw.includes('\\u0275\\u0275ngDeclare'))
          ) {
            inMemoryLinkerCache.set(args.path, raw);
            return { contents: raw, loader: 'js' };
          }
          const linked = await linkAngularPackageFile(args.path, raw, {
            cacheDir: linkerCacheDir,
            optimizeForBundling: false,
            linkerJitMode: true,
          });
          inMemoryLinkerCache.set(args.path, linked);
          return { contents: linked, loader: 'js' };
        },
      );
    },
  });
}

async function installBunTestGlobalsOnContext() {
  try {
    const bunTest = await import('bun:test');
    const baseVi = bunTest.vi || bunTest.jest;
    const hoistHelper = (fn) => (typeof fn === 'function' ? fn() : fn);
    if (baseVi && (typeof baseVi === 'object' || typeof baseVi === 'function')) {
      try {
        baseVi.hoisted = hoistHelper;
      } catch {}
    }
    const enhancedVi = baseVi ? Object.create(baseVi) : {};
    enhancedVi.hoisted = hoistHelper;

    const autoMockModuleExports = (actualMod) => {
      const mocked = {};
      if (!actualMod || typeof actualMod !== 'object') return mocked;
      for (const [k, v] of Object.entries(actualMod)) {
        if (typeof v === 'function') {
          const isClassLike =
            v.prototype && Object.getOwnPropertyNames(v.prototype).length > 1;
          if (isClassLike) {
            const protoMethods = {};
            for (const pk of Object.getOwnPropertyNames(v.prototype)) {
              if (pk === 'constructor') continue;
              const desc = Object.getOwnPropertyDescriptor(v.prototype, pk);
              if (typeof desc?.value === 'function') {
                protoMethods[pk] = bunTest.mock(() => undefined);
              }
            }
            const MockCtor = function (...args) {
              Object.assign(this, protoMethods);
              return MockCtor.__fn?.apply(this, args);
            };
            MockCtor.__fn = bunTest.mock(() => undefined);
            MockCtor.prototype = v.prototype;
            mocked[k] = MockCtor;
          } else {
            mocked[k] = bunTest.mock(() => undefined);
          }
        } else {
          mocked[k] = v;
        }
      }
      return mocked;
    };

    /** @type {Map<string, any>} */
    const activeMockOriginalBackups = new Map();
    let scheduledRestoreAfterAll = false;
    const resolveMockSpecifier = (importerDir, spec) => {
      let resolvedPath = null;
      const mappings = globalThis.__ngrsBunPathMappings || [];
      if (mappings.length > 0 && !spec.startsWith('.') && !spec.startsWith('/')) {
        resolvedPath = resolveTsconfigPathAlias(spec, mappings);
      }
      if (!resolvedPath && typeof globalThis.Bun?.resolveSync === 'function') {
        try {
          resolvedPath = globalThis.Bun.resolveSync(spec, importerDir || process.cwd());
        } catch {}
      }
      return resolvedPath;
    };

    const registerViMock = async (importerDir, spec, factory) => {
      if (!spec || typeof bunTest.mock?.module !== 'function') return;
      const resolvedPath = resolveMockSpecifier(importerDir, spec);
      const importTarget = resolvedPath ? pathToFileURL(resolvedPath).href : spec;
      let actualSnapshot = null;
      try {
        const origMod = await import(importTarget);
        actualSnapshot = Object.assign({}, origMod);
      } catch {}

      const importOriginal = async () =>
        actualSnapshot || Object.assign({}, await import(importTarget));

      let mockedExports;
      if (typeof factory === 'function') {
        mockedExports = await factory(importOriginal);
      } else if (actualSnapshot) {
        mockedExports = autoMockModuleExports(actualSnapshot);
      } else {
        mockedExports = {};
      }

      const targetKey = resolvedPath || spec;
      if (actualSnapshot && !activeMockOriginalBackups.has(targetKey)) {
        activeMockOriginalBackups.set(targetKey, actualSnapshot);
      }
      if (!scheduledRestoreAfterAll && typeof bunTest.afterAll === 'function') {
        scheduledRestoreAfterAll = true;
        bunTest.afterAll(() => {
          scheduledRestoreAfterAll = false;
          return restoreAllModuleMocks();
        });
      }
      await bunTest.mock.module(targetKey, () => mockedExports);
      if (resolvedPath && spec !== resolvedPath && !spec.startsWith('.')) {
        if (actualSnapshot && !activeMockOriginalBackups.has(spec)) {
          activeMockOriginalBackups.set(spec, actualSnapshot);
        }
        try {
          await bunTest.mock.module(spec, () => mockedExports);
        } catch {}
      }
    };

    const unmockModule = async (importerDir, spec) => {
      if (!spec || typeof bunTest.mock?.module !== 'function') return;
      const resolvedPath = resolveMockSpecifier(importerDir, spec);
      const targetKey = resolvedPath || spec;
      for (const k of [targetKey, spec]) {
        const orig = activeMockOriginalBackups.get(k);
        if (orig) {
          activeMockOriginalBackups.delete(k);
          try {
            await bunTest.mock.module(k, () => orig);
          } catch {}
        }
      }
    };

    const restoreAllModuleMocks = async () => {
      if (activeMockOriginalBackups.size === 0 || typeof bunTest.mock?.module !== 'function') {
        return;
      }
      const entries = [...activeMockOriginalBackups.entries()];
      activeMockOriginalBackups.clear();
      for (const [k, orig] of entries) {
        try {
          await bunTest.mock.module(k, () => orig);
        } catch {}
      }
    };

    /** @type {Map<string, PropertyDescriptor | undefined>} */
    const stubbedGlobals = new Map();
    /** @type {Map<string, string | undefined>} */
    const stubbedEnvs = new Map();
    const nativeSetTimeout = globalThis.setTimeout.bind(globalThis);
    const flushAsyncMicrotasks = async () => {
      for (let i = 0; i < 8; i++) {
        await Promise.resolve();
      }
      const inFakeTimers =
        typeof enhancedVi.isFakeTimers === 'function' && enhancedVi.isFakeTimers();
      if (!inFakeTimers) {
        await new Promise((r) => nativeSetTimeout(r, 0));
      }
    };

    const findOwnOrProtoDescriptor = (obj, prop) => {
      let cur = obj;
      while (cur && cur !== Object.prototype) {
        const desc = Object.getOwnPropertyDescriptor(cur, prop);
        if (desc) return { desc, isOwn: cur === obj };
        cur = Object.getPrototypeOf(cur);
      }
      return null;
    };
    /** @type {Array<() => void>} */
    const activeAccessorSpyRestores = [];
    const origSpyOn =
      (typeof baseVi?.spyOn === 'function' && baseVi.spyOn.bind(baseVi)) ||
      (typeof bunTest.spyOn === 'function' && bunTest.spyOn.bind(bunTest));
    const origRestoreAllMocks =
      (typeof baseVi?.restoreAllMocks === 'function' && baseVi.restoreAllMocks.bind(baseVi)) ||
      (() => {});

    enhancedVi.spyOn = (target, prop, accessType) => {
      const found = target && (typeof target === 'object' || typeof target === 'function')
        ? findOwnOrProtoDescriptor(target, prop)
        : null;
      const isAccessor =
        accessType === 'get' ||
        accessType === 'set' ||
        Boolean(found && (found.desc.get || found.desc.set));
      if (!isAccessor) {
        return origSpyOn(target, prop);
      }
      const origDesc = found?.desc || { configurable: true, enumerable: true };
      const isOwn = Boolean(found?.isOwn);
      const mode = accessType === 'set' ? 'set' : 'get';
      const origFn = mode === 'set' ? origDesc.set : origDesc.get;
      const spy = bunTest.mock(origFn || (() => undefined));
      const restore = () => {
        try {
          if (isOwn && found) {
            Object.defineProperty(target, prop, origDesc);
          } else {
            delete target[prop];
          }
        } catch {}
      };
      Object.defineProperty(spy, 'mockRestore', {
        value: () => {
          restore();
          return spy;
        },
        configurable: true,
        writable: true,
      });
      activeAccessorSpyRestores.push(restore);
      Object.defineProperty(target, prop, {
        configurable: true,
        enumerable: origDesc.enumerable ?? true,
        get: mode === 'get' ? function () { return spy.call(this); } : origDesc.get,
        set: mode === 'set' ? function (v) { return spy.call(this, v); } : origDesc.set,
      });
      return spy;
    };

    enhancedVi.restoreAllMocks = () => {
      while (activeAccessorSpyRestores.length > 0) {
        const fn = activeAccessorSpyRestores.pop();
        try {
          fn?.();
        } catch {}
      }
      return origRestoreAllMocks();
    };

    globalThis.__ngrsViMock = registerViMock;
    globalThis.__ngrsRestoreViMocks = restoreAllModuleMocks;
    enhancedVi.mock = (spec, factory) => registerViMock(process.cwd(), spec, factory);
    enhancedVi.doMock = (spec, factory) => registerViMock(process.cwd(), spec, factory);
    enhancedVi.unmock = (spec) => unmockModule(process.cwd(), spec);
    enhancedVi.doUnmock = (spec) => unmockModule(process.cwd(), spec);
    enhancedVi.mocked = (item) => item;
    enhancedVi.isMockFunction = (fn) => Boolean(fn && (fn._isMockFunction || fn.mock));
    enhancedVi.setSystemTime = (date) => {
      if (typeof bunTest.setSystemTime === 'function') return bunTest.setSystemTime(date);
      if (typeof bunTest.jest?.setSystemTime === 'function') return bunTest.jest.setSystemTime(date);
    };
    enhancedVi.getRealSystemTime = () => Date.now();
    enhancedVi.getMockedSystemTime = () => new Date();
    enhancedVi.advanceTimersByTimeAsync = async (ms) => {
      if (typeof enhancedVi.advanceTimersByTime === 'function') {
        enhancedVi.advanceTimersByTime(ms);
      }
      await flushAsyncMicrotasks();
    };
    enhancedVi.runAllTimersAsync = async () => {
      if (typeof enhancedVi.runAllTimers === 'function') {
        enhancedVi.runAllTimers();
      }
      await flushAsyncMicrotasks();
    };
    enhancedVi.runOnlyPendingTimersAsync = async () => {
      if (typeof enhancedVi.runOnlyPendingTimers === 'function') {
        enhancedVi.runOnlyPendingTimers();
      }
      await flushAsyncMicrotasks();
    };
    enhancedVi.advanceTimersToNextTimerAsync = async (steps) => {
      if (typeof enhancedVi.advanceTimersToNextTimer === 'function') {
        enhancedVi.advanceTimersToNextTimer(steps);
      }
      await flushAsyncMicrotasks();
    };
    enhancedVi.stubGlobal = (name, value) => {
      if (!stubbedGlobals.has(name)) {
        stubbedGlobals.set(name, Object.getOwnPropertyDescriptor(globalThis, name));
      }
      Object.defineProperty(globalThis, name, {
        value,
        configurable: true,
        writable: true,
        enumerable: true,
      });
      return enhancedVi;
    };
    enhancedVi.unstubAllGlobals = () => {
      for (const [name, desc] of stubbedGlobals.entries()) {
        try {
          if (desc === undefined) {
            delete globalThis[name];
          } else {
            Object.defineProperty(globalThis, name, desc);
          }
        } catch {}
      }
      stubbedGlobals.clear();
      return enhancedVi;
    };
    enhancedVi.stubEnv = (name, value) => {
      if (!stubbedEnvs.has(name)) {
        stubbedEnvs.set(
          name,
          Object.prototype.hasOwnProperty.call(process.env, name) ? process.env[name] : undefined,
        );
      }
      if (value === undefined) delete process.env[name];
      else process.env[name] = String(value);
      return enhancedVi;
    };
    enhancedVi.unstubAllEnvs = () => {
      for (const [name, orig] of stubbedEnvs.entries()) {
        if (orig === undefined) delete process.env[name];
        else process.env[name] = orig;
      }
      stubbedEnvs.clear();
      return enhancedVi;
    };
    enhancedVi.dynamicImportSettled = () => flushAsyncMicrotasks();
    enhancedVi.resetModules = () => enhancedVi;
    enhancedVi.waitFor = async (cb, opts) => {
      const timeout = opts?.timeout ?? 1000;
      const interval = opts?.interval ?? 25;
      const deadline = Date.now() + timeout;
      let lastErr;
      while (true) {
        try {
          return await cb();
        } catch (err) {
          lastErr = err;
          if (Date.now() >= deadline) throw lastErr;
          await new Promise((r) => nativeSetTimeout(r, interval));
        }
      }
    };
    enhancedVi.waitUntil = async (cb, opts) => {
      const timeout = opts?.timeout ?? 1000;
      const interval = opts?.interval ?? 25;
      const deadline = Date.now() + timeout;
      while (true) {
        const res = await cb();
        if (res) return res;
        if (Date.now() >= deadline) {
          throw new Error(`Timed out in vi.waitUntil after ${timeout}ms`);
        }
        await new Promise((r) => nativeSetTimeout(r, interval));
      }
    };
    enhancedVi.importActual = async (spec) => {
      const mappings = globalThis.__ngrsBunPathMappings || [];
      const aliased =
        mappings.length > 0 && !spec.startsWith('.') && !spec.startsWith('/')
          ? resolveTsconfigPathAlias(spec, mappings)
          : null;
      const target = aliased ? pathToFileURL(aliased).href : spec;
      return Object.assign({}, await import(target));
    };
    enhancedVi.importMock = async (spec) => autoMockModuleExports(await enhancedVi.importActual(spec));

    // Patch Bun's native `bunTest.vi` in-place as well so specs doing `import { vi } from 'vitest'`
    // (which Bun intercepts natively in C++ before `Bun.plugin`) receive all Vitest 4 APIs!
    if (baseVi && (typeof baseVi === 'object' || typeof baseVi === 'function')) {
      for (const k of [
        'hoisted',
        'mock',
        'doMock',
        'unmock',
        'doUnmock',
        'spyOn',
        'restoreAllMocks',
        'mocked',
        'isMockFunction',
        'setSystemTime',
        'getRealSystemTime',
        'getMockedSystemTime',
        'advanceTimersByTimeAsync',
        'runAllTimersAsync',
        'runOnlyPendingTimersAsync',
        'advanceTimersToNextTimerAsync',
        'stubGlobal',
        'unstubAllGlobals',
        'stubEnv',
        'unstubAllEnvs',
        'dynamicImportSettled',
        'resetModules',
        'waitFor',
        'waitUntil',
        'importActual',
        'importMock',
      ]) {
        if (typeof enhancedVi[k] === 'function') {
          try {
            Object.defineProperty(baseVi, k, {
              value: enhancedVi[k],
              configurable: true,
              writable: true,
              enumerable: true,
            });
          } catch {}
        }
      }
    }

    // Note: in Bun, accessing `.only` eagerly when `CI=1` throws `.only is disabled in CI environments`.
    // Wrap `fdescribe` and `fit` lazily so `.only` is only accessed if a spec actually invokes them!
    const makeLazyOnly = (holder) => {
      if (typeof holder !== 'function') return undefined;
      const lazyFn = (...args) => holder.only(...args);
      lazyFn.each = (...tableArgs) => (...callArgs) => holder.only.each(...tableArgs)(...callArgs);
      return lazyFn;
    };

    const globalMappings = {
      describe: bunTest.describe,
      fdescribe: makeLazyOnly(bunTest.describe),
      xdescribe: bunTest.describe?.skip,
      it: bunTest.it,
      fit: makeLazyOnly(bunTest.it),
      xit: bunTest.it?.skip,
      test: bunTest.test,
      xtest: bunTest.test?.skip || bunTest.it?.skip,
      expect: bunTest.expect,
      beforeEach: bunTest.beforeEach,
      afterEach: bunTest.afterEach,
      beforeAll: bunTest.beforeAll,
      afterAll: bunTest.afterAll,
      spyOn: enhancedVi.spyOn || bunTest.spyOn,
      expectTypeOf: bunTest.expectTypeOf,
      onTestFinished: bunTest.onTestFinished,
      jest: bunTest.jest,
      vi: enhancedVi,
    };
    for (const [k, val] of Object.entries(globalMappings)) {
      if (val !== undefined && (globalThis[k] === undefined || k === 'vi')) {
        globalThis[k] = val;
      }
    }

    if (globalThis.jasmine === undefined && typeof bunTest.mock === 'function') {
      globalThis.jasmine = {
        createSpy(_name, originalFn) {
          const fn = bunTest.mock(originalFn || (() => undefined));
          fn.and = {
            returnValue(v) {
              fn.mockImplementation(() => v);
              return fn;
            },
            returnValues(...values) {
              let idx = 0;
              fn.mockImplementation(() => values[Math.min(idx++, values.length - 1)]);
              return fn;
            },
            callFake(fake) {
              fn.mockImplementation(fake);
              return fn;
            },
            callThrough() {
              if (originalFn) fn.mockImplementation(originalFn);
              return fn;
            },
            resolveTo(v) {
              fn.mockImplementation(() => Promise.resolve(v));
              return fn;
            },
            rejectWith(err) {
              fn.mockImplementation(() => Promise.reject(err));
              return fn;
            },
          };
          return fn;
        },
        createSpyObj(_baseName, methodNames, propertyNames) {
          const obj = {};
          const methods = Array.isArray(methodNames)
            ? methodNames
            : methodNames && typeof methodNames === 'object'
              ? Object.keys(methodNames)
              : [];
          for (const m of methods) {
            const spy = globalThis.jasmine.createSpy(m);
            if (!Array.isArray(methodNames) && methodNames?.[m] !== undefined) {
              spy.and.returnValue(methodNames[m]);
            }
            obj[m] = spy;
          }
          if (propertyNames && typeof propertyNames === 'object' && !Array.isArray(propertyNames)) {
            Object.assign(obj, propertyNames);
          }
          return obj;
        },
      };
    }
    return bunTest;
  } catch {
    return null;
  }
}

function setDomGlobalOnCurrentContext(k, v) {
  try {
    Object.defineProperty(globalThis, k, {
      value: v,
      configurable: true,
      writable: true,
    });
  } catch {
    try {
      globalThis[k] = v;
    } catch {}
  }
}

const BUN_NATIVE_PRESERVED_GLOBALS = new Set([
  'Array',
  'ArrayBuffer',
  'Atomics',
  'BigInt',
  'BigInt64Array',
  'BigUint64Array',
  'Boolean',
  'Buffer',
  'Bun',
  'DataView',
  'Date',
  'Error',
  'EvalError',
  'Float32Array',
  'Float64Array',
  'Function',
  'Infinity',
  'Int8Array',
  'Int16Array',
  'Int32Array',
  'Intl',
  'JSON',
  'Map',
  'Math',
  'NaN',
  'Number',
  'Object',
  'Promise',
  'Proxy',
  'RangeError',
  'ReferenceError',
  'Reflect',
  'RegExp',
  'Set',
  'SharedArrayBuffer',
  'String',
  'Symbol',
  'SyntaxError',
  'TypeError',
  'URIError',
  'Uint8Array',
  'Uint8ClampedArray',
  'Uint16Array',
  'Uint32Array',
  'WeakMap',
  'WeakSet',
  'WebAssembly',
  'clearInterval',
  'clearTimeout',
  'console',
  'decodeURI',
  'decodeURIComponent',
  'encodeURI',
  'encodeURIComponent',
  'escape',
  'eval',
  'fetch',
  'global',
  'globalThis',
  'isFinite',
  'isNaN',
  'parseFloat',
  'parseInt',
  'process',
  'queueMicrotask',
  'setInterval',
  'setTimeout',
  'structuredClone',
  'undefined',
  'unescape',
  'URL',
  'URLSearchParams',
  'crypto',
]);

function bindWindowToGlobalThis(win) {
  setDomGlobalOnCurrentContext('window', win);
  setDomGlobalOnCurrentContext('self', win);

  // Populate all happy-dom Window constructors & Web APIs (ResizeObserver, IntersectionObserver,
  // matchMedia, SVGElement, DOMParser, KeyboardEvent, HTMLInputElement, XMLHttpRequest, etc.)
  const seen = new Set(['window', 'self']);
  let proto = win;
  while (proto && proto !== Object.prototype) {
    for (const k of Object.getOwnPropertyNames(proto)) {
      if (seen.has(k) || BUN_NATIVE_PRESERVED_GLOBALS.has(k)) continue;
      seen.add(k);
      if (k === 'constructor' || k.startsWith('_')) continue;
      try {
        const desc = Object.getOwnPropertyDescriptor(proto, k);
        if (!desc) continue;
        if (typeof desc.value === 'function') {
          // Bind window-context methods (`matchMedia`, `getComputedStyle`, `scrollTo`, etc.)
          // while preserving class/constructor functions intact!
          const isCtor = /^[A-Z]/.test(k) && desc.value.prototype;
          setDomGlobalOnCurrentContext(k, isCtor ? desc.value : desc.value.bind(win));
        } else if (desc.get) {
          Object.defineProperty(globalThis, k, {
            configurable: true,
            enumerable: desc.enumerable ?? false,
            get: () => win[k],
            set: desc.set ? (v) => { win[k] = v; } : undefined,
          });
        } else {
          setDomGlobalOnCurrentContext(k, desc.value);
        }
      } catch {}
    }
    proto = Object.getPrototypeOf(proto);
  }

  for (const explicitKey of [
    'document',
    'navigator',
    'location',
    'history',
    'localStorage',
    'sessionStorage',
    'CustomEvent',
    'Event',
    'HTMLElement',
    'Element',
    'Node',
    'SVGElement',
    'MutationObserver',
    'ResizeObserver',
    'IntersectionObserver',
    'DOMParser',
    'XMLSerializer',
    'XMLHttpRequest',
  ]) {
    if (win[explicitKey] !== undefined) {
      setDomGlobalOnCurrentContext(explicitKey, win[explicitKey]);
    }
  }
  for (const methodKey of [
    'getComputedStyle',
    'matchMedia',
    'requestAnimationFrame',
    'cancelAnimationFrame',
    'scrollTo',
    'scrollBy',
    'scroll',
    'getSelection',
  ]) {
    if (typeof win[methodKey] === 'function') {
      setDomGlobalOnCurrentContext(methodKey, win[methodKey].bind(win));
    }
  }

  applyDomParityShims(win);
  installRelativeFsFallback();
}

function installRelativeFsFallback() {
  const marker = Symbol.for('ngrs:bun-fs-fallback');
  if (globalThis[marker]) return;
  globalThis[marker] = true;

  const wsRoot = process.env.NGRS_BUN_TEST_WORKSPACE_ROOT || process.cwd();
  const projRoot = process.env.NGRS_BUN_TEST_PROJECT_ROOT || process.cwd();
  const candidateRoots = [];
  for (const r of [projRoot, wsRoot, process.cwd()]) {
    if (r && !candidateRoots.includes(r)) candidateRoots.push(r);
  }
  if (candidateRoots.length <= 1) return;

  const nodeFs = require('node:fs');
  globalThis.__ngrsWrappedNodeFs = nodeFs;
  const origExists = nodeFs.existsSync.bind(nodeFs);
  const resolveRelFallback = (p) => {
    if (typeof p !== 'string' || !p || path.isAbsolute(p)) return null;
    if (origExists(p)) return null;
    for (const root of candidateRoots) {
      const cand = path.resolve(root, p);
      if (origExists(cand)) return cand;
    }
    return null;
  };
  nodeFs.existsSync = (p) => origExists(p) || Boolean(resolveRelFallback(p));

  for (const syncMethod of ['readFileSync', 'statSync', 'lstatSync', 'readdirSync', 'accessSync']) {
    const orig = nodeFs[syncMethod]?.bind(nodeFs);
    if (!orig) continue;
    nodeFs[syncMethod] = (p, ...rest) => {
      try {
        return orig(p, ...rest);
      } catch (err) {
        if (err?.code === 'ENOENT') {
          const alt = resolveRelFallback(p);
          if (alt) return orig(alt, ...rest);
        }
        throw err;
      }
    };
  }

  for (const asyncMethod of ['readFile', 'stat', 'lstat', 'readdir', 'access']) {
    const orig = nodeFs.promises?.[asyncMethod]?.bind(nodeFs.promises);
    if (!orig) continue;
    nodeFs.promises[asyncMethod] = async (p, ...rest) => {
      try {
        return await orig(p, ...rest);
      } catch (err) {
        if (err?.code === 'ENOENT') {
          const alt = resolveRelFallback(p);
          if (alt) return orig(alt, ...rest);
        }
        throw err;
      }
    };
  }
}

const NATIVE_URL_CTOR = globalThis.URL;
const NGRS_BUN_BLOB_REGISTRY = new Map();
let ngrsBunBlobCounter = 0;

function applyDomParityShims(win) {
  if (!win) return;

  // 1. Ensure `URL.createObjectURL` & `URL.revokeObjectURL` work on both `window.URL` and
  // `globalThis.URL` (supporting both native `Blob` and `happy-dom` `Blob`, plus `file-saver`).
  const urlTargets = [win.URL, globalThis.URL, NATIVE_URL_CTOR].filter(Boolean);
  const patchedUrlMarker = Symbol.for('ngrs:bun-url-patched');
  for (const UrlTarget of urlTargets) {
    if (UrlTarget[patchedUrlMarker]) continue;
    try {
      UrlTarget[patchedUrlMarker] = true;
      const origCreate =
        typeof UrlTarget.createObjectURL === 'function'
          ? UrlTarget.createObjectURL.bind(UrlTarget)
          : typeof NATIVE_URL_CTOR?.createObjectURL === 'function'
            ? NATIVE_URL_CTOR.createObjectURL.bind(NATIVE_URL_CTOR)
            : null;
      const origRevoke =
        typeof UrlTarget.revokeObjectURL === 'function'
          ? UrlTarget.revokeObjectURL.bind(UrlTarget)
          : typeof NATIVE_URL_CTOR?.revokeObjectURL === 'function'
            ? NATIVE_URL_CTOR.revokeObjectURL.bind(NATIVE_URL_CTOR)
            : null;

      Object.defineProperty(UrlTarget, 'createObjectURL', {
        configurable: true,
        writable: true,
        value(obj) {
          if (origCreate) {
            try {
              return origCreate(obj);
            } catch {}
          }
          const url = `blob:ngrs-bun/${++ngrsBunBlobCounter}`;
          NGRS_BUN_BLOB_REGISTRY.set(url, obj);
          return url;
        },
      });
      Object.defineProperty(UrlTarget, 'revokeObjectURL', {
        configurable: true,
        writable: true,
        value(url) {
          NGRS_BUN_BLOB_REGISTRY.delete(url);
          if (origRevoke) {
            try {
              origRevoke(url);
            } catch {}
          }
        },
      });
    } catch {}
  }

  // 2. Ensure `window.print()`, `iframe.contentWindow.print()`, `srcdoc`, and `afterprint` work.
  if (typeof win.print !== 'function') {
    const printFn = () => {
      try {
        const EvCtor = win.Event || globalThis.Event;
        if (EvCtor) win.dispatchEvent(new EvCtor('afterprint'));
      } catch {}
    };
    try {
      Object.defineProperty(win, 'print', {
        configurable: true,
        writable: true,
        value: printFn,
      });
    } catch {
      win.print = printFn;
    }
  }
  setDomGlobalOnCurrentContext('print', win.print.bind(win));

  const IframeProto = win.HTMLIFrameElement?.prototype;
  const iframeMarker = Symbol.for('ngrs:bun-iframe-patched');
  if (IframeProto && !IframeProto[iframeMarker]) {
    try {
      IframeProto[iframeMarker] = true;
      const cwDesc = Object.getOwnPropertyDescriptor(IframeProto, 'contentWindow');
      if (cwDesc?.get) {
        Object.defineProperty(IframeProto, 'contentWindow', {
          configurable: true,
          enumerable: cwDesc.enumerable ?? true,
          get() {
            const cw = cwDesc.get.call(this);
            if (cw && typeof cw.print !== 'function') {
              try {
                cw.print = () => {
                  try {
                    const EvCtor = cw.Event || win.Event || globalThis.Event;
                    if (EvCtor) {
                      cw.dispatchEvent?.(new EvCtor('afterprint'));
                      win.dispatchEvent?.(new EvCtor('afterprint'));
                    }
                  } catch {}
                };
              } catch {}
            }
            return cw;
          },
        });
      }
      const srcdocDesc = Object.getOwnPropertyDescriptor(IframeProto, 'srcdoc');
      if (srcdocDesc?.set) {
        Object.defineProperty(IframeProto, 'srcdoc', {
          configurable: true,
          enumerable: srcdocDesc.enumerable ?? true,
          get: srcdocDesc.get,
          set(val) {
            srcdocDesc.set.call(this, val);
            try {
              const doc = this.contentDocument;
              if (doc && typeof val === 'string' && (!doc.body || !doc.body.innerHTML)) {
                doc.open?.();
                doc.write?.(val);
                doc.close?.();
              }
            } catch {}
          },
        });
      }
    } catch {}
  }

  // 3. Sanitize `GET`/`HEAD` `Request` init with empty `body: null | ''` (happy-dom strictness vs jsdom).
  const OrigRequest = win.Request || globalThis.Request;
  const reqMarker = Symbol.for('ngrs:bun-request-patched');
  if (typeof OrigRequest === 'function' && !OrigRequest[reqMarker]) {
    try {
      const WrappedRequest = function Request(input, init) {
        if (init && typeof init === 'object' && 'body' in init) {
          const method = String(init.method || (input && typeof input === 'object' ? input.method : '') || 'GET').toUpperCase();
          if ((method === 'GET' || method === 'HEAD') && (init.body === null || init.body === '' || init.body === undefined)) {
            const cloned = { ...init };
            delete cloned.body;
            return new OrigRequest(input, cloned);
          }
        }
        return new OrigRequest(input, init);
      };
      WrappedRequest.prototype = OrigRequest.prototype;
      Object.setPrototypeOf(WrappedRequest, OrigRequest);
      WrappedRequest[reqMarker] = true;
      win.Request = WrappedRequest;
      setDomGlobalOnCurrentContext('Request', WrappedRequest);
    } catch {}
  }
}

function snapshotWindowBaselineKeys(state) {
  const ownKeys = Object.getOwnPropertyNames(state.win);
  state.baselineEnumKeys = new Set(Object.keys(state.win));
  state.baselineOwnKeys = new Set(ownKeys);
  state.baselineOwnKeyCount = ownKeys.length;
}

function scrubSharedWindow(state, fullOwnKeyScan = false) {
  const win = state.win;
  const resetBodyAndState = () => {
    try {
      try {
        globalThis.vi?.unstubAllGlobals?.();
        globalThis.vi?.unstubAllEnvs?.();
      } catch {}
      if (win.document?.body?.firstChild !== null) {
        win.document.body.innerHTML = '';
      }
      if (win.localStorage?.length > 0) {
        win.localStorage.clear();
      }
      if (win.sessionStorage?.length > 0) {
        win.sessionStorage.clear();
      }
      if (win.document?.cookie) {
        win.document.cookie = '';
      }
      if (win.location && (win.location.pathname !== '/' || win.location.search !== '')) {
        win.history.replaceState({}, '', '/');
      }
      const enumKeys = Object.keys(win);
      for (let i = 0; i < enumKeys.length; i++) {
        const k = enumKeys[i];
        if (!state.baselineEnumKeys.has(k)) {
          try {
            delete win[k];
          } catch {}
        }
      }
      if (fullOwnKeyScan) {
        const ownKeys = Object.getOwnPropertyNames(win);
        if (ownKeys.length !== state.baselineOwnKeyCount) {
          for (let i = 0; i < ownKeys.length; i++) {
            const k = ownKeys[i];
            if (!state.baselineOwnKeys.has(k)) {
              try {
                delete win[k];
              } catch {}
            }
          }
        }
      }
    } catch {
      state.win = new state.WindowCtor({ url: 'http://localhost/' });
      snapshotWindowBaselineKeys(state);
      bindWindowToGlobalThis(state.win);
    }
  };

  try {
    const pendingTasks = win.happyDOM?.asyncTaskManager?.getTaskCount?.() ?? 0;
    if (pendingTasks > 0 && typeof win.happyDOM?.abort === 'function') {
      const maybePromise = win.happyDOM.abort();
      if (maybePromise && typeof maybePromise.then === 'function') {
        return maybePromise.then(resetBodyAndState, resetBodyAndState);
      }
    }
  } catch {}
  resetBodyAndState();
  return undefined;
}

function installFastProxyZoneOnContext(zoneSnap) {
  const Z = zoneSnap.Zone;
  if (!Z || !Z.ProxyZoneSpec || !Z.SyncTestZoneSpec) return;
  const rootZone = zoneSnap.rootZone || Z.root || Z.current;
  const syncZone = rootZone.fork(new Z.SyncTestZoneSpec('jest.describe'));
  const proxyZoneSpec = new Z.ProxyZoneSpec();
  const proxyZone = rootZone.fork(proxyZoneSpec);

  const wrapDescribeBody = (describeBody) => {
    if (typeof describeBody !== 'function') return describeBody;
    return function (...dArgs) {
      return syncZone.run(describeBody, this, dArgs);
    };
  };

  const wrapTestBody = (testBody, isTestFunc = false) => {
    if (typeof testBody !== 'function') return testBody;
    const wrappedFunc = function (...tArgs) {
      let body = testBody;
      if (
        Z.FakeAsyncTestZoneSpec &&
        typeof proxyZoneSpec.getDelegate === 'function' &&
        proxyZoneSpec.getDelegate() instanceof Z.FakeAsyncTestZoneSpec
      ) {
        const faMod = Z[Z.__symbol__('fakeAsyncTest')];
        if (faMod && typeof faMod.fakeAsync === 'function' && !body.isFakeAsync) {
          body = faMod.fakeAsync(body);
        }
      }
      proxyZoneSpec.isTestFunc = isTestFunc;
      return proxyZone.run(body, null, tArgs);
    };
    try {
      Object.defineProperty(wrappedFunc, 'length', {
        configurable: true,
        writable: true,
        enumerable: false,
        value: testBody.length,
      });
    } catch {}
    return wrappedFunc;
  };

  for (const methodName of ['describe', 'xdescribe', 'fdescribe']) {
    const orig = globalThis[methodName];
    if (typeof orig !== 'function') continue;
    const sym = Z.__symbol__(methodName);
    if (globalThis[sym]) continue;
    globalThis[sym] = orig;
    const patched = function (...args) {
      if (args.length >= 2) args[1] = wrapDescribeBody(args[1]);
      return orig.apply(this, args);
    };
    if (typeof orig.each === 'function') {
      const origEach = orig.each.bind(orig);
      patched.each = (...tableArgs) => {
        const bound = origEach(...tableArgs);
        return function (...args) {
          if (args.length >= 2) args[1] = wrapDescribeBody(args[1]);
          return bound.apply(this, args);
        };
      };
    }
    globalThis[methodName] = patched;
    if (globalThis.window && globalThis.window !== globalThis) {
      try {
        globalThis.window[methodName] = patched;
      } catch {}
    }
  }
  if (globalThis.describe) {
    try {
      globalThis.describe.only = globalThis.fdescribe;
      globalThis.describe.skip = globalThis.xdescribe;
    } catch {}
  }

  for (const methodName of ['it', 'xit', 'fit', 'test', 'xtest']) {
    const orig = globalThis[methodName];
    if (typeof orig !== 'function') continue;
    const sym = Z.__symbol__(methodName);
    if (globalThis[sym]) continue;
    globalThis[sym] = orig;
    const patched = function (...args) {
      if (args.length >= 2) args[1] = wrapTestBody(args[1], true);
      return orig.apply(this, args);
    };
    if (typeof orig.each === 'function') {
      const origEach = orig.each.bind(orig);
      patched.each = (...tableArgs) => {
        const bound = origEach(...tableArgs);
        return function (...args) {
          if (args.length >= 2) args[1] = wrapTestBody(args[1], true);
          return bound.apply(this, args);
        };
      };
    }
    if (orig.todo !== undefined) patched.todo = orig.todo;
    if (orig.failing !== undefined) patched.failing = orig.failing;
    globalThis[methodName] = patched;
    if (globalThis.window && globalThis.window !== globalThis) {
      try {
        globalThis.window[methodName] = patched;
      } catch {}
    }
  }
  if (globalThis.it) {
    try {
      globalThis.it.only = globalThis.fit;
      globalThis.it.skip = globalThis.xit;
    } catch {}
  }
  if (globalThis.test) {
    try {
      globalThis.test.only = globalThis.fit;
      globalThis.test.skip = globalThis.xit;
    } catch {}
  }

  for (const methodName of ['beforeEach', 'afterEach', 'beforeAll', 'afterAll']) {
    const orig = globalThis[methodName];
    if (typeof orig !== 'function') continue;
    const sym = Z.__symbol__(methodName);
    if (globalThis[sym]) continue;
    globalThis[sym] = orig;
    const patched = function (...args) {
      if (args.length >= 1) args[0] = wrapTestBody(args[0], false);
      return orig.apply(this, args);
    };
    globalThis[methodName] = patched;
    if (globalThis.window && globalThis.window !== globalThis) {
      try {
        globalThis.window[methodName] = patched;
      } catch {}
    }
  }
}

/**
 * Bootstraps test globals (`describe`/`it`/`expect`/`vi`/`jasmine`), pooled `happy-dom` DOM
 * globals, zero-eval `TurboCompilerFacade` (with lazy `@angular/compiler` JIT fallback),
 * 1:1 Angular `TestBed` (`DynamicDOMTestComponentRenderer` + `providersFile` + cooperative
 * `initTestEnvironment`), and `TurboTestBed` optimizations on the active `globalThis` context.
 */
export async function setupAngularBunTestEnv(options = {}) {
  globalThis.ngDevMode ??= true;

  const workspaceRoot = path.resolve(
    options.workspaceRoot || process.env.NGRS_BUN_TEST_WORKSPACE_ROOT || process.cwd(),
  );
  const bunTest = options.injectGlobals === false ? null : await installBunTestGlobalsOnContext();

  // Install zero-eval TurboCompilerFacade with lazy `@angular/compiler` fallback on `globalThis.ng`
  installTurboCompilerFacade({
    resolveFrom: workspaceRoot,
    searchDirs: [workspaceRoot, process.cwd()],
  });

  // 1. Register or reuse worker-pooled `happy-dom` Window onto `globalThis` when `document` is absent
  let runDomCleanup = null;
  if (typeof globalThis.document === 'undefined') {
    if (workerSharedWindowState) {
      await scrubSharedWindow(workerSharedWindowState, true);
      bindWindowToGlobalThis(workerSharedWindowState.win);
      runDomCleanup = () => scrubSharedWindow(workerSharedWindowState, false);
    } else {
      const happyDomMain = resolveWorkspaceDep('happy-dom', workspaceRoot);
      if (happyDomMain) {
        const { Window } = await import(pathToFileURL(happyDomMain).href);
        const win = new Window({ url: 'http://localhost/' });
        workerSharedWindowState = {
          win,
          WindowCtor: Window,
          baselineEnumKeys: new Set(),
          baselineOwnKeys: new Set(),
          baselineOwnKeyCount: 0,
        };
        snapshotWindowBaselineKeys(workerSharedWindowState);
        bindWindowToGlobalThis(win);
        runDomCleanup = () => scrubSharedWindow(workerSharedWindowState, false);
      }
    }
  }

  // Track TestBed initialization per `globalThis` (so `--isolate` initializes hooks in every isolated file!)
  if (globalThis.__ngrsTestBedReady) return;
  globalThis.__ngrsTestBedReady = true;

  const wsCfg = discoverWorkspaceTestingConfig(workspaceRoot);
  const isZoneless =
    Boolean(options.zoneless) ||
    process.env.NGRS_ZONELESS === '1' ||
    (process.env.NGRS_ZONELESS === undefined && options.zoneless === undefined && wsCfg.zoneless);

  // 2. Load `@angular/localize/init` if installed
  const localizeInit = resolveWorkspaceDep('@angular/localize/init', workspaceRoot);
  if (localizeInit) {
    try {
      await import(pathToFileURL(localizeInit).href);
    } catch {}
  }

  // 3. Load Zone.js once per worker process; on 2nd+ `--isolate` contexts inside the same worker,
  // rebind Zone + ProxyZone directly in memory (~0.02ms) with zero disk I/O or UMD re-compilation!
  if (!isZoneless && typeof globalThis.Zone === 'undefined') {
    if (cachedWorkerZoneSnapshot) {
      for (const [k, val] of Object.entries(cachedWorkerZoneSnapshot.zoneGlobals)) {
        try {
          globalThis[k] = val;
        } catch {}
        if (globalThis.window && globalThis.window !== globalThis) {
          try {
            globalThis.window[k] = val;
          } catch {}
        }
      }
      installFastProxyZoneOnContext(cachedWorkerZoneSnapshot);
    } else {
      const zoneEntry = resolveWorkspaceDep('zone.js', workspaceRoot);
      if (zoneEntry) {
        await import(pathToFileURL(zoneEntry).href);
        const zoneGlobals = {};
        for (const k of Object.getOwnPropertyNames(globalThis)) {
          if (k.startsWith('__zone_symbol__') || k === 'Zone') {
            zoneGlobals[k] = globalThis[k];
            if (globalThis.window && globalThis.window !== globalThis) {
              try {
                globalThis.window[k] = globalThis[k];
              } catch {}
            }
          }
        }
        for (const tKey of ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'queueMicrotask']) {
          if (typeof globalThis[tKey] === 'function') {
            zoneGlobals[tKey] = globalThis[tKey];
            if (globalThis.window && globalThis.window !== globalThis && tKey !== 'queueMicrotask') {
              try {
                globalThis.window[tKey] = globalThis[tKey];
              } catch {}
            }
          }
        }
        const rootZone = globalThis.Zone?.root || globalThis.Zone?.current;
        const zoneTesting = resolveWorkspaceDep('zone.js/testing', workspaceRoot);
        if (zoneTesting) {
          const sanitizeSkipOnlyFn = (fn) => {
            if (typeof fn !== 'function') return fn;
            const wrapped = (...args) => fn(...args);
            let eachFn = null;
            try {
              if (typeof fn.each === 'function') eachFn = fn.each.bind(fn);
            } catch {}
            wrapped.each = eachFn || (() => (...a) => fn(...a));
            try {
              if (typeof fn.todo === 'function') wrapped.todo = fn.todo.bind(fn);
            } catch {}
            try {
              if (typeof fn.failing === 'function') wrapped.failing = fn.failing.bind(fn);
            } catch {}
            return wrapped;
          };
          const zoneHookKeys = [
            'it',
            'test',
            'xit',
            'fit',
            'xtest',
            'describe',
            'xdescribe',
            'fdescribe',
            'beforeEach',
            'afterEach',
            'beforeAll',
            'afterAll',
          ];
          if (globalThis.jest && typeof globalThis.jest === 'object') {
            globalThis.jest = Object.assign({}, globalThis.jest);
            delete globalThis.jest.__zone_patch__;
          }
          for (const key of zoneHookKeys) {
            const gFn = globalThis[key];
            if (typeof gFn !== 'function') continue;
            const target = sanitizeSkipOnlyFn(gFn);
            for (const sub of ['skip', 'only']) {
              try {
                const subFn = gFn[sub];
                if (typeof subFn === 'function') {
                  target[sub] = sanitizeSkipOnlyFn(subFn);
                }
              } catch {}
            }
            globalThis[key] = target;
            if (globalThis.window && globalThis.window !== globalThis) {
              try {
                globalThis.window[key] = target;
              } catch {}
            }
          }
          if (globalThis.window && globalThis.window !== globalThis && globalThis.jest) {
            try {
              globalThis.window.jest = globalThis.jest;
            } catch {}
          }
          await import(pathToFileURL(zoneTesting).href);
          if (globalThis.window && globalThis.window !== globalThis && globalThis.Zone?.__symbol__) {
            for (const key of zoneHookKeys) {
              const sym = globalThis.Zone.__symbol__(key);
              if (globalThis[sym] && typeof globalThis[key] === 'function') {
                try {
                  globalThis.window[key] = globalThis[key];
                } catch {}
              } else if (globalThis.window[sym] && typeof globalThis.window[key] === 'function') {
                globalThis[key] = globalThis.window[key];
              }
            }
          }
          const Z = globalThis.Zone;
          if (Z?.__symbol__ && Z.ProxyZoneSpec) {
            const faMod = Z[Z.__symbol__('fakeAsyncTest')];
            if (faMod && typeof faMod.fakeAsync === 'function' && !faMod.fakeAsync.__ngrsWrapped) {
              const rawFakeAsync = faMod.fakeAsync;
              const safeFakeAsync = (...faArgs) => {
                const inner = rawFakeAsync(...faArgs);
                const wrappedInner = function (...callArgs) {
                  if (Z.current?.get?.('ProxyZoneSpec')) {
                    return inner.apply(this, callArgs);
                  }
                  return Z.current.fork(new Z.ProxyZoneSpec()).run(inner, this, callArgs);
                };
                wrappedInner.isFakeAsync = true;
                return wrappedInner;
              };
              safeFakeAsync.__ngrsWrapped = true;
              faMod.fakeAsync = safeFakeAsync;
            }
          }
        }
        if (globalThis.Zone) {
          cachedWorkerZoneSnapshot = {
            Zone: globalThis.Zone,
            rootZone,
            zoneGlobals,
          };
        }
        if (workerSharedWindowState) {
          snapshotWindowBaselineKeys(workerSharedWindowState);
        }
      }
    }
  }

  // 4. Fast rebind on 2nd+ `--isolate` contexts when TestBed was already initialized in this worker!
  if (cachedWorkerTestBed && !options.providersFile) {
    const { testBed, coreTesting, ngCore } = cachedWorkerTestBed;
    try {
      testBed.resetTestingModule();
    } catch {}
    const beforeAllFn = globalThis.beforeAll || bunTest?.beforeAll;
    const beforeEachFn = globalThis.beforeEach || bunTest?.beforeEach;
    const afterEachFn = globalThis.afterEach || bunTest?.afterEach;
    if (typeof beforeAllFn === 'function' && typeof ngCore?.ɵflushModuleScopingQueueAsMuchAsPossible === 'function') {
      beforeAllFn(() => {
        try {
          ngCore.ɵflushModuleScopingQueueAsMuchAsPossible();
        } catch {}
      });
    }
    if (typeof coreTesting.ɵgetCleanupHook === 'function') {
      if (typeof beforeEachFn === 'function') beforeEachFn(coreTesting.ɵgetCleanupHook(false));
      if (typeof afterEachFn === 'function') afterEachFn(coreTesting.ɵgetCleanupHook(true));
    } else if (typeof afterEachFn === 'function') {
      afterEachFn(() => {
        try {
          testBed.resetTestingModule();
        } catch {}
      });
    }
    if (runDomCleanup && typeof afterEachFn === 'function') {
      afterEachFn(runDomCleanup);
    }
    await executeCustomSetupFilesIfNeeded(options, wsCfg, workspaceRoot);
    return;
  }

  // 5. First-time 1:1 Angular `TestBed` + `TurboTestBed` initialization in this worker
  const ngCoreEntry = resolveWorkspaceDep('@angular/core', workspaceRoot);
  const coreTestingEntry = resolveWorkspaceDep('@angular/core/testing', workspaceRoot);
  const pbTestingEntry =
    resolveWorkspaceDep('@angular/platform-browser/testing', workspaceRoot) ||
    resolveWorkspaceDep('@angular/platform-browser-dynamic/testing', workspaceRoot);

  if (ngCoreEntry && coreTestingEntry && pbTestingEntry) {
    const providersFile = options.providersFile
      ? path.resolve(workspaceRoot, options.providersFile)
      : wsCfg.providersFile;
    const teardown = options.teardown ?? wsCfg.teardown ?? true;
    const commonEntry = resolveWorkspaceDep('@angular/common', workspaceRoot);

    const [ngCore, coreTesting, pbTesting, ngCommon] = await Promise.all([
      import(pathToFileURL(ngCoreEntry).href),
      import(pathToFileURL(coreTestingEntry).href),
      import(pathToFileURL(pbTestingEntry).href),
      commonEntry ? import(pathToFileURL(commonEntry).href) : Promise.resolve(null),
    ]);

    let extraProviders = [];
    if (providersFile && fs.existsSync(providersFile)) {
      try {
        const mod = await import(providersFile);
        if (Array.isArray(mod?.default)) {
          extraProviders = mod.default;
        }
      } catch {}
    }

    const testBed = coreTesting.getTestBed?.() || coreTesting.TestBed;
    const TestingModule =
      pbTesting.BrowserTestingModule || pbTesting.BrowserDynamicTestingModule;
    const platformTesting =
      pbTesting.platformBrowserTesting || pbTesting.platformBrowserDynamicTesting;

    if (testBed && TestingModule && platformTesting) {
      const beforeAllFn = globalThis.beforeAll || bunTest?.beforeAll;
      const beforeEachFn = globalThis.beforeEach || bunTest?.beforeEach;
      const afterEachFn = globalThis.afterEach || bunTest?.afterEach;

      if (typeof beforeAllFn === 'function' && typeof ngCore?.ɵflushModuleScopingQueueAsMuchAsPossible === 'function') {
        beforeAllFn(() => {
          try {
            ngCore.ɵflushModuleScopingQueueAsMuchAsPossible();
          } catch {}
        });
      }

      if (typeof coreTesting.ɵgetCleanupHook === 'function') {
        if (typeof beforeEachFn === 'function') beforeEachFn(coreTesting.ɵgetCleanupHook(false));
        if (typeof afterEachFn === 'function') afterEachFn(coreTesting.ɵgetCleanupHook(true));
      } else if (typeof afterEachFn === 'function') {
        afterEachFn(() => {
          try {
            testBed.resetTestingModule();
          } catch {}
        });
      }
      if (runDomCleanup && typeof afterEachFn === 'function') {
        const cleanupFn = runDomCleanup;
        runDomCleanup = null;
        afterEachFn(cleanupFn);
      }

      const initModules = [TestingModule];
      let NgrsRendererModule = null;
      let NgrsZoneDefaultModule = null;

      if (
        typeof ngCore.ɵɵdefineNgModule === 'function' &&
        typeof ngCore.ɵɵdefineInjector === 'function'
      ) {
        const rendererProviders = [];
        if (coreTesting.TestComponentRenderer && typeof ngCommon?.ɵgetDOM === 'function') {
          const BaseRenderer = coreTesting.TestComponentRenderer;
          class DynamicDOMTestComponentRenderer extends BaseRenderer {
            insertRootElement(rootElId, tagName = 'div') {
              this.removeAllRootElements();
              const dom = ngCommon.ɵgetDOM();
              const doc = dom.getDefaultDocument();
              if (doc?.body) {
                const rootElement = doc.createElement(tagName);
                rootElement.setAttribute('id', rootElId);
                doc.body.appendChild(rootElement);
              }
            }
            removeAllRootElements() {
              const dom = ngCommon.ɵgetDOM();
              const doc = dom.getDefaultDocument();
              if (doc && typeof doc.querySelectorAll === 'function') {
                const oldRoots = doc.querySelectorAll('[id^=root]');
                for (let i = 0; i < oldRoots.length; i++) {
                  dom.remove(oldRoots[i]);
                }
              }
            }
          }
          rendererProviders.push({
            provide: BaseRenderer,
            useClass: DynamicDOMTestComponentRenderer,
          });
        }

        NgrsRendererModule = class NgrsRendererModule {};
        NgrsRendererModule.ɵfac = function NgrsRendererModule_Factory(t) {
          return new (t || NgrsRendererModule)();
        };
        NgrsRendererModule.ɵmod = ngCore.ɵɵdefineNgModule({ type: NgrsRendererModule });
        NgrsRendererModule.ɵinj = ngCore.ɵɵdefineInjector({
          providers: [...extraProviders, ...rendererProviders],
        });
        initModules.push(NgrsRendererModule);

        if (
          !isZoneless &&
          typeof globalThis.Zone !== 'undefined' &&
          typeof ngCore.provideZoneChangeDetection === 'function'
        ) {
          NgrsZoneDefaultModule = class NgrsZoneDefaultModule {};
          NgrsZoneDefaultModule.ɵfac = function NgrsZoneDefaultModule_Factory(t) {
            return new (t || NgrsZoneDefaultModule)();
          };
          NgrsZoneDefaultModule.ɵmod = ngCore.ɵɵdefineNgModule({ type: NgrsZoneDefaultModule });
          NgrsZoneDefaultModule.ɵinj = ngCore.ɵɵdefineInjector({
            providers: [ngCore.provideZoneChangeDetection()],
          });
          initModules.push(NgrsZoneDefaultModule);
        }
      }

      const ngrsInitOptions = {
        errorOnUnknownElements: true,
        errorOnUnknownProperties: true,
        ...(teardown === false ? { teardown: { destroyAfterEach: false } } : {}),
      };

      const originalInit = testBed.initTestEnvironment.bind(testBed);
      try {
        testBed.resetTestEnvironment?.();
      } catch {}
      originalInit(initModules, platformTesting(), ngrsInitOptions);

      // Install Turbo TestBed runtime optimizer (reflection cache, graph memoization, TView reuse)
      installTurboTestBed({ ngCore, coreTesting });
      cachedWorkerTestBed = { testBed, coreTesting, ngCore };

      // Cooperative re-init if user setup files call `TestBed.initTestEnvironment(...)` again.
      // Only attach `NgrsRendererModule` (never force `provideZoneChangeDetection()` so user
      // zoneless setups with `provideZonelessChangeDetection()` work seamlessly!).
      testBed.initTestEnvironment = (ngModule, platform, userOpts) => {
        try {
          testBed.resetTestEnvironment();
        } catch {}
        const modules = Array.isArray(ngModule) ? [...ngModule] : [ngModule];
        if (NgrsRendererModule && !modules.includes(NgrsRendererModule)) {
          modules.push(NgrsRendererModule);
        }
        const res = originalInit(modules, platform, { ...ngrsInitOptions, ...(userOpts || {}) });
        installTurboTestBed({ ngCore, coreTesting });
        return res;
      };
    }
  }
  if (runDomCleanup) {
    const afterEachFn = globalThis.afterEach || bunTest?.afterEach;
    if (typeof afterEachFn === 'function') {
      afterEachFn(runDomCleanup);
    }
  }
  await executeCustomSetupFilesIfNeeded(options, wsCfg, workspaceRoot);
}

async function executeCustomSetupFilesIfNeeded(options, wsCfg, workspaceRoot) {
  const explicitList = Array.isArray(options.setupFiles)
    ? options.setupFiles.map((f) => path.resolve(workspaceRoot, f))
    : [];
  // When invoked via `@ngrs/build:unit-test`, the builder already passes `setupFiles`/`preload`
  // via CLI `--preload`, so only auto-import `wsCfg.setupFiles` during direct standalone `bun test`!
  const autoWsList =
    process.env.NGRS_BUN_BUILDER_MANAGED_SETUP === '1' ? [] : wsCfg?.setupFiles || [];
  const combined = [...explicitList, ...autoWsList];
  if (combined.length === 0) return;

  const alreadyHandled = readActiveBunfigPreloadFiles([process.cwd(), workspaceRoot]);
  const seen = new Set();
  for (const sf of combined) {
    let realSf = sf;
    try {
      realSf = fs.realpathSync(sf);
    } catch {}
    if (seen.has(realSf) || alreadyHandled.has(sf) || alreadyHandled.has(realSf)) {
      continue;
    }
    seen.add(realSf);
    if (fs.existsSync(sf)) {
      await import(sf);
    }
  }
}
