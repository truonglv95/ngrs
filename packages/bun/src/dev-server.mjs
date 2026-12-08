import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { pathToFileURL } from 'node:url';
import {
  applyWorkspacePostCss,
  hasWorkspacePostCss,
} from '@ngrs/compiler/shared/postcss.mjs';
import {
  angularLinkerBunPlugin,
  loadTsconfigPathMappings,
  resolveTsconfigPathAlias,
} from './index.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

const { NgrsProgram, bundleGlobalStyle, compileSassWithDeps, purgeMemory } = napi;

const HMR_WS_PATH = '/@ngrs/hmr-ws';
const HMR_CLIENT_PATH = '/@ngrs/hmr-client.js';
const VENDOR_URL_PREFIX = '/@ngrs-vendor/';
const ANGULAR_HMR_COMPONENT_PATH = '/@ng/component';

const CORE_DEV_VENDOR_SPECIFIERS = [
  '@angular/core',
  '@angular/core/rxjs-interop',
  '@angular/core/primitives/signals',
  '@angular/core/primitives/event-dispatch',
  '@angular/common',
  '@angular/common/http',
  '@angular/platform-browser',
  '@angular/platform-browser/animations',
  '@angular/platform-browser/animations/async',
  '@angular/animations',
  '@angular/animations/browser',
  '@angular/router',
  '@angular/forms',
  'rxjs',
  'rxjs/operators',
];

function toPosix(p) {
  return p.replace(/\\/g, '/');
}

function normalizeUrlPrefix(raw) {
  if (!raw || raw === '/') return '';
  const withLead = raw.startsWith('/') ? raw : `/${raw}`;
  return withLead.replace(/\/+$/, '');
}

function buildBrowserHmrClientScript(wsPath) {
  return `\
(() => {
  const listeners = new Map();
  const hot = {
    data: {},
    accept() {},
    dispose() {},
    invalidate() { location.reload(); },
    on(event, cb) {
      let list = listeners.get(event);
      if (!list) { list = new Set(); listeners.set(event, list); }
      list.add(cb);
    },
    off(event, cb) {
      listeners.get(event)?.delete(cb);
    },
    emit(event, payload) {
      const list = listeners.get(event);
      if (list) { for (const cb of list) { try { cb(payload); } catch (e) { console.error(e); } } }
    },
  };
  globalThis.__ngrsBunHot = hot;

  function clearOverlay() {
    document.getElementById('__ngrs_bun_error_overlay__')?.remove();
  }

  function showOverlay(diagnostics) {
    clearOverlay();
    if (typeof document === 'undefined' || !document.body) return;
    const box = document.createElement('div');
    box.id = '__ngrs_bun_error_overlay__';
    box.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:rgba(15,23,42,0.94);color:#f8fafc;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;padding:24px;overflow:auto;';
    const pre = document.createElement('pre');
    pre.style.cssText = 'white-space:pre-wrap;color:#fca5a5;font-size:13px;line-height:1.5;margin:0;';
    pre.textContent = diagnostics.map((d) => (d.file ? d.file + ':' + (d.line || 1) + ':' + (d.column || 1) + ' - ' : '') + d.message).join('\\n\\n');
    const closeBtn = document.createElement('button');
    closeBtn.textContent = 'Dismiss (Esc)';
    closeBtn.style.cssText = 'position:fixed;top:16px;right:20px;background:#334155;color:#fff;border:0;border-radius:6px;padding:6px 12px;cursor:pointer;';
    closeBtn.onclick = clearOverlay;
    box.appendChild(closeBtn);
    box.appendChild(pre);
    document.body.appendChild(box);
  }

  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  function connect() {
    const ws = new WebSocket(proto + '//' + location.host + ${JSON.stringify(wsPath)});
    ws.onmessage = (ev) => {
      let msg;
      try { msg = JSON.parse(ev.data); } catch { return; }
      if (msg.type === 'connected') return;
      if (msg.type === 'clear-errors') { clearOverlay(); return; }
      if (msg.type === 'error' && Array.isArray(msg.diagnostics)) {
        showOverlay(msg.diagnostics);
        return;
      }
      clearOverlay();
      if (msg.type === 'custom' && msg.event) {
        hot.emit(msg.event, msg.data);
      } else if (msg.type === 'css-update' && msg.bundleName) {
        const links = document.querySelectorAll('link[rel="stylesheet"]');
        for (const link of links) {
          const url = new URL(link.href, location.origin);
          if (url.pathname.endsWith('/' + msg.bundleName) || url.pathname === msg.bundleName) {
            url.searchParams.set('t', String(msg.timestamp || Date.now()));
            link.href = url.pathname + url.search;
          }
        }
      } else if (msg.type === 'full-reload') {
        location.reload();
      }
    };
  }
  if (typeof WebSocket !== 'undefined' && typeof location !== 'undefined') {
    connect();
  }
})();
`;
}

function injectDevHtmlAssets(
  rawHtml,
  { urlPrefix, hasPolyfills, injectedStyleNames, injectedScriptNames, hmr, importMapJson },
) {
  let html = rawHtml;
  if (importMapJson && !/<script\b[^>]*type=["']importmap["']/i.test(html)) {
    const importMapTag = `<script type="importmap">${importMapJson}</script>`;
    const firstScriptIdx = html.search(/<script\b/i);
    if (firstScriptIdx !== -1) {
      html = `${html.slice(0, firstScriptIdx)}${importMapTag}\n  ${html.slice(firstScriptIdx)}`;
    } else if (/<\/head>/i.test(html)) {
      html = html.replace(/<\/head>/i, `  ${importMapTag}\n</head>`);
    } else {
      html = `${importMapTag}\n${html}`;
    }
  }
  const headTags = [];
  if (hmr !== false) {
    headTags.push(`<script type="module" src="${urlPrefix}${HMR_CLIENT_PATH}"></script>`);
  }
  for (const styleName of injectedStyleNames) {
    headTags.push(`<link rel="stylesheet" href="${urlPrefix}/${styleName}">`);
  }
  if (headTags.length > 0) {
    if (/<\/head>/i.test(html)) {
      html = html.replace(/<\/head>/i, `  ${headTags.join('\n  ')}\n</head>`);
    } else {
      html = `${headTags.join('\n')}\n${html}`;
    }
  }

  const bodyTags = [];
  for (const scriptName of injectedScriptNames || []) {
    bodyTags.push(`<script src="${urlPrefix}/${scriptName}" defer></script>`);
  }
  if (hasPolyfills) {
    bodyTags.push(`<script type="module" src="${urlPrefix}/@ngrs/polyfills.js"></script>`);
  }
  bodyTags.push(`<script type="module" src="${urlPrefix}/@ngrs/main.js"></script>`);
  if (/<\/body>/i.test(html)) {
    html = html.replace(/<\/body>/i, `  ${bodyTags.join('\n  ')}\n</body>`);
  } else {
    html = `${html}\n${bodyTags.join('\n')}\n`;
  }
  return html;
}

function normalizeStyleEntries(styles, workspaceRoot) {
  const entries = [];
  for (const raw of styles || []) {
    if (typeof raw === 'string') {
      entries.push({
        input: path.resolve(workspaceRoot, raw),
        bundleName: 'styles.css',
        inject: true,
      });
    } else if (raw && typeof raw === 'object' && typeof raw.input === 'string') {
      const base = (raw.bundleName || 'styles').replace(/\.css$/i, '');
      entries.push({
        input: path.resolve(workspaceRoot, raw.input),
        bundleName: `${base}.css`,
        inject: raw.inject !== false,
      });
    }
  }
  return entries;
}

function normalizeScriptEntries(scripts, workspaceRoot) {
  const entries = [];
  for (const raw of scripts || []) {
    if (typeof raw === 'string') {
      entries.push({
        input: path.resolve(workspaceRoot, raw),
        bundleName: 'scripts.js',
        inject: true,
      });
    } else if (raw && typeof raw === 'object' && typeof raw.input === 'string') {
      const base = (raw.bundleName || 'scripts').replace(/\.m?js$/i, '');
      entries.push({
        input: path.resolve(workspaceRoot, raw.input),
        bundleName: `${base}.js`,
        inject: raw.inject !== false,
      });
    }
  }
  return entries;
}

function normalizeVariantKey(p) {
  const clean = toPosix(path.normalize(String(p)))
    .replace(/^\/\/\?\//, '');
  return process.platform === 'win32' ? clean.toLowerCase() : clean;
}

function collectPathVariantKeys(filePath) {
  const keys = new Set([normalizeVariantKey(filePath)]);
  try {
    keys.add(normalizeVariantKey(fs.realpathSync(filePath)));
  } catch {}
  try {
    if (typeof fs.realpathSync.native === 'function') {
      keys.add(normalizeVariantKey(fs.realpathSync.native(filePath)));
    }
  } catch {}
  return keys;
}

function registerPathVariants(map, filePath, value) {
  for (const key of collectPathVariantKeys(filePath)) {
    let set = map.get(key);
    if (!set) {
      set = new Set();
      map.set(key, set);
    }
    set.add(value);
  }
}

function lookupPathVariants(map, filePath) {
  for (const key of collectPathVariantKeys(filePath)) {
    const hit = map.get(key);
    if (hit) return hit;
  }
  return undefined;
}

function stripAngularGeneratedMetadata(jsCode) {
  if (!jsCode) return '';
  let cleaned = jsCode
    .replace(/\/\/#\s*sourceMappingURL=.*$/gm, '')
    .replace(/^import\s+\*\s+as\s+i\d+\s+from\s+['"][^'"]+['"];?\s*$/gm, '');
  const staticIdx = cleaned.search(/\bstatic\s+ɵ(?:fac|cmp|dir|pipe|mod|inj)\s*=/);
  if (staticIdx !== -1) {
    cleaned = cleaned.slice(0, staticIdx);
  }
  const propIdx = cleaned.search(/\n\s*\w+\.ɵ(?:fac|cmp|dir|pipe|mod|inj)\s*=/);
  if (propIdx !== -1) {
    cleaned = cleaned.slice(0, propIdx);
  }
  const metaParts = [];
  const needle = 'ɵɵdefineComponent(';
  let pos = 0;
  while (true) {
    const idx = jsCode.indexOf(needle, pos);
    if (idx === -1) break;
    const open = idx + needle.length - 1;
    let depth = 0;
    let quote = '';
    let end = -1;
    for (let i = open; i < jsCode.length; i++) {
      const ch = jsCode[i];
      if (quote) {
        if (ch === '\\') i++;
        else if (ch === quote) quote = '';
        continue;
      }
      if (ch === "'" || ch === '"' || ch === '`') quote = ch;
      else if (ch === '(' || ch === '{' || ch === '[') depth++;
      else if (ch === ')' || ch === '}' || ch === ']') {
        depth--;
        if (depth === 0) {
          end = i;
          break;
        }
      }
    }
    if (end === -1) break;
    const body = jsCode.slice(open + 1, end);
    const sel = body.match(/\bselectors:\s*(\[\[[\s\S]*?\]\])/)?.[1] || '';
    const inp = body.match(/\binputs:\s*(\{[\s\S]*?\})/)?.[1] || '';
    const out = body.match(/\boutputs:\s*(\{[\s\S]*?\})/)?.[1] || '';
    const enc = body.match(/\bencapsulation:\s*(\d+)/)?.[1] || '0';
    const cd = body.match(/\bchangeDetection:\s*(\d+)/)?.[1] || '1';
    const sa = body.match(/\bstandalone:\s*(true|false)/)?.[1] || 'true';
    metaParts.push(`${sel}|${inp}|${out}|${enc}|${cd}|${sa}`);
    pos = end + 1;
  }
  return `${cleaned.trim()}\n@@META@@${metaParts.join(';')}`;
}

function getHmrIdsWithRealpath(program, filePath) {
  const direct = program.getHmrIdsForFile(filePath);
  if (direct && direct.length > 0) return direct;
  try {
    const real = fs.realpathSync(filePath);
    if (real !== filePath) {
      return program.getHmrIdsForFile(real) || [];
    }
  } catch {}
  return [];
}

function resolveStaticAssetFile(reqSubPath, assetMappings, workspaceRoot) {
  const cleanRel = reqSubPath.replace(/^\/+/, '');
  if (!cleanRel || cleanRel.includes('..')) return null;

  for (const a of assetMappings) {
    if (typeof a === 'string') {
      const baseDir = path.resolve(workspaceRoot, a);
      const cand = path.join(baseDir, cleanRel);
      if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        return cand;
      }
    } else if (a && typeof a === 'object' && typeof a.input === 'string') {
      const outPrefix = String(a.output || '').replace(/^\/+|\/+$/g, '');
      if (outPrefix && cleanRel !== outPrefix && !cleanRel.startsWith(`${outPrefix}/`)) {
        continue;
      }
      const sub = outPrefix ? cleanRel.slice(outPrefix.length).replace(/^\/+/, '') : cleanRel;
      const cand = path.resolve(workspaceRoot, a.input, sub);
      if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        return cand;
      }
    }
  }
  return null;
}

/**
 * Pure Bun Angular Development Server (`Bun.serve` + zero-disk in-memory `Bun.build` + native
 * C++ WebSocket pub/sub + Rust `NgrsProgram` incremental Component HMR `/@ng/component`).
 * Zero Vite dependency required!
 */
export async function serveAngularWithBun(options = {}) {
  if (typeof globalThis.Bun?.serve !== 'function' || typeof globalThis.Bun?.build !== 'function') {
    throw new Error('[@ngrs/bun/dev-server] serveAngularWithBun() requires the Bun runtime.');
  }

  const tStart = performance.now();
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const projectRoot = path.resolve(workspaceRoot, options.projectRoot || '.');
  const tsconfig = path.resolve(workspaceRoot, options.tsconfig || 'tsconfig.app.json');
  const browserEntry = path.resolve(workspaceRoot, options.browser || 'src/main.ts');
  const indexHtmlPath =
    options.index === false
      ? null
      : path.resolve(
          workspaceRoot,
          typeof options.index === 'object' && options.index?.input
            ? options.index.input
            : options.index || 'src/index.html',
        );

  const port = options.port !== undefined ? Number(options.port) : 4200;
  const hostname = options.host || 'localhost';
  const enableHmr = options.hmr !== false;
  const liveReload = options.liveReload !== false;
  const enableWatch = options.watch !== false;
  const urlPrefix = normalizeUrlPrefix(options.servePath || options.baseHref || '/');
  const styleIncludePaths = (options.styleIncludePaths || []).map((p) =>
    path.resolve(workspaceRoot, p),
  );
  const fileReplacements = (options.fileReplacements || []).map((r) => ({
    replace: path.resolve(workspaceRoot, r.replace),
    with: path.resolve(workspaceRoot, r.with || r.replaceWith),
  }));

  const cacheRoot = path.join(
    os.tmpdir(),
    `ngrs-bun-dev-${process.pid}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`,
  );
  const linkerCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');

  const resolvedServerEntry = options.serverEntry
    ? path.resolve(workspaceRoot, options.serverEntry)
    : null;
  const hasAutoDevSsr = Boolean(
    options.ssr &&
      !options.ssrRenderHtml &&
      resolvedServerEntry &&
      fs.existsSync(resolvedServerEntry),
  );

  // Prepare optional polyfills entrypoint file once in OS temp dir (`['zone.js']`, etc.)
  const polyfillsList = Array.isArray(options.polyfills)
    ? options.polyfills
    : typeof options.polyfills === 'string' && options.polyfills
      ? [options.polyfills]
      : [];
  let polyfillsEntryPath = null;
  if (polyfillsList.length > 0) {
    await mkdir(cacheRoot, { recursive: true });
    polyfillsEntryPath = path.join(cacheRoot, 'polyfills.mjs');
    const polyLines = polyfillsList.map((spec) => {
      const localCand = path.resolve(workspaceRoot, spec);
      if (fs.existsSync(localCand) && fs.statSync(localCand).isFile()) {
        return `import ${JSON.stringify(toPosix(localCand))};`;
      }
      return `import ${JSON.stringify(spec)};`;
    });
    await writeFile(polyfillsEntryPath, `${polyLines.join('\n')}\n`, 'utf8');
  }

  const pathMappings = loadTsconfigPathMappings(tsconfig);
  const externalExactSet = new Set();
  const externalPrefixes = [];
  for (const ext of options.externalDependencies || []) {
    if (ext.endsWith('/*')) externalPrefixes.push(ext.slice(0, -1));
    else externalExactSet.add(ext);
  }
  const isExternalSpec = (spec) =>
    externalExactSet.has(spec) || externalPrefixes.some((p) => spec.startsWith(p));

  const linkerPlugin = angularLinkerBunPlugin({
    workspaceRoot,
    cacheDir: linkerCacheDir,
    optimizeForBundling: false,
  });

  // Pre-bundle core `@angular/*` & `rxjs` vendor chunks into memory concurrently with `NgrsProgram.openAsync`!
  const memoryVendorBundles = new Map();
  const vendorUrlMap = new Map();
  let vendorImportMapJson = '';

  async function prebundleCoreVendorsInMemory() {
    if (
      options.prebundleVendor === false ||
      (options.externalAliasMap instanceof Map && options.externalAliasMap.size > 0)
    ) {
      return;
    }
    let wsReq;
    try {
      wsReq = createRequire(path.join(workspaceRoot, '__ngrs_vendor_resolve__.js'));
    } catch {
      return;
    }
    const vendorStageDir = path.join(cacheRoot, 'vendor-entries');
    const resolvedEntries = [];
    for (const spec of CORE_DEV_VENDOR_SPECIFIERS) {
      if (isExternalSpec(spec)) continue;
      if (options.externalAliasMap instanceof Map && options.externalAliasMap.has(spec)) continue;
      if (pathMappings.length > 0 && resolveTsconfigPathAlias(spec, pathMappings)) continue;
      let targetFile;
      try {
        targetFile = wsReq.resolve(spec);
      } catch {
        continue;
      }
      if (
        !targetFile ||
        /\.d\.[cm]?ts$/i.test(targetFile) ||
        (!targetFile.includes('/node_modules/') && !targetFile.includes('\\node_modules\\')) ||
        !fs.existsSync(targetFile)
      ) {
        continue;
      }
      const slug = spec.replace(/^@/, '').replace(/[^a-zA-Z0-9_-]+/g, '-');
      resolvedEntries.push({ spec, slug, targetFile });
    }
    if (resolvedEntries.length === 0) return;

    await mkdir(vendorStageDir, { recursive: true });
    const entrypoints = [];
    for (const item of resolvedEntries) {
      let hasDefault = false;
      try {
        const srcHead = await readFile(item.targetFile, 'utf8');
        hasDefault = /\bexport\s+(?:default\b|\{[^}]*\bdefault\b)/.test(srcHead);
      } catch {}
      const proxyFile = path.join(vendorStageDir, `${item.slug}.js`);
      const posixTarget = toPosix(item.targetFile);
      const code = hasDefault
        ? `export * from ${JSON.stringify(posixTarget)};\nexport { default } from ${JSON.stringify(posixTarget)};\n`
        : `export * from ${JSON.stringify(posixTarget)};\n`;
      await writeFile(proxyFile, code, 'utf8');
      entrypoints.push(proxyFile);
    }

    try {
      const res = await globalThis.Bun.build({
        entrypoints,
        splitting: true,
        format: 'esm',
        target: 'browser',
        minify: false,
        sourcemap: 'none',
        naming: {
          entry: '[name].js',
          chunk: 'chunk-[hash].js',
          asset: 'asset-[name]-[hash].[ext]',
        },
        define: {
          ngDevMode: 'true',
          ngJitMode: 'false',
          ...(options.define || {}),
        },
        plugins: [linkerPlugin],
      });
      if (!res.success) return;

      for (const artifact of res.outputs) {
        const base = path.posix.basename(toPosix(artifact.path));
        memoryVendorBundles.set(`${VENDOR_URL_PREFIX}${base}`, artifact);
      }
      const importsObj = {};
      for (const item of resolvedEntries) {
        const relKey = `${VENDOR_URL_PREFIX}${item.slug}.js`;
        if (memoryVendorBundles.has(relKey)) {
          const browserUrl = `${urlPrefix}${relKey}`;
          vendorUrlMap.set(item.spec, browserUrl);
          importsObj[item.spec] = browserUrl;
        }
      }
      if (Object.keys(importsObj).length > 0) {
        vendorImportMapJson = JSON.stringify({ imports: importsObj });
      }
    } catch {
      memoryVendorBundles.clear();
      vendorUrlMap.clear();
      vendorImportMapJson = '';
    }
  }

  // 1. Open incremental multi-core Rust `NgrsProgram` concurrently with vendor pre-bundling!
  const wantTypeCheck = options.typeCheck !== false;
  const [program] = await Promise.all([
    NgrsProgram.openAsync(tsconfig, {
      workspaceRoot,
      hmr: enableHmr,
      sourceMap: options.sourceMap !== false,
      emitDts: false,
      deferTypecheck: wantTypeCheck,
      trackResources: true,
      emitOnError: true,
      fileReplacements,
      ...(hasAutoDevSsr ? { extraRootNames: [resolvedServerEntry] } : {}),
      ...(styleIncludePaths.length > 0 ? { styleIncludePaths } : {}),
      ...(options.fast ? { fast: true } : {}),
      ...(options.checkers ? { checkers: options.checkers } : {}),
      ...(options.maxMemory ? { maxMemory: options.maxMemory } : {}),
    }),
    prebundleCoreVendorsInMemory(),
  ]);

  if (wantTypeCheck) {
    program.startDeferredTypecheck();
  }

  const emittedMap = new Map();
  const activeHmrUpdates = new Map();
  const partialToCompStyles = new Map();
  const wantDevSourceMap = options.sourceMap !== false;

  function rewriteDevHmrMeta(code) {
    if (enableHmr && typeof code === 'string' && code.includes('import.meta.hot')) {
      return code.replace(/\bimport\.meta\.hot\b/g, 'globalThis.__ngrsBunHot');
    }
    return code;
  }

  function cacheEmittedEntry(filePath, rawCode) {
    const norm = path.normalize(filePath);
    if (norm.endsWith('.d.ts') || typeof rawCode !== 'string') return;
    const code = rewriteDevHmrMeta(rawCode);
    const tsStem = norm.replace(/\.(?:[cm]?js|[cm]?tsx?)$/, '');
    for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
      emittedMap.set(`${tsStem}${ext}`, code);
    }
    try {
      const realDir = fs.realpathSync(path.dirname(tsStem));
      const realStem = path.join(realDir, path.basename(tsStem));
      if (realStem !== tsStem) {
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          emittedMap.set(`${realStem}${ext}`, code);
        }
      }
    } catch {}
  }

  function ingestEmittedFiles(files) {
    for (const f of files || []) {
      cacheEmittedEntry(f.path, f.js ?? f.content);
    }
  }

  function getDevEmittedJs(filePath) {
    const norm = path.normalize(filePath);
    const hit = emittedMap.get(norm);
    if (hit !== undefined) return hit;
    let raw = wantDevSourceMap
      ? program.getEmittedJs?.(norm) ?? program.getEmittedCode?.(norm)
      : program.getEmittedCode?.(norm) ?? program.getEmittedJs?.(norm);
    if (raw === null || raw === undefined) {
      try {
        const real = fs.realpathSync(norm);
        if (real !== norm) {
          raw = wantDevSourceMap
            ? program.getEmittedJs?.(real) ?? program.getEmittedCode?.(real)
            : program.getEmittedCode?.(real) ?? program.getEmittedJs?.(real);
        }
      } catch {}
    }
    if (typeof raw === 'string') {
      const rewritten = rewriteDevHmrMeta(raw);
      emittedMap.set(norm, rewritten);
      return rewritten;
    }
    return undefined;
  }

  // Seed initial HMR modules & track external `.scss` component partials
  for (const resPath of program.getAllResources?.() || []) {
    if (/\.(?:scss|sass)$/i.test(resPath) && fs.existsSync(resPath)) {
      try {
        const sassRes = compileSassWithDeps(
          resPath,
          [path.dirname(resPath), ...styleIncludePaths],
          false,
        );
        for (const dep of sassRes.loadedFiles || []) {
          registerPathVariants(partialToCompStyles, dep, path.normalize(resPath));
        }
      } catch {}
    }
  }

  // 2. Compile global stylesheets (`styles`) and global scripts (`scripts`) into memory
  const styleEntries = normalizeStyleEntries(options.styles, workspaceRoot);
  const memoryStyles = new Map();
  const partialToGlobalBundles = new Map();

  async function compileGlobalStylesInMemory(targetBundleName = null) {
    const workspaceUsesPostCss = hasWorkspacePostCss(projectRoot, workspaceRoot);
    const grouped = new Map();
    for (const entry of styleEntries) {
      if (targetBundleName && entry.bundleName !== targetBundleName) continue;
      let arr = grouped.get(entry.bundleName);
      if (!arr) {
        arr = [];
        grouped.set(entry.bundleName, arr);
      }
      arr.push(entry);
    }

    for (const [bundleName, list] of grouped.entries()) {
      const existingInputs = list.map((it) => it.input).filter((p) => fs.existsSync(p));
      if (typeof bundleGlobalStyle === 'function' && existingInputs.length > 0) {
        try {
          const nativeRes = bundleGlobalStyle(existingInputs, {
            workspaceRoot,
            projectRoot,
            projectSourceRoot: path.join(projectRoot, 'src'),
            includePaths: styleIncludePaths,
            minify: false,
            removeSpecialComments: false,
            assetMap: {},
          });
          let outCss = nativeRes.css;
          const postCssDeps = new Set();
          if (workspaceUsesPostCss && outCss.trim().length > 0) {
            outCss = await applyWorkspacePostCss(outCss, existingInputs[0], {
              projectRoot,
              workspaceRoot,
              loadedFiles: postCssDeps,
            });
          }
          memoryStyles.set(bundleName, outCss);
          for (const dep of [...existingInputs, ...(nativeRes.loadedFiles || []), ...postCssDeps]) {
            registerPathVariants(partialToGlobalBundles, dep, bundleName);
          }
          continue;
        } catch {}
      }
      const chunks = [];
      for (const item of list) {
        if (!fs.existsSync(item.input)) continue;
        if (/\.(?:scss|sass)$/i.test(item.input)) {
          try {
            const res = compileSassWithDeps(
              item.input,
              [path.dirname(item.input), ...styleIncludePaths],
              false,
            );
            chunks.push(res.css);
            for (const dep of [item.input, ...(res.loadedFiles || [])]) {
              registerPathVariants(partialToGlobalBundles, dep, bundleName);
            }
          } catch (sassErr) {
            const cacheKey = createHash('sha1').update(item.input).digest('hex').slice(0, 16);
            const sassCacheFile = path.join(cacheRoot, `sass-${cacheKey}.json`);
            try {
              if (fs.existsSync(sassCacheFile)) {
                const cached = JSON.parse(fs.readFileSync(sassCacheFile, 'utf8'));
                if (
                  cached &&
                  typeof cached.css === 'string' &&
                  Array.isArray(cached.deps) &&
                  cached.deps.every((d) => {
                    try {
                      const st = fs.statSync(d.path);
                      return Math.floor(st.mtimeMs) === d.mtime && st.size === d.size;
                    } catch {
                      return false;
                    }
                  })
                ) {
                  chunks.push(cached.css);
                  for (const d of cached.deps) {
                    registerPathVariants(partialToGlobalBundles, d.path, bundleName);
                  }
                  continue;
                }
              }
            } catch {}

            const wsReq = createRequire(path.join(workspaceRoot, 'package.json'));
            let dartSass = null;
            try {
              dartSass = wsReq('sass');
            } catch {
              try {
                dartSass = require('sass');
              } catch {}
            }
            if (!dartSass || typeof dartSass.compile !== 'function') {
              throw sassErr;
            }
            const dartRes = dartSass.compile(item.input, {
              loadPaths: [
                path.dirname(item.input),
                path.join(workspaceRoot, 'node_modules'),
                ...styleIncludePaths,
              ],
            });
            chunks.push(dartRes.css);
            const depPaths = [item.input];
            registerPathVariants(partialToGlobalBundles, item.input, bundleName);
            for (const u of dartRes.loadedUrls || []) {
              if (u.protocol === 'file:') {
                try {
                  const p = new URL(u).pathname;
                  depPaths.push(p);
                  registerPathVariants(partialToGlobalBundles, p, bundleName);
                } catch {}
              }
            }
            try {
              const depsMeta = depPaths.map((p) => {
                const st = fs.statSync(p);
                return { path: p, mtime: Math.floor(st.mtimeMs), size: st.size };
              });
              fs.writeFileSync(sassCacheFile, JSON.stringify({ css: dartRes.css, deps: depsMeta }), 'utf8');
            } catch {}
          }
        } else {
          chunks.push(fs.readFileSync(item.input, 'utf8'));
          registerPathVariants(partialToGlobalBundles, item.input, bundleName);
        }
      }
      let joinedCss = chunks.join('\n');
      if (workspaceUsesPostCss && joinedCss.trim().length > 0 && existingInputs.length > 0) {
        const postCssDeps = new Set();
        joinedCss = await applyWorkspacePostCss(joinedCss, existingInputs[0], {
          projectRoot,
          workspaceRoot,
          loadedFiles: postCssDeps,
        });
        for (const dep of postCssDeps) {
          registerPathVariants(partialToGlobalBundles, dep, bundleName);
        }
      }
      memoryStyles.set(bundleName, joinedCss);
    }
  }

  await compileGlobalStylesInMemory();

  const injectedStyleNames = [
    ...new Set(styleEntries.filter((s) => s.inject).map((s) => s.bundleName)),
  ];

  const scriptEntries = normalizeScriptEntries(options.scripts, workspaceRoot);
  const memoryScripts = new Map();
  const scriptFileToBundles = new Map();

  function compileGlobalScriptsInMemory(targetBundleName = null) {
    const grouped = new Map();
    for (const entry of scriptEntries) {
      if (targetBundleName && entry.bundleName !== targetBundleName) continue;
      let arr = grouped.get(entry.bundleName);
      if (!arr) {
        arr = [];
        grouped.set(entry.bundleName, arr);
      }
      arr.push(entry);
    }
    for (const [bundleName, list] of grouped.entries()) {
      const chunks = [];
      for (const item of list) {
        if (!fs.existsSync(item.input)) continue;
        chunks.push(fs.readFileSync(item.input, 'utf8'));
        registerPathVariants(scriptFileToBundles, item.input, bundleName);
      }
      memoryScripts.set(bundleName, chunks.join('\n;\n'));
    }
  }

  compileGlobalScriptsInMemory();

  const injectedScriptNames = [
    ...new Set(scriptEntries.filter((s) => s.inject).map((s) => s.bundleName)),
  ];

  // 3. Zero-disk in-memory `Bun.build` bundler
  const memoryBundles = new Map();
  let bundleDirty = false;
  let activeRebuildBundlePromise = null;

  const replacementMap = new Map(
    fileReplacements.map((r) => [path.normalize(r.replace), path.normalize(r.with)]),
  );

  const inMemoryAngularPlugin = {
    name: 'ngrs-bun-dev-angular',
    setup(build) {
      if (options.externalAliasMap instanceof Map && options.externalAliasMap.size > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) => {
          const mapped = options.externalAliasMap.get(args.path);
          if (mapped) return { path: mapped, external: true };
          return undefined;
        });
      }
      if (externalExactSet.size > 0 || externalPrefixes.length > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) =>
          isExternalSpec(args.path) ? { path: args.path, external: true } : undefined,
        );
      }
      if (vendorUrlMap.size > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) => {
          const prebundledUrl = vendorUrlMap.get(args.path);
          return prebundledUrl ? { path: prebundledUrl, external: true } : undefined;
        });
      }
      if (pathMappings.length > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) => {
          const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
          return aliased ? { path: aliased } : undefined;
        });
      }
      if (replacementMap.size > 0) {
        build.onResolve({ filter: /.*/ }, (args) => {
          if (!args.importer) return undefined;
          const cand = path.normalize(path.resolve(path.dirname(args.importer), args.path));
          for (const ext of ['', '.ts', '.mts', '.js', '.mjs']) {
            const swapped = replacementMap.get(cand + ext);
            if (swapped) return { path: swapped };
          }
          return undefined;
        });
      }
      build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
        if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
          return undefined;
        }
        const code = getDevEmittedJs(args.path);
        if (code !== undefined) {
          return { contents: code, loader: 'ts' };
        }
        return undefined;
      });
    },
  };

  async function rebuildBundlesInMemory() {
    const entrypoints = [browserEntry, ...(polyfillsEntryPath ? [polyfillsEntryPath] : [])];
    const browserBaseName = path.basename(browserEntry).replace(/\.[cm]?tsx?$/, '');

    const res = await globalThis.Bun.build({
      entrypoints,
      splitting: true,
      minify: false,
      sourcemap: options.sourceMap === false ? 'none' : 'inline',
      target: 'browser',
      naming: {
        entry: '[name].js',
        chunk: 'chunk-[hash].js',
        asset: 'asset-[name]-[hash].[ext]',
      },
      define: {
        ngDevMode: 'true',
        ngJitMode: 'false',
        ...(options.define || {}),
      },
      external: options.externalDependencies || [],
      plugins: [inMemoryAngularPlugin, linkerPlugin],
    });

    if (!res.success) {
      return {
        success: false,
        errors: (res.logs || []).map((l) => l.message || String(l)),
      };
    }

    memoryBundles.clear();
    for (const artifact of res.outputs) {
      const base = path.posix.basename(toPosix(artifact.path));
      if (base === `${browserBaseName}.js`) {
        memoryBundles.set('/@ngrs/main.js', artifact);
      } else if (polyfillsEntryPath && base === 'polyfills.js') {
        memoryBundles.set('/@ngrs/polyfills.js', artifact);
      } else {
        memoryBundles.set(`/@ngrs/${base}`, artifact);
      }
    }
    bundleDirty = false;
    return { success: true, errors: [] };
  }

  const tBeforeOpen = performance.now();
  const initialBundleStart = () => performance.now();
  void tBeforeOpen;
  void initialBundleStart;

  const tBundle0 = performance.now();
  const initialBundle = await rebuildBundlesInMemory();
  const bunBuildMs = performance.now() - tBundle0;

  let initialDiagnostics = program.getDiagnostics() || [];
  const tTc0 = performance.now();
  if (wantTypeCheck && options.typeCheck !== 'async') {
    const tcDiags = await program.finishDeferredTypecheckAsync();
    if (tcDiags?.length) initialDiagnostics = tcDiags;
  } else if (wantTypeCheck && options.typeCheck === 'async') {
    program.finishDeferredTypecheckAsync().then((tcDiags) => {
      const errs = (tcDiags || []).filter((d) => d.category === 'error');
      if (errs.length > 0 && server) {
        server.publish('ngrs-hmr', JSON.stringify({ type: 'error', diagnostics: errs }));
      }
    });
  }
  const typecheckWaitMs = performance.now() - tTc0;
  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }

  const hmrClientJs = buildBrowserHmrClientScript(`${urlPrefix}${HMR_WS_PATH}`);
  const assetMappings = options.assets || ['public', 'src/assets'];
  const customHeaders = options.headers || {};

  // Optional proxy entries (`{ context: '/api', target: 'http://...', pathRewrite }`)
  const proxyEntries = Array.isArray(options.proxyEntries) ? options.proxyEntries : [];

  // Optional TLS
  const tls =
    options.ssl && options.sslKey && options.sslCert
      ? {
          key: globalThis.Bun.file(path.resolve(workspaceRoot, options.sslKey)),
          cert: globalThis.Bun.file(path.resolve(workspaceRoot, options.sslCert)),
        }
      : undefined;

  let cachedRawIndexHtml =
    indexHtmlPath && fs.existsSync(indexHtmlPath)
      ? await readFile(indexHtmlPath, 'utf8')
      : '<!doctype html><html><head><meta charset="utf-8"><base href="/"></head><body><app-root></app-root></body></html>';

  // Optional automatic Live Dev-Server SSR (`options.ssr && options.serverEntry`)
  let ssrBuildSeq = 0;
  let ssrDirty = true;
  let cachedSsrRenderFn = null;

  async function renderViaDevSsr(requestUrl, documentHtml) {
    if (typeof options.ssrRenderHtml === 'function') {
      return options.ssrRenderHtml(requestUrl, documentHtml);
    }
    if (!hasAutoDevSsr) return documentHtml;

    if (ssrDirty || !cachedSsrRenderFn) {
      const ssrStageDir = path.join(cacheRoot, 'dev-ssr');
      await mkdir(ssrStageDir, { recursive: true });
      // Reuse the live unified `program` when `extraRootNames` compiled `resolvedServerEntry`,
      // falling back to a one-shot synthetic tsconfig only on legacy N-API binaries.
      let ssrLookupProgram = program;
      if (
        (program.getEmittedCode?.(resolvedServerEntry) ??
          program.getEmittedJs?.(resolvedServerEntry)) == null
      ) {
        const synthTsconfig = path.join(ssrStageDir, 'tsconfig.dev-ssr.json');
        await writeFile(
          synthTsconfig,
          JSON.stringify(
            {
              extends: toPosix(path.relative(ssrStageDir, tsconfig)),
              files: [
                toPosix(path.relative(ssrStageDir, browserEntry)),
                toPosix(path.relative(ssrStageDir, resolvedServerEntry)),
              ],
            },
            null,
            2,
          ),
          'utf8',
        );
        ssrLookupProgram = await NgrsProgram.openAsync(synthTsconfig, {
          hmr: false,
          sourceMap: false,
          emitDts: false,
          skipTypecheck: true,
          oneShot: true,
          fileReplacements,
          ...(styleIncludePaths.length > 0 ? { styleIncludePaths } : {}),
        });
      }
      const seq = ++ssrBuildSeq;
      const outName = `main-server-${seq}.mjs`;
      const ssrBuild = await globalThis.Bun.build({
        entrypoints: [resolvedServerEntry],
        outdir: ssrStageDir,
        target: 'bun',
        format: 'esm',
        splitting: false,
        minify: false,
        naming: { entry: outName },
        define: { ngDevMode: 'true', ngJitMode: 'false', ngServerMode: 'true' },
        plugins: [
          {
            name: 'ngrs-bun-dev-ssr',
            setup(build) {
              if (pathMappings.length > 0) {
                build.onResolve({ filter: /^[^./\\]/ }, (args) => {
                  const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
                  return aliased ? { path: aliased } : undefined;
                });
              }
              build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
                if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
                  return undefined;
                }
                const norm = path.normalize(args.path);
                let c =
                  ssrLookupProgram === program
                    ? getDevEmittedJs(norm)
                    : ssrLookupProgram.getEmittedCode?.(norm) ??
                      ssrLookupProgram.getEmittedJs?.(norm);
                if (c === undefined || c === null) {
                  try {
                    const real = fs.realpathSync(norm);
                    if (real !== norm) {
                      c =
                        ssrLookupProgram === program
                          ? getDevEmittedJs(real)
                          : ssrLookupProgram.getEmittedCode?.(real) ??
                            ssrLookupProgram.getEmittedJs?.(real);
                    }
                  } catch {}
                }
                return c !== undefined && c !== null ? { contents: c, loader: 'ts' } : undefined;
              });
            },
          },
          linkerPlugin,
        ],
      });
      if (ssrBuild.success) {
        const modUrl = pathToFileURL(path.join(ssrStageDir, outName)).href;
        const srvMod = await import(modUrl);
        if (typeof srvMod.renderRoute === 'function') {
          cachedSsrRenderFn = srvMod.renderRoute;
          ssrDirty = false;
        } else {
          const bootstrap = srvMod.default || srvMod.bootstrap;
          try {
            const wsReq = createRequire(path.join(workspaceRoot, 'package.json'));
            const platServer = await import(
              pathToFileURL(wsReq.resolve('@angular/platform-server')).href
            );
            if (typeof bootstrap === 'function' && typeof platServer.renderApplication === 'function') {
              cachedSsrRenderFn = (urlStr, doc) =>
                platServer.renderApplication(bootstrap, { document: doc, url: urlStr });
              ssrDirty = false;
            }
          } catch {}
        }
      }
    }

    if (cachedSsrRenderFn) {
      return cachedSsrRenderFn(requestUrl, documentHtml);
    }
    return documentHtml;
  }

  // 4. Start native `Bun.serve` HTTP + C++ WebSocket server
  const server = globalThis.Bun.serve({
    port,
    hostname,
    ...(tls ? { tls } : {}),
    websocket: {
      open(ws) {
        ws.subscribe('ngrs-hmr');
        ws.send(JSON.stringify({ type: 'connected' }));
        const errs = initialDiagnostics.filter((d) => d.category === 'error');
        if (errs.length > 0) {
          ws.send(JSON.stringify({ type: 'error', diagnostics: errs }));
        }
      },
      message() {},
      close(ws) {
        ws.unsubscribe('ngrs-hmr');
      },
    },
    async fetch(req, srv) {
      const url = new URL(req.url);
      let pathname = decodeURIComponent(url.pathname);

      if (urlPrefix && pathname.startsWith(urlPrefix)) {
        pathname = pathname.slice(urlPrefix.length) || '/';
      }

      // 4a-custom. Optional custom middleware hook (used by Native Federation MFE `/remoteEntry.json`, `/@ngrs/shared/*`, `/@ngrs/exposed/*`, `/@ngrs/mf-hmr`)
      if (typeof options.customFetch === 'function') {
        const customRes = await options.customFetch(req, pathname, url);
        if (customRes) return customRes;
      }

      // 4a. Upgrade HMR WebSocket
      if (pathname === HMR_WS_PATH || url.pathname === HMR_WS_PATH) {
        if (srv.upgrade(req)) return undefined;
        return new Response('WebSocket upgrade failed', { status: 400 });
      }

      // 4b. Browser HMR client runtime
      if (pathname === HMR_CLIENT_PATH) {
        return new Response(hmrClientJs, {
          headers: {
            'Content-Type': 'application/javascript; charset=utf-8',
            'Cache-Control': 'no-cache',
            ...customHeaders,
          },
        });
      }

      // 4c. Angular Component HMR Metadata Update (`/@ng/component?c=...`)
      if (pathname.endsWith(ANGULAR_HMR_COMPONENT_PATH)) {
        const compId = url.searchParams.get('c');
        if (!compId) return new Response('', { status: 400 });
        const encoded = encodeURIComponent(compId);
        const code =
          activeHmrUpdates.get(encoded) ??
          activeHmrUpdates.get(compId) ??
          program.getHmrUpdateModule(encoded) ??
          program.getHmrUpdateModule(compId) ??
          'export default null;\n';
        return new Response(code, {
          headers: {
            'Content-Type': 'application/javascript; charset=utf-8',
            'Cache-Control': 'no-cache',
            ...customHeaders,
          },
        });
      }

      // 4d-0. Pre-bundled immutable vendor chunks (`/@ngrs-vendor/angular-core.js`, `/@ngrs-vendor/chunk-*.js`)
      if (pathname.startsWith(VENDOR_URL_PREFIX)) {
        const vendorBlob = memoryVendorBundles.get(pathname);
        if (vendorBlob) {
          return new Response(vendorBlob, {
            headers: {
              'Content-Type': 'application/javascript; charset=utf-8',
              'Cache-Control': 'public, max-age=31536000, immutable',
              ...customHeaders,
            },
          });
        }
      }

      // 4d. In-memory JS bundles (`/@ngrs/main.js`, `/@ngrs/polyfills.js`, `/@ngrs/chunk-*.js`)
      if (pathname.startsWith('/@ngrs/')) {
        if (bundleDirty) {
          if (!activeRebuildBundlePromise) {
            activeRebuildBundlePromise = rebuildBundlesInMemory().finally(() => {
              activeRebuildBundlePromise = null;
            });
          }
          await activeRebuildBundlePromise;
        }
        const blob = memoryBundles.get(pathname);
        if (blob) {
          return new Response(blob, {
            headers: {
              'Content-Type': 'application/javascript; charset=utf-8',
              'Cache-Control': 'no-cache',
              ...customHeaders,
            },
          });
        }
      }

      // 4e. Global stylesheets (`/styles.css`) & global scripts (`/scripts.js`, lazy `inject: false` scripts)
      const trimmedName = pathname.replace(/^\/+/, '');
      if (memoryStyles.has(trimmedName)) {
        return new Response(memoryStyles.get(trimmedName), {
          headers: {
            'Content-Type': 'text/css; charset=utf-8',
            'Cache-Control': 'no-cache',
            ...customHeaders,
          },
        });
      }
      if (memoryScripts.has(trimmedName)) {
        return new Response(memoryScripts.get(trimmedName), {
          headers: {
            'Content-Type': 'application/javascript; charset=utf-8',
            'Cache-Control': 'no-cache',
            ...customHeaders,
          },
        });
      }

      // 4f. Proxy forwarding (`proxyConfig`)
      for (const rule of proxyEntries) {
        if (rule.matches(url.pathname)) {
          let targetPath = url.pathname + url.search;
          if (typeof rule.rewrite === 'function') {
            targetPath = rule.rewrite(targetPath);
          }
          const targetUrl = new URL(targetPath, rule.target);
          return fetch(targetUrl, {
            method: req.method,
            headers: req.headers,
            body: req.method !== 'GET' && req.method !== 'HEAD' ? req.body : undefined,
            redirect: 'manual',
          });
        }
      }

      // 4g. Static workspace assets (`public/`, `src/assets/`)
      if (req.method === 'GET' || req.method === 'HEAD') {
        const assetFile = resolveStaticAssetFile(pathname, assetMappings, workspaceRoot);
        if (assetFile) {
          const bunFile = globalThis.Bun.file(assetFile);
          return new Response(bunFile, {
            headers: {
              'Content-Type': bunFile.type || 'application/octet-stream',
              ...customHeaders,
            },
          });
        }
      }

      // 4h. SPA `index.html` fallback (or Live Dev-Server SSR hook)
      const accept = req.headers.get('accept') || '';
      const looksLikeRoute =
        pathname === '/' ||
        pathname === '/index.html' ||
        (!path.posix.extname(pathname) && (accept.includes('text/html') || accept === '*/*' || !accept));

      if (looksLikeRoute) {
        let html = injectDevHtmlAssets(cachedRawIndexHtml, {
          urlPrefix,
          hasPolyfills: Boolean(polyfillsEntryPath),
          injectedStyleNames,
          injectedScriptNames,
          hmr: enableHmr,
          importMapJson: vendorImportMapJson,
        });
        if (typeof options.transformIndexHtml === 'function') {
          html = await options.transformIndexHtml(html, pathname);
        }
        if (typeof options.ssrRenderHtml === 'function' || hasAutoDevSsr) {
          try {
            html = await renderViaDevSsr(req.url, html);
          } catch {}
        }
        return new Response(html, {
          headers: {
            'Content-Type': 'text/html; charset=utf-8',
            'Cache-Control': 'no-cache',
            ...customHeaders,
          },
        });
      }

      return new Response('Not Found', { status: 404 });
    },
  });

  // 5. Incremental OS file watcher for 5ms–20ms Component HMR & CSS hot-swap
  let fsWatcher = null;
  let pendingChangedSet = new Set();
  let debounceTimer = null;
  let processingChange = false;

  async function processChangedFiles(changedPaths) {
    if (processingChange) {
      for (const p of changedPaths) pendingChangedSet.add(p);
      return;
    }
    processingChange = true;
    try {
      const files = [...changedPaths];

      // 5a. `index.html` updated
      if (indexHtmlPath && files.some((f) => path.normalize(f) === path.normalize(indexHtmlPath))) {
        if (fs.existsSync(indexHtmlPath)) {
          cachedRawIndexHtml = await readFile(indexHtmlPath, 'utf8');
        }
        if (liveReload) {
          server.publish('ngrs-hmr', JSON.stringify({ type: 'full-reload' }));
        }
        return;
      }

      // 5b. Global style / `@use` partial or global script updated
      const affectedGlobalBundles = new Set();
      const affectedScriptBundles = new Set();
      for (const f of files) {
        const bundles = lookupPathVariants(partialToGlobalBundles, f);
        if (bundles) {
          for (const b of bundles) affectedGlobalBundles.add(b);
        }
        const sBundles = lookupPathVariants(scriptFileToBundles, f);
        if (sBundles) {
          for (const sb of sBundles) affectedScriptBundles.add(sb);
        }
      }
      if (affectedGlobalBundles.size > 0) {
        const ts = Date.now();
        for (const b of affectedGlobalBundles) {
          await compileGlobalStylesInMemory(b);
          server.publish(
            'ngrs-hmr',
            JSON.stringify({ type: 'css-update', bundleName: b, timestamp: ts }),
          );
        }
      }
      if (affectedScriptBundles.size > 0) {
        for (const sb of affectedScriptBundles) {
          compileGlobalScriptsInMemory(sb);
        }
        if (liveReload) {
          server.publish('ngrs-hmr', JSON.stringify({ type: 'full-reload' }));
        }
      }

      // 5c. Component `.html` / `.scss` / `.css` (or inline `.component.ts` template/styles) -> True Component HMR!
      const rebuildTargets = new Set();
      const tsChangedFiles = [];
      const prevStrippedTsByFile = new Map();
      const overrides = [];

      for (const f of files) {
        const norm = path.normalize(f);
        if (/\.[cm]?tsx?$/i.test(norm) && !norm.endsWith('.d.ts')) {
          tsChangedFiles.push(norm);
          prevStrippedTsByFile.set(norm, stripAngularGeneratedMetadata(getDevEmittedJs(norm)));
          rebuildTargets.add(norm);
        } else if (/\.html$/i.test(norm)) {
          const owners = program.getOwnersForResource(norm) || [];
          if (owners.length > 0) {
            rebuildTargets.add(norm);
          }
        } else if (/\.(?:scss|sass|css)$/i.test(norm)) {
          const directOwners = program.getOwnersForResource(norm) || [];
          const affectedCompStyles = new Set();
          if (directOwners.length > 0) {
            affectedCompStyles.add(norm);
          }
          const viaPartial = lookupPathVariants(partialToCompStyles, norm);
          if (viaPartial) {
            for (const cs of viaPartial) affectedCompStyles.add(cs);
          }
          for (const compStyle of affectedCompStyles) {
            if (/\.(?:scss|sass)$/i.test(compStyle) && fs.existsSync(compStyle)) {
              const sassRes = compileSassWithDeps(
                compStyle,
                [path.dirname(compStyle), ...styleIncludePaths],
                false,
              );
              overrides.push({ path: compStyle, content: sassRes.css });
            }
            rebuildTargets.add(compStyle);
          }
        }
      }

      if (rebuildTargets.size === 0) return;

      if (overrides.length > 0) {
        program.setResourceOverrides(overrides);
      }

      const rebuildRes = program.rebuild([...rebuildTargets]);
      ingestEmittedFiles(rebuildRes.emittedFiles);
      ssrDirty = true;

      const errDiags = (rebuildRes.diagnostics || []).filter((d) => d.category === 'error');
      if (errDiags.length > 0) {
        initialDiagnostics = rebuildRes.diagnostics;
        server.publish('ngrs-hmr', JSON.stringify({ type: 'error', diagnostics: errDiags }));
        options.onWatchUpdate?.({ success: false, diagnostics: errDiags });
        return;
      }

      initialDiagnostics = [];

      // Check if `.ts` edits ONLY modified inline `@Component({ template, styles })` metadata!
      const isInlineMetadataOnlyTsChange =
        tsChangedFiles.length > 0 &&
        tsChangedFiles.every((tsFile) => {
          const hmrIds = getHmrIdsWithRealpath(program, tsFile);
          if (hmrIds.length === 0) return false;
          const prevBody = prevStrippedTsByFile.get(tsFile);
          const nextBody = stripAngularGeneratedMetadata(getDevEmittedJs(tsFile));
          return prevBody !== '' && prevBody === nextBody;
        });

      // Pure template/style edit (external OR inline `.component.ts`) -> send `angular:component-update` without full reload!
      if ((tsChangedFiles.length === 0 || isInlineMetadataOnlyTsChange) && enableHmr) {
        const timestamp = Date.now();
        let sentHmr = false;
        const ownerCandidates = new Set();
        for (const target of rebuildTargets) {
          if (/\.[cm]?tsx?$/i.test(target)) {
            ownerCandidates.add(target);
          } else {
            for (const o of program.getOwnersForResource(target) || []) {
              ownerCandidates.add(o);
            }
          }
        }
        for (const owner of ownerCandidates) {
          const hmrIds = getHmrIdsWithRealpath(program, owner);
          for (const hmrId of hmrIds) {
            const updateCode = program.getHmrUpdateModule(hmrId);
            if (updateCode) {
              activeHmrUpdates.set(hmrId, updateCode);
              server.publish(
                'ngrs-hmr',
                JSON.stringify({
                  type: 'custom',
                  event: 'angular:component-update',
                  data: { id: hmrId, timestamp },
                }),
              );
              sentHmr = true;
            }
          }
        }
        // Lazily mark bundle dirty so F5 reload re-bundles on demand
        bundleDirty = true;
        if (sentHmr) {
          options.onWatchUpdate?.({ success: true, kind: 'hmr' });
          return;
        }
      }

      // `.ts` structural edit -> rebuild in-memory `Bun.build` (~5–15ms) & reload
      const rebundle = await rebuildBundlesInMemory();
      if (!rebundle.success) {
        server.publish(
          'ngrs-hmr',
          JSON.stringify({
            type: 'error',
            diagnostics: rebundle.errors.map((m) => ({ message: m })),
          }),
        );
        options.onWatchUpdate?.({ success: false, errors: rebundle.errors });
        return;
      }

      if (liveReload) {
        server.publish('ngrs-hmr', JSON.stringify({ type: 'full-reload' }));
      }
      options.onWatchUpdate?.({ success: true, kind: 'full-reload' });
    } finally {
      processingChange = false;
      if (pendingChangedSet.size > 0) {
        const nextBatch = new Set(pendingChangedSet);
        pendingChangedSet.clear();
        await processChangedFiles(nextBatch);
      }
    }
  }

  const extraWatchers = [];
  if (enableWatch) {
    const onFsChange = (baseDir) => (_eventType, relFilename) => {
      if (!relFilename) return;
      const normRel = toPosix(String(relFilename));
      if (
        normRel.startsWith('node_modules/') ||
        normRel.includes('/node_modules/') ||
        normRel.startsWith('.git/') ||
        normRel.startsWith('.angular/') ||
        normRel.startsWith('dist/')
      ) {
        return;
      }
      const absChanged = path.resolve(baseDir, String(relFilename));
      pendingChangedSet.add(absChanged);
      if (debounceTimer) clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => {
        const batch = new Set(pendingChangedSet);
        pendingChangedSet.clear();
        debounceTimer = null;
        processChangedFiles(batch).catch(() => {});
      }, 8);
    };
    try {
      fsWatcher = fs.watch(projectRoot, { recursive: true }, onFsChange(projectRoot));
    } catch {}
    if (workspaceRoot !== projectRoot) {
      for (const sharedDirName of ['libs', 'packages']) {
        const sharedDir = path.join(workspaceRoot, sharedDirName);
        if (fs.existsSync(sharedDir) && !projectRoot.startsWith(`${sharedDir}${path.sep}`)) {
          try {
            extraWatchers.push(fs.watch(sharedDir, { recursive: true }, onFsChange(sharedDir)));
          } catch {}
        }
      }
    }
  }

  const protocol = tls ? 'https' : 'http';
  const displayHost = hostname === '0.0.0.0' || hostname === '::' ? 'localhost' : hostname;
  const actualPort = server.port;
  const baseUrl = `${protocol}://${displayHost}:${actualPort}${urlPrefix || '/'}`;
  const durationMs = performance.now() - tStart;

  const closeListeners = new Set();
  let isClosed = false;
  const close = async () => {
    if (isClosed) return;
    isClosed = true;
    if (debounceTimer) clearTimeout(debounceTimer);
    try {
      fsWatcher?.close();
    } catch {}
    for (const w of extraWatchers) {
      try {
        w.close();
      } catch {}
    }
    server.stop(true);
    try {
      fs.rmSync(cacheRoot, { recursive: true, force: true });
    } catch {}
    for (const cb of closeListeners) {
      try {
        cb();
      } catch {}
    }
    closeListeners.clear();
  };

  if (process.env.NGRS_TIMING === '1') {
    const rssMiB = (process.memoryUsage().rss / (1024 * 1024)).toFixed(1);
    console.error(
      `[ngrs:bun-dev-timing] bunBuild=${bunBuildMs.toFixed(2)}ms typecheckWait=${typecheckWaitMs.toFixed(2)}ms totalReady=${durationMs.toFixed(2)}ms rss=${rssMiB}MiB`,
    );
  }

  return {
    success: initialBundle.success && initialDiagnostics.every((d) => d.category !== 'error'),
    port: actualPort,
    hostname: server.hostname,
    baseUrl,
    durationMs,
    bunBuildMs,
    diagnostics: initialDiagnostics,
    errors: initialBundle.errors,
    triggerFileUpdate: (files) =>
      processChangedFiles(new Set((Array.isArray(files) ? files : [files]).map((f) => path.resolve(f)))),
    server: {
      port: actualPort,
      close,
      stop: () => close(),
      raw: server,
      httpServer: {
        once(ev, cb) {
          if (ev === 'close' && typeof cb === 'function') {
            closeListeners.add(cb);
          }
        },
      },
    },
    close,
  };
}
