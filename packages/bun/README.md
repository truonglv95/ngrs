# `@ngrs/bun`

[![npm version](https://img.shields.io/npm/v/@ngrs/bun.svg)](https://www.npmjs.com/package/@ngrs/bun)
[![license](https://img.shields.io/npm/l/@ngrs/bun.svg)](https://github.com/truonglv95/ngrs/blob/main/LICENSE)

**Native Bun 1.2+ / 1.4+ bundler, zero-disk in-memory Dev-Server (`Bun.serve` + `Bun.build`), isolated parallel test runner, Turbo `TestBed` optimizer, and zero-copy SSR adapter for Angular** — powered by 100% Rust [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) (`ngrs_ngtsc` + Rust Ivy Linker + `grass` SCSS).

- **Pure-Bun Zero-Disk Dev-Server (`@ngrs/bun/dev-server` & `ngrs serve --bun`)**: Serves Angular 16–21 apps from in-memory `Bun.build` `Blob`s over C++ uWebSockets (`Bun.serve`) with zero Vite runtime overhead — **1.2×–1.8× faster startup**, **18×–33× faster initial browser HTTP load (`~2.3 ms`)**, **2.0×–3.4× faster live Component HMR**, and **~30%–34% lower Peak RSS** than Node + Vite 8.
- **Ultra-Fast `Bun.build` Bundler (`@ngrs/bun`)**: Combines multi-core Rust `NgrsProgram` AOT + deferred TCB type-checking + Rust Ivy Linker with native `Bun.build()` (supporting multi-level `tsconfig.paths` `extends` chains, code-splitting, and minification).
- **Isolated Parallel Unit Testing (`@ngrs/bun/preload` & `@ngrs/bun/testing`)**: Runs existing Angular `.spec.ts` suites on `bun test --parallel --isolate` **3.1×–7.3× faster** than Node + Vitest — with zero-import Jasmine/Karma/Vitest globals (`describe`, `it`, `expect`, `spyOn`, `jasmine.createSpyObj`, `vi`), per-test `happy-dom` DOM/storage/history sanitization, RAM + disk transform cache (`.angular/cache/ngrs-bun-test`), and **Turbo `TestBed`** (`2.2×–10.9×` faster `TestBed` & zero-JIT `shallowComponent()`).
- **Zero-Copy `Bun.serve` SSR (`@ngrs/bun/ssr`)**: Serves immutable hashed browser bundles via kernel `sendfile` (`Bun.file()`) and dispatches SSR requests directly as native Web `Request`/`Response` objects to Angular's `AngularAppEngine` / `CommonEngine`.

---

## Installation

```bash
bun add -d @ngrs/bun @ngrs/build happy-dom
# Or migrate an existing Angular CLI workspace in 1 command:
npx ngrs init --bun --lint
```

---

## 1. Angular CLI & Nx Integration (`"bundler": "bun"`, `"runner": "bun"`)

In `angular.json` (or Nx `project.json`):

```json
{
  "architect": {
    "build": {
      "builder": "@ngrs/build:application",
      "options": {
        "bundler": "bun",
        "browser": "src/main.ts",
        "tsConfig": "tsconfig.app.json"
      }
    },
    "test": {
      "builder": "@ngrs/build:unit-test",
      "options": {
        "runner": "bun",
        "isolate": true,
        "tsConfig": "tsconfig.spec.json"
      }
    }
  }
}
```

---

## 2. Direct `bun test` Usage & Zero-JIT `shallowComponent()`

Run existing Angular `.spec.ts` files directly (even with legacy Jasmine/Karma globals and zero test imports):

```bash
bun test --parallel --isolate --preload @ngrs/bun/preload
```

For complex Standalone or NgModule pages, use `shallowComponent()` to strip or mock heavy child components at the Ivy runtime level **without triggering `@angular/compiler` JIT** (**10.8× faster** than `TestBed.overrideComponent`):

```ts
import { TestBed } from '@angular/core/testing';
import { shallowComponent } from '@ngrs/bun/testing';
import { OrderDashboardComponent } from './order-dashboard.component';

describe('OrderDashboardComponent', () => {
  it('renders shallowly in microseconds without JIT', () => {
    shallowComponent(OrderDashboardComponent, {
      replace: [[HeavyChartComponent, MockChartComponent]],
    });
    const fixture = TestBed.createComponent(OrderDashboardComponent);
    fixture.detectChanges();
    expect(fixture.nativeElement.textContent).toContain('Orders');
  });
});
```

---

## 3. Pure-Bun Zero-Disk Dev-Server (`@ngrs/bun/dev-server`)

Run via CLI (`ngrs serve --bun` or automatically when `"bundler": "bun"` is set on your `build` / `serve` target in `angular.json`), or programmatically:

```ts
import { serveAngularWithBun } from '@ngrs/bun/dev-server';

const handle = await serveAngularWithBun({
  root: process.cwd(),
  browser: 'src/main.ts',
  tsconfig: 'tsconfig.app.json',
  styles: ['src/styles.scss'],
  port: 4200,
});
console.log(`Angular Bun Dev-Server ready at ${handle.url}`);
```

---

## 4. Production SSR Server (`@ngrs/bun/ssr`)

```ts
import { serveAngularSsrWithBun } from '@ngrs/bun/ssr';

const server = await serveAngularSsrWithBun({
  distDir: './dist/my-app',
  port: Number(process.env.PORT || 4000),
});
console.log(`Angular SSR listening on http://localhost:${server.port}`);
```

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Drop-in `@angular/build` replacement for Angular CLI (`ng add @ngrs/build`)
- [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite) — Vite 8 (Rolldown) & Vitest plugins
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin, executors & generators
- [`@ngrs/module-federation`](https://www.npmjs.com/package/@ngrs/module-federation) — Zero-Webpack Native Federation Micro Frontends
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter
- [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) — Native Rust N-API compiler, Ivy linker & Sass bindings

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
