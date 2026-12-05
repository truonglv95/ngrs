import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const HASHED_ASSET_RE = /-[0-9a-zA-Z]{8,}\.[a-z0-9]+$/;

/**
 * Creates a zero-copy Web Standard `fetch(req)` handler for `Bun.serve()`, serving browser
 * static assets via `Bun.file()` (`sendfile`) and delegating dynamic routes directly to
 * Angular's `AngularAppEngine` (`Request -> Promise<Response>`) or `renderRoute(url, html)`.
 */
export async function createBunSsrFetchHandler({
  browserDistDir,
  serverEntryPath,
  indexHtmlFile = 'index.html',
  immutableCacheMaxAge = 31536000,
}) {
  const absBrowserDir = path.resolve(browserDistDir);
  const absServerEntry = path.resolve(serverEntryPath);
  const serverMod = await import(pathToFileURL(absServerEntry).href);

  const fallbackHtmlPath = fs.existsSync(path.join(absBrowserDir, 'index.csr.html'))
    ? path.join(absBrowserDir, 'index.csr.html')
    : path.join(absBrowserDir, indexHtmlFile);
  const baseHtml = fs.existsSync(fallbackHtmlPath)
    ? fs.readFileSync(fallbackHtmlPath, 'utf8')
    : '';

  return async function handleRequest(req) {
    const url = new URL(req.url);
    const cleanPath = decodeURIComponent(url.pathname);

    // 1. Zero-copy static file delivery (`Bun.file`) when pathname maps to an emitted browser asset
    if (cleanPath !== '/' && !cleanPath.endsWith('/')) {
      const candidatePath = path.resolve(absBrowserDir, `.${cleanPath}`);
      if (candidatePath.startsWith(absBrowserDir + path.sep)) {
        const bunFile = globalThis.Bun.file(candidatePath);
        if (await bunFile.exists()) {
          const isImmutable = HASHED_ASSET_RE.test(path.basename(candidatePath));
          return new Response(bunFile, {
            headers: {
              'Cache-Control': isImmutable
                ? `public, max-age=${immutableCacheMaxAge}, immutable`
                : 'public, max-age=0, must-revalidate',
            },
          });
        }
      }
    }

    // Check pre-rendered static `<route>/index.html` if present
    const prerenderIndex = path.resolve(
      absBrowserDir,
      `.${cleanPath.replace(/\/+$/, '')}/index.html`,
    );
    if (
      cleanPath !== '/' &&
      prerenderIndex.startsWith(absBrowserDir + path.sep) &&
      (await globalThis.Bun.file(prerenderIndex).exists())
    ) {
      return new Response(globalThis.Bun.file(prerenderIndex), {
        headers: { 'Content-Type': 'text/html; charset=utf-8' },
      });
    }

    // 2. Native Web `Request` pass-through to `AngularAppEngine` (zero Express/IncomingMessage overhead!)
    if (typeof serverMod.angularAppEngine?.handle === 'function') {
      const res = await serverMod.angularAppEngine.handle(req);
      if (res) return res;
    }

    // 3. Function-based `renderRoute(pathname, baseHtml)` / `default(pathname, baseHtml)`
    const renderFn =
      typeof serverMod.renderRoute === 'function'
        ? serverMod.renderRoute
        : typeof serverMod.default === 'function'
          ? serverMod.default
          : null;

    if (renderFn) {
      const html = await renderFn(url.pathname + url.search, baseHtml);
      if (typeof html === 'string') {
        return new Response(html, {
          headers: { 'Content-Type': 'text/html; charset=utf-8' },
        });
      }
    }

    return new Response(baseHtml || 'Not Found', {
      status: baseHtml ? 200 : 404,
      headers: { 'Content-Type': 'text/html; charset=utf-8' },
    });
  };
}

/**
 * Starts a high-throughput `Bun.serve()` HTTP server for an Angular SSR production build.
 */
export async function serveAngularSsrWithBun(options = {}) {
  if (typeof globalThis.Bun?.serve !== 'function') {
    throw new Error('[@ngrs/bun/ssr] serveAngularSsrWithBun() requires the Bun runtime.');
  }
  const distRoot = path.resolve(options.distDir || 'dist');
  const browserDistDir = options.browserDistDir || path.join(distRoot, 'browser');
  const serverEntryPath = options.serverEntryPath || path.join(distRoot, 'server', 'server.mjs');
  const fetchHandler = await createBunSsrFetchHandler({
    browserDistDir,
    serverEntryPath,
    indexHtmlFile: options.indexHtmlFile,
  });

  return globalThis.Bun.serve({
    port: options.port ?? Number(process.env.PORT ?? 4000),
    hostname: options.hostname || '0.0.0.0',
    fetch: fetchHandler,
  });
}
