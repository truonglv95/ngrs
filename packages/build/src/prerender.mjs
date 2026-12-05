import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

/**
 * Resolves the list of static routes to prerender from `prerender` options (`routes`, `routesFile`,
 * or default `['/']`).
 */
export async function resolvePrerenderRoutes(prerenderOpt, workspaceRoot) {
  const routes = new Set();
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
  if (routes.size === 0) {
    routes.add('/');
  }
  return [...routes];
}

/**
 * Prerenders static routes into `<browserOutDir>/<route>/index.html` using the built SSR server
 * entry (`renderRoute`, `renderApplication`, `reqHandler`, or default export render function).
 */
export async function prerenderStaticRoutes({
  serverOutDir,
  browserOutDir,
  prerenderOption,
  workspaceRoot,
  indexHtmlFile = 'index.html',
  logger = console,
}) {
  const routes = await resolvePrerenderRoutes(prerenderOption, workspaceRoot);
  const indexHtmlPath = path.join(browserOutDir, indexHtmlFile);
  const baseHtml = fs.existsSync(indexHtmlPath) ? await readFile(indexHtmlPath, 'utf8') : '';

  // Locate built SSR server module
  const serverCandidates = [
    path.join(serverOutDir, 'server.mjs'),
    path.join(serverOutDir, 'main.server.mjs'),
    path.join(serverOutDir, 'main.mjs'),
    path.join(serverOutDir, 'server.js'),
  ];
  const serverModulePath = serverCandidates.find((p) => fs.existsSync(p));
  if (!serverModulePath) {
    return { prerenderedRoutes: [], skipped: true };
  }

  const serverMod = await import(`${pathToFileURL(serverModulePath).href}?t=${Date.now()}`);
  const renderFn =
    typeof serverMod.renderRoute === 'function'
      ? (url, html) => serverMod.renderRoute(url, html)
      : typeof serverMod.default === 'function'
        ? (url, html) => serverMod.default(url, html)
        : typeof serverMod.angularAppEngine?.handle === 'function'
          ? async (url) => {
              const res = await serverMod.angularAppEngine.handle(
                new Request(`http://localhost${url}`),
              );
              return res ? await res.text() : baseHtml;
            }
          : null;

  if (!renderFn) {
    logger.warn?.(
      `[ngrs] Prerender skipped: "${path.basename(serverModulePath)}" does not export renderRoute(), default(), or angularAppEngine.`,
    );
    return { prerenderedRoutes: [], skipped: true };
  }

  const prerenderedRoutes = [];
  for (const route of routes) {
    const renderedHtml = await renderFn(route, baseHtml);
    if (typeof renderedHtml !== 'string' || renderedHtml.length === 0) continue;

    const cleanRoute = route.replace(/^\/+|\/+$/g, '');
    const destDir = cleanRoute ? path.join(browserOutDir, cleanRoute) : browserOutDir;
    await mkdir(destDir, { recursive: true });
    const destFile = path.join(destDir, 'index.html');
    await writeFile(destFile, renderedHtml, 'utf8');
    prerenderedRoutes.push({ route, file: destFile });
  }

  return { prerenderedRoutes, skipped: false };
}
