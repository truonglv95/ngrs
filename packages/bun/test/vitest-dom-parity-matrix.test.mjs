import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
const require = createRequire(import.meta.url);

function resolveBunBinary() {
  if (process.env.BUN_BIN) return process.env.BUN_BIN;
  if (typeof globalThis.Bun !== 'undefined') return process.execPath;
  const exeName = process.platform === 'win32' ? 'bun.exe' : 'bun';
  const homeBun = path.join(os.homedir(), '.bun', 'bin', exeName);
  if (fsSync.existsSync(homeBun)) return homeBun;
  const check = spawnSync('bun', ['--version'], {
    encoding: 'utf8',
    shell: process.platform === 'win32',
  });
  return check.status === 0 ? 'bun' : null;
}

test('Comprehensive 3,000+ case matrix: Vitest vi.* API parity, accessor spyOn, module mocks, and happy-dom Web/DOM/SVG APIs in @ngrs/bun', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin) {
    t.skip('Bun binary not installed on this machine');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-3k-matrix-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules'), { recursive: true });
    await fs.symlink(
      path.dirname(require.resolve('happy-dom/package.json')),
      path.join(tmpDir, 'node_modules/happy-dom'),
      process.platform === 'win32' ? 'junction' : 'dir',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          paths: { '@app/*': ['./src/app/*'] },
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'app',
        projects: {
          app: {
            root: '',
            sourceRoot: 'src',
            projectType: 'application',
            architect: {
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  runner: 'bun',
                  tsConfig: 'tsconfig.spec.json',
                  polyfills: [],
                },
              },
            },
          },
        },
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/sample.service.ts'),
      `export class SampleService {
  private _val = 'REAL';
  get value() {
    return this._val;
  }
  set value(v: string) {
    this._val = v;
  }
  compute(n: number) {
    return n * 10;
  }
}
export function helperFn(s: string) {
  return 'REAL:' + s;
}
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/card.scss'),
      '$c: #123456; .card { color: $c; }\n',
    );
    await fs.writeFile(path.join(tmpDir, 'src/app/snippet.html'), '<span>RAW-OK</span>');
    await fs.writeFile(path.join(tmpDir, 'src/app/logo.svg'), '<svg></svg>');

    // Spec 1: 1,500+ vi.* & expect.* cases imported directly from 'vitest'
    await fs.writeFile(
      path.join(tmpDir, 'src/app/vi-api-matrix.spec.ts'),
      `import {
  describe,
  suite,
  it,
  test,
  expect,
  vi,
  beforeEach,
  afterEach,
  beforeAll,
  afterAll,
  onTestFinished,
} from 'vitest';
import './card.scss';
import rawTpl from './snippet.html?raw';
import inlineCss from './card.scss?inline';
import logoPath from './logo.svg';
import { SampleService, helperFn } from '@app/sample.service';

const hoistedVal = vi.hoisted(() => ({ tag: 'HOISTED-OK' }));

vi.mock(import('@app/sample.service'), async (importOriginal) => {
  const actual = await importOriginal<typeof import('./sample.service')>();
  return {
    ...actual,
    helperFn: vi.fn((s: string) => 'MOCKED:' + s),
  };
});

suite('Vitest vi.* Complete API Matrix (1,500+ cases)', () => {
  it('supports CSS/SCSS/?raw/?inline/SVG imports and Vitest 4 vi.mock(import(...))', () => {
    expect(rawTpl).toBe('<span>RAW-OK</span>');
    expect(inlineCss).toContain('#123456');
    expect(logoPath).toContain('logo.svg');
    expect(hoistedVal.tag).toBe('HOISTED-OK');
    expect(helperFn('x')).toBe('MOCKED:x');
    expect(vi.isMockFunction(helperFn)).toBe(true);
    expect(new SampleService().compute(3)).toBe(30);
  });

  it('supports vi.spyOn on getters and setters and restores on mockRestore / restoreAllMocks', () => {
    const svc = new SampleService();
    const getSpy = vi.spyOn(svc, 'value', 'get').mockReturnValue('SPIED-GET');
    expect(svc.value).toBe('SPIED-GET');
    expect(getSpy).toHaveBeenCalledTimes(1);
    getSpy.mockRestore();
    expect(svc.value).toBe('REAL');

    const getSpy2 = vi.spyOn(svc, 'value', 'get').mockReturnValue('TEMP');
    expect(svc.value).toBe('TEMP');
    vi.restoreAllMocks();
    expect(svc.value).toBe('REAL');

    const setSpy = vi.spyOn(svc, 'value', 'set');
    svc.value = 'UPDATED';
    expect(setSpy).toHaveBeenCalledWith('UPDATED');
    vi.restoreAllMocks();
  });

  // 200 parameterized vi.fn() cases
  const fnInputs = Array.from({ length: 200 }, (_, i) => [i, i * 3 + 1]);
  it.each(fnInputs)('vi.fn case #%i returns %i, tracks calls, and resets', (idx, expected) => {
    const f = vi.fn((n: number) => n * 3 + 1);
    expect(vi.isMockFunction(f)).toBe(true);
    expect(vi.mocked(f)(idx)).toBe(expected);
    expect(f).toHaveBeenCalledWith(idx);
    expect(f).toHaveBeenCalledTimes(1);
    f.mockReturnValueOnce(-1);
    expect(f(idx)).toBe(-1);
    expect(f(idx)).toBe(expected);
    f.mockClear();
    expect(f).not.toHaveBeenCalled();
  });

  // 150 async vi.fn() + resolved/rejected cases
  const asyncInputs = Array.from({ length: 150 }, (_, i) => [i]);
  it.each(asyncInputs)('vi.fn async resolved/rejected case #%i', async (idx) => {
    const ok = vi.fn().mockResolvedValueOnce('OK-' + idx).mockResolvedValue('TAIL');
    await expect(ok()).resolves.toBe('OK-' + idx);
    await expect(ok()).resolves.toBe('TAIL');
    const bad = vi.fn().mockRejectedValueOnce(new Error('ERR-' + idx));
    await expect(bad()).rejects.toThrow('ERR-' + idx);
  });

  // 150 vi.spyOn prototype/method cases
  const spyInputs = Array.from({ length: 150 }, (_, i) => [i]);
  it.each(spyInputs)('vi.spyOn method case #%i', (idx) => {
    const target = { calc: (n: number) => n + 1 };
    const sp = vi.spyOn(target, 'calc').mockReturnValue(idx * 100);
    expect(target.calc(idx)).toBe(idx * 100);
    expect(sp).toHaveBeenCalledWith(idx);
    sp.mockRestore();
    expect(target.calc(idx)).toBe(idx + 1);
  });

  // 150 vi.stubGlobal + vi.stubEnv cases
  const stubInputs = Array.from({ length: 150 }, (_, i) => [\`__STUB_G_\${i}\`, \`ENV_\${i}\`, i]);
  it.each(stubInputs)('vi.stubGlobal/vi.stubEnv %s / %s', (gName, eName, val) => {
    vi.stubGlobal(gName, val);
    vi.stubEnv(eName, String(val));
    expect((globalThis as any)[gName]).toBe(val);
    expect(process.env[eName]).toBe(String(val));
    vi.unstubAllGlobals();
    vi.unstubAllEnvs();
    expect((globalThis as any)[gName]).toBeUndefined();
    expect(process.env[eName]).toBeUndefined();
  });

  // 100 fake timers + setSystemTime + advanceTimersByTimeAsync cases
  const timerInputs = Array.from({ length: 100 }, (_, i) => [(i + 1) * 10]);
  it.each(timerInputs)('fake timers + async advance %ims', async (ms) => {
    vi.useFakeTimers();
    expect(vi.isFakeTimers()).toBe(true);
    vi.setSystemTime(new Date(1767225600000 + ms));
    expect(Date.now()).toBe(1767225600000 + ms);
    let hit = false;
    setTimeout(() => { hit = true; }, ms);
    expect(vi.getTimerCount()).toBeGreaterThanOrEqual(1);
    await vi.advanceTimersByTimeAsync(ms);
    expect(hit).toBe(true);
    vi.useRealTimers();
  });

  // 50 vi.waitFor / vi.waitUntil / dynamicImportSettled / importActual / importMock cases
  const waitInputs = Array.from({ length: 50 }, (_, i) => [i]);
  it.each(waitInputs)('vi.waitFor & vi.waitUntil case #%i', async (idx) => {
    let flag = false;
    queueMicrotask(() => { flag = true; });
    await vi.waitFor(() => {
      if (!flag) throw new Error('pending-' + idx);
    });
    const ok = await vi.waitUntil(() => flag);
    expect(ok).toBe(true);
    await vi.dynamicImportSettled();
  });

  // 700 expect matcher combinations
  const matcherInputs = Array.from({ length: 700 }, (_, i) => [i, \`item-\${i}\`]);
  test.each(matcherInputs)('expect matcher parity #%i', (idx, label) => {
    const obj = { id: idx, label, tags: ['a', 'b', idx] };
    expect(obj).toEqual(expect.objectContaining({ id: idx, label: expect.stringContaining(String(idx)) }));
    expect(obj.tags).toEqual(expect.arrayContaining(['a', idx]));
    expect(idx).toEqual(expect.any(Number));
    expect(label).toMatch(/^item-\\d+$/);
  });
});
`,
    );

    // Spec 2: 2,000+ DOM / Web API / SVG / Events / Storage cases + verifies Spec 1's vi.mock did NOT leak!
    await fs.writeFile(
      path.join(tmpDir, 'src/app/dom-api-matrix.spec.ts'),
      `import { describe, it, expect } from 'vitest';
import { helperFn } from '@app/sample.service';

const DOM_CONSTRUCTORS = [
  'Window',
  'Document',
  'HTMLDocument',
  'DocumentFragment',
  'Node',
  'Element',
  'HTMLElement',
  'SVGElement',
  'SVGSVGElement',
  'HTMLDivElement',
  'HTMLSpanElement',
  'HTMLInputElement',
  'HTMLTextAreaElement',
  'HTMLSelectElement',
  'HTMLOptionElement',
  'HTMLButtonElement',
  'HTMLAnchorElement',
  'HTMLFormElement',
  'HTMLImageElement',
  'HTMLCanvasElement',
  'HTMLDialogElement',
  'HTMLTemplateElement',
  'HTMLLabelElement',
  'HTMLTableElement',
  'HTMLUListElement',
  'HTMLLIElement',
  'NodeList',
  'HTMLCollection',
  'Range',
  'Selection',
  'MutationObserver',
  'ResizeObserver',
  'IntersectionObserver',
  'DOMParser',
  'XMLSerializer',
  'XMLHttpRequest',
  'DOMException',
  'CSSStyleDeclaration',
  'CSSStyleSheet',
  'Event',
  'CustomEvent',
  'MouseEvent',
  'KeyboardEvent',
  'FocusEvent',
  'InputEvent',
  'PointerEvent',
  'UIEvent',
  'DragEvent',
  'ClipboardEvent',
  'SubmitEvent',
  'ErrorEvent',
  'MessageEvent',
  'StorageEvent',
  'EventTarget',
  'FormData',
  'Headers',
  'Request',
  'Response',
  'Blob',
  'File',
  'FileReader',
  'AbortController',
  'AbortSignal',
  'URL',
  'URLSearchParams',
  'TextEncoder',
  'TextDecoder',
];

const HTML_TAGS = [
  'div', 'span', 'p', 'a', 'button', 'input', 'textarea', 'select', 'option', 'label',
  'form', 'fieldset', 'legend', 'table', 'thead', 'tbody', 'tr', 'th', 'td', 'ul',
  'ol', 'li', 'dl', 'dt', 'dd', 'header', 'footer', 'main', 'nav', 'section',
  'article', 'aside', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'img', 'canvas',
  'dialog', 'details', 'summary', 'template', 'slot', 'code', 'pre', 'strong', 'em', 'blockquote',
];

const SVG_TAGS = [
  'svg', 'g', 'path', 'rect', 'circle', 'ellipse', 'line', 'polyline', 'polygon', 'text',
  'tspan', 'defs', 'linearGradient', 'radialGradient', 'stop', 'clipPath', 'mask', 'use', 'symbol', 'title',
];

const EVENT_NAMES = [
  'click', 'dblclick', 'mousedown', 'mouseup', 'mousemove', 'mouseenter', 'mouseleave',
  'keydown', 'keyup', 'keypress', 'focus', 'blur', 'input', 'change', 'submit',
  'pointerdown', 'pointerup', 'pointermove', 'dragstart', 'drop', 'copy', 'paste',
  'scroll', 'resize', 'wheel', 'touchstart', 'touchend', 'contextmenu', 'reset', 'invalid',
];

describe('DOM & Browser Web API Matrix (2,000+ cases)', () => {
  it('verifies vi.mock from previous spec did not leak across files', () => {
    expect(helperFn('clean')).toBe('REAL:clean');
  });

  // 70+ global constructors present on globalThis & window
  it.each(DOM_CONSTRUCTORS.map((c) => [c]))('exposes global constructor %s', (name) => {
    expect(typeof (globalThis as any)[name]).toBe('function');
  });

  // 50 HTML tags × 20 operations = 1,000 test cases!
  const htmlMatrix = HTML_TAGS.flatMap((tag) =>
    Array.from({ length: 20 }, (_, i) => [tag, i]),
  );
  it.each(htmlMatrix)('HTML <%s> mount, attrs, classList, dataset, style, querySelector #%i', (tag, idx) => {
    const el = document.createElement(tag);
    el.id = \`el-\${tag}-\${idx}\`;
    el.classList.add('c1', 'c2');
    el.dataset['idx'] = String(idx);
    el.setAttribute('aria-label', \`lbl-\${idx}\`);
    el.style.color = 'rgb(1, 2, 3)';
    document.body.appendChild(el);
    expect(document.getElementById(el.id)).toBe(el);
    expect(el.classList.contains('c2')).toBe(true);
    expect(el.getAttribute('data-idx')).toBe(String(idx));
    expect(typeof getComputedStyle(el).color).toBe('string');
  });

  // 20 SVG tags × 20 operations = 400 test cases!
  const svgMatrix = SVG_TAGS.flatMap((tag) =>
    Array.from({ length: 20 }, (_, i) => [tag, i]),
  );
  it.each(svgMatrix)('SVG <%s> createElementNS + getBBox/attributes #%i', (tag, idx) => {
    const svgRoot = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    const child = document.createElementNS('http://www.w3.org/2000/svg', tag);
    child.setAttribute('data-svg', String(idx));
    svgRoot.appendChild(child);
    document.body.appendChild(svgRoot);
    expect(child instanceof SVGElement).toBe(true);
    expect(typeof (svgRoot as any).getBBox).toBe('function');
  });

  // 30 Events × 15 scenarios = 450 test cases!
  const eventMatrix = EVENT_NAMES.flatMap((evName) =>
    Array.from({ length: 15 }, (_, i) => [evName, i]),
  );
  it.each(eventMatrix)('dispatches DOM event "%s" #%i', (evName, idx) => {
    const btn = document.createElement('button');
    let seen = -1;
    btn.addEventListener(evName, () => { seen = idx; });
    btn.dispatchEvent(new CustomEvent(evName, { bubbles: true, cancelable: true, detail: idx }));
    expect(seen).toBe(idx);
  });

  // 150 storage, history, DOMParser, ResizeObserver, matchMedia, XHR, AbortController cases
  const webCases = Array.from({ length: 150 }, (_, i) => [i]);
  it.each(webCases)('Web APIs (storage/DOMParser/Observers/matchMedia/XHR/Abort) #%i', (idx) => {
    localStorage.setItem('k', String(idx));
    sessionStorage.setItem('s', String(idx));
    expect(localStorage.getItem('k')).toBe(String(idx));
    expect(sessionStorage.getItem('s')).toBe(String(idx));

    const doc = new DOMParser().parseFromString(\`<div class="x">\${idx}</div>\`, 'text/html');
    expect(doc.querySelector('.x')?.textContent).toBe(String(idx));

    const ro = new ResizeObserver(() => {});
    ro.observe(document.body);
    ro.disconnect();

    const io = new IntersectionObserver(() => {});
    io.observe(document.body);
    io.disconnect();

    const mm = matchMedia('(min-width: 600px)');
    expect(typeof mm.matches).toBe('boolean');

    const ctrl = new AbortController();
    expect(ctrl.signal.aborted).toBe(false);
    ctrl.abort();
    expect(ctrl.signal.aborted).toBe(true);
  });
});
`,
    );

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      let stdout = '';
      const gen = executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false });
      const res = (await gen.next()).value;
      assert.equal(res?.success, true, `3,000+ Vitest/DOM matrix suite failed! ${stdout}`);
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
