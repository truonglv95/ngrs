---
title: SSR, SSG, i18n, PWA & Testing
section: Guide
order: 4
description: Enterprise feature guide for Server-Side Rendering, Static Prerendering, Multi-Locale i18n, PWA Service Workers, Web Workers, and TurboTestBed unit testing.
---

# SSR, SSG, i18n, PWA & Unit Testing

`@ngrs/build` implements the full Angular 17–22 enterprise application feature set — including **Server-Side Rendering (`@angular/ssr`)**, **Static Site Generation (SSG)**, **Multi-Locale `$localize` i18n**, **PWA Service Workers (`ngsw.json`)**, **Web Workers**, and **Turbo `TestBed` unit testing**.

---

## 1. Server-Side Rendering (SSR) & Hydration

Scaffold a new SSR app (`npm create ngrs@latest my-app -- --ssr`) or configure `server` and `ssr` on `@ngrs/build:application`:

```json
{
  "architect": {
    "build": {
      "builder": "@ngrs/build:application",
      "options": {
        "outputPath": "dist/my-app",
        "index": "src/index.html",
        "browser": "src/main.ts",
        "server": "src/main.server.ts",
        "tsConfig": "tsconfig.app.json",
        "outputMode": "server",
        "ssr": {
          "entry": "src/server.ts"
        }
      }
    }
  }
}
```

- Automatically injects `@angular/ssr` server manifests (`ɵsetAngularAppManifest`, `ɵsetAngularAppEngineManifest`), `provideClientHydration(withEventReplay())` asset preloads, and critical above-the-fold CSS (`inlineCritical: true`).
- Supports **Live Dev-Server SSR** during `npx ngrs serve` as well as production Node Express (`node dist/my-app/server/server.mjs`) and zero-copy Bun (`@ngrs/bun/ssr`).

---

## 2. Static Site Generation (SSG Prerendering)

Prerender static routes at build time into `dist/<project>/browser/<route>/index.html`:

```json
{
  "prerender": {
    "discoverRoutes": true,
    "routesFile": "routes.txt"
  }
}
```

- **`discoverRoutes: true`**: Walks your Angular `Routes` configuration (including parameterized routes providing `getPrerenderParams` in `app.routes.server.ts`).
- **`routesFile`**: Newline-delimited text file listing explicit paths (`/`, `/pricing`, `/docs/getting-started`) to prerender.
- **`outputMode: "static"`**: Emits pure static HTML + hashed assets ready for Cloudflare Pages, GitHub Pages, S3, or Nginx with no server runtime required.

---

## 3. Multi-Locale Internationalization (`i18n` & `$localize`)

`@ngrs/build` supports both **message extraction** (`ngrs xi18n`) and **compile-time multi-locale translation** (`localize`) in Rust across **XLIFF 1.2 (`.xlf`)**, **XLIFF 2.0 (`.xlf2`)**, **XMB / XTB**, **JSON**, and **ARB** formats.

```json
{
  "projects": {
    "my-app": {
      "i18n": {
        "sourceLocale": "en-US",
        "locales": {
          "vi": {
            "translation": "src/locale/messages.vi.xlf",
            "baseHref": "/vi/"
          },
          "ja": "src/locale/messages.ja.json"
        }
      },
      "architect": {
        "build": {
          "builder": "@ngrs/build:application",
          "options": {
            "polyfills": ["@angular/localize/init"],
            "localize": ["en-US", "vi", "ja"]
          }
        }
      }
    }
  }
}
```

Extract messages from templates and `$localize` tagged strings:

```bash
npx ngrs xi18n --format xlf2 --out-file src/locale/messages.xlf
```

When `localize` is enabled on `ngrs build`, `@ngrs/compiler` compiles the application once and translates `$localize` chunks in parallel across all target locales (`translateLocalizeBundles`), emitting `dist/my-app/browser/en-US/`, `dist/my-app/browser/vi/`, and `dist/my-app/browser/ja/` with locale-specific `<html lang="...">` and `<base href="...">`.

---

## 4. Progressive Web App Service Worker (`ngsw-config.json`)

Enable Angular PWA asset & API caching by setting `serviceWorker` in `angular.json`:

```json
{
  "options": {
    "serviceWorker": "ngsw-config.json"
  }
}
```

`@ngrs/build` computes SHA-1 content hashes (`hashTable`), expands `assetGroups` and `dataGroups` globs, writes `dist/<project>/browser/ngsw.json`, and copies `ngsw-worker.js` + `safety-worker.js` from `@angular/service-worker`.

---

## 5. Web Workers (`webWorkerTsConfig`)

Standard `new Worker(new URL('./heavy.worker', import.meta.url), { type: 'module' })` expressions are detected automatically when `webWorkerTsConfig` (e.g. `"tsconfig.worker.json"`) is configured, bundling each worker into its own hashed ESM worker chunk.

---

## 6. High-Speed Unit Testing: Turbo `TestBed` & `shallowComponent()`

Both `@ngrs/vite/testing` (Vitest) and `@ngrs/bun/testing` (`bun test`) automatically activate **Turbo `TestBed`**:

- Eliminates JIT `eval` overhead via a zero-`eval` `TurboCompilerFacade`, WeakMap reflection caching, static DI graph memoization, and `NgModule` `TView` preservation (**2.2x – 10.9x faster** `TestBed` execution).
- Ships **`shallowComponent(Component, options)`** to stub or strip heavy child components/directives/pipes directly on compiled Ivy metadata (`ɵcmp`) **without triggering `@angular/compiler` JIT** (**7.6x – 10.8x faster** than `TestBed.overrideComponent`):

```ts
import { TestBed } from '@angular/core/testing';
import { shallowComponent } from '@ngrs/vite/testing'; // or '@ngrs/bun/testing'
import { OrderPageComponent } from './order-page.component';
import { HeavyMapComponent } from './heavy-map.component';
import { Component } from '@angular/core';

@Component({ selector: 'app-heavy-map', standalone: true, template: '<div class="stub-map"></div>' })
class StubMapComponent {}

describe('OrderPageComponent', () => {
  it('replaces HeavyMapComponent with StubMapComponent in zero-JIT AOT mode', async () => {
    shallowComponent(OrderPageComponent, {
      replace: [[HeavyMapComponent, StubMapComponent]],
      stripDirectives: false,
      stripPipes: false,
    });

    await TestBed.configureTestingModule({ imports: [OrderPageComponent] }).compileComponents();
    const fixture = TestBed.createComponent(OrderPageComponent);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.stub-map')).toBeTruthy();
  });
});
```

### `ShallowComponentOptions` Parameters

| Option | Type | Description |
| :--- | :--- | :--- |
| `replace` | `Array<[OriginalType, MockType]>` | Swaps specific child components, directives, or pipes in `Component.ɵcmp.dependencies`. |
| `remove` | `unknown[]` | Removes listed components/directives/pipes from the component's template dependencies. |
| `keep` | `unknown[]` | Whitelists dependencies to preserve while stripping all other child components. |
| `add` | `unknown[]` | Appends mock standalone directives/components/pipes into `ɵcmp.dependencies`. |
| `stripDirectives` | `boolean` | Strips non-core attribute/structural directives when shallowing (`false` by default). |
| `stripPipes` | `boolean` | Strips custom pipes when shallowing (`false` by default). |
