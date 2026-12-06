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

const { NgrsProgram, transformAngularFiles, compileSass, diskCacheGet, diskCacheSet } = napi;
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
          const innerArgs = code.slice(openIdx + 1, closeIdx);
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

  const runnerImports = [];
  let uid = 0;
  const STATIC_IMPORT_RE =
    /(^|\n)\s*import\s+(?:([\s\S]*?)\s+from\s+)?(['"][^'"\n]+['"])\s*;?/g;
  const bodyRewritten = stripped.replace(
    STATIC_IMPORT_RE,
    (_full, leadingNl, clause, specLit) => {
      const rawSpec = specLit.slice(1, -1);
      const stmt = rewriteStaticImportClauseToAwait(clause || '', specLit, uid++);
      if (rawSpec === 'vitest' || rawSpec === 'bun:test') {
        runnerImports.push(stmt);
        return leadingNl;
      }
      return `${leadingNl}${stmt}`;
    },
  );

  const hoistedBlock = extracted.map((e) => e.replacement).join('\n');
  return `${runnerImports.join('\n')}\n${hoistedBlock}\n${bodyRewritten}`;
}

/**
 * Bun's `bun test` transpiler injects lexical C++ `bun:test` bindings (`it = [native code]`) into
 * `.spec.ts` files when those identifiers are undeclared, bypassing `globalThis.it` (`ProxyZone`
 * wrapped by `zone.js/testing`). Binding undeclared test hooks from `globalThis` on line 1 keeps
 * line numbers 1:1 while routing `describe`/`it`/`beforeEach` through `ProxyZone`!
 */
function injectSpecGlobalBindings(filePath, code) {
  if (!SPEC_FILE_RE.test(filePath)) return code;
  const needed = SPEC_HOOK_IDENTIFIERS.filter((id) => {
    const declRe = new RegExp(
      `\\b(?:import\\s*\\{[^}]*\\b${id}\\b|(?:const|let|var|function)\\s+${id}\\b)`,
    );
    return !declRe.test(code);
  });
  const transformed = hoistViMocksInSpecJs(filePath, code);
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

function discoverWorkspaceTestingConfig(workspaceRoot) {
  const sassPaths = new Set();
  let providersFile = null;
  let teardown = true;

  for (const cfgName of ['angular.json', 'workspace.json']) {
    const cfgPath = path.join(workspaceRoot, cfgName);
    if (!fs.existsSync(cfgPath)) continue;
    try {
      const parsed = parseJsonc(fs.readFileSync(cfgPath, 'utf8'), [], { allowTrailingComma: true });
      for (const proj of Object.values(parsed?.projects || {})) {
        const targets = proj?.architect || proj?.targets || {};
        for (const [targetName, t] of Object.entries(targets)) {
          const inc = t?.options?.stylePreprocessorOptions?.includePaths;
          if (Array.isArray(inc)) {
            for (const p of inc) {
              if (typeof p === 'string' && p.trim()) {
                sassPaths.add(path.resolve(workspaceRoot, p.trim()));
              }
            }
          }
          if (targetName === 'test' && t?.options) {
            if (!providersFile && typeof t.options.providersFile === 'string') {
              providersFile = path.resolve(workspaceRoot, t.options.providersFile);
            }
            if (typeof t.options.teardown === 'boolean') {
              teardown = t.options.teardown;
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

  return {
    sassIncludePaths: [...sassPaths],
    providersFile,
    teardown,
  };
}

function collectCompanionResources(tsPath, tsSource, extraSassPaths) {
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

function inspectCompanionStatSigOnly(tsPath, tsSource) {
  const dir = path.dirname(tsPath);
  const parts = [];
  for (const m of tsSource.matchAll(EXTERNAL_TEMPLATE_URL_RE)) {
    const absTpl = path.resolve(dir, m[2]);
    try {
      const st = fs.statSync(absTpl);
      parts.push(`${absTpl}:${st.mtimeMs}:${st.size}`);
    } catch {}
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

function computeTransformDiskCacheKey(filePath, source, additionalFiles, useDefineForClassFields) {
  const h = createHash('sha256');
  h.update(COMPILER_VERSION);
  h.update('\0');
  h.update(useDefineForClassFields === false ? 'udfcf:0' : 'udfcf:1');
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

  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const linkerCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const transformCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-bun-test');

  const useFullAot = Boolean(options.aot || process.env.NGRS_BUN_TEST_AOT === '1');
  const wsCfg = discoverWorkspaceTestingConfig(workspaceRoot);
  const sassIncludePaths = [
    ...wsCfg.sassIncludePaths,
    ...(options.styleIncludePaths || []).map((p) => path.resolve(workspaceRoot, p)),
  ];

  const tsCand =
    options.tsconfig ||
    (fs.existsSync(path.join(workspaceRoot, 'tsconfig.spec.json'))
      ? 'tsconfig.spec.json'
      : fs.existsSync(path.join(workspaceRoot, 'tsconfig.json'))
        ? 'tsconfig.json'
        : null);
  const resolvedTsCand = tsCand ? path.resolve(workspaceRoot, tsCand) : null;
  const pathMappings = resolvedTsCand ? loadTsconfigPathMappings(resolvedTsCand) : [];
  const useDefineForClassFields =
    typeof options.useDefineForClassFields === 'boolean'
      ? options.useDefineForClassFields
      : resolveTsconfigUseDefineForClassFields(resolvedTsCand, workspaceRoot);
  globalThis.__ngrsBunPathMappings = pathMappings;

  let aotProgram = null;
  if (useFullAot && resolvedTsCand) {
    aotProgram = NgrsProgram.open(resolvedTsCand, {
      hmr: false,
      sourceMap: true,
      emitDts: false,
      supportTestBed: true,
      ...(typeof useDefineForClassFields === 'boolean' ? { useDefineForClassFields } : {}),
      ...(sassIncludePaths.length > 0 ? { styleIncludePaths: sassIncludePaths } : {}),
    });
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
export default { vi, describe, it, test, expect, beforeEach, afterEach, beforeAll, afterAll };
`,
        loader: 'js',
      }));

      if (pathMappings.length > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) => {
          const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
          return aliased ? { path: aliased } : undefined;
        });
      }

      // 1. Compile Angular `.ts` files with two-level RAM + Disk cache across `--isolate` contexts
      build.onLoad({ filter: /\.[cm]?tsx?$/ }, async (args) => {
        const defaultLoader = args.path.endsWith('.tsx') ? 'tsx' : 'ts';
        if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
          return { contents: await readFile(args.path, 'utf8'), loader: defaultLoader };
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
            return {
              contents: injectSpecGlobalBindings(args.path, memHit.source),
              loader: defaultLoader,
            };
          }
          const currentCompSig = memHit.hasCompanions
            ? inspectCompanionStatSigOnly(args.path, memHit.source)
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
          return { contents: injectSpecGlobalBindings(args.path, source), loader: defaultLoader };
        }

        const { additionalFiles, companionSig } = hasAngularImport
          ? collectCompanionResources(args.path, source, sassIncludePaths)
          : { additionalFiles: [], companionSig: '' };

        const diskKey = computeTransformDiskCacheKey(
          args.path,
          source,
          additionalFiles,
          useDefineForClassFields,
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
        return { contents: injectSpecGlobalBindings(args.path, source), loader: defaultLoader };
      });

      // 2. Link `@angular/*`, `file://` symlinks, and `dist/*` APF `fesm2022` Partial-Ivy `.mjs` runtime modules on demand
      build.onLoad(
        { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js)$/ },
        async (args) => {
          const raw = await readFile(args.path, 'utf8');
          if (!raw.includes('ɵɵngDeclare') && !raw.includes('\\u0275\\u0275ngDeclare')) {
            return { contents: raw, loader: 'js' };
          }
          const linked = await linkAngularPackageFile(args.path, raw, {
            cacheDir: linkerCacheDir,
            optimizeForBundling: false,
          });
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

    const registerViMock = async (importerDir, spec, factory) => {
      if (!spec || typeof bunTest.mock?.module !== 'function') return;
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

      const importTarget = resolvedPath ? pathToFileURL(resolvedPath).href : spec;
      let actualSnapshot = null;
      if (!factory || factory.length >= 1) {
        try {
          const origMod = await import(importTarget);
          actualSnapshot = Object.assign({}, origMod);
        } catch {}
      }

      const importOriginal = async () => actualSnapshot || Object.assign({}, await import(importTarget));

      let mockedExports;
      if (typeof factory === 'function') {
        mockedExports = await factory(importOriginal);
      } else if (actualSnapshot) {
        mockedExports = {};
        for (const [k, v] of Object.entries(actualSnapshot)) {
          mockedExports[k] = typeof v === 'function' ? bunTest.mock(() => undefined) : v;
        }
      } else {
        mockedExports = {};
      }

      const targetKey = resolvedPath || spec;
      await bunTest.mock.module(targetKey, () => mockedExports);
      if (resolvedPath && spec !== resolvedPath && !spec.startsWith('.')) {
        try {
          await bunTest.mock.module(spec, () => mockedExports);
        } catch {}
      }
    };

    globalThis.__ngrsViMock = registerViMock;
    enhancedVi.mock = (spec, factory) => registerViMock(process.cwd(), spec, factory);
    enhancedVi.importActual = async (spec) => {
      const mappings = globalThis.__ngrsBunPathMappings || [];
      const aliased =
        mappings.length > 0 && !spec.startsWith('.') && !spec.startsWith('/')
          ? resolveTsconfigPathAlias(spec, mappings)
          : null;
      const target = aliased ? pathToFileURL(aliased).href : spec;
      return Object.assign({}, await import(target));
    };

    const globalMappings = {
      describe: bunTest.describe,
      fdescribe: bunTest.describe?.only,
      xdescribe: bunTest.describe?.skip,
      it: bunTest.it,
      fit: bunTest.it?.only,
      xit: bunTest.it?.skip,
      test: bunTest.test,
      xtest: bunTest.test?.skip || bunTest.it?.skip,
      expect: bunTest.expect,
      beforeEach: bunTest.beforeEach,
      afterEach: bunTest.afterEach,
      beforeAll: bunTest.beforeAll,
      afterAll: bunTest.afterAll,
      spyOn: bunTest.spyOn,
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

/**
 * Bootstraps test globals (`describe`/`it`/`expect`/`vi`/`jasmine`), isolated `happy-dom` DOM
 * globals, zero-eval `TurboCompilerFacade` (with lazy `@angular/compiler` JIT fallback),
 * 1:1 Angular `TestBed` (`DynamicDOMTestComponentRenderer` + `providersFile` + cooperative
 * `initTestEnvironment`), and `TurboTestBed` optimizations on the active `globalThis` context.
 */
export async function setupAngularBunTestEnv(options = {}) {
  globalThis.ngDevMode ??= true;
  globalThis.ngJitMode ??= false;

  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const bunTest = options.injectGlobals === false ? null : await installBunTestGlobalsOnContext();

  // Install zero-eval TurboCompilerFacade with lazy `@angular/compiler` fallback on `globalThis.ng`
  installTurboCompilerFacade({ resolveFrom: workspaceRoot });

  // 1. Register a fresh isolated `happy-dom` Window onto `globalThis` when `document` is absent
  if (typeof globalThis.document === 'undefined') {
    const happyDomMain = resolveWorkspaceDep('happy-dom', workspaceRoot);
    if (happyDomMain) {
      const { Window } = await import(pathToFileURL(happyDomMain).href);
      const setDomGlobal = (k, v) => {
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
      };
      const installFreshWindow = () => {
        const win = new Window({ url: 'http://localhost/' });
        setDomGlobal('window', win);
        setDomGlobal('document', win.document);
        setDomGlobal('navigator', win.navigator);
        setDomGlobal('location', win.location);
        setDomGlobal('history', win.history);
        setDomGlobal('localStorage', win.localStorage);
        setDomGlobal('sessionStorage', win.sessionStorage);
        setDomGlobal('CustomEvent', win.CustomEvent);
        setDomGlobal('Event', win.Event);
        setDomGlobal('HTMLElement', win.HTMLElement);
        setDomGlobal('Element', win.Element);
        setDomGlobal('Node', win.Node);
        setDomGlobal('MutationObserver', win.MutationObserver);
        setDomGlobal('getComputedStyle', win.getComputedStyle.bind(win));
        setDomGlobal('requestAnimationFrame', win.requestAnimationFrame.bind(win));
        setDomGlobal('cancelAnimationFrame', win.cancelAnimationFrame.bind(win));
        return win;
      };
      let currentWin = installFreshWindow();
      const baselineWinKeys = new Set(Object.getOwnPropertyNames(currentWin));

      const afterEachFn = bunTest?.afterEach || globalThis.afterEach;
      if (typeof afterEachFn === 'function') {
        afterEachFn(async () => {
          try {
            await currentWin.happyDOM?.abort?.();
          } catch {}
          try {
            currentWin.document.body.innerHTML = '';
            currentWin.localStorage.clear();
            currentWin.sessionStorage.clear();
            currentWin.document.cookie = '';
            if (currentWin.location.pathname !== '/' || currentWin.location.search !== '') {
              currentWin.history.replaceState({}, '', '/');
            }
            for (const k of Object.getOwnPropertyNames(currentWin)) {
              if (!baselineWinKeys.has(k)) {
                try {
                  delete currentWin[k];
                } catch {}
              }
            }
          } catch {
            currentWin = installFreshWindow();
          }
        });
      }
    }
  }

  // Track TestBed initialization per `globalThis` (so `--isolate` initializes TestBed in every isolated file!)
  if (globalThis.__ngrsTestBedReady) return;
  globalThis.__ngrsTestBedReady = true;

  // 2. Load `@angular/localize/init` if installed
  const localizeInit = resolveWorkspaceDep('@angular/localize/init', workspaceRoot);
  if (localizeInit) {
    try {
      await import(pathToFileURL(localizeInit).href);
    } catch {}
  }

  // 3. Load Zone.js if present (unless `zoneless: true`).
  // Under `bun test --isolate`, each spec file gets a fresh `globalThis`, so append a unique query
  // suffix when `globalThis.Zone` is absent on the current context so `zone.js` patches timers BEFORE `zone.js/testing` runs!
  if (!options.zoneless && process.env.NGRS_ZONELESS !== '1' && typeof globalThis.Zone === 'undefined') {
    const zoneEntry = resolveWorkspaceDep('zone.js', workspaceRoot);
    if (zoneEntry) {
      const ctxTag = `?ngrs_ctx=${Math.random().toString(36).slice(2)}`;
      await import(`${pathToFileURL(zoneEntry).href}${ctxTag}`);
      // Sync Zone-patched timers & `__zone_symbol__*` onto `happy-dom`'s `window` so `zone.js/testing` (`fakeAsync` / `tick`)
      // and component `window.setTimeout(...)` calls share the exact Zone-patched timers!
      if (globalThis.window && globalThis.window !== globalThis) {
        for (const k of Object.getOwnPropertyNames(globalThis)) {
          if (k.startsWith('__zone_symbol__') || k === 'Zone') {
            try {
              globalThis.window[k] = globalThis[k];
            } catch {}
          }
        }
        for (const tKey of ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval']) {
          try {
            globalThis.window[tKey] = globalThis[tKey];
          } catch {}
        }
      }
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
        // Ensure per-context `jest` object so `jest.__zone_patch__ = true` executes in every `--isolate` context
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
        await import(`${pathToFileURL(zoneTesting).href}${ctxTag}`);
        // Sync whichever object (`globalThis` or `window`) received `patchJest`'s ProxyZone wrappers onto both!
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
        // Fallback safety for explicit `import { test } from 'bun:test'` + `fakeAsync(...)`:
        // auto-enter a fresh `ProxyZoneSpec` if not already inside one!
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
    }
  }

  // 4. Initialize 1:1 Angular `TestBed` + `TurboTestBed`
  const ngCoreEntry = resolveWorkspaceDep('@angular/core', workspaceRoot);
  const coreTestingEntry = resolveWorkspaceDep('@angular/core/testing', workspaceRoot);
  const pbTestingEntry =
    resolveWorkspaceDep('@angular/platform-browser/testing', workspaceRoot) ||
    resolveWorkspaceDep('@angular/platform-browser-dynamic/testing', workspaceRoot);

  if (ngCoreEntry && coreTestingEntry && pbTestingEntry) {
    const wsCfg = discoverWorkspaceTestingConfig(workspaceRoot);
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
        const mod = await import(pathToFileURL(providersFile).href);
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
      const beforeEachFn = globalThis.beforeEach || bunTest?.beforeEach;
      const afterEachFn = globalThis.afterEach || bunTest?.afterEach;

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

      const initModules = [TestingModule];
      let NgrsTestProvidersModule = null;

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

        NgrsTestProvidersModule = class NgrsTestProvidersModule {};
        NgrsTestProvidersModule.ɵfac = function NgrsTestProvidersModule_Factory(t) {
          return new (t || NgrsTestProvidersModule)();
        };
        NgrsTestProvidersModule.ɵmod = ngCore.ɵɵdefineNgModule({ type: NgrsTestProvidersModule });
        NgrsTestProvidersModule.ɵinj = ngCore.ɵɵdefineInjector({
          providers: [
            ...(typeof globalThis.Zone !== 'undefined' &&
            typeof ngCore.provideZoneChangeDetection === 'function'
              ? [ngCore.provideZoneChangeDetection()]
              : []),
            ...extraProviders,
            ...rendererProviders,
          ],
        });
        initModules.push(NgrsTestProvidersModule);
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

      // Cooperative re-init if user setup files call `TestBed.initTestEnvironment(...)` again
      testBed.initTestEnvironment = (ngModule, platform, userOpts) => {
        try {
          testBed.resetTestEnvironment();
        } catch {}
        const modules = Array.isArray(ngModule) ? [...ngModule] : [ngModule];
        if (NgrsTestProvidersModule && !modules.includes(NgrsTestProvidersModule)) {
          modules.push(NgrsTestProvidersModule);
        }
        const res = originalInit(modules, platform, { ...ngrsInitOptions, ...(userOpts || {}) });
        installTurboTestBed({ ngCore, coreTesting });
        return res;
      };
    }
  }
}
