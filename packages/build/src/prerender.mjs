import fs from 'node:fs';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

/**
 * Statically scans `*.routes.ts` and `*.routes.server.ts` under `sourceRoot` to discover
 * non-parameterized static Angular routes and respect Angular 19-21 `RenderMode.Client` /
 * `RenderMode.Server` exclusions when `discoverRoutes !== false`.
 */
export async function discoverStaticRoutesFromSource(sourceRoot) {
  const discovered = new Set();
  const excludedNonPrerender = new Set();
  if (!sourceRoot || !fs.existsSync(sourceRoot)) {
    return { discovered: [], excludedNonPrerender };
  }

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
        const text = await readFile(full, 'utf8').catch(() => '');
        if (ent.name.endsWith('.routes.server.ts')) {
          const serverRouteRe =
            /\{\s*path\s*:\s*['"]([^'"]*)['"][^}]*?renderMode\s*:\s*RenderMode\.(\w+)/gs;
          for (const m of text.matchAll(serverRouteRe)) {
            const rawPath = m[1].trim().replace(/^\/+|\/+$/g, '');
            const mode = m[2];
            const route = rawPath ? `/${rawPath}` : '/';
            if (rawPath.includes(':') || rawPath.includes('*')) continue;
            if (mode === 'Prerender') {
              discovered.add(route);
            } else if (mode === 'Server' || mode === 'Client') {
              excludedNonPrerender.add(route);
            }
          }
        } else {
          const routePathRe = /\bpath\s*:\s*['"]([^'"]*)['"]/g;
          for (const m of text.matchAll(routePathRe)) {
            const rawPath = m[1].trim().replace(/^\/+|\/+$/g, '');
            if (rawPath.includes(':') || rawPath.includes('*')) continue;
            discovered.add(rawPath ? `/${rawPath}` : '/');
          }
        }
      }
    }
  }

  await walk(sourceRoot);
  return {
    discovered: [...discovered].filter((r) => !excludedNonPrerender.has(r)),
    excludedNonPrerender,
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
  for (const cand of serverCandidates) {
    if (!fs.existsSync(cand)) continue;
    const serverMod = await import(`${pathToFileURL(cand).href}?t=${Date.now()}`);
    if (typeof serverMod.renderRoute === 'function') {
      return {
        file: cand,
        render: (url, html) => serverMod.renderRoute(url, html),
      };
    }
    if (typeof serverMod.angularAppEngine?.handle === 'function') {
      return {
        file: cand,
        render: async (url) => {
          const res = await serverMod.angularAppEngine.handle(new Request(`http://localhost${url}`));
          return res ? await res.text() : baseHtml;
        },
      };
    }
    if (typeof serverMod.default === 'function' && serverMod.default.length >= 1) {
      return {
        file: cand,
        render: (url, html) => serverMod.default(url, html),
      };
    }
  }
  return null;
}

/**
 * Prerenders static & parameterized routes into `<browserOutDir>/<route>/index.html` AND
 * optionally renders an Angular App Shell (`appShell: true | "/shell"`) into `<browserOutDir>/index.html`.
 */
export async function prerenderStaticRoutes({
  serverOutDir,
  browserOutDir,
  prerenderOption,
  appShellOption = false,
  workspaceRoot,
  sourceRoot,
  indexHtmlFile = 'index.html',
  logger = console,
}) {
  const indexHtmlPath = path.join(browserOutDir, indexHtmlFile);
  const baseHtml = fs.existsSync(indexHtmlPath) ? await readFile(indexHtmlPath, 'utf8') : '';

  const resolved = await resolveServerRenderFunction(serverOutDir, baseHtml);
  if (!resolved) {
    logger.warn?.(
      `[ngrs] Prerender skipped: server bundle in "${serverOutDir}" does not export renderRoute(), default(url, html), or angularAppEngine.`,
    );
    return { prerenderedRoutes: [], skipped: true };
  }

  const prerenderedRoutes = [];

  if (prerenderOption) {
    const routes = await resolvePrerenderRoutes(
      prerenderOption,
      workspaceRoot,
      sourceRoot,
      serverOutDir,
    );
    for (const route of routes) {
      const renderedHtml = await resolved.render(route, baseHtml);
      if (typeof renderedHtml !== 'string' || renderedHtml.length === 0) continue;

      const cleanRoute = route.replace(/^\/+|\/+$/g, '');
      const destDir = cleanRoute ? path.join(browserOutDir, cleanRoute) : browserOutDir;
      await mkdir(destDir, { recursive: true });
      const destFile = path.join(destDir, 'index.html');
      await writeFile(destFile, renderedHtml, 'utf8');
      prerenderedRoutes.push({ route, file: destFile });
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
    const shellHtml = await resolved.render(shellRoute, baseHtml);
    if (typeof shellHtml === 'string' && shellHtml.length > 0) {
      await mkdir(browserOutDir, { recursive: true });
      await writeFile(indexHtmlPath, shellHtml, 'utf8');
      prerenderedRoutes.push({ route: shellRoute, file: indexHtmlPath, appShell: true });
    }
  }

  return { prerenderedRoutes, skipped: false };
}
