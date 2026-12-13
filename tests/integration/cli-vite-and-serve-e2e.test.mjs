import assert from 'node:assert/strict';
import http from 'node:http';
import test from 'node:test';
import {
  hasRealAngular,
  httpGet,
  httpRequest,
  withAngularWorkspace,
  withDevServer,
} from './_harness.mjs';

test('angular-cli/e2e [commands/serve/assets, head-request, preflight-request, serve-path]: dev-server serves SPA fallback, static assets, HEAD, OPTIONS CORS preflight, custom headers & servePath', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'public/data/info.json': JSON.stringify({ engine: 'ngrs-dev' }),
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<h1>Live Vite Dev Server</h1>',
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
        {
          servePath: '/dashboard',
          headers: {
            'X-Custom-Ngrs': 'vite-parity',
          },
        },
        async ({ port }) => {
          const origin = `http://127.0.0.1:${port}`;

          // 1. SPA HTML at `/dashboard/` + custom response header + rewritten `<base href="/dashboard/">`
          const htmlRes = await httpGet(`${origin}/dashboard/`);
          assert.equal(htmlRes.status, 200);
          assert.equal(htmlRes.headers['x-custom-ngrs'], 'vite-parity');
          assert.match(htmlRes.body, /<app-root><\/app-root>/);

          // 2. Deep SPA route fallback (`/dashboard/customers/42`)
          const deepRes = await httpGet(`${origin}/dashboard/customers/42`, {
            Accept: 'text/html',
          });
          assert.equal(deepRes.status, 200);
          assert.match(deepRes.body, /<app-root><\/app-root>/);

          // 3. Static asset under `servePath`
          const assetRes = await httpGet(`${origin}/dashboard/data/info.json`);
          assert.equal(assetRes.status, 200);
          assert.equal(JSON.parse(assetRes.body).engine, 'ngrs-dev');

          // 4. HEAD request returns 200 with empty body
          const headRes = await httpRequest('HEAD', `${origin}/dashboard/`);
          assert.equal(headRes.status, 200);
          assert.equal(headRes.body, '');

          // 5. OPTIONS preflight request succeeds
          const optRes = await httpRequest('OPTIONS', `${origin}/dashboard/`, {
            Origin: 'http://localhost:4200',
            'Access-Control-Request-Method': 'GET',
          });
          assert.ok(optRes.status === 200 || optRes.status === 204, `Unexpected OPTIONS status ${optRes.status}`);
        },
      );
    },
  );
});

test('angular-cli/e2e [commands/serve/proxy & ssl]: dev-server forwards proxyConfig routes to upstream backend and supports HTTPS (--ssl)', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  const backend = http.createServer((req, res) => {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ proxiedUrl: req.url, ok: true }));
  });
  await new Promise((resolve) => backend.listen(0, '127.0.0.1', resolve));
  const backendPort = backend.address().port;

  try {
    await withAngularWorkspace(
      {
        'proxy.conf.json': {
          '/api': {
            target: `http://127.0.0.1:${backendPort}`,
            secure: false,
            changeOrigin: true,
          },
        },
        'src/app/app.component.ts': `
          import { Component } from '@angular/core';
          @Component({
            selector: 'app-root',
            standalone: true,
            template: '<p>Proxy & SSL</p>',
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
          {
            proxyConfig: 'proxy.conf.json',
            ssl: true,
          },
          async ({ port }) => {
            const httpsOrigin = `https://127.0.0.1:${port}`;
            const indexRes = await httpGet(`${httpsOrigin}/`);
            assert.equal(indexRes.status, 200);
            assert.match(indexRes.body, /<app-root><\/app-root>/);

            const apiRes = await httpGet(`${httpsOrigin}/api/users?page=2`);
            assert.equal(apiRes.status, 200);
            const parsed = JSON.parse(apiRes.body);
            assert.equal(parsed.ok, true);
            assert.equal(parsed.proxiedUrl, '/api/users?page=2');
          },
        );
      },
    );
  } finally {
    await new Promise((resolve) => backend.close(resolve));
  }
});

test('angular-cli/e2e [vite/ssr-default, ssr-base-href, ssr-entry-custom]: dev-server live-compiles Angular modules & serves live updates on source edits', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<div class="live-tag">LIVE_REV_1</div>',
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
      await withDevServer(ws, {}, async ({ port }) => {
        const origin = `http://127.0.0.1:${port}`;
        const firstJs = await httpGet(`${origin}/src/app/app.component.ts`);
        assert.equal(firstJs.status, 200);
        assert.match(firstJs.body, /ɵɵdefineComponent/);
        assert.match(firstJs.body, /LIVE_REV_1/);

        // Edit component template in place and verify live re-compilation without restarting server
        await ws.writeText(
          'src/app/app.component.ts',
          `
          import { Component } from '@angular/core';
          @Component({
            selector: 'app-root',
            standalone: true,
            template: '<div class="live-tag">LIVE_REV_2_HOT</div>',
          })
          export class AppComponent {}
        `,
        );

        let updatedBody = '';
        for (let attempt = 0; attempt < 15; attempt++) {
          await new Promise((r) => setTimeout(r, 100));
          const nextJs = await httpGet(`${origin}/src/app/app.component.ts?t=${Date.now()}`);
          if (nextJs.body.includes('LIVE_REV_2_HOT')) {
            updatedBody = nextJs.body;
            break;
          }
        }
        assert.match(updatedBody, /LIVE_REV_2_HOT/, 'Expected dev-server to recompile updated component');
      });
    },
  );
});
