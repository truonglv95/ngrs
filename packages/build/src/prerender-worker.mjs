import fs from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parentPort, workerData } from 'node:worker_threads';

async function resolveWorkerRenderFn(serverOutDir, baseHtml) {
  const serverCandidates = [
    path.join(serverOutDir, 'server.mjs'),
    path.join(serverOutDir, 'main.server.mjs'),
    path.join(serverOutDir, 'main.mjs'),
    path.join(serverOutDir, 'server.js'),
  ];
  for (const cand of serverCandidates) {
    if (!fs.existsSync(cand)) continue;
    const serverMod = await import(pathToFileURL(cand).href);
    if (typeof serverMod.renderRoute === 'function') {
      return (url, html) => serverMod.renderRoute(url, html);
    }
    if (typeof serverMod.angularAppEngine?.handle === 'function') {
      return async (url) => {
        const res = await serverMod.angularAppEngine.handle(new Request(`http://localhost${url}`));
        return res ? await res.text() : baseHtml;
      };
    }
    if (typeof serverMod.default === 'function' && serverMod.default.length >= 1) {
      return (url, html) => serverMod.default(url, html);
    }
  }
  return null;
}

async function runWorker() {
  const { serverOutDir, browserOutDir, baseHtml } = workerData;
  const render = await resolveWorkerRenderFn(serverOutDir, baseHtml);
  if (!render) {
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
          const renderedHtml = await render(route, baseHtml);
          if (typeof renderedHtml !== 'string' || renderedHtml.length === 0) continue;
          const cleanRoute = route.replace(/^\/+|\/+$/g, '');
          const destDir = cleanRoute ? path.join(browserOutDir, cleanRoute) : browserOutDir;
          await mkdir(destDir, { recursive: true });
          const destFile = path.join(destDir, 'index.html');
          await writeFile(destFile, renderedHtml, 'utf8');
          results.push({ route, file: destFile });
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
