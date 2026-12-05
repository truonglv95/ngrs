import assert from 'node:assert/strict';
import http from 'node:http';
import test from 'node:test';
import {
  getFederationHealth,
  getRemoteStatus,
  initFederation,
  loadRemoteModule,
  resetFederationState,
} from '../src/runtime.mjs';

test('fault-tolerant initFederation boots Shell when a remote is offline and supports fallback & recovery', async () => {
  resetFederationState();

  let billingOnline = false;
  const fakeFetch = async (url) => {
    if (String(url).includes('4201')) {
      return {
        ok: true,
        status: 200,
        async json() {
          return {
            name: 'shop',
            shared: [
              {
                packageName: '@angular/core',
                outFileName: 'core-21.js',
                version: '21.0.0',
                singleton: true,
              },
            ],
            exposes: [{ key: './Routes', outFileName: 'routes.mjs' }],
          };
        },
      };
    }
    if (String(url).includes('4202')) {
      if (!billingOnline) {
        return { ok: false, status: 503 };
      }
      return {
        ok: true,
        status: 200,
        async json() {
          return {
            name: 'billing',
            shared: [],
            exposes: [{ key: './Routes', outFileName: 'billing-routes.mjs' }],
          };
        },
      };
    }
    return { ok: false, status: 404 };
  };

  const errorsSeen = [];
  const importMap = await initFederation(
    {
      shop: 'http://localhost:4201/remoteEntry.json',
      billing: 'http://localhost:4202/remoteEntry.json',
    },
    {
      fetchImpl: fakeFetch,
      hostRemoteEntry: null,
      injectImportMap: false,
      onRemoteError(ev) {
        errorsSeen.push(ev.remoteName);
      },
    },
  );

  assert.equal(importMap.imports['@angular/core'], 'http://localhost:4201/core-21.js');
  assert.deepEqual(errorsSeen, ['billing']);

  const health = getFederationHealth();
  assert.deepEqual(health.healthy, ['shop']);
  assert.equal(health.offline.length, 1);
  assert.equal(health.offline[0].remoteName, 'billing');
  assert.equal(getRemoteStatus('billing').status, 'offline');

  // While billing is still offline, `loadRemoteModule` invokes `fallback` cleanly!
  const fallbackMod = await loadRemoteModule({
    remoteName: 'billing',
    exposedModule: './Routes',
    fetchImpl: fakeFetch,
    fallback: () => ({ routes: [{ path: '', data: { degraded: true } }] }),
  });
  assert.equal(fallbackMod.routes[0].data.degraded, true);
});

test('Node.js SSR loadRemoteModule stages HTTP ESM chunks and resolves relative imports without DOM', async () => {
  resetFederationState();

  const server = http.createServer((req, res) => {
    if (req.url === '/remoteEntry.json') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(
        JSON.stringify({
          name: 'catalog',
          shared: [],
          exposes: [{ key: './Catalog', outFileName: 'entry.js' }],
        }),
      );
      return;
    }
    if (req.url === '/entry.js') {
      res.writeHead(200, { 'Content-Type': 'application/javascript' });
      res.end(`import { ITEMS } from './chunk-items.js';\nexport const CATALOG = ITEMS;\n`);
      return;
    }
    if (req.url === '/chunk-items.js') {
      res.writeHead(200, { 'Content-Type': 'application/javascript' });
      res.end(`export const ITEMS = ['book', 'keyboard'];\n`);
      return;
    }
    res.writeHead(404);
    res.end();
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();

  try {
    await initFederation(
      { catalog: `http://127.0.0.1:${port}/remoteEntry.json` },
      { hostRemoteEntry: null, injectImportMap: false },
    );

    const mod = await loadRemoteModule('catalog', './Catalog');
    assert.deepEqual(mod.CATALOG, ['book', 'keyboard']);
  } finally {
    await new Promise((resolve) => server.close(resolve));
    resetFederationState();
  }
});
