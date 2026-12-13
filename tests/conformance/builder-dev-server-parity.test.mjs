import assert from 'node:assert/strict';
import http from 'node:http';
import test from 'node:test';
import {
  hasRealAngular,
  httpGet,
  withAngularWorkspace,
  withDevServer,
} from '../integration/_harness.mjs';

test('conformance/dev-server [options: port, headers, define, allowedHosts, prebundle, watch:false]: enforces allowedHosts, injects dev define constants & headers', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        declare const __DEV_BANNER__: string;
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p>{{ banner }}</p>',
        })
        export class AppComponent {
          banner = __DEV_BANNER__;
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      await withDevServer(
        ws,
        {
          headers: {
            'Cache-Control': 'no-store',
            'X-Frame-Options': 'SAMEORIGIN',
          },
          define: {
            __DEV_BANNER__: '"DEV_DEFINE_ACTIVE"',
          },
          allowedHosts: ['trusted.example.local'],
          prebundle: false,
        },
        async ({ port }) => {
          const origin = `http://127.0.0.1:${port}`;

          // Request with allowed Host header succeeds
          const okRes = await httpGet(`${origin}/`, { Host: 'trusted.example.local' });
          assert.equal(okRes.status, 200);
          assert.equal(okRes.headers['x-frame-options'], 'SAMEORIGIN');

          // Request for transformed component contains `define` replacement
          const cmpRes = await httpGet(`${origin}/src/app/app.component.ts`, {
            Host: 'trusted.example.local',
          });
          assert.equal(cmpRes.status, 200);
          assert.match(cmpRes.body, /DEV_DEFINE_ACTIVE/);

          // Disallowed Host header is rejected (403) by Vite host check
          const blockedRes = await httpGet(`${origin}/`, { Host: 'evil.attacker.invalid' });
          assert.equal(blockedRes.status, 403);
        },
      );
    },
  );
});

test('conformance/dev-server [options/proxy-config CJS/ESM array format & behavior/build-errors recovery]: supports context-array proxy.conf.mjs and recovers cleanly after syntax error fix', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  const apiServer = http.createServer((req, res) => {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ hit: req.url }));
  });
  await new Promise((resolve) => apiServer.listen(0, '127.0.0.1', resolve));
  const apiPort = apiServer.address().port;

  try {
    await withAngularWorkspace(
      {
        'proxy.conf.mjs': `
          export default [
            {
              context: ['/v1', '/v2'],
              target: 'http://127.0.0.1:${apiPort}',
              secure: false,
            },
          ];
        `,
        'src/app/app.component.ts': `
          import { Component } from '@angular/core';
          @Component({
            selector: 'app-root',
            standalone: true,
            template: '<span>HEALTHY_V1</span>',
          })
          export class AppComponent {}
        `,
        'src/main.ts': `
          import { provideZonelessChangeDetection } from '@angular/core';
          import { bootstrapApplication } from '@angular/platform-browser';
          import { AppComponent } from './app/app.component';
          bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
        `,
      },
      async (ws) => {
        await withDevServer(
          ws,
          { proxyConfig: 'proxy.conf.mjs' },
          async ({ port }) => {
            const origin = `http://127.0.0.1:${port}`;

            // 1. Both `/v1` and `/v2` context-array proxy paths forward to backend
            const p1 = JSON.parse((await httpGet(`${origin}/v1/items`)).body);
            const p2 = JSON.parse((await httpGet(`${origin}/v2/orders`)).body);
            assert.equal(p1.hit, '/v1/items');
            assert.equal(p2.hit, '/v2/orders');

            // 2. Introduce a broken template error, then fix it — server stays alive and recovers!
            await ws.writeText(
              'src/app/app.component.ts',
              `
              import { Component } from '@angular/core';
              @Component({
                selector: 'app-root',
                standalone: true,
                template: '@if (true) { <div>BROKEN_UNCLOSED',
              })
              export class AppComponent {}
            `,
            );
            await new Promise((r) => setTimeout(r, 150));

            await ws.writeText(
              'src/app/app.component.ts',
              `
              import { Component } from '@angular/core';
              @Component({
                selector: 'app-root',
                standalone: true,
                template: '<span>RECOVERED_V2</span>',
              })
              export class AppComponent {}
            `,
            );

            let recovered = '';
            for (let i = 0; i < 15; i++) {
              await new Promise((r) => setTimeout(r, 100));
              const res = await httpGet(`${origin}/src/app/app.component.ts?t=${Date.now()}`);
              if (res.body.includes('RECOVERED_V2')) {
                recovered = res.body;
                break;
              }
            }
            assert.match(recovered, /RECOVERED_V2/, 'Expected dev-server to recover after fixing template error');
          },
        );
      },
    );
  } finally {
    await new Promise((resolve) => apiServer.close(resolve));
  }
});

test('conformance/dev-server [vite/server_spec getDevServerConditions]: resolves browser & server package conditions (including custom conditions, empty conditions: [], and neutral SSR platform)', async () => {
  const { getDevServerConditions } = await import('../../packages/build/src/resolve-conditions.mjs');

  assert.deepEqual(getDevServerConditions({ optimization: false }), {
    browser: ['es2015', 'es2020', 'browser', 'module', 'development'],
    server: ['es2015', 'es2020', 'node', 'module', 'development'],
  });
  assert.deepEqual(getDevServerConditions({}), {
    browser: ['es2015', 'es2020', 'browser', 'module', 'production'],
    server: ['es2015', 'es2020', 'node', 'module', 'production'],
  });
  assert.deepEqual(getDevServerConditions({ conditions: ['my-condition'], optimization: false }), {
    browser: ['es2015', 'es2020', 'browser', 'my-condition'],
    server: ['es2015', 'es2020', 'node', 'my-condition'],
  });
  assert.deepEqual(getDevServerConditions({ conditions: [], optimization: false }), {
    browser: ['es2015', 'es2020', 'browser'],
    server: ['es2015', 'es2020', 'node'],
  });
  assert.deepEqual(
    getDevServerConditions({
      optimization: false,
      ssr: { entry: 'src/server.ts', platform: 'neutral' },
    }).server,
    ['es2015', 'es2020', 'module', 'development'],
  );
});
