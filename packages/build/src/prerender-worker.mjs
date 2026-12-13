import fs from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parentPort, workerData } from 'node:worker_threads';
import { generateRedirectStaticPage, resolvePrerenderDestinationFile } from './prerender.mjs';

async function resolveWorkerRenderFn(serverOutDir, baseHtml) {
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
    const serverMod = await import(pathToFileURL(cand).href);
    if (typeof serverMod.renderRoute === 'function') {
      return {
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
        isHttpEngine: true,
        renderResult: (url) => handleEngineRequest(serverMod.angularAppEngine, url),
      };
    }
    if (typeof serverMod.default === 'function' && serverMod.default.length >= 1) {
      return {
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

async function runWorker() {
  const {
    serverOutDir,
    browserOutDir,
    baseHtml,
    format = 'directory',
    indexHtmlFile = 'index.html',
    staticRedirects = {},
  } = workerData;
  const resolved = await resolveWorkerRenderFn(serverOutDir, baseHtml);
  if (!resolved) {
    parentPort.postMessage({ type: 'error', message: 'No SSR render function found in worker.' });
    return;
  }

  parentPort.on('message', async (msg) => {
    if (!msg || msg.type === 'shutdown') {
      process.exit(0);
    }
    if (msg.type === 'batch') {
      try {
        const results = [];
        for (const route of msg.routes) {
          const staticTarget = Object.hasOwn(staticRedirects, route)
            ? staticRedirects[route]
            : undefined;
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
          results.push({
            route,
            file: destFile,
            ...(redirectTo !== undefined ? { redirectTo } : {}),
          });
        }
        parentPort.postMessage({ type: 'done', results });
      } catch (err) {
        parentPort.postMessage({
          type: 'error',
          message: err instanceof Error ? err.stack || err.message : String(err),
        });
      }
    }
  });

  parentPort.postMessage({ type: 'ready' });
}

runWorker().catch((err) => {
  parentPort?.postMessage({
    type: 'error',
    message: err instanceof Error ? err.stack || err.message : String(err),
  });
});
