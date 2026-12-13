/**
 * In-browser Pure-AOT Angular Unit Test Runner (`ngrs test` / `npm test`) for `/sandbox`.
 * Compiles `.ts` + `*.spec.ts` via `ngrs_wasm`, mounts a zero-JIT `@angular/core/testing`
 * `TestBed` + Vitest-compatible BDD harness (`describe`, `it`, `expect`) inside an isolated
 * sandboxed iframe, and returns structured pass/fail results.
 */

export interface SandboxSpecCaseResult {
  suite: string;
  name: string;
  passed: boolean;
  durationMs: number;
  error?: string;
}

export interface SandboxSpecFileResult {
  specFile: string;
  cases: SandboxSpecCaseResult[];
  fileError?: string;
}

function resolveRelativeJs(fromJsPath: string, rel: string): string {
  const withExt = /\.(mjs|js|cjs)$/.test(rel) ? rel : rel + '.js';
  const baseDir = fromJsPath.slice(0, Math.max(0, fromJsPath.lastIndexOf('/')));
  const stack = baseDir.split('/').filter(Boolean);
  for (const seg of withExt.split('/')) {
    if (!seg || seg === '.') continue;
    if (seg === '..') stack.pop();
    else stack.push(seg);
  }
  return '/' + stack.join('/');
}

const CORE_TESTING_SHIM_MJS = `
import { createComponent, provideZonelessChangeDetection } from '@angular/core';
import { createApplication } from '@angular/platform-browser';

class BrowserAotTestBed {
  constructor() {
    this.resetTestingModule();
  }

  resetTestingModule() {
    if (this._fixtures) {
      for (const f of this._fixtures) {
        try { f.destroy(); } catch {}
      }
    }
    if (this._appRef) {
      try { this._appRef.destroy(); } catch {}
    }
    this._providers = [];
    this._appRef = null;
    this._appPromise = null;
    this._fixtures = [];
    return this;
  }

  configureTestingModule(moduleDef = {}) {
    if (Array.isArray(moduleDef.providers)) {
      this._providers.push(...moduleDef.providers);
    }
    return this;
  }

  async _ensureApp() {
    if (this._appRef) return this._appRef;
    if (!this._appPromise) {
      this._appPromise = createApplication({
        providers: [provideZonelessChangeDetection(), ...this._providers],
      }).then((app) => {
        this._appRef = app;
        return app;
      });
    }
    return this._appPromise;
  }

  async compileComponents() {
    await this._ensureApp();
  }

  createComponent(componentType) {
    if (!this._appRef) {
      throw new Error(
        'Call "await TestBed.configureTestingModule(...).compileComponents()" before TestBed.createComponent() in async Pure-AOT mode.',
      );
    }
    const hostElement = document.createElement('div');
    document.body.appendChild(hostElement);
    const ref = createComponent(componentType, {
      environmentInjector: this._appRef.injector,
      hostElement,
    });
    this._appRef.attachView(ref.hostView);
    ref.changeDetectorRef.detectChanges();
    const fixture = {
      componentRef: ref,
      componentInstance: ref.instance,
      nativeElement: hostElement,
      debugElement: { nativeElement: hostElement, componentInstance: ref.instance },
      detectChanges: () => {
        ref.changeDetectorRef.detectChanges();
        try { this._appRef.tick(); } catch {}
      },
      destroy: () => {
        try { this._appRef.detachView(ref.hostView); } catch {}
        try { ref.destroy(); } catch {}
        hostElement.remove();
      },
    };
    this._fixtures.push(fixture);
    return fixture;
  }

  inject(token, notFoundValue) {
    if (!this._appRef) {
      throw new Error('Call "await TestBed.compileComponents()" before TestBed.inject().');
    }
    return this._appRef.injector.get(token, notFoundValue);
  }
}

export const TestBed = new BrowserAotTestBed();
export function fakeAsync(fn) { return fn; }
export function tick() {}
export function flush() {}
export function waitForAsync(fn) { return fn; }
`;

export async function runSandboxUnitTests(opts: {
  files: Record<string, string>;
  wasmMod: any;
  loadVendorModules: () => Promise<Record<string, string>>;
  collectExternalModules: (
    emittedJs: Record<string, string>,
  ) => Promise<{ linkedInline: Record<string, string>; externalUrls: Record<string, string> }>;
}): Promise<{
  ok: boolean;
  compileErrors: string[];
  results: SandboxSpecFileResult[];
  durationMs: number;
}> {
  const t0 = performance.now();
  const specTsPaths = Object.keys(opts.files)
    .filter((p) => /\.(?:spec|test)\.(?:ts|mts)$/i.test(p))
    .sort();

  if (specTsPaths.length === 0) {
    return {
      ok: false,
      compileErrors: ['No *.spec.ts files found in workspace (e.g. /src/app/app.component.spec.ts).'],
      results: [],
      durationMs: Math.round(performance.now() - t0),
    };
  }

  const raw = opts.wasmMod.compile_workspace(
    JSON.stringify({ hmr: false, files: opts.files }),
  );
  const parsed = JSON.parse(raw);
  const diags: Array<{ category: string; file?: string; line?: number; message: string }> =
    parsed.diagnostics ?? [];
  const errors = diags.filter((d) => d.category !== 'warning');
  if (errors.length > 0) {
    return {
      ok: false,
      compileErrors: errors.map((d) => `${d.file || ''}${d.line ? ':' + d.line : ''} ${d.message}`),
      results: [],
      durationMs: Math.round(performance.now() - t0),
    };
  }

  const emitted: Record<string, string> = parsed.emittedFiles ?? {};
  const vfsModules: Record<string, string> = {};
  for (const [jsPath, code] of Object.entries(emitted)) {
    vfsModules[`__ngrs_spec__${jsPath}`] = code.replace(
      /(from\s+|import\s*\(\s*)(['"])(\.[^'"]+)\2/g,
      (_m, pfx, q, rel) => `${pfx}${q}__ngrs_spec__${resolveRelativeJs(jsPath, rel)}${q}`,
    );
  }

  const vendorJson = await opts.loadVendorModules();
  const { linkedInline, externalUrls } = await opts.collectExternalModules(emitted);
  Object.assign(vfsModules, vendorJson, linkedInline, {
    '@angular/core/testing': CORE_TESTING_SHIM_MJS,
  });

  const specEntries = specTsPaths
    .map((tsPath) => ({
      tsPath,
      specImport: `__ngrs_spec__${tsPath.replace(/\.(mts|ts)$/, '.js')}`,
    }))
    .filter((e) => e.specImport in vfsModules);

  const runId = `ngrs-spec-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
  const safeMods = JSON.stringify(vfsModules).replace(/<\/script>/gi, '<\\/script>');
  const safeExt = JSON.stringify(externalUrls).replace(/<\/script>/gi, '<\\/script>');
  const safeSpecs = JSON.stringify(specEntries).replace(/<\/script>/gi, '<\\/script>');

  const runnerHtml = `<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <script>
    (function () {
      var mods = ${safeMods};
      var imports = ${safeExt};
      for (var k in mods) {
        if (Object.prototype.hasOwnProperty.call(mods, k)) {
          imports[k] = URL.createObjectURL(new Blob([mods[k]], { type: 'text/javascript' }));
        }
      }
      var im = document.createElement('script');
      im.type = 'importmap';
      im.textContent = JSON.stringify({ imports: imports });
      document.head.appendChild(im);
    })();
  </script>
</head>
<body>
  <script type="module">
    import { TestBed } from '@angular/core/testing';

    const deepEqual = (a, b) => {
      if (Object.is(a, b)) return true;
      if (typeof a !== typeof b || a === null || b === null || typeof a !== 'object') return false;
      const ka = Object.keys(a), kb = Object.keys(b);
      if (ka.length !== kb.length) return false;
      return ka.every((k) => deepEqual(a[k], b[k]));
    };

    const makeMatchers = (actual, inverted = false) => {
      const check = (cond, msg) => {
        if (inverted ? cond : !cond) throw new Error(msg);
      };
      const api = {
        toBe: (exp) => check(Object.is(actual, exp), \`Expected \${JSON.stringify(actual)} \${inverted ? 'not ' : ''}to be \${JSON.stringify(exp)}\`),
        toEqual: (exp) => check(deepEqual(actual, exp), \`Expected \${JSON.stringify(actual)} \${inverted ? 'not ' : ''}to equal \${JSON.stringify(exp)}\`),
        toContain: (sub) => check(
          typeof actual === 'string' || Array.isArray(actual) ? actual.includes(sub) : false,
          \`Expected \${JSON.stringify(actual)} \${inverted ? 'not ' : ''}to contain \${JSON.stringify(sub)}\`
        ),
        toBeTruthy: () => check(Boolean(actual), \`Expected \${JSON.stringify(actual)} \${inverted ? 'not ' : ''}to be truthy\`),
        toBeFalsy: () => check(!actual, \`Expected \${JSON.stringify(actual)} \${inverted ? 'not ' : ''}to be falsy\`),
        toBeDefined: () => check(actual !== undefined, \`Expected value \${inverted ? 'not ' : ''}to be defined\`),
        toBeUndefined: () => check(actual === undefined, \`Expected value \${inverted ? 'not ' : ''}to be undefined\`),
        toBeNull: () => check(actual === null, \`Expected \${JSON.stringify(actual)} \${inverted ? 'not ' : ''}to be null\`),
        toBeGreaterThan: (n) => check(Number(actual) > n, \`Expected \${actual} > \${n}\`),
        toBeLessThan: (n) => check(Number(actual) < n, \`Expected \${actual} < \${n}\`),
        toMatch: (re) => check(re instanceof RegExp ? re.test(String(actual)) : String(actual).includes(String(re)), \`Expected \${actual} to match \${re}\`),
        toThrow: () => {
          let threw = false;
          try { if (typeof actual === 'function') actual(); } catch { threw = true; }
          check(threw, \`Expected function \${inverted ? 'not ' : ''}to throw\`);
        },
      };
      if (!inverted) api.not = makeMatchers(actual, true);
      return api;
    };

    let currentQueue = [];
    let suiteStack = [];
    let beforeEachStack = [[]];
    let afterEachStack = [[]];

    globalThis.expect = (actual) => makeMatchers(actual, false);
    globalThis.beforeEach = (fn) => { beforeEachStack[beforeEachStack.length - 1].push(fn); };
    globalThis.afterEach = (fn) => { afterEachStack[afterEachStack.length - 1].push(fn); };
    globalThis.describe = (title, fn) => {
      suiteStack.push(title);
      beforeEachStack.push([]);
      afterEachStack.push([]);
      try { fn(); } finally {
        afterEachStack.pop();
        beforeEachStack.pop();
        suiteStack.pop();
      }
    };
    globalThis.it = globalThis.test = (name, fn) => {
      const suite = suiteStack.join(' > ') || 'root';
      const befores = beforeEachStack.flat();
      const afters = afterEachStack.flat();
      currentQueue.push({ suite, name, fn, befores, afters });
    };

    const specs = ${safeSpecs};
    const results = [];
    for (const entry of specs) {
      currentQueue = [];
      suiteStack = [];
      beforeEachStack = [[]];
      afterEachStack = [[]];
      try {
        await import(entry.specImport);
        const cases = [];
        for (const c of currentQueue) {
          const ct0 = performance.now();
          TestBed.resetTestingModule();
          try {
            await TestBed.compileComponents();
            for (const b of c.befores) await b();
            await c.fn();
            for (const a of c.afters) await a();
            cases.push({ suite: c.suite, name: c.name, passed: true, durationMs: Math.round((performance.now() - ct0) * 10) / 10 });
          } catch (err) {
            cases.push({
              suite: c.suite,
              name: c.name,
              passed: false,
              durationMs: Math.round((performance.now() - ct0) * 10) / 10,
              error: err?.message || String(err),
            });
          } finally {
            TestBed.resetTestingModule();
          }
        }
        results.push({ specFile: entry.tsPath, cases });
      } catch (err) {
        results.push({ specFile: entry.tsPath, cases: [], fileError: err?.message || String(err) });
      }
    }

    parent.postMessage({ source: 'ngrs-test-done', runId: '${runId}', results }, '*');
  </script>
</body>
</html>`;

  const results = await new Promise<SandboxSpecFileResult[]>((resolve) => {
    const iframe = document.createElement('iframe');
    iframe.style.display = 'none';
    const blobUrl = URL.createObjectURL(new Blob([runnerHtml], { type: 'text/html' }));

    const cleanup = () => {
      window.removeEventListener('message', onMsg);
      iframe.remove();
      URL.revokeObjectURL(blobUrl);
    };
    const timer = setTimeout(() => {
      cleanup();
      resolve(
        specEntries.map((s) => ({
          specFile: s.tsPath,
          cases: [],
          fileError: 'Unit test runner timed out after 10s.',
        })),
      );
    }, 10000);

    const onMsg = (ev: MessageEvent) => {
      const d = ev.data;
      if (d && d.source === 'ngrs-test-done' && d.runId === runId) {
        clearTimeout(timer);
        cleanup();
        resolve(Array.isArray(d.results) ? d.results : []);
      }
    };
    window.addEventListener('message', onMsg);
    iframe.src = blobUrl;
    document.body.appendChild(iframe);
  });

  const allPassed =
    results.length > 0 &&
    results.every((r) => !r.fileError && r.cases.length > 0 && r.cases.every((c) => c.passed));

  return {
    ok: allPassed,
    compileErrors: [],
    results,
    durationMs: Math.round(performance.now() - t0),
  };
}
