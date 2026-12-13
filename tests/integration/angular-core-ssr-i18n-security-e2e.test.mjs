import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  withAngularWorkspace,
} from './_harness.mjs';

function evalServerRenderScript(serverDir, entryFile = 'main.server.mjs') {
  const entryUrl = pathToFileURL(path.join(serverDir, entryFile)).href;
  const code = `
    const mod = await import(${JSON.stringify(entryUrl)});
    const renderFn = mod.default || mod.render;
    const html = typeof renderFn === 'function' ? await renderFn() : '';
    process.stdout.write('__SSR_HTML__' + html + '__END_SSR_HTML__');
  `;
  const res = spawnSync(process.execPath, ['--input-type=module', '-e', code], {
    cwd: serverDir,
    encoding: 'utf8',
    timeout: 20000,
  });
  const m = /__SSR_HTML__([\s\S]*?)__END_SSR_HTML__/.exec(res.stdout || '');
  if (!m) {
    throw new Error(`SSR evaluation failed (status=${res.status}):\n${res.stdout}\n${res.stderr}`);
  }
  return m[1];
}

test('angular/integration [platform-server]: Standalone renderApplication & NgModule renderModule serialize DOM and component styles', async (t) => {
  if (!hasRealAngular('@angular/platform-server')) {
    return t.skip('benchmarks/node_modules/@angular/platform-server not installed');
  }

  // 1. Standalone renderApplication
  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          styles: [':host { border-top: 3px solid #dd0031; }'],
          template: '<main class="ssr-standalone">Hello from Standalone Platform Server!</main>',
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
        import { renderApplication } from '@angular/platform-server';
        import { AppComponent } from './app/app.component';

        export async function render() {
          return renderApplication(
            (context) => bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] }, context),
            { document: '<!doctype html><html><head></head><body><app-root></app-root></body></html>' },
          );
        }
        export default render;
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        ssr: true,
        prerender: false,
      },
    },
    async (ws) => {
      const { result, serverDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const serverFiles = await ws.listFiles('dist/app/server');
      const serverEntry = serverFiles.find((f) => /^main\.server\.(?:mjs|js)$/.test(f));
      assert.ok(serverEntry, `Expected main.server.mjs in ${JSON.stringify(serverFiles)}`);

      const html = evalServerRenderScript(serverDir, serverEntry);
      assert.match(html, /Hello from Standalone Platform Server!/);
      assert.match(html, /#dd0031/);
    },
  );

  // 2. NgModule renderModule
  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: false,
          template: '<div class="ssr-ngmodule">NgModule SSR Output</div>',
        })
        export class AppComponent {}
      `,
      'src/app/app.module.ts': `
        import { NgModule, provideZonelessChangeDetection } from '@angular/core';
        import { BrowserModule } from '@angular/platform-browser';
        import { AppComponent } from './app.component';
        @NgModule({
          declarations: [AppComponent],
          imports: [BrowserModule],
          providers: [provideZonelessChangeDetection()],
          bootstrap: [AppComponent],
        })
        export class AppModule {}
      `,
      'src/app/app.server.module.ts': `
        import { NgModule } from '@angular/core';
        import { ServerModule } from '@angular/platform-server';
        import { AppModule } from './app.module';
        import { AppComponent } from './app.component';
        @NgModule({
          imports: [AppModule, ServerModule],
          bootstrap: [AppComponent],
        })
        export class AppServerModule {}
      `,
      'src/main.ts': `
        import { platformBrowser } from '@angular/platform-browser';
        import { AppModule } from './app/app.module';
        platformBrowser().bootstrapModule(AppModule);
      `,
      'src/main.server.ts': `
        import { renderModule } from '@angular/platform-server';
        import { AppServerModule } from './app/app.server.module';
        export default function render() {
          return renderModule(AppServerModule, {
            document: '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
          });
        }
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        ssr: true,
        prerender: false,
      },
    },
    async (ws) => {
      const { result, serverDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const serverFiles = await ws.listFiles('dist/app/server');
      const serverEntry = serverFiles.find((f) => /^main\.server\.(?:mjs|js)$/.test(f));
      const html = evalServerRenderScript(serverDir, serverEntry);
      assert.match(html, /NgModule SSR Output/);
    },
  );
});

test('angular/integration [platform-server-hydration & platform-server-zoneless]: provideClientHydration(withEventReplay()), TransferState & zoneless SSR', async (t) => {
  if (!hasRealAngular('@angular/platform-server')) {
    return t.skip('benchmarks/node_modules/@angular/platform-server not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component, inject, makeStateKey, signal, TransferState } from '@angular/core';
        const DATA_KEY = makeStateKey<string>('hydration-banner');

        @Component({
          selector: 'app-root',
          standalone: true,
          template: \`
            <section id="hydrated">
              <h2>{{ banner() }}</h2>
              <button id="inc" (click)="clicks.set(clicks() + 1)">Clicks: {{ clicks() }}</button>
            </section>
          \`,
        })
        export class AppComponent {
          banner = signal('Zoneless Hydration Ready');
          clicks = signal(0);
          constructor() {
            const ts = inject(TransferState);
            ts.set(DATA_KEY, this.banner());
          }
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication, provideClientHydration, withEventReplay } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, {
          providers: [
            provideZonelessChangeDetection(),
            provideClientHydration(withEventReplay()),
          ],
        });
      `,
      'src/main.server.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication, provideClientHydration, withEventReplay } from '@angular/platform-browser';
        import { provideServerRendering, renderApplication } from '@angular/platform-server';
        import { AppComponent } from './app/app.component';

        export default function render() {
          return renderApplication(
            (context) =>
              bootstrapApplication(
                AppComponent,
                {
                  providers: [
                    provideZonelessChangeDetection(),
                    provideServerRendering(),
                    provideClientHydration(withEventReplay()),
                  ],
                },
                context,
              ),
            { document: '<!doctype html><html><head></head><body><app-root></app-root></body></html>' },
          );
        }
      `,
    },
    {
      buildOptions: {
        server: 'src/main.server.ts',
        ssr: true,
        prerender: false,
      },
    },
    async (ws) => {
      const { result, serverDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const serverFiles = await ws.listFiles('dist/app/server');
      const serverEntry = serverFiles.find((f) => /^main\.server\.(?:mjs|js)$/.test(f));
      const html = evalServerRenderScript(serverDir, serverEntry);

      assert.match(html, /Zoneless Hydration Ready/);
      // Verify Angular hydration & TransferState serialization markers
      assert.match(html, /ng-server-context=/);
      assert.match(html, /ngh=/);
      assert.match(html, /hydration-banner/);
    },
  );
});

test('angular/integration [cli-hello-world-ivy-i18n & ng-add-localize]: multi-locale i18n build translates template attributes, interpolations & $localize runtime strings', async (t) => {
  if (!hasRealAngular('@angular/localize')) {
    return t.skip('benchmarks/node_modules/@angular/localize not installed');
  }

  await withAngularWorkspace(
    {
      'src/locales/messages.fr.json': {
        locale: 'fr',
        translations: {
          greetingTitle: 'Bonjour le monde!',
          codeBanner: 'Propulsé par {$PH}',
        },
      },
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: \`
            <h1 i18n="@@greetingTitle">Hello world!</h1>
            <p class="runtime-msg">{{ banner }}</p>
          \`,
        })
        export class AppComponent {
          engine = 'ngrs';
          banner = $localize\`:@@codeBanner:Powered by \${this.engine}:PH:\`;
        }
      `,
      'src/main.ts': `
        import '@angular/localize/init';
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    {
      i18n: {
        sourceLocale: 'en-US',
        locales: {
          fr: 'src/locales/messages.fr.json',
        },
      },
      buildOptions: {
        localize: ['en-US', 'fr'],
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const enDom = bootBrowserBundleInHappyDom(path.join(browserDir, 'en-US'));
      assert.deepEqual(enDom.errors, []);
      assert.match(enDom.text, /Hello world!/);
      assert.match(enDom.text, /Powered by ngrs/);

      const frDom = bootBrowserBundleInHappyDom(path.join(browserDir, 'fr'));
      assert.deepEqual(frDom.errors, []);
      assert.match(frDom.text, /Bonjour le monde!/);
      assert.match(frDom.text, /Propulsé par ngrs/);
    },
  );
});

test('angular/integration [trusted-types]: DomSanitizer SafeHtml, SafeResourceUrl, sanitized [innerHTML] & [outerHTML] with Trusted Types policy', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { DomSanitizer, SafeHtml, SafeResourceUrl } from '@angular/platform-browser';

        @Component({
          selector: 'app-root',
          standalone: true,
          template: \`
            <h1>{{ title }} app is running!</h1>
            <div id="bound-html" [innerHTML]="html"></div>
            <div id="bound-safehtml" [innerHTML]="safeHtml"></div>
            <div id="outerhtml"><span [outerHTML]="replace">Hello from first outerHTML</span></div>
            <object id="trusted-types-object" [data]="safeResourceUrl"></object>
          \`,
        })
        export class AppComponent {
          title = 'trusted-types';
          html = '<span>Hello from bound HTML</span><iframe id="unsafe-iframe"></iframe>';
          replace = '<span>Hello from second outerHTML</span>';
          safeHtml: SafeHtml;
          safeResourceUrl: SafeResourceUrl;

          constructor(sanitizer: DomSanitizer) {
            this.safeHtml = sanitizer.bypassSecurityTrustHtml(
              '<span>Hello from bound SafeHtml</span><iframe id="safe-iframe"></iframe>',
            );
            this.safeResourceUrl = sanitizer.bypassSecurityTrustResourceUrl(
              'data:text/html,<body><h1>Hello from object</h1></body>',
            );
          }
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
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const dom = bootBrowserBundleInHappyDom(browserDir, {
        preBootScript: `
          const policies = [];
          globalThis.trustedTypes = win.trustedTypes = {
            createPolicy(name, rules) {
              policies.push(name);
              return {
                createHTML: (s) => (rules.createHTML ? rules.createHTML(s) : s),
                createScript: (s) => (rules.createScript ? rules.createScript(s) : s),
                createScriptURL: (s) => (rules.createScriptURL ? rules.createScriptURL(s) : s),
              };
            },
          };
          globalThis.__ttPolicies = policies;
        `,
        postBootScript: `
          customData = {
            policies: globalThis.__ttPolicies,
            unsafeIframePresent: Boolean(win.document.querySelector('#unsafe-iframe')),
            safeIframePresent: Boolean(win.document.querySelector('#safe-iframe')),
            outerText: win.document.querySelector('#outerhtml')?.textContent?.trim(),
          };
        `,
      });

      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /trusted-types app is running!/);
      assert.match(dom.text, /Hello from bound HTML/);
      assert.match(dom.text, /Hello from bound SafeHtml/);
      assert.equal(dom.customData?.unsafeIframePresent, false, 'Expected sanitizer to strip unsafe iframe');
      assert.equal(dom.customData?.safeIframePresent, true, 'Expected SafeHtml iframe to be preserved');
      assert.equal(dom.customData?.outerText, 'Hello from second outerHTML');
      assert.ok(
        dom.customData?.policies?.some((p) => String(p).startsWith('angular')),
        `Expected Angular Trusted Types policy registration, got: ${JSON.stringify(dom.customData?.policies)}`,
      );
    },
  );
});

test('angular/integration [service-worker-schema]: serviceWorker build validates ngsw-config.json and emits compliant ngsw.json + worker scripts', async (t) => {
  if (!hasRealAngular('@angular/service-worker')) {
    return t.skip('benchmarks/node_modules/@angular/service-worker not installed');
  }

  await withAngularWorkspace(
    {
      'ngsw-config.json': {
        $schema: './node_modules/@angular/service-worker/config/schema.json',
        index: '/index.html',
        assetGroups: [
          {
            name: 'app',
            installMode: 'prefetch',
            resources: {
              files: ['/favicon.ico', '/index.html', '/*.css', '/*.js'],
            },
          },
        ],
        dataGroups: [
          {
            name: 'api-fresh',
            urls: ['/api/**'],
            cacheConfig: {
              strategy: 'freshness',
              maxSize: 50,
              maxAge: '1h',
              timeout: '5s',
            },
          },
        ],
      },
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p>PWA Ready</p>',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideServiceWorker } from '@angular/service-worker';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, {
          providers: [
            provideZonelessChangeDetection(),
            provideServiceWorker('ngsw-worker.js', { enabled: true }),
          ],
        });
      `,
    },
    {
      buildOptions: {
        serviceWorker: 'ngsw-config.json',
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const ngswJson = JSON.parse(await fs.readFile(path.join(browserDir, 'ngsw.json'), 'utf8'));
      assert.equal(ngswJson.configVersion, 1);
      assert.equal(ngswJson.index, '/index.html');
      assert.ok(ngswJson.hashTable['/index.html'], 'Expected SHA-1 hash for /index.html');
      assert.ok(ngswJson.hashTable['/main.js'], 'Expected SHA-1 hash for /main.js');
      assert.equal(ngswJson.assetGroups?.[0]?.name, 'app');
      assert.equal(ngswJson.dataGroups?.[0]?.name, 'api-fresh');
      assert.ok(ws.exists('dist/app/browser/ngsw-worker.js'), 'Expected ngsw-worker.js copied from @angular/service-worker');
    },
  );
});
