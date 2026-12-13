import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { Worker } from 'node:worker_threads';

const localRequire = createRequire(import.meta.url);
const { discoverAngularStaticRoutes } = localRequire('@ngrs/compiler');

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

/**
 * Statically parses `*.routes.ts` (including nested `children: [...]` and cross-file
 * `loadChildren: () => import(...)` hierarchies) and `*.routes.server.ts` under `sourceRoot`
 * natively in Rust via `tsrs_parser` AST traversal (`@ngrs/compiler.discoverAngularStaticRoutes`).
 */
export async function discoverStaticRoutesFromSource(sourceRoot) {
  const staticRedirects = new Map();
  const routeHeaders = new Map();
  if (!sourceRoot || !fs.existsSync(sourceRoot)) {
    return {
      discovered: [],
      excludedNonPrerender: new Set(),
      staticRedirects,
      routeHeaders,
    };
  }

  const res = discoverAngularStaticRoutes(path.resolve(sourceRoot));
  for (const redir of res.staticRedirects || []) {
    staticRedirects.set(redir.from, redir.to);
  }
  for (const hdr of res.routeHeaders || []) {
    routeHeaders.set(hdr.route, hdr.headers);
  }
  return {
    discovered: res.discovered || [],
    excludedNonPrerender: new Set(res.excludedNonPrerender || []),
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
