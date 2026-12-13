import fs from 'node:fs';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { Worker } from 'node:worker_threads';

function escapeHtml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Generates a static HTML page with a `<meta http-equiv="refresh">` tag to redirect to `url`
 * (1:1 port of `@angular/build` `generateRedirectStaticPage`).
 */
export function generateRedirectStaticPage(url) {
  const escapedUrl = escapeHtml(url);
  return [
    '<!DOCTYPE html>',
    '<html>',
    '  <head>',
    '    <meta charset="utf-8">',
    '    <title>Redirecting</title>',
    `    <meta http-equiv="refresh" content="0; url=${escapedUrl}">`,
    '  </head>',
    '  <body>',
    `    <pre>Redirecting to <a href="${escapedUrl}">${escapedUrl}</a></pre>`,
    '  </body>',
    '</html>',
    '',
  ].join('\n');
}

export function resolvePrerenderDestinationFile(
  browserOutDir,
  route,
  format = 'directory',
  indexHtmlFile = 'index.html',
) {
  const cleanRoute = route.replace(/^\/+|\/+$/g, '');
  if (!cleanRoute) {
    return path.join(browserOutDir, indexHtmlFile);
  }
  if (format === 'file') {
    return path.join(browserOutDir, `${cleanRoute}.html`);
  }
  return path.join(browserOutDir, cleanRoute, 'index.html');
}

function skipQuoted(src, start) {
  const q = src[start];
  let i = start + 1;
  while (i < src.length) {
    if (src[i] === '\\') {
      i += 2;
      continue;
    }
    if (src[i] === q) {
      return i + 1;
    }
    i++;
  }
  return src.length;
}

function findMatchingClose(src, startAfterOpen, openCh, closeCh) {
  let depth = 1;
  let i = startAfterOpen;
  while (i < src.length) {
    const ch = src[i];
    if (ch === '/' && src[i + 1] === '/') {
      i += 2;
      while (i < src.length && src[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && src[i + 1] === '*') {
      i += 2;
      while (i + 1 < src.length && !(src[i] === '*' && src[i + 1] === '/')) i++;
      i = Math.min(src.length, i + 2);
      continue;
    }
    if (ch === "'" || ch === '"' || ch === '`') {
      i = skipQuoted(src, i);
      continue;
    }
    if (ch === openCh) depth++;
    else if (ch === closeCh) {
      depth--;
      if (depth === 0) return i;
    }
    i++;
  }
  return -1;
}

/**
 * Extracts top-level `{ ... }` object literal slices directly inside an array body `...`.
 */
function extractTopLevelObjectsInArray(arrayBody) {
  const objects = [];
  let paren = 0;
  let bracket = 0;
  let i = 0;
  while (i < arrayBody.length) {
    const ch = arrayBody[i];
    if (ch === '/' && arrayBody[i + 1] === '/') {
      i += 2;
      while (i < arrayBody.length && arrayBody[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && arrayBody[i + 1] === '*') {
      i += 2;
      while (i + 1 < arrayBody.length && !(arrayBody[i] === '*' && arrayBody[i + 1] === '/')) i++;
      i = Math.min(arrayBody.length, i + 2);
      continue;
    }
    if (ch === "'" || ch === '"' || ch === '`') {
      i = skipQuoted(arrayBody, i);
      continue;
    }
    if (ch === '(') paren++;
    else if (ch === ')') paren = Math.max(0, paren - 1);
    else if (ch === '[') bracket++;
    else if (ch === ']') bracket = Math.max(0, bracket - 1);
    else if (ch === '{' && paren === 0 && bracket === 0) {
      const closeIdx = findMatchingClose(arrayBody, i + 1, '{', '}');
      if (closeIdx === -1) break;
      objects.push(arrayBody.slice(i + 1, closeIdx));
      i = closeIdx + 1;
      continue;
    }
    i++;
  }
  return objects;
}

/**
 * Strips nested `{...}`, `[...]`, `(...)` bodies so property regexes on a route object only inspect
 * top-level properties of that route object (never matching inner `children` properties!).
 */
function maskNestedStructures(objBody) {
  let out = '';
  let i = 0;
  while (i < objBody.length) {
    const ch = objBody[i];
    if (ch === '/' && objBody[i + 1] === '/') {
      i += 2;
      while (i < objBody.length && objBody[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && objBody[i + 1] === '*') {
      i += 2;
      while (i + 1 < objBody.length && !(objBody[i] === '*' && objBody[i + 1] === '/')) i++;
      i = Math.min(objBody.length, i + 2);
      continue;
    }
    if (ch === "'" || ch === '"' || ch === '`') {
      const end = skipQuoted(objBody, i);
      out += objBody.slice(i, end);
      i = end;
      continue;
    }
    if (ch === '{' || ch === '[' || ch === '(') {
      const closeCh = ch === '{' ? '}' : ch === '[' ? ']' : ')';
      const end = findMatchingClose(objBody, i + 1, ch, closeCh);
      if (end === -1) break;
      out += `${ch}${closeCh}`;
      i = end + 1;
      continue;
    }
    out += ch;
    i++;
  }
  return out;
}

function extractChildrenArrayBody(objBody) {
  let i = 0;
  while (i < objBody.length) {
    const ch = objBody[i];
    if (ch === '/' && objBody[i + 1] === '/') {
      i += 2;
      while (i < objBody.length && objBody[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && objBody[i + 1] === '*') {
      i += 2;
      while (i + 1 < objBody.length && !(objBody[i] === '*' && objBody[i + 1] === '/')) i++;
      i = Math.min(objBody.length, i + 2);
      continue;
    }
    if (ch === "'" || ch === '"' || ch === '`') {
      i = skipQuoted(objBody, i);
      continue;
    }
    if (ch === '{' || ch === '[' || ch === '(') {
      const closeCh = ch === '{' ? '}' : ch === '[' ? ']' : ')';
      const end = findMatchingClose(objBody, i + 1, ch, closeCh);
      if (end === -1) break;
      i = end + 1;
      continue;
    }
    const rest = objBody.slice(i);
    const m = /^children\s*:\s*\[/.exec(rest);
    if (m && (i === 0 || !/[A-Za-z0-9_$]/.test(objBody[i - 1]))) {
      const openBracket = i + m[0].length - 1;
      const closeBracket = findMatchingClose(objBody, openBracket + 1, '[', ']');
      if (closeBracket !== -1) {
        return objBody.slice(openBracket + 1, closeBracket);
      }
    }
    i++;
  }
  return null;
}

function extractLoadChildrenImportSpec(objBody) {
  const m = /\bloadChildren\s*:[\s\S]*?\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)/.exec(objBody);
  return m ? m[1] : null;
}

function joinRoutePaths(prefix, segment) {
  const cleanPrefix = (prefix || '').replace(/^\/+|\/+$/g, '');
  const cleanSeg = (segment || '').trim().replace(/^\/+|\/+$/g, '');
  if (!cleanPrefix && !cleanSeg) return '/';
  if (!cleanPrefix) return `/${cleanSeg}`;
  if (!cleanSeg) return `/${cleanPrefix}`;
  return `/${cleanPrefix}/${cleanSeg}`;
}

function resolveRouteTsFile(fromFile, importSpec) {
  if (!importSpec || !importSpec.startsWith('.')) return null;
  const base = path.resolve(path.dirname(fromFile), importSpec);
  for (const cand of [
    base,
    `${base}.ts`,
    `${base}.mts`,
    base.replace(/\.[cm]?js$/, '.ts'),
    path.join(base, 'index.ts'),
  ]) {
    if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
      return cand;
    }
  }
  return null;
}

function findTopLevelRouteArrayBodies(fileText) {
  const bodies = [];
  let i = 0;
  while (i < fileText.length) {
    const ch = fileText[i];
    if (ch === '/' && fileText[i + 1] === '/') {
      i += 2;
      while (i < fileText.length && fileText[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && fileText[i + 1] === '*') {
      i += 2;
      while (i + 1 < fileText.length && !(fileText[i] === '*' && fileText[i + 1] === '/')) i++;
      i = Math.min(fileText.length, i + 2);
      continue;
    }
    if (ch === "'" || ch === '"' || ch === '`') {
      i = skipQuoted(fileText, i);
      continue;
    }
    if (ch === '[') {
      // Skip TypeScript type annotations like `Routes[]`
      const closeIdx = findMatchingClose(fileText, i + 1, '[', ']');
      if (closeIdx === -1) break;
      const body = fileText.slice(i + 1, closeIdx);
      if (body.includes('path')) {
        bodies.push(body);
      }
      i = closeIdx + 1;
      continue;
    }
    i++;
  }
  return bodies;
}

/**
 * Statically parses `*.routes.ts` (including nested `children: [...]` and cross-file
 * `loadChildren: () => import(...)` hierarchies) and `*.routes.server.ts` under `sourceRoot` to
 * discover non-parameterized static Angular routes and respect Angular 19-22 `RenderMode.Client` /
 * `RenderMode.Server` exclusions when `discoverRoutes !== false`.
 */
export async function discoverStaticRoutesFromSource(sourceRoot) {
  const discovered = new Set();
  const excludedExact = new Set();
  const excludedPrefixes = [];
  const staticRedirects = new Map();
  const routeHeaders = new Map();
  if (!sourceRoot || !fs.existsSync(sourceRoot)) {
    return {
      discovered: [],
      excludedNonPrerender: excludedExact,
      staticRedirects,
      routeHeaders,
    };
  }

  const clientRouteFiles = [];
  const serverRouteFiles = [];

  async function walk(dir) {
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        if (ent.name === 'node_modules' || ent.name === 'dist') continue;
        await walk(full);
      } else if (ent.isFile() && /\.routes(?:\.server)?\.ts$/.test(ent.name)) {
        if (ent.name.endsWith('.routes.server.ts')) {
          serverRouteFiles.push(full);
        } else {
          clientRouteFiles.push(full);
        }
      }
    }
  }

  await walk(sourceRoot);

  // Cache file contents & pre-scan which `.routes.ts` files are loaded lazily via `loadChildren`
  // so child route files are only mounted under their parent prefix rather than duplicated at `/`.
  const fileTextCache = new Map();
  const referencedChildFiles = new Set();

  for (const file of clientRouteFiles) {
    const text = await readFile(file, 'utf8').catch(() => '');
    fileTextCache.set(file, text);
    for (const m of text.matchAll(/\bloadChildren\s*:[\s\S]*?\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)/g)) {
      const target = resolveRouteTsFile(file, m[1]);
      if (target) {
        referencedChildFiles.add(path.resolve(target));
      }
    }
  }

  async function getFileText(absFile) {
    if (fileTextCache.has(absFile)) return fileTextCache.get(absFile);
    const text = await readFile(absFile, 'utf8').catch(() => '');
    fileTextCache.set(absFile, text);
    return text;
  }

  async function parseRoutesArray(arrayBody, fromFile, prefix, visitedStack) {
    const objects = extractTopLevelObjectsInArray(arrayBody);
    for (const objBody of objects) {
      const masked = maskNestedStructures(objBody);
      const pathMatch = /\bpath\s*:\s*['"]([^'"]*)['"]/.exec(masked);
      if (!pathMatch) continue;
      const rawSeg = pathMatch[1].trim();
      if (rawSeg.includes(':') || rawSeg.includes('*')) continue;

      const fullRoute = joinRoutePaths(prefix, rawSeg);
      const childrenBody = extractChildrenArrayBody(objBody);
      const loadChildrenSpec = extractLoadChildrenImportSpec(objBody);
      const hasComponent = /\b(?:component|loadComponent)\s*:/.test(masked);
      const hasRedirect = /\bredirectTo\s*:/.test(masked);
      const redirectMatch = /\bredirectTo\s*:\s*['"]([^'"]*)['"]/.exec(masked);

      if (redirectMatch) {
        const rawTarget = redirectMatch[1].trim();
        const targetUrl =
          /^https?:\/\//i.test(rawTarget) || rawTarget.startsWith('/')
            ? rawTarget || '/'
            : joinRoutePaths(prefix, rawTarget);
        discovered.add(fullRoute);
        staticRedirects.set(fullRoute, targetUrl);
      } else if (hasComponent || (!childrenBody && !loadChildrenSpec && !hasRedirect)) {
        // Emit the route itself unless it is a pure prefix wrapper (`children`/`loadChildren` with no `component`)
        discovered.add(fullRoute);
      }

      if (childrenBody) {
        await parseRoutesArray(childrenBody, fromFile, fullRoute, visitedStack);
      }

      if (loadChildrenSpec) {
        const childFile = resolveRouteTsFile(fromFile, loadChildrenSpec);
        if (childFile) {
          const absChild = path.resolve(childFile);
          if (!visitedStack.has(absChild)) {
            visitedStack.add(absChild);
            const childText = await getFileText(absChild);
            for (const arr of findTopLevelRouteArrayBodies(childText)) {
              await parseRoutesArray(arr, absChild, fullRoute, visitedStack);
            }
            visitedStack.delete(absChild);
          }
        }
      }
    }
  }

  const rootRouteFiles = clientRouteFiles.filter((f) => !referencedChildFiles.has(path.resolve(f)));
  const entryFiles = rootRouteFiles.length > 0 ? rootRouteFiles : clientRouteFiles;

  for (const rootFile of entryFiles) {
    const absRoot = path.resolve(rootFile);
    const text = await getFileText(absRoot);
    const stack = new Set([absRoot]);
    for (const arrBody of findTopLevelRouteArrayBodies(text)) {
      await parseRoutesArray(arrBody, absRoot, '', stack);
    }
  }

  // Parse `*.routes.server.ts` (`RenderMode.Prerender` / `RenderMode.Server` / `RenderMode.Client`)
  for (const sFile of serverRouteFiles) {
    const text = await readFile(sFile, 'utf8').catch(() => '');
    for (const arrBody of findTopLevelRouteArrayBodies(text)) {
      for (const objBody of extractTopLevelObjectsInArray(arrBody)) {
        const masked = maskNestedStructures(objBody);
        const pMatch = /\bpath\s*:\s*['"]([^'"]*)['"]/.exec(masked);
        const mMatch = /\brenderMode\s*:\s*RenderMode\.(\w+)/.exec(masked);
        if (!pMatch || !mMatch) continue;
        const rawPath = pMatch[1].trim().replace(/^\/+|\/+$/g, '');
        const mode = mMatch[1];

        if (rawPath.endsWith('/**') && (mode === 'Server' || mode === 'Client')) {
          const basePrefix = rawPath.slice(0, -3).replace(/^\/+|\/+$/g, '');
          if (basePrefix) {
            excludedExact.add(`/${basePrefix}`);
            excludedPrefixes.push(`/${basePrefix}/`);
          }
          continue;
        }
        if (rawPath.includes(':') || rawPath.includes('*')) continue;
        const route = rawPath ? `/${rawPath}` : '/';
        if (mode === 'Prerender') {
          discovered.add(route);
          const hdrMatch = /\bheaders\s*:\s*\{([\s\S]*?)\}/.exec(objBody);
          if (hdrMatch) {
            const hdrs = {};
            for (const kv of hdrMatch[1].matchAll(
              /(?:['"]([^'"]+)['"]|([A-Za-z0-9_-]+))\s*:\s*['"]([^'"]*)['"]/g,
            )) {
              const k = kv[1] || kv[2];
              if (k) hdrs[k] = kv[3];
            }
            if (Object.keys(hdrs).length > 0) {
              routeHeaders.set(route, hdrs);
            }
          }
        } else if (mode === 'Server' || mode === 'Client') {
          excludedExact.add(route);
        }
      }
    }
  }

  const isExcluded = (r) =>
    excludedExact.has(r) || excludedPrefixes.some((pref) => r.startsWith(pref));

  for (const r of discovered) {
    if (excludedPrefixes.some((pref) => r.startsWith(pref))) {
      excludedExact.add(r);
    }
  }

  return {
    discovered: [...discovered].filter((r) => !isExcluded(r)),
    excludedNonPrerender: excludedExact,
    staticRedirects,
    routeHeaders,
  };
}

/**
 * Evaluates parameterized `getPrerenderParams()` functions exported in compiled `app.routes.server.mjs`
 * (or `serverRoutes` on the server module) to expand dynamic routes like `products/:id` -> `/products/1`.
 */
export async function expandDynamicPrerenderRoutes(serverOutDir) {
  const expanded = [];
  if (!serverOutDir || !fs.existsSync(serverOutDir)) {
    return expanded;
  }

  const candidates = [
    path.join(serverOutDir, 'app.routes.server.mjs'),
    path.join(serverOutDir, 'server.mjs'),
    path.join(serverOutDir, 'main.server.mjs'),
  ].filter((p) => fs.existsSync(p));

  for (const modPath of candidates) {
    try {
      const mod = await import(`${pathToFileURL(modPath).href}?t=${Date.now()}`);
      const serverRoutes =
        mod.serverRoutes || mod.routes || (Array.isArray(mod.default) ? mod.default : null);
      if (!Array.isArray(serverRoutes)) continue;

      for (const routeDef of serverRoutes) {
        if (
          routeDef &&
          typeof routeDef.path === 'string' &&
          routeDef.path.includes(':') &&
          typeof routeDef.getPrerenderParams === 'function'
        ) {
          const paramSets = await routeDef.getPrerenderParams();
          if (!Array.isArray(paramSets)) continue;
          for (const params of paramSets) {
            if (!params || typeof params !== 'object') continue;
            let concrete = routeDef.path.replace(/^\/+|\/+$/g, '');
            let complete = true;
            concrete = concrete.replace(/:([a-zA-Z0-9_]+)/g, (_m, key) => {
              if (params[key] === undefined || params[key] === null) {
                complete = false;
                return '';
              }
              return encodeURIComponent(String(params[key]));
            });
            if (complete) {
              expanded.push(concrete ? `/${concrete}` : '/');
            }
          }
        }
      }
    } catch {
      // Ignore modules that require runtime context not needed for pure route param extraction
    }
  }
  return expanded;
}

/**
 * Resolves the list of static + parameterized routes to prerender from `prerender` options
 * (`routes`, `routesFile`, `discoverRoutes`, `getPrerenderParams()`, or default `['/']`).
 */
export async function resolvePrerenderRoutes(
  prerenderOpt,
  workspaceRoot,
  sourceRoot,
  serverOutDir,
) {
  const routes = new Set();
  const shouldDiscover =
    !prerenderOpt ||
    typeof prerenderOpt !== 'object' ||
    prerenderOpt.discoverRoutes !== false;

  if (prerenderOpt && typeof prerenderOpt === 'object') {
    if (Array.isArray(prerenderOpt.routes)) {
      for (const r of prerenderOpt.routes) {
        if (typeof r === 'string' && r.trim()) {
          routes.add(r.trim().startsWith('/') ? r.trim() : `/${r.trim()}`);
        }
      }
    }
    if (typeof prerenderOpt.routesFile === 'string' && prerenderOpt.routesFile.trim()) {
      const absRoutesFile = path.resolve(workspaceRoot, prerenderOpt.routesFile.trim());
      if (fs.existsSync(absRoutesFile)) {
        const lines = (await readFile(absRoutesFile, 'utf8')).split(/\r?\n/);
        for (const raw of lines) {
          const line = raw.trim();
          if (!line || line.startsWith('#')) continue;
          routes.add(line.startsWith('/') ? line : `/${line}`);
        }
      }
    }
  }

  if (shouldDiscover && sourceRoot) {
    const { discovered, excludedNonPrerender } = await discoverStaticRoutesFromSource(sourceRoot);
    for (const r of discovered) {
      routes.add(r);
    }
    if (serverOutDir) {
      const dynamicRoutes = await expandDynamicPrerenderRoutes(serverOutDir);
      for (const dr of dynamicRoutes) {
        routes.add(dr);
      }
    }
    for (const ex of excludedNonPrerender) {
      if (!Array.isArray(prerenderOpt?.routes) || !prerenderOpt.routes.includes(ex)) {
        routes.delete(ex);
      }
    }
  }

  if (routes.size === 0) {
    routes.add('/');
  }
  return [...routes];
}

async function resolveServerRenderFunction(serverOutDir, baseHtml) {
  const serverCandidates = [
    path.join(serverOutDir, 'server.mjs'),
    path.join(serverOutDir, 'main.server.mjs'),
    path.join(serverOutDir, 'main.mjs'),
    path.join(serverOutDir, 'server.js'),
  ];
  const handleEngineRequest = async (engine, url) => {
    const res = await engine.handle(new Request(`http://localhost${url}`));
    if (!res) {
      return { html: baseHtml };
    }
    const location = res.headers?.get?.('Location') ?? res.headers?.get?.('location') ?? undefined;
    if (location) {
      return {
        html: generateRedirectStaticPage(location),
        redirectTo: location,
      };
    }
    return { html: await res.text() };
  };

  for (const cand of serverCandidates) {
    if (!fs.existsSync(cand)) continue;
    const serverMod = await import(`${pathToFileURL(cand).href}?t=${Date.now()}`);
    if (typeof serverMod.renderRoute === 'function') {
      return {
        file: cand,
        isHttpEngine: false,
        renderResult: async (url, html) => {
          const out = await serverMod.renderRoute(url, html);
          if (out && typeof out === 'object' && typeof out.content === 'string') {
            return { html: out.content, redirectTo: out.redirectTo, headers: out.headers };
          }
          return { html: out };
        },
      };
    }
    if (typeof serverMod.angularAppEngine?.handle === 'function') {
      return {
        file: cand,
        isHttpEngine: true,
        renderResult: (url) => handleEngineRequest(serverMod.angularAppEngine, url),
      };
    }
    if (typeof serverMod.default === 'function' && serverMod.default.length >= 1) {
      return {
        file: cand,
        isHttpEngine: false,
        renderResult: async (url, html) => {
          const out = await serverMod.default(url, html);
          if (out && typeof out === 'object' && typeof out.content === 'string') {
            return { html: out.content, redirectTo: out.redirectTo, headers: out.headers };
          }
          return { html: out };
        },
      };
    }
    if (typeof serverMod.ɵgetOrCreateAngularServerApp === 'function') {
      try {
        const serverApp = serverMod.ɵgetOrCreateAngularServerApp({ allowStaticRouteRender: true });
        if (typeof serverApp?.handle === 'function') {
          return {
            file: cand,
            isHttpEngine: true,
            renderResult: (url) => handleEngineRequest(serverApp, url),
          };
        }
      } catch {
        // Manifest not registered in this bundle; try next server candidate
      }
    }
  }
  return null;
}

/**
 * Renders `routes` across a multi-core `worker_threads` pool using dynamic work-stealing batches.
 */
async function renderRoutesWithWorkerPool({
  routes,
  serverOutDir,
  browserOutDir,
  baseHtml,
  workerCount,
  format = 'directory',
  indexHtmlFile = 'index.html',
  staticRedirectsObj = {},
}) {
  const workerUrl = new URL('./prerender-worker.mjs', import.meta.url);
  const batchSize = Math.max(1, Math.min(8, Math.ceil(routes.length / (workerCount * 3))));
  let cursor = 0;
  const prerenderedRoutes = [];

  await new Promise((resolve, reject) => {
    const workers = [];
    let finishedWorkers = 0;
    let settled = false;

    const cleanup = () => {
      for (const w of workers) {
        w.terminate().catch(() => {});
      }
    };

    const fail = (err) => {
      if (settled) return;
      settled = true;
      cleanup();
      reject(err instanceof Error ? err : new Error(String(err)));
    };

    const dispatchNext = (worker) => {
      if (settled) return;
      if (cursor >= routes.length) {
        worker.postMessage({ type: 'shutdown' });
        return;
      }
      const slice = routes.slice(cursor, cursor + batchSize);
      cursor += slice.length;
      worker.postMessage({ type: 'batch', routes: slice });
    };

    for (let i = 0; i < workerCount; i++) {
      const worker = new Worker(workerUrl, {
        workerData: {
          serverOutDir,
          browserOutDir,
          baseHtml,
          format,
          indexHtmlFile,
          staticRedirects: staticRedirectsObj,
        },
      });
      workers.push(worker);

      worker.on('message', (msg) => {
        if (settled || !msg) return;
        if (msg.type === 'ready') {
          dispatchNext(worker);
        } else if (msg.type === 'done') {
          if (Array.isArray(msg.results)) {
            prerenderedRoutes.push(...msg.results);
          }
          dispatchNext(worker);
        } else if (msg.type === 'error') {
          fail(new Error(msg.message || 'Prerender worker failed'));
        }
      });

      worker.on('error', fail);
      worker.on('exit', (code) => {
        if (settled) return;
        if (code !== 0 && cursor < routes.length) {
          fail(new Error(`Prerender worker exited unexpectedly with code ${code}`));
          return;
        }
        finishedWorkers++;
        if (finishedWorkers === workerCount) {
          settled = true;
          resolve();
        }
      });
    }
  });

  // Preserve deterministic route order matching input `routes`
  const indexByRoute = new Map(routes.map((r, idx) => [r, idx]));
  prerenderedRoutes.sort(
    (a, b) => (indexByRoute.get(a.route) ?? 0) - (indexByRoute.get(b.route) ?? 0),
  );
  return prerenderedRoutes;
}

/**
 * Prerenders static & parameterized routes into `<browserOutDir>/<route>/index.html` (scaling across
 * a multi-core `worker_threads` pool for multi-route SSG apps) AND optionally renders an Angular
 * App Shell (`appShell: true | "/shell"`) into `<browserOutDir>/index.html`.
 */
export async function prerenderStaticRoutes({
  serverOutDir,
  browserOutDir,
  prerenderOption,
  appShellOption = false,
  workspaceRoot,
  sourceRoot,
  indexHtmlFile = 'index.html',
  maxWorkers,
  useWorkers,
  logger = console,
}) {
  const indexHtmlPath = path.join(browserOutDir, indexHtmlFile);
  const baseHtml = fs.existsSync(indexHtmlPath) ? await readFile(indexHtmlPath, 'utf8') : '';
  const format =
    prerenderOption && typeof prerenderOption === 'object' && prerenderOption.format === 'file'
      ? 'file'
      : 'directory';

  const resolved = await resolveServerRenderFunction(serverOutDir, baseHtml);
  if (!resolved) {
    logger.warn?.(
      `[ngrs] Prerender skipped: server bundle in "${serverOutDir}" does not export renderRoute(), default(url, html), or angularAppEngine.`,
    );
    return { prerenderedRoutes: [], routesRecord: {}, skipped: true };
  }

  let prerenderedRoutes = [];
  let staticRedirects = new Map();
  let routeHeaders = new Map();

  if (prerenderOption) {
    if (sourceRoot) {
      const disc = await discoverStaticRoutesFromSource(sourceRoot);
      staticRedirects = disc.staticRedirects;
      routeHeaders = disc.routeHeaders;
    }
    const routes = await resolvePrerenderRoutes(
      prerenderOption,
      workspaceRoot,
      sourceRoot,
      serverOutDir,
    );
    const staticRedirectsObj = Object.fromEntries(staticRedirects.entries());

    const cpuCount = typeof os.availableParallelism === 'function' ? os.availableParallelism() : os.cpus().length;
    const desiredMax = Math.max(1, maxWorkers || Math.min(cpuCount, 8));
    const shouldUseWorkerPool =
      useWorkers === true || (useWorkers !== false && routes.length >= 6 && desiredMax > 1);

    if (shouldUseWorkerPool && routes.length > 1) {
      const workerCount = Math.min(desiredMax, Math.ceil(routes.length / 2));
      prerenderedRoutes = await renderRoutesWithWorkerPool({
        routes,
        serverOutDir,
        browserOutDir,
        baseHtml,
        workerCount: Math.max(1, workerCount),
        format,
        indexHtmlFile,
        staticRedirectsObj,
      });
    } else {
      // Fast concurrent in-process rendering for small route counts (< 6 routes)
      const concurrency = Math.min(4, Math.max(1, routes.length));
      let idx = 0;
      const ordered = new Array(routes.length);
      await Promise.all(
        Array.from({ length: concurrency }, async () => {
          while (idx < routes.length) {
            const myIdx = idx++;
            const route = routes[myIdx];
            const staticTarget = staticRedirects.get(route);
            let renderedHtml;
            let redirectTo;
            if (staticTarget !== undefined && !resolved.isHttpEngine) {
              renderedHtml = generateRedirectStaticPage(staticTarget);
              redirectTo = staticTarget;
            } else {
              const res = await resolved.renderResult(route, baseHtml);
              renderedHtml = res?.html;
              redirectTo = res?.redirectTo;
              if (redirectTo === undefined && staticTarget !== undefined) {
                redirectTo = staticTarget;
                if (
                  typeof renderedHtml !== 'string' ||
                  !renderedHtml.includes('http-equiv="refresh"')
                ) {
                  renderedHtml = generateRedirectStaticPage(staticTarget);
                }
              }
            }
            if (typeof renderedHtml !== 'string' || renderedHtml.length === 0) continue;
            const destFile = resolvePrerenderDestinationFile(
              browserOutDir,
              route,
              format,
              indexHtmlFile,
            );
            await mkdir(path.dirname(destFile), { recursive: true });
            await writeFile(destFile, renderedHtml, 'utf8');
            ordered[myIdx] = {
              route,
              file: destFile,
              ...(redirectTo !== undefined ? { redirectTo } : {}),
            };
          }
        }),
      );
      prerenderedRoutes = ordered.filter(Boolean);
    }
  }

  // Optional App Shell (`appShell: true | "/app-shell-path"`): renders shell HTML into root `index.html`
  if (appShellOption) {
    const shellRoute =
      typeof appShellOption === 'string' && appShellOption.trim()
        ? appShellOption.trim().startsWith('/')
          ? appShellOption.trim()
          : `/${appShellOption.trim()}`
        : '/shell';
    const shellRes = await resolved.renderResult(shellRoute, baseHtml);
    const shellHtml = shellRes?.html;
    if (typeof shellHtml === 'string' && shellHtml.length > 0) {
      await mkdir(browserOutDir, { recursive: true });
      await writeFile(indexHtmlPath, shellHtml, 'utf8');
      prerenderedRoutes.push({ route: shellRoute, file: indexHtmlPath, appShell: true });
    }
  }

  /** @type {Record<string, { headers?: Record<string, string>; redirectTo?: string }>} */
  const routesRecord = {};
  for (const item of prerenderedRoutes) {
    if (item.appShell) continue;
    const meta = {};
    const hdrs = item.headers || routeHeaders.get(item.route);
    if (hdrs && Object.keys(hdrs).length > 0) {
      meta.headers = hdrs;
    }
    if (item.redirectTo !== undefined) {
      meta.redirectTo = item.redirectTo;
    }
    routesRecord[item.route] = meta;
  }

  return { prerenderedRoutes, routesRecord, skipped: false };
}
