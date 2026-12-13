import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  withAngularWorkspace,
} from './_harness.mjs';

const require = createRequire(import.meta.url);

test('angular/integration [cli-hello-world & standalone-bootstrap]: NgModule + Standalone zoneless bootstrap & root injectable rendering', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  // 1. Standalone zoneless bootstrap (`integration/standalone-bootstrap`)
  await withAngularWorkspace(
    {
      'src/app/greeting.service.ts': `
        import { Injectable } from '@angular/core';
        @Injectable({ providedIn: 'root' })
        export class GreetingService {
          message() { return 'Hello Standalone World!'; }
        }
      `,
      'src/app/app.component.ts': `
        import { Component, inject } from '@angular/core';
        import { GreetingService } from './greeting.service';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<h1 id="headline">{{ svc.message() }}</h1>',
        })
        export class AppComponent {
          svc = inject(GreetingService);
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, {
          providers: [provideZonelessChangeDetection()],
        }).catch((err) => console.error(err));
      `,
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Hello Standalone World!/);
    },
  );

  // 2. Classic NgModule bootstrap (`integration/cli-hello-world`)
  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: false,
          template: '<p class="ngmod-msg">{{ title }} app is running!</p>',
        })
        export class AppComponent {
          title = 'cli-hello-world';
        }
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
      'src/main.ts': `
        import { platformBrowser } from '@angular/platform-browser';
        import { AppModule } from './app/app.module';
        platformBrowser().bootstrapModule(AppModule).catch((err) => console.error(err));
      `,
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /cli-hello-world app is running!/);
    },
  );
});

test('angular/integration [cli-hello-world-lazy]: lazy loadComponent & loadChildren code-splitting + production ngDevMode elision', async (t) => {
  if (!hasRealAngular('@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/router not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/lazy-feature/lazy.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-lazy',
          standalone: true,
          template: '<section id="lazy-view">Lazy Route Loaded!</section>',
        })
        export class LazyComponent {}
      `,
      'src/app/admin/admin.routes.ts': `
        import { Routes } from '@angular/router';
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-admin',
          standalone: true,
          template: '<div id="admin-view">Admin Child Route</div>',
        })
        export class AdminComponent {}
        export const ADMIN_ROUTES: Routes = [{ path: '', component: AdminComponent }];
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { RouterOutlet } from '@angular/router';
        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [RouterOutlet],
          template: '<h1>Shell</h1><router-outlet />',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideRouter } from '@angular/router';
        import { AppComponent } from './app/app.component';

        bootstrapApplication(AppComponent, {
          providers: [
            provideZonelessChangeDetection(),
            provideRouter([
              {
                path: '',
                loadComponent: () => import('./app/lazy-feature/lazy.component').then((m) => m.LazyComponent),
              },
              {
                path: 'admin',
                loadChildren: () => import('./app/admin/admin.routes').then((m) => m.ADMIN_ROUTES),
              },
            ]),
          ],
        }).catch((err) => console.error(err));
      `,
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws, {}, { configuration: 'production' });
      assert.equal(result?.success, true);

      const files = await ws.listFiles('dist/app/browser');
      const jsFiles = files.filter((f) => f.endsWith('.js'));
      assert.ok(
        jsFiles.length >= 3,
        `Expected main + >=2 lazy router chunks, got: ${JSON.stringify(jsFiles)}`,
      );

      // Verify production optimization stripped ngDevMode truthy guards (mirrors check-output-for-ngdevmode.js)
      for (const f of jsFiles) {
        const content = await fs.readFile(path.join(browserDir, f), 'utf8');
        assert.ok(
          !content.includes('typeof ngDevMode'),
          `Expected ngDevMode guard to be constant-folded in production chunk ${f}`,
        );
      }

      const dom = bootBrowserBundleInHappyDom(browserDir, { routePath: '/', waitMs: 200 });
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Lazy Route Loaded!/);
    },
  );
});

test('angular/integration [cli-signal-inputs]: input.required, input transform, model(), output(), outputFromObservable & viewChildren', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/greet.component.ts': `
        import { ChangeDetectionStrategy, Component, Input, input, model, output } from '@angular/core';
        import { outputFromObservable } from '@angular/core/rxjs-interop';
        import { Subject } from 'rxjs';

        @Component({
          selector: 'greet',
          standalone: true,
          changeDetection: ChangeDetectionStrategy.OnPush,
          template: \`
            <span class="greet-text">{{ firstName() }} - {{ lastName() }} ({{ count() }})</span>
            <button class="emit-btn" (click)="trigger()">Emit</button>
          \`,
        })
        export class GreetComponent {
          firstName = input.required<string>();
          lastName = input('transformed-fallback', {
            transform: (v?: string) => (v === undefined ? 'transformed-fallback' : \`ng-\${v}\`),
          });
          count = model(0);
          @Input() decoratorInput = 0;

          clickFromInside = output<string>();
          private interop$ = new Subject<number>();
          clickFromInsideInterop = outputFromObservable(this.interop$, { alias: 'clickFromInside2' });

          trigger() {
            this.count.update((c) => c + 1);
            this.clickFromInside.emit('someString');
            this.interop$.next(7);
          }
        }
      `,
      'src/app/app.component.ts': `
        import { ChangeDetectionStrategy, Component, signal, viewChildren } from '@angular/core';
        import { GreetComponent } from './greet.component';

        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [GreetComponent],
          changeDetection: ChangeDetectionStrategy.OnPush,
          template: \`
            <greet [firstName]="firstName()" [lastName]="lastName()" [(count)]="sharedCount" [decoratorInput]="10"
              (clickFromInside)="events.push($event)"
              (clickFromInside2)="events.push('num:' + $event)" />
            <greet class="second" [firstName]="firstName()" />
            <button id="set-last" (click)="lastName.set('Doe')">Set</button>
            <p id="summary">count={{ greets().length }}|shared={{ sharedCount() }}|events={{ events.join(',') }}</p>
          \`,
        })
        export class AppComponent {
          firstName = signal('John');
          lastName = signal<string | undefined>(undefined);
          sharedCount = signal(5);
          events: string[] = [];
          greets = viewChildren(GreetComponent);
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
        postBootScript: `
          win.document.querySelector('#set-last')?.click();
          win.document.querySelector('.emit-btn')?.click();
          await new Promise((r) => setTimeout(r, 80));
        `,
      });
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /John - ng-Doe \(6\)/);
      assert.match(dom.text, /John - transformed-fallback \(0\)/);
      assert.match(dom.text, /count=2\|shared=6\|events=someString,num:7/);
    },
  );
});

test('angular/integration [defer]: @defer (when ...) + @placeholder + @loading + @error emits deferred chunk and renders component', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/app/defer.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'defer-cmp',
          standalone: true,
          template: '<div id="deferred-loaded">Deferred Widget Ready!</div>',
        })
        export class DeferComponent {}
      `,
      'src/app/app.component.ts': `
        import { Component, signal } from '@angular/core';
        import { DeferComponent } from './defer.component';
        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [DeferComponent],
          template: \`
            <h1>Defer feature</h1>
            @defer (when isVisible()) {
              <defer-cmp />
            } @loading {
              <p>loading</p>
            } @placeholder {
              <p>Placeholder</p>
            } @error {
              <p>Error</p>
            }
          \`,
        })
        export class AppComponent {
          isVisible = signal(true);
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

      const jsFiles = (await ws.listFiles('dist/app/browser')).filter((f) => f.endsWith('.js'));
      assert.ok(
        jsFiles.length >= 2,
        `Expected separate deferred chunk alongside main.js, got: ${JSON.stringify(jsFiles)}`,
      );

      const dom = bootBrowserBundleInHappyDom(browserDir, { waitMs: 200 });
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Deferred Widget Ready!/);
    },
  );
});

test('angular/integration [animations, legacy-animations, legacy-animations-async]: @trigger state & provideAnimationsAsync("noop")', async (t) => {
  if (!hasRealAngular('@angular/animations')) {
    return t.skip('benchmarks/node_modules/@angular/animations not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/app.component.ts': `
        import { Component, signal } from '@angular/core';
        import { animate, state, style, transition, trigger } from '@angular/animations';

        @Component({
          selector: 'app-root',
          standalone: true,
          animations: [
            trigger('openClose', [
              state('open', style({ opacity: 1 })),
              state('closed', style({ opacity: 0.25 })),
              transition('open <=> closed', [animate('50ms')]),
            ]),
          ],
          template: \`
            <div id="anim-box" [@openClose]="isOpen() ? 'open' : 'closed'">
              State: {{ isOpen() ? 'OPEN' : 'CLOSED' }}
            </div>
            <button id="toggle-anim" (click)="isOpen.set(!isOpen())">Toggle</button>
          \`,
        })
        export class AppComponent {
          isOpen = signal(true);
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { provideAnimationsAsync } from '@angular/platform-browser/animations/async';
        import { AppComponent } from './app/app.component';

        bootstrapApplication(AppComponent, {
          providers: [
            provideZonelessChangeDetection(),
            provideAnimationsAsync('noop'),
          ],
        });
      `,
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const dom = bootBrowserBundleInHappyDom(browserDir, {
        waitMs: 160,
        postBootScript: `
          win.document.querySelector('#toggle-anim')?.click();
          await new Promise((r) => setTimeout(r, 100));
        `,
      });
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /State: CLOSED/);
    },
  );
});

test('angular/integration [ng_elements]: createCustomElement upgrades custom DOM element & bridges inputs/outputs', async (t) => {
  if (!hasRealAngular('@angular/elements')) {
    return t.skip('benchmarks/node_modules/@angular/elements not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/popup.component.ts': `
        import { Component, EventEmitter, Input, Output } from '@angular/core';
        @Component({
          selector: 'app-popup',
          standalone: true,
          template: '<div class="popup-msg">Popup: {{ message }}</div><button class="close-btn" (click)="closed.emit(message)">X</button>',
        })
        export class PopupComponent {
          @Input() message = 'default';
          @Output() closed = new EventEmitter<string>();
        }
      `,
      'src/app/app.component.ts': `
        import { Component, Injector } from '@angular/core';
        import { createCustomElement } from '@angular/elements';
        import { PopupComponent } from './popup.component';

        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<div id="host"></div>',
        })
        export class AppComponent {
          constructor(injector: Injector) {
            if (!customElements.get('popup-element')) {
              const PopupEl = createCustomElement(PopupComponent, { injector });
              customElements.define('popup-element', PopupEl);
            }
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
        postBootScript: `
          let emittedDetail = null;
          const el = win.document.createElement('popup-element');
          el.setAttribute('message', 'Custom Element Works!');
          el.addEventListener('closed', (ev) => { emittedDetail = ev.detail; });
          win.document.querySelector('#host').appendChild(el);
          await new Promise((r) => setTimeout(r, 100));
          el.querySelector('.close-btn')?.click();
          await new Promise((r) => setTimeout(r, 50));
          customData = { emittedDetail };
        `,
      });
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Popup: Custom Element Works!/);
      assert.equal(dom.customData?.emittedDetail, 'Custom Element Works!');
    },
  );
});

test('angular/integration [no_ts_linker & ng-modules-importability]: Rust Ivy linker operates without TypeScript & links precompiled partial-Ivy library', async (t) => {
  // 1. Direct Rust native linker check (zero TypeScript runtime required)
  const compiler = require('@ngrs/compiler');
  const partialCode = `
    import * as i0 from '@angular/core';
    export class PrecompiledWidget {
      static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.2.0", ngImport: i0, type: PrecompiledWidget, deps: [], target: i0.ɵɵFactoryTarget.Component });
      static ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: "14.0.0", version: "21.2.0", type: PrecompiledWidget, isStandalone: true, selector: "precompiled-widget", ngImport: i0, template: "<b class='linked-ok'>Linked Partial Ivy!</b>", isInline: true });
    }
  `;
  assert.equal(compiler.needsLinking('widget.mjs', partialCode), true);
  const linked = compiler.linkFile('widget.mjs', partialCode, { sourceMapping: false });
  assert.match(linked.code, /ɵɵdefineComponent/);
  assert.ok(!linked.code.includes('ɵɵngDeclareComponent'));

  if (!hasRealAngular()) return;

  // 2. Full application consuming a partial-Ivy ESM package that has only `.mjs` + `.d.ts` (zero `.ts` sources)
  await withAngularWorkspace(
    {
      'libs/partial-widget/package.json': {
        name: '@acme/partial-widget',
        version: '1.0.0',
        type: 'module',
        exports: {
          '.': {
            types: './index.d.ts',
            default: './fesm2022/partial-widget.mjs',
          },
        },
      },
      'libs/partial-widget/index.d.ts': `
        import * as i0 from '@angular/core';
        export declare class PrecompiledWidget {
          static ɵfac: i0.ɵɵFactoryDeclaration<PrecompiledWidget, never>;
          static ɵcmp: i0.ɵɵComponentDeclaration<PrecompiledWidget, 'precompiled-widget', never, {}, {}, never, never, true, never>;
        }
      `,
      'libs/partial-widget/fesm2022/partial-widget.mjs': partialCode,
      'tsconfig.json': {
        compileOnSave: false,
        compilerOptions: {
          baseUrl: '.',
          paths: {
            '@acme/partial-widget': ['libs/partial-widget/index.d.ts'],
          },
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
      },
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { PrecompiledWidget } from '@acme/partial-widget';
        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [PrecompiledWidget],
          template: '<precompiled-widget />',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, {
          providers: [provideZonelessChangeDetection()],
        });
      `,
    },
    async (ws) => {
      // Also wire Vite/Rolldown resolution via package symlink inside workspace
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const mainJs = await fs.readFile(path.join(browserDir, 'main.js'), 'utf8');
      assert.ok(!mainJs.includes('ɵɵngDeclareComponent'), 'Expected partial library to be linked');
      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Linked Partial Ivy!/);
    },
  );
});

test('angular/integration [nodenext_resolution]: compiles & runs with module="NodeNext", moduleResolution="NodeNext" and explicit .js imports', async (t) => {
  if (!hasRealAngular('@angular/forms', '@angular/router')) {
    return t.skip('benchmarks/node_modules/@angular/* not installed');
  }

  await withAngularWorkspace(
    {
      'tsconfig.json': {
        compilerOptions: {
          target: 'ES2022',
          module: 'NodeNext',
          moduleResolution: 'NodeNext',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
      },
      'src/app/helper.ts': `
        export function formatBanner(label: string): string {
          return \`NodeNext:\${label}\`;
        }
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { CommonModule } from '@angular/common';
        import { ReactiveFormsModule, FormControl } from '@angular/forms';
        import { formatBanner } from './helper.js';

        @Component({
          selector: 'app-root',
          standalone: true,
          imports: [CommonModule, ReactiveFormsModule],
          template: '<div id="nodenext">{{ banner }} ({{ ctrl.value }})</div>',
        })
        export class AppComponent {
          banner = formatBanner('OK');
          ctrl = new FormControl('forms-ready');
        }
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component.js';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /NodeNext:OK \(forms-ready\)/);
    },
  );
});
