import assert from 'node:assert/strict';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import {
  installTurboCompilerFacade,
  installTurboTestBed,
  shallowComponent,
} from '../src/testing.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
const BENCH_PKG = path.join(REPO_ROOT, 'benchmarks', 'package.json');

async function loadRealAngularTestingStack() {
  const ngCorePkg = path.join(REPO_ROOT, 'benchmarks', 'node_modules', '@angular', 'core');
  if (!fs.existsSync(ngCorePkg)) return null;
  const benchReq = createRequire(BENCH_PKG);
  const viteReq = createRequire(path.join(REPO_ROOT, 'packages', 'vite', 'package.json'));
  const compilerNapi = viteReq('@ngrs/compiler');

  const linkAndImport = async (specifier) => {
    const resolved = benchReq.resolve(specifier);
    return import(pathToFileURL(resolved).href);
  };

  if (typeof globalThis.document === 'undefined') {
    const happyPath = viteReq.resolve('happy-dom');
    const { Window } = await import(pathToFileURL(happyPath).href);
    const win = new Window({ url: 'http://localhost/' });
    for (const [k, v] of Object.entries({
      window: win,
      document: win.document,
      navigator: win.navigator,
      HTMLElement: win.HTMLElement,
      Element: win.Element,
      Node: win.Node,
      Event: win.Event,
      CustomEvent: win.CustomEvent,
      MutationObserver: win.MutationObserver,
    })) {
      Object.defineProperty(globalThis, k, { value: v, configurable: true, writable: true });
    }
  }

  installTurboCompilerFacade({ resolveFrom: path.dirname(BENCH_PKG) });

  const [ngCore, ngCommon, coreTesting, pbTesting] = await Promise.all([
    linkAndImport('@angular/core'),
    linkAndImport('@angular/common'),
    linkAndImport('@angular/core/testing'),
    linkAndImport('@angular/platform-browser/testing'),
  ]);
  return { ngCore, ngCommon, coreTesting, pbTesting, compilerNapi };
}

test('TurboTestBed + TurboCompilerFacade + shallowComponent: full Standalone & NgModule parity, TView preservation, override safety, and zero-JIT shallow rendering', async (t) => {
  const stack = await loadRealAngularTestingStack();
  if (!stack) {
    t.skip('Real @angular/* packages not present in benchmarks/node_modules');
    return;
  }

  const { ngCore, ngCommon, coreTesting, pbTesting, compilerNapi } = stack;
  const { TestBed, getTestBed, TestComponentRenderer } = coreTesting;
  const { BrowserTestingModule, platformBrowserTesting } = pbTesting;

  class DynamicDOMRenderer extends TestComponentRenderer {
    insertRootElement(rootElId, tagName = 'div') {
      const dom = ngCommon.ɵgetDOM();
      const doc = dom.getDefaultDocument();
      const old = doc.querySelectorAll('[id^=root]');
      for (let i = 0; i < old.length; i++) dom.remove(old[i]);
      const el = doc.createElement(tagName);
      el.setAttribute('id', rootElId);
      doc.body.appendChild(el);
    }
  }

  class ExtraTestingProviders {}
  ExtraTestingProviders.ɵfac = (tp) => new (tp || ExtraTestingProviders)();
  ExtraTestingProviders.ɵmod = ngCore.ɵɵdefineNgModule({ type: ExtraTestingProviders });
  ExtraTestingProviders.ɵinj = ngCore.ɵɵdefineInjector({
    providers: [{ provide: TestComponentRenderer, useClass: DynamicDOMRenderer }],
  });

  const tb = getTestBed();
  try {
    tb.resetTestEnvironment();
  } catch {}
  tb.initTestEnvironment([BrowserTestingModule, ExtraTestingProviders], platformBrowserTesting(), {
    errorOnUnknownElements: true,
    errorOnUnknownProperties: true,
  });
  installTurboTestBed({ ngCore, coreTesting });

  // Compile realistic NgModule + Standalone fixtures via Rust `transformAngularFiles`!
  const tsSource = `
import { Component, Injectable, Input, NgModule, Pipe, PipeTransform } from '@angular/core';

export let heavyNgModuleChildConstructs = 0;
export let heavyStandaloneChildConstructs = 0;

@Injectable({ providedIn: 'root' })
export class LabelService {
  getLabel() { return 'REAL-SVC'; }
}

@Pipe({ name: 'shout', standalone: false })
export class ShoutPipe implements PipeTransform {
  transform(v: string) { return v.toUpperCase() + '!'; }
}

@Component({
  selector: 'app-heavy-mod-child',
  standalone: false,
  template: '<span class="heavy-mod">HEAVY-{{ item }}</span>',
})
export class HeavyModChildComponent {
  @Input() item = '';
  constructor() { heavyNgModuleChildConstructs++; }
}

@NgModule({
  declarations: [ShoutPipe, HeavyModChildComponent],
  exports: [ShoutPipe, HeavyModChildComponent],
})
export class SharedUiModule {}

@Component({
  selector: 'app-mod-host',
  standalone: false,
  providers: [LabelService],
  template: '<div class="mod-host"><b class="lbl">{{ svc.getLabel() | shout }}</b><app-heavy-mod-child [item]="code"></app-heavy-mod-child></div>',
})
export class ModHostComponent {
  code = 'M1';
  constructor(public svc: LabelService) {}
}

@Pipe({ name: 'tag', standalone: true })
export class TagPipe implements PipeTransform {
  transform(v: string) { return '[' + v + ']'; }
}

@Component({
  selector: 'app-heavy-sa-child',
  standalone: true,
  template: '<em class="heavy-sa">SA-{{ count }}</em>',
})
export class HeavySaChildComponent {
  @Input() count = 0;
  constructor() { heavyStandaloneChildConstructs++; }
}

@Component({
  selector: 'app-heavy-sa-child',
  standalone: true,
  template: '<em class="mock-sa">MOCKED-{{ count }}</em>',
})
export class MockSaChildComponent {
  @Input() count = 0;
}

@Component({
  selector: 'app-sa-page',
  standalone: true,
  imports: [TagPipe, HeavySaChildComponent],
  providers: [LabelService],
  template: '<section class="sa-page"><span class="t">{{ svc.getLabel() | tag }}</span><app-heavy-sa-child [count]="42"></app-heavy-sa-child></section>',
})
export class StandalonePageComponent {
  constructor(public svc: LabelService) {}
}
`;

  const compiled = compilerNapi.transformAngularFiles(
    [{ path: '/virtual/spec-fixtures.ts', content: tsSource }],
    { compilationMode: 'experimental-local' },
  );
  const jsCode = compiled.files[0].js;

  // Evaluate compiled Ivy module by mapping `@angular/core` to our loaded `ngCore`
  const moduleExports = {};
  const evalBody = jsCode
    .replace(/import\s+\*\s+as\s+(\w+)\s+from\s+['"]@angular\/core['"];?/g, 'const $1 = __ngCore;')
    .replace(/import\s+\{([^}]+)\}\s+from\s+['"]@angular\/core['"];?/g, (_m, specifiers) => {
      const normalized = specifiers.replace(/\s+as\s+/g, ': ');
      return `const { ${normalized} } = __ngCore;`;
    })
    .replace(/export\s+let\s+(\w+)/g, 'let $1')
    .replace(/export\s+class\s+(\w+)/g, 'class $1');

  const runner = new Function(
    '__ngCore',
    '__out',
    `${evalBody}
__out.getCounts = () => ({ heavyNgModuleChildConstructs, heavyStandaloneChildConstructs });
__out.resetCounts = () => { heavyNgModuleChildConstructs = 0; heavyStandaloneChildConstructs = 0; };
__out.LabelService = LabelService;
__out.ShoutPipe = ShoutPipe;
__out.HeavyModChildComponent = HeavyModChildComponent;
__out.SharedUiModule = SharedUiModule;
__out.ModHostComponent = ModHostComponent;
__out.TagPipe = TagPipe;
__out.HeavySaChildComponent = HeavySaChildComponent;
__out.MockSaChildComponent = MockSaChildComponent;
__out.StandalonePageComponent = StandalonePageComponent;
`,
  );
  runner(ngCore, moduleExports);

  const {
    LabelService,
    SharedUiModule,
    ModHostComponent,
    HeavySaChildComponent,
    MockSaChildComponent,
    StandalonePageComponent,
    getCounts,
    resetCounts,
  } = moduleExports;

  // --- 1. NgModule Test 1: warms scope + TView ---
  resetCounts();
  TestBed.configureTestingModule({
    imports: [SharedUiModule],
    declarations: [ModHostComponent],
  });
  const f1 = TestBed.createComponent(ModHostComponent);
  f1.detectChanges();
  assert.equal(f1.nativeElement.querySelector('.lbl').textContent, 'REAL-SVC!');
  assert.equal(f1.nativeElement.querySelector('.heavy-mod').textContent, 'HEAVY-M1');
  assert.equal(getCounts().heavyNgModuleChildConstructs, 1);
  const warmNgModuleTView = ModHostComponent.ɵcmp.tView;
  assert.ok(warmNgModuleTView, 'ModHostComponent.ɵcmp.tView should be populated');
  TestBed.resetTestingModule();

  // --- 2. NgModule Test 2 (identical scope): preserves exact `TView` without rebuilding! ---
  TestBed.configureTestingModule({
    imports: [SharedUiModule],
    declarations: [ModHostComponent],
  });
  const f2 = TestBed.createComponent(ModHostComponent);
  f2.detectChanges();
  assert.equal(
    ModHostComponent.ɵcmp.tView,
    warmNgModuleTView,
    'TurboTestBed must preserve warm NgModule TView across identical configureTestingModule runs!',
  );
  TestBed.resetTestingModule();

  // --- 3. NgModule Test 3: `shallowComponent(ModHostComponent)` strips HeavyModChildComponent (0 constructs!) while keeping ShoutPipe! ---
  resetCounts();
  TestBed.configureTestingModule({
    imports: [SharedUiModule],
    declarations: [ModHostComponent],
  });
  shallowComponent(ModHostComponent);
  const f3 = TestBed.createComponent(ModHostComponent);
  f3.detectChanges();
  assert.equal(f3.nativeElement.querySelector('.lbl').textContent, 'REAL-SVC!');
  assert.equal(
    getCounts().heavyNgModuleChildConstructs,
    0,
    'shallowComponent on NgModule host must NOT instantiate HeavyModChildComponent!',
  );
  TestBed.resetTestingModule();

  // --- 4. NgModule Test 4: verify automatic restore after `shallowComponent()` ---
  resetCounts();
  TestBed.configureTestingModule({
    imports: [SharedUiModule],
    declarations: [ModHostComponent],
  });
  const f4 = TestBed.createComponent(ModHostComponent);
  f4.detectChanges();
  assert.equal(
    getCounts().heavyNgModuleChildConstructs,
    1,
    'HeavyModChildComponent must be automatically restored after TestBed.resetTestingModule()!',
  );
  TestBed.resetTestingModule();

  // --- 5. NgModule Override Safety: `overrideProvider` invalidates warm TView cleanly ---
  TestBed.configureTestingModule({
    imports: [SharedUiModule],
    declarations: [ModHostComponent],
  });
  TestBed.overrideProvider(LabelService, { useValue: { getLabel: () => 'overridden-mod' } });
  const f5 = TestBed.createComponent(ModHostComponent);
  f5.detectChanges();
  assert.equal(f5.nativeElement.querySelector('.lbl').textContent, 'OVERRIDDEN-MOD!');
  TestBed.resetTestingModule();

  // --- 6. Standalone Test 1 & 2: O(1) cached graph + overrideProvider + shallowComponent replace ---
  resetCounts();
  TestBed.configureTestingModule({ imports: [StandalonePageComponent] });
  const s1 = TestBed.createComponent(StandalonePageComponent);
  s1.detectChanges();
  assert.equal(s1.nativeElement.querySelector('.t').textContent, '[REAL-SVC]');
  assert.equal(s1.nativeElement.querySelector('.heavy-sa').textContent, 'SA-42');
  assert.equal(getCounts().heavyStandaloneChildConstructs, 1);
  TestBed.resetTestingModule();

  // Standalone shallowComponent with zero-JIT child replacement (`HeavySaChildComponent` -> `MockSaChildComponent`)
  resetCounts();
  shallowComponent(StandalonePageComponent, {
    replace: [[HeavySaChildComponent, MockSaChildComponent]],
  });
  TestBed.configureTestingModule({ imports: [StandalonePageComponent] });
  const s2 = TestBed.createComponent(StandalonePageComponent);
  s2.detectChanges();
  assert.equal(s2.nativeElement.querySelector('.t').textContent, '[REAL-SVC]');
  assert.equal(s2.nativeElement.querySelector('.mock-sa').textContent, 'MOCKED-42');
  assert.equal(
    getCounts().heavyStandaloneChildConstructs,
    0,
    'shallowComponent replace must swap HeavySaChildComponent for MockSaChildComponent with zero heavy instantiations!',
  );
  TestBed.resetTestingModule();

  // Standalone automatic restore + `TestBed.overrideTemplate` lazy JIT fallback
  TestBed.configureTestingModule({ imports: [StandalonePageComponent] });
  TestBed.overrideTemplate(StandalonePageComponent, '<div class="jit-tpl">LAZY-JIT-OK</div>');
  const s3 = TestBed.createComponent(StandalonePageComponent);
  s3.detectChanges();
  assert.equal(s3.nativeElement.querySelector('.jit-tpl').textContent, 'LAZY-JIT-OK');
  TestBed.resetTestingModule();

  // Verify original Rust AOT template is restored after `overrideTemplate`!
  resetCounts();
  const s4 = TestBed.createComponent(StandalonePageComponent);
  s4.detectChanges();
  assert.equal(s4.nativeElement.querySelector('.heavy-sa').textContent, 'SA-42');
  assert.equal(getCounts().heavyStandaloneChildConstructs, 1);
  TestBed.resetTestingModule();
});

test('Standalone CI-safe TurboCompilerFacade & shallowComponent contract (zero external Angular install required)', () => {
  const facade = installTurboCompilerFacade();
  assert.ok(facade);
  assert.equal(facade, globalThis.ng.ɵcompilerFacade);
  assert.equal(typeof facade.compileInjector, 'function');
  assert.equal(typeof facade.compileNgModule, 'function');
  const injDef = facade.compileInjector({ ɵɵdefineInjector: (d) => d }, 'test.js', {
    providers: ['P1'],
  });
  assert.deepEqual(injDef, { providers: ['P1'] });

  // Zero-eval Partial-Ivy declaration fast paths (`compileFactoryDeclaration`, `compileInjectorDeclaration`,
  // `compileNgModuleDeclaration`, `compileInjectableDeclaration`) without loading `@angular/compiler`
  class FastSvc {}
  const fastFac = facade.compileFactoryDeclaration({}, 'svc.js', { type: FastSvc, deps: [] });
  assert.ok(fastFac() instanceof FastSvc);
  FastSvc.ɵfac = fastFac;

  const fastInj = facade.compileInjectableDeclaration(
    { ɵɵdefineInjectable: (d) => d },
    'svc.js',
    { type: FastSvc, providedIn: 'root' },
  );
  assert.equal(fastInj.token, FastSvc);
  assert.equal(fastInj.providedIn, 'root');
  assert.ok(fastInj.factory() instanceof FastSvc);

  const fastInjDecl = facade.compileInjectorDeclaration(
    { ɵɵdefineInjector: (d) => d },
    'mod.js',
    { type: FastSvc, providers: ['P2'], imports: ['M1'] },
  );
  assert.deepEqual(fastInjDecl, { providers: ['P2'], imports: ['M1'] });

  const forwardClosure = () => ['DirA'];
  let registeredId = null;
  const fastModDecl = facade.compileNgModuleDeclaration(
    {
      ɵɵdefineNgModule: (d) => d,
      ɵɵregisterNgModuleType: (_t, id) => {
        registeredId = id;
      },
    },
    'mod.js',
    { type: FastSvc, imports: forwardClosure, exports: ['DirA'], id: 'fast-mod' },
  );
  assert.equal(fastModDecl.type, FastSvc);
  assert.equal(fastModDecl.imports, forwardClosure);
  assert.deepEqual(fastModDecl.exports, ['DirA']);
  assert.equal(registeredId, 'fast-mod');

  class ChildA {
    static ɵcmp = { type: ChildA, selectors: [['app-a']] };
  }
  class ChildB {
    static ɵcmp = { type: ChildB, selectors: [['app-b']] };
  }
  class MockB {
    static ɵcmp = { type: MockB, selectors: [['app-b']] };
  }
  class DirX {
    static ɵdir = { type: DirX, selectors: [['', 'dirX', '']] };
  }
  class PipeY {
    static ɵpipe = { type: PipeY, name: 'pipeY' };
  }
  class HostComp {
    static ɵcmp = {
      type: HostComp,
      standalone: true,
      selectors: [['app-host']],
      dependencies: () => [ChildA, ChildB, DirX, PipeY],
    };
  }

  // 1. Default mode (no `keep`): strips child components (ChildA, ChildB) while preserving directives (DirX) & pipes (PipeY)
  shallowComponent(HostComp);
  assert.deepEqual(HostComp.ɵcmp.dependencies(), [DirX, PipeY]);

  const stateSym = Symbol.for('@ngrs/testing/turbo-state');
  const restores = globalThis[stateSym]?.pendingShallowRestores || [];
  while (restores.length > 0) restores.pop()();
  assert.deepEqual(HostComp.ɵcmp.dependencies(), [ChildA, ChildB, DirX, PipeY]);

  // 2. Explicit `keep` whitelist + `replace`: keeps only ChildA + MockB
  shallowComponent(HostComp, {
    keep: [ChildA],
    replace: [[ChildB, MockB]],
  });
  const deps = HostComp.ɵcmp.dependencies();
  assert.deepEqual(deps, [ChildA, MockB]);

  // Restore via pendingShallowRestores
  while (restores.length > 0) restores.pop()();
  assert.deepEqual(HostComp.ɵcmp.dependencies(), [ChildA, ChildB, DirX, PipeY]);

  class PlainClass {}
  assert.throws(() => shallowComponent(PlainClass), /does not have an Angular static ɵcmp/);

  // 3. Verify DI `deps` fast-path & inherited `deps: null` in `compileFactory` / `compileInjectableDeclaration`
  // work zero-JIT without `@angular/compiler` installed!
  class TokenA {}
  class TokenB {}
  class ServiceWithDeps {
    constructor(a, b, attr) {
      this.a = a;
      this.b = b;
      this.attr = attr;
    }
  }
  const dirCalls = [];
  const injCalls = [];
  const attrCalls = [];
  const fakeEnv = {
    ɵɵdirectiveInject(tok, flags) {
      dirCalls.push([tok, flags]);
      return `dir:${tok.name}:${flags ?? 0}`;
    },
    ɵɵinject(tok, flags) {
      injCalls.push([tok, flags]);
      return `inj:${tok.name}:${flags ?? 0}`;
    },
    ɵɵinjectAttribute(name) {
      attrCalls.push(name);
      return `attr:${name}`;
    },
    ɵɵgetInheritedFactory(cls) {
      return (sub) => new sub('from-base', 'b', 'c');
    },
    ɵɵdefineInjectable(def) {
      return def;
    },
  };
  const compFac = facade.compileFactory(fakeEnv, 'cmp.js', {
    name: 'ServiceWithDeps',
    type: ServiceWithDeps,
    target: 1, // Component -> directiveInject
    deps: [
      { token: TokenA },
      { token: TokenB, optional: true, self: true },
      { token: 'role', attribute: true },
    ],
  });
  const cmpInst = compFac();
  assert.equal(cmpInst.a, 'dir:TokenA:0');
  assert.equal(cmpInst.b, 'dir:TokenB:10'); // Optional(8) | Self(2) = 10
  assert.equal(cmpInst.attr, 'attr:role');
  assert.deepEqual(attrCalls, ['role']);

  const pipeFac = facade.compileFactory(fakeEnv, 'pipe.js', {
    name: 'ServiceWithDeps',
    type: ServiceWithDeps,
    target: 3, // Pipe -> directiveInject with ForPipe(16)
    deps: [{ token: TokenA, skipSelf: true }],
  });
  assert.equal(pipeFac().a, 'dir:TokenA:20'); // ForPipe(16) | SkipSelf(4) = 20

  const inhFac = facade.compileFactoryDeclaration(fakeEnv, 'inh.js', {
    type: ServiceWithDeps,
    target: 2,
    deps: null,
  });
  assert.equal(inhFac().a, 'from-base');

  const injDecl = facade.compileInjectableDeclaration(fakeEnv, 'svc.js', {
    type: ServiceWithDeps,
    providedIn: 'root',
    deps: [{ token: TokenA, optional: true }],
  });
  assert.equal(injDecl.providedIn, 'root');
  assert.equal(injDecl.factory().a, 'inj:TokenA:8');
});
