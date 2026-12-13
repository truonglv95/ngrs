import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import {
  hasRealAngular,
  runBuild,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [build/prerender/discover-routes-standalone & routesFile]: discovers static Angular routes, reads routesFile, skips parameterized routes & emits per-route index.html', async (t) => {
  if (!hasRealAngular('@angular/platform-server', '@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/platform-server not installed');
  }

  await withAngularWorkspace(
    {
      'prerender-routes.txt': '/docs/getting-started\n/docs/faq\n',
      'src/app/app.routes.ts': `
        import { Component } from '@angular/core';
        import { Routes } from '@angular/router';

        @Component({ selector: 'app-home', standalone: true, template: '<h2>SSG Home Page</h2>' })
        export class HomeComponent {}

        @Component({ selector: 'app-about', standalone: true, template: '<h2>SSG About Team</h2>' })
        export class AboutComponent {}

        @Component({ selector: 'app-doc', standalone: true, template: '<h2>SSG Doc Entry</h2>' })
        export class DocComponent {}

        export const routes: Routes = [
          { path: '', component: HomeComponent },
          { path: 'about', component: AboutComponent },
          { path: 'docs/:slug', component: DocComponent },
        ];
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { RouterOutlet } from '@angular/router';
        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [RouterOutlet],
          template: '<header>Brand</header><router-outlet />',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        import { routes } from './app/app.routes';
        bootstrapApplication(AppComponent, {
          providers: [provideZonelessChangeDetection(), provideRouter(routes)],
        });
      `,
      'src/main.server.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideServerRendering, renderApplication } from '@angular/platform-server';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        import { routes } from './app/app.routes';

        export async function renderRoute(url: string, document: string) {
          return renderApplication(
            (context) =>
              bootstrapApplication(
                AppComponent,
                {
                  providers: [
                    provideZonelessChangeDetection(),
                    provideServerRendering(),
                    provideRouter(routes),
                  ],
                },
                context,
              ),
            { url, document },
          );
        }
        export default renderRoute;
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        prerender: {
          discoverRoutes: true,
          routesFile: 'prerender-routes.txt',
        },
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const homeHtml = await fs.readFile(path.join(browserDir, 'index.html'), 'utf8');
      const aboutHtml = await fs.readFile(path.join(browserDir, 'about/index.html'), 'utf8');
      const docStartedHtml = await fs.readFile(
        path.join(browserDir, 'docs/getting-started/index.html'),
        'utf8',
      );
      const docFaqHtml = await fs.readFile(path.join(browserDir, 'docs/faq/index.html'), 'utf8');

      assert.match(homeHtml, /SSG Home Page/);
      assert.match(aboutHtml, /SSG About Team/);
      assert.match(docStartedHtml, /SSG Doc Entry/);
      assert.match(docFaqHtml, /SSG Doc Entry/);
      assert.ok(!ws.exists('dist/app/browser/docs/:slug/index.html'), 'Unexpanded :slug route must not be emitted');
    },
  );
});

test('angular-cli/e2e [build/server-rendering/*]: outputMode "server" & "static", externalDependencies, modulepreload links, and localized SSR manifests', async (t) => {
  if (!hasRealAngular('@angular/platform-server', '@angular/ssr', '@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/ssr not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<article id="ssr-mode">Server Output Mode OK</article>',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
      'src/main.server.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideServerRendering, renderApplication } from '@angular/platform-server';
        import { AppComponent } from './app/app.component';

        export async function renderRoute(url: string, document: string) {
          return renderApplication(
            (ctx) =>
              bootstrapApplication(
                AppComponent,
                { providers: [provideZonelessChangeDetection(), provideServerRendering()] },
                ctx,
              ),
            { url, document },
          );
        }
        export default renderRoute;
      `,
      'src/server.ts': `
        import renderRoute from './main.server';
        export async function reqHandler(url = '/') {
          return renderRoute(url, '<!doctype html><html><head></head><body><app-root></app-root></body></html>');
        }
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        ssr: { entry: 'src/server.ts' },
        outputMode: 'server',
        externalDependencies: ['node:sqlite'],
      },
    },
    async (ws) => {
      const { result, serverDir, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const serverFiles = await ws.listFiles('dist/app/server');
      assert.ok(serverFiles.includes('angular-app-manifest.mjs'), 'Expected angular-app-manifest.mjs');
      assert.ok(serverFiles.includes('angular-app-engine-manifest.mjs'), 'Expected angular-app-engine-manifest.mjs');
      assert.ok(serverFiles.includes('index.server.html'), 'Expected index.server.html');
      assert.ok(ws.exists('dist/app/browser/index.csr.html'), 'Expected index.csr.html');

      const srvHtml = await fs.readFile(path.join(serverDir, 'index.server.html'), 'utf8');
      assert.match(srvHtml, /ng-server-context="ssr"/);

      // Verify `outputMode: "static"` prerenders index.html cleanly
      const staticRes = await runBuild(ws, {
        outputMode: 'static',
        prerender: true,
      });
      assert.equal(staticRes.result?.success, true);
      const staticIndex = await fs.readFile(path.join(browserDir, 'index.html'), 'utf8');
      assert.match(staticIndex, /Server Output Mode OK/);
    },
  );
});

test('angular-cli/e2e [build/app-shell/app-shell-with-service-worker]: renders App Shell route into root index.html and hashes shell HTML in ngsw.json', async (t) => {
  if (!hasRealAngular('@angular/platform-server', '@angular/router', '@angular/service-worker')) {
    return t.skip('benchmarks/node_modules/@angular/service-worker not installed');
  }

  await withAngularWorkspace(
    {
      'ngsw-config.json': {
        index: '/index.html',
        assetGroups: [
          {
            name: 'shell',
            installMode: 'prefetch',
            resources: { files: ['/index.html', '/*.js', '/*.css'] },
          },
        ],
      },
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { RouterOutlet } from '@angular/router';
        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [RouterOutlet],
          template: '<nav>TopBar</nav><router-outlet />',
        })
        export class AppComponent {}
      `,
      'src/app/shell.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-shell-view',
          standalone: true,
          template: '<div class="app-shell-skeleton">Loading Application Shell...</div>',
        })
        export class AppShellComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        import { AppShellComponent } from './app/shell.component';
        bootstrapApplication(AppComponent, {
          providers: [
            provideZonelessChangeDetection(),
            provideRouter([{ path: 'shell', component: AppShellComponent }]),
          ],
        });
      `,
      'src/main.server.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideServerRendering, renderApplication } from '@angular/platform-server';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        import { AppShellComponent } from './app/shell.component';

        export default function renderRoute(url: string, document: string) {
          return renderApplication(
            (ctx) =>
              bootstrapApplication(
                AppComponent,
                {
                  providers: [
                    provideZonelessChangeDetection(),
                    provideServerRendering(),
                    provideRouter([{ path: 'shell', component: AppShellComponent }]),
                  ],
                },
                ctx,
              ),
            { url, document },
          );
        }
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        appShell: true,
        serviceWorker: 'ngsw-config.json',
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const shellIndex = await fs.readFile(path.join(browserDir, 'index.html'), 'utf8');
      assert.match(shellIndex, /Loading Application Shell\.\.\./);

      const ngsw = JSON.parse(await fs.readFile(path.join(browserDir, 'ngsw.json'), 'utf8'));
      assert.ok(ngsw.hashTable['/index.html'], 'Expected App Shell /index.html hash in ngsw.json');
    },
  );
});

test('angular-cli/e2e [build/server-rendering/prerendered-routes-redirects]: records redirect targets in prerendered-routes.json and emits meta-refresh redirect pages (including format: "file")', async (t) => {
  if (!hasRealAngular('@angular/platform-server', '@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/platform-server not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { RouterOutlet } from '@angular/router';
        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [RouterOutlet],
          template: '<router-outlet />',
        })
        export class AppComponent {}
      `,
      'src/app/pages.ts': `
        import { Component } from '@angular/core';
        @Component({ selector: 'app-home', standalone: true, template: '<p>home works!</p>' })
        export class HomeComponent {}
        @Component({ selector: 'app-foo', standalone: true, template: '<p>foo works!</p>' })
        export class FooComponent {}
        @Component({ selector: 'app-bar', standalone: true, template: '<p>foo-bar works!</p>' })
        export class BarComponent {}
      `,
      'src/app/app.routes.ts': `
        import { Routes } from '@angular/router';
        import { HomeComponent, FooComponent, BarComponent } from './pages';
        export const routes: Routes = [
          { path: '', component: HomeComponent },
          { path: 'foo', component: FooComponent },
          { path: 'foo/bar', component: BarComponent },
          { path: 'old-foo', redirectTo: 'foo' },
        ];
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        import { routes } from './app/app.routes';
        bootstrapApplication(AppComponent, {
          providers: [provideZonelessChangeDetection(), provideRouter(routes)],
        });
      `,
      'src/main.server.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideServerRendering, renderApplication } from '@angular/platform-server';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';
        import { routes } from './app/app.routes';

        export const angularAppEngine = {
          async handle(request: Request): Promise<Response> {
            const { pathname } = new URL(request.url);
            if (pathname === '/old-foo') {
              return new Response(null, { status: 302, headers: { Location: '/foo' } });
            }
            if (pathname === '/guarded-foo') {
              return new Response(null, { status: 302, headers: { Location: '/foo?via=guard' } });
            }
            const html = await renderApplication(
              (ctx) =>
                bootstrapApplication(
                  AppComponent,
                  {
                    providers: [
                      provideZonelessChangeDetection(),
                      provideServerRendering(),
                      provideRouter(routes),
                    ],
                  },
                  ctx,
                ),
              {
                url: pathname,
                document: '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
              },
            );
            return new Response(html, { status: 200, headers: { 'Content-Type': 'text/html' } });
          },
        };
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        outputMode: 'static',
        prerender: {
          format: 'file',
          routes: ['/guarded-foo'],
        },
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      const outBaseDir = path.dirname(browserDir);
      assert.equal(result?.success, true);

      assert.match(await fs.readFile(path.join(browserDir, 'index.html'), 'utf8'), /home works!/);
      assert.match(await fs.readFile(path.join(browserDir, 'foo.html'), 'utf8'), /foo works!/);
      assert.match(await fs.readFile(path.join(browserDir, 'foo', 'bar.html'), 'utf8'), /foo-bar works!/);
      assert.equal(ws.exists('dist/app/browser/foo/index.html'), false);

      const oldFooHtml = await fs.readFile(path.join(browserDir, 'old-foo.html'), 'utf8');
      assert.match(oldFooHtml, /<meta http-equiv="refresh" content="0; url=\/foo">/);

      const guardedFooHtml = await fs.readFile(path.join(browserDir, 'guarded-foo.html'), 'utf8');
      assert.match(guardedFooHtml, /<meta http-equiv="refresh" content="0; url=\/foo\?via=guard">/);

      const { routes } = JSON.parse(
        await fs.readFile(path.join(outBaseDir, 'prerendered-routes.json'), 'utf8'),
      );
      assert.deepEqual(routes['/'], {});
      assert.deepEqual(routes['/foo'], {});
      assert.deepEqual(routes['/foo/bar'], {});
      assert.deepEqual(routes['/old-foo'], { redirectTo: '/foo' });
      assert.deepEqual(routes['/guarded-foo'], { redirectTo: '/foo?via=guard' });
    },
  );
});
