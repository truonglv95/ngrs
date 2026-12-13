import assert from 'node:assert/strict';
import fs from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import * as vite from 'vite';
import angular, {
  createEsbuildLinkerPlugin,
  createRolldownLinkerPlugin,
  isRolldownVite,
} from '../src/index.mjs';

const { build: viteBuild, createServer } = vite;

const MINIMAL_ANGULAR_CORE_DTS = `
export interface Component {
  selector?: string;
  standalone?: boolean;
  template?: string;
  templateUrl?: string;
  styles?: string[];
  styleUrls?: string[];
  styleUrl?: string;
  imports?: any[];
}
export interface Directive {
  selector?: string;
  standalone?: boolean;
}
export declare function Component( meta: Component ): ClassDecorator;
export declare function Directive( meta: Directive ): ClassDecorator;
export declare const ɵɵFactoryTarget: {
  readonly Directive: 0;
  readonly Component: 1;
  readonly Injectable: 2;
  readonly Pipe: 3;
  readonly NgModule: 4;
};
export declare function ɵɵdefineComponent( def: any ): any;
export declare function ɵɵngDeclareComponent( decl: any ): any;
export declare function ɵɵdefineDirective( def: any ): any;
export declare function ɵɵngDeclareDirective( decl: any ): any;
export declare function ɵɵdefineFactory( def: any ): any;
export declare function ɵɵngDeclareFactory( decl: any ): any;
export type ɵɵFactoryDeclaration<T, CtorDependencies> = unknown;
export type ɵɵComponentDeclaration<T, Selector, ExportAs, InputMap, OutputMap, QueryFields, NgContentSelectors, IsStandalone, HostDirectives> = unknown;
export type ɵɵDirectiveDeclaration<T, Selector, ExportAs, InputMap, OutputMap, QueryFields, Never, IsStandalone, HostDirectives> = unknown;
export declare function ɵɵelementStart( index: number, name: string, attrsIndex?: number | null, localRefsIndex?: number ): any;
export declare function ɵɵelementEnd(): any;
export declare function ɵɵtext( index: number, value?: string ): any;
export declare function ɵɵtextInterpolate( v0: any ): any;
export declare function ɵɵtextInterpolate1( prefix: string, v0: any, suffix?: string ): any;
export declare function ɵɵadvance( delta?: number ): void;
export declare function ɵɵreplaceMetadata( type: any, cb: any, namespaces: any[], locals: any[], meta: any, id: string ): void;
export declare function ɵɵgetReplaceMetadataURL( id: string, timestamp: any, base: string ): string;
`;

const MINIMAL_ANGULAR_CORE_MJS = `
export function Component() { return (cls) => cls; }
export function Directive() { return (cls) => cls; }
export const ɵɵFactoryTarget = { Directive: 0, Component: 1, Injectable: 2, Pipe: 3, NgModule: 4 };
export function ɵɵdefineComponent(def) { globalThis.__ng = def; return def; }
export function ɵɵdefineDirective(def) { globalThis.__ngDir = def; return def; }
export function ɵɵdefineFactory(def) { return def.factory; }
export function ɵɵelementStart(...a) { globalThis.__ng = a; return ɵɵelementStart; }
export function ɵɵelementEnd(...a) { globalThis.__ng = a; return ɵɵelementEnd; }
export function ɵɵelement(...a) { globalThis.__ng = a; return ɵɵelement; }
export function ɵɵdomElementStart(...a) { globalThis.__ng = a; return ɵɵdomElementStart; }
export function ɵɵdomElementEnd(...a) { globalThis.__ng = a; return ɵɵdomElementEnd; }
export function ɵɵdomElement(...a) { globalThis.__ng = a; return ɵɵdomElement; }
export function ɵɵtext(...a) { globalThis.__ng = a; }
export function ɵɵtextInterpolate(...a) { globalThis.__ng = a; }
export function ɵɵtextInterpolate1(...a) { globalThis.__ng = a; }
export function ɵɵadvance(...a) { globalThis.__ng = a; }
export function ɵɵsetComponentScope(...a) { globalThis.__ng = a; }
export function ɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
export function ɵɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
export function ɵɵreplaceMetadata(...a) { globalThis.__ng = a; }
export function ɵɵgetReplaceMetadataURL(id, t) { return '/@ng/component?c=' + id + '&t=' + t; }
`;

async function createTempAngularFixture() {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-vite-test-'));

  await mkdir(path.join(dir, 'node_modules', '@angular', 'core'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '21.0.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
  );
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.d.ts'),
    MINIMAL_ANGULAR_CORE_DTS,
  );
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.mjs'),
    MINIMAL_ANGULAR_CORE_MJS,
  );

  // Partially compiled Angular library inside node_modules (`ɵɵngDeclareComponent` + `ɵɵngDeclareDirective`)
  await mkdir(path.join(dir, 'node_modules', 'demo-ui-lib'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', 'demo-ui-lib', 'package.json'),
    JSON.stringify({
      name: 'demo-ui-lib',
      version: '1.0.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
  );
  await writeFile(
    path.join(dir, 'node_modules', 'demo-ui-lib', 'index.d.ts'),
    `import * as i0 from '@angular/core';
export declare class UiHighlightDirective {
  static ɵfac: i0.ɵɵFactoryDeclaration<UiHighlightDirective, never>;
  static ɵdir: i0.ɵɵDirectiveDeclaration<UiHighlightDirective, "[uiHighlight]", never, {}, {}, never, never, true, never>;
}
export declare class UiBadgeComponent {
  static ɵfac: i0.ɵɵFactoryDeclaration<UiBadgeComponent, never>;
  static ɵcmp: i0.ɵɵComponentDeclaration<UiBadgeComponent, "ui-badge", never, {}, {}, never, never, true, never>;
}
`,
  );
  await writeFile(
    path.join(dir, 'node_modules', 'demo-ui-lib', 'index.mjs'),
    `import * as i0 from '@angular/core';
export class UiHighlightDirective {}
UiHighlightDirective.ɵfac = i0.ɵɵngDeclareFactory({
  minVersion: "12.0.0",
  version: "21.0.0",
  ngImport: i0,
  type: UiHighlightDirective,
  deps: [],
  target: i0.ɵɵFactoryTarget.Directive
});
UiHighlightDirective.ɵdir = i0.ɵɵngDeclareDirective({
  minVersion: "14.0.0",
  version: "21.0.0",
  type: UiHighlightDirective,
  isStandalone: true,
  selector: "[uiHighlight]",
  ngImport: i0
});
export class UiBadgeComponent {}
UiBadgeComponent.ɵfac = i0.ɵɵngDeclareFactory({
  minVersion: "12.0.0",
  version: "21.0.0",
  ngImport: i0,
  type: UiBadgeComponent,
  deps: [],
  target: i0.ɵɵFactoryTarget.Component
});
UiBadgeComponent.ɵcmp = i0.ɵɵngDeclareComponent({
  minVersion: "14.0.0",
  version: "21.0.0",
  type: UiBadgeComponent,
  isStandalone: true,
  selector: "ui-badge",
  ngImport: i0,
  template: "<span class=\\"badge\\">Linked Badge</span>",
  isInline: true
});
`,
  );

  await mkdir(path.join(dir, 'src', 'styles'), { recursive: true });
  await mkdir(path.join(dir, 'src', 'environments'), { recursive: true });
  await mkdir(path.join(dir, 'src', 'app'), { recursive: true });

  await writeFile(
    path.join(dir, 'src', 'styles', '_tokens.scss'),
    `$brand-color: rgb(12, 34, 56);\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'environments', 'environment.ts'),
    `export const environment = { mode: 'dev' };\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'environments', 'environment.prod.ts'),
    `export const environment = { mode: 'prod-replaced' };\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.html'),
    `<div class="hero" uiHighlight><h1>Mode: {{ mode }}</h1><ui-badge></ui-badge></div>\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.scss'),
    `@use 'tokens';\n:host { display: block; }\n.hero { color: tokens.$brand-color; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import { UiBadgeComponent, UiHighlightDirective } from 'demo-ui-lib';
import { environment } from '../environments/environment';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [UiBadgeComponent, UiHighlightDirective],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  mode = environment.mode;
}
`,
  );
  await writeFile(
    path.join(dir, 'src', 'main.ts'),
    `import { AppComponent } from './app/app.component';\nconsole.log(AppComponent);\n`,
  );
  await writeFile(
    path.join(dir, 'tsconfig.app.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
        strict: true,
      },
      files: ['src/main.ts'],
    }),
  );

  return dir;
}

test('Vite 8 Rolldown engine check & @ngrs/vite Rolldown + esbuild fallback linker plugin configuration', async (t) => {
  assert.equal(Boolean(vite.rolldownVersion), true, 'Expected Vite 8 native Rust Rolldown engine');
  assert.equal(isRolldownVite, true);

  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  const plugins = angular({
    tsconfig: 'tsconfig.app.json',
    workspaceRoot: dir,
    hmr: false,
    sourceMap: true,
    stylePreprocessorOptions: {
      includePaths: ['src/styles'],
    },
    fileReplacements: [
      {
        replace: 'src/environments/environment.ts',
        with: 'src/environments/environment.prod.ts',
      },
    ],
  });

  assert.equal(plugins.length, 2);
  assert.equal(plugins[0].name, 'ngrs:angular-compiler');
  assert.equal(plugins[1].name, 'ngrs:ivy-linker');

  // Vite 8 registers native Rolldown plugin under optimizeDeps.rolldownOptions.plugins (zero esbuildOptions)
  const rolldownConfig = plugins[1].config({}, { command: 'serve', mode: 'development' });
  assert.equal(rolldownConfig.optimizeDeps.esbuildOptions, undefined);
  const rolldownPlugins = rolldownConfig.optimizeDeps.rolldownOptions.plugins;
  assert.ok(rolldownPlugins.some((p) => p.name === 'ngrs:rolldown-ivy-linker'));

  // Fallback for Vite 6/7 (`useRolldown: false`) preserves optimizeDeps.esbuildOptions.plugins
  const legacyPlugins = angular({ workspaceRoot: dir, useRolldown: false });
  const legacyConfig = legacyPlugins[1].config({}, { command: 'serve', mode: 'development' });
  assert.ok(
    legacyConfig.optimizeDeps.esbuildOptions.plugins.some(
      (p) => p.name === 'ngrs-esbuild-ivy-linker',
    ),
  );

  // Test native Rolldown linker plugin `transform` hook directly on Partial-Ivy component + directive
  const libPath = path.join(dir, 'node_modules', 'demo-ui-lib', 'index.mjs');
  const libSource = await readFile(libPath, 'utf8');
  const rolldownLinked = createRolldownLinkerPlugin({ sourceMapping: true }).transform(
    libSource,
    libPath,
  );
  assert.ok(rolldownLinked);
  assert.match(rolldownLinked.code, /ɵɵdefineComponent/);
  assert.match(rolldownLinked.code, /ɵɵdefineDirective/);
  assert.doesNotMatch(rolldownLinked.code, /ɵɵngDeclare/);

  // Test Vite 6/7 esbuild fallback plugin `onLoad` hook directly
  let onLoadCallback;
  createEsbuildLinkerPlugin({ sourceMapping: false }).setup({
    onLoad(_opts, cb) {
      onLoadCallback = cb;
    },
  });
  const esbuildLinked = await onLoadCallback({ path: libPath });
  assert.ok(esbuildLinked);
  assert.match(esbuildLinked.contents, /ɵɵdefineComponent/);
  assert.match(esbuildLinked.contents, /ɵɵdefineDirective/);
  assert.doesNotMatch(esbuildLinked.contents, /ɵɵngDeclare/);

  // Run a full Vite 8 Rolldown production bundle (`build.rolldownOptions`)
  const outDir = path.join(dir, 'dist');
  const output = await viteBuild({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    plugins,
    build: {
      outDir,
      minify: false,
      sourcemap: true,
      rolldownOptions: {
        input: path.join(dir, 'src', 'main.ts'),
      },
    },
  });

  const chunks = (Array.isArray(output) ? output : [output]).flatMap((r) => r.output);
  const entryChunk = chunks.find((c) => c.type === 'chunk' && c.isEntry);
  assert.ok(entryChunk, 'Expected Rolldown-emitted entry chunk');

  // 1. Component compiled to ɵɵdefineComponent
  assert.match(entryChunk.code, /ɵɵdefineComponent/);
  // 2. External SCSS compiled via `sass` with `includePaths` + `:host` & element encapsulated by ShadowCss
  assert.match(entryChunk.code, /rgb\(12,\s*34,\s*56\)/);
  assert.match(entryChunk.code, /\[_nghost-/);
  assert.match(entryChunk.code, /\[_ngcontent-/);
  // 3. fileReplacements applied (`prod-replaced` instead of `dev`)
  assert.match(entryChunk.code, /prod-replaced/);
  assert.doesNotMatch(entryChunk.code, /mode:\s*['"]dev['"]/);
  // 4. `demo-ui-lib` in node_modules linked by `ngrs:ivy-linker` (both component & directive, zero ɵɵngDeclare*)
  assert.match(entryChunk.code, /Linked Badge/);
  assert.match(entryChunk.code, /ɵɵdefineDirective/);
  assert.doesNotMatch(entryChunk.code, /ɵɵngDeclare/);
});

test('@ngrs/vite Vite 8 dev server pre-bundles Partial-Ivy deps with Rolldown, serves live HMR, and incrementally rebuilds on HTTP fetch', async (t) => {
  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  const server = await createServer({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    cacheDir: path.join(dir, '.vite-cache'),
    optimizeDeps: {
      noDiscovery: true,
      include: ['demo-ui-lib'],
    },
    plugins: angular({
      tsconfig: 'tsconfig.app.json',
      workspaceRoot: dir,
      hmr: true,
      stylePreprocessorOptions: {
        includePaths: ['src/styles'],
      },
    }),
    server: { port: 0, watch: null },
  });
  await server.listen();
  t.after(() => server.close());

  // Wait for Vite 8 Rolldown optimizeDeps pre-bundling of `demo-ui-lib` and verify linked output on disk
  await server.environments.client.depsOptimizer?.init();
  const prebundledCacheDir = path.join(dir, '.vite-cache', 'deps');
  if (fs.existsSync(prebundledCacheDir)) {
    const prebundledFiles = fs.readdirSync(prebundledCacheDir).filter((f) => f.endsWith('.js'));
    const prebundledDemo = prebundledFiles.find((f) => f.startsWith('demo-ui-lib'));
    if (prebundledDemo) {
      const prebundledCode = await readFile(path.join(prebundledCacheDir, prebundledDemo), 'utf8');
      assert.match(prebundledCode, /ɵɵdefineComponent/);
      assert.match(prebundledCode, /ɵɵdefineDirective/);
      assert.doesNotMatch(prebundledCode, /ɵɵngDeclare/);
    }
  }

  const address = server.httpServer.address();
  const baseUrl = `http://localhost:${address.port}`;

  // Fetch /src/app/app.component.ts over real HTTP and verify Ivy compilation + HMR bootstrap
  const compRes1 = await fetch(`${baseUrl}/src/app/app.component.ts`);
  assert.equal(compRes1.status, 200);
  const initialCode = await compRes1.text();
  assert.match(initialCode, /AppComponent_HmrLoad/);
  assert.match(initialCode, /Mode:/);

  // Extract HMR ID from emitted code
  const idMatch = /const id = ["']([^"']+)["']/.exec(initialCode);
  assert.ok(idMatch, 'Expected encoded HMR component ID');
  const encodedId = idMatch[1];

  // Initial /@ng/component request returns clean no-op module
  const initHmrRes = await fetch(`${baseUrl}/@ng/component?c=${encodedId}&t=1`);
  assert.equal(initHmrRes.status, 200);
  assert.match(await initHmrRes.text(), /export default null/);

  // Modify external HTML template on disk and immediately re-fetch /src/app/app.component.ts via HTTP
  // (even with `watch: null`, @ngrs/vite detects the resource edit and runs incremental NgrsProgram::rebuild!)
  const htmlFile = path.join(dir, 'src', 'app', 'app.component.html');
  await writeFile(
    htmlFile,
    `<div class="hero" uiHighlight><h1>Updated Live HMR: {{ mode }}</h1><ui-badge></ui-badge></div>\n`,
  );

  const compRes2 = await fetch(`${baseUrl}/src/app/app.component.ts`);
  assert.equal(compRes2.status, 200);
  const rebuiltCode = await compRes2.text();
  assert.match(rebuiltCode, /Updated Live HMR/);

  // Also verify /@ng/component returns the compiled Angular HMR update callback
  const updatedHmrRes = await fetch(`${baseUrl}/@ng/component?c=${encodedId}&t=2`);
  const updatedHmrBody = await updatedHmrRes.text();
  assert.match(updatedHmrBody, /Updated Live HMR/);
  assert.match(updatedHmrBody, /export default function/);

  // Also verify SCSS partial edit triggers re-preprocessing + incremental rebuild
  await writeFile(
    path.join(dir, 'src', 'styles', '_tokens.scss'),
    `$brand-color: rgb(200, 100, 50);\n`,
  );
  const compRes3 = await fetch(`${baseUrl}/src/app/app.component.ts`);
  assert.match(await compRes3.text(), /rgb\(200,\s*100,\s*50\)/);
});

test('@ngrs/vite handleHotUpdate sends angular:component-update with zero full-reload on watched .html, .scss, and partial edits', async (t) => {
  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  const server = await createServer({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    cacheDir: path.join(dir, '.vite-cache-watch'),
    optimizeDeps: { noDiscovery: true },
    plugins: angular({
      tsconfig: 'tsconfig.app.json',
      workspaceRoot: dir,
      hmr: true,
      stylePreprocessorOptions: {
        includePaths: ['src/styles'],
      },
    }),
    server: { port: 0 },
  });
  await server.listen();
  t.after(() => server.close());

  const wsPayloads = [];
  const origWsSend = server.ws.send.bind(server.ws);
  server.ws.send = (...args) => {
    wsPayloads.push(args[0]);
    return origWsSend(...args);
  };
  if (server.environments?.client?.hot) {
    const origHotSend = server.environments.client.hot.send.bind(server.environments.client.hot);
    server.environments.client.hot.send = (...args) => {
      wsPayloads.push(args[0]);
      return origHotSend(...args);
    };
  }

  // Transform component first so `this.addWatchFile` registers `.html`, `.scss`, and `_tokens.scss`
  const tx = await server.transformRequest('/src/app/app.component.ts');
  assert.ok(tx?.code.includes('AppComponent_HmrLoad'));

  const waitForUpdates = async (minCount) => {
    const deadline = Date.now() + 5000;
    while (Date.now() < deadline) {
      const count = wsPayloads.filter(
        (p) => p?.type === 'custom' && p?.event === 'angular:component-update',
      ).length;
      if (count >= minCount) {
        await new Promise((r) => setTimeout(r, 80));
        return;
      }
      await new Promise((r) => setTimeout(r, 30));
    }
    assert.fail(`Timed out waiting for ${minCount} angular:component-update events`);
  };

  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.html'),
    `<div class="hero" uiHighlight><h1>Live Watcher HTML HMR: {{ mode }}</h1><ui-badge></ui-badge></div>\n`,
  );
  await waitForUpdates(1);

  const countBeforeScss = wsPayloads.filter(
    (p) => p?.type === 'custom' && p?.event === 'angular:component-update',
  ).length;
  await writeFile(
    path.join(dir, 'src', 'styles', '_tokens.scss'),
    `$brand-color: rgb(99, 88, 77);\n`,
  );
  await waitForUpdates(countBeforeScss + 1);

  const fullReloads = wsPayloads.filter((p) => p?.type === 'full-reload');
  assert.equal(
    fullReloads.length,
    0,
    `Expected zero full-reload events on .html / partial .scss edits, got: ${JSON.stringify(fullReloads)}`,
  );
});

test('Standalone @ngrs/vite compiles global .scss, ?direct, ?inline, .module.scss, node_modules @use, additionalData, and subdirectory url() without sass or sass-embedded installed', async (t) => {
  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  // Confirm neither `sass` nor `sass-embedded` is installed in the test workspace
  const tempReq = createRequire(path.join(dir, 'package.json'));
  assert.throws(() => tempReq.resolve('sass-embedded'), /Cannot find module/);
  assert.throws(() => tempReq.resolve('sass'), /Cannot find module/);

  await mkdir(path.join(dir, 'node_modules', '@acme', 'tokens'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', '@acme', 'tokens', '_index.scss'),
    `$acme-accent: #4f46e5;\n$injected-space: 20px;\n`,
  );

  await mkdir(path.join(dir, 'src', 'styles', 'fonts'), { recursive: true });
  await writeFile(path.join(dir, 'src', 'styles', 'fonts', 'Inter.woff2'), 'WOFF2DATA');
  await writeFile(
    path.join(dir, 'src', 'styles', 'fonts', '_font.scss'),
    `@font-face { font-family: 'InterTest'; src: url('./Inter.woff2') format('woff2'); }\n`,
  );

  await writeFile(
    path.join(dir, 'src', 'global.scss'),
    `@use './styles/fonts/font';\nbody { background: acme.$acme-accent; padding: acme.$injected-space; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'card.module.scss'),
    `.cardBox { border: 2px solid acme.$acme-accent; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'vite-env.d.ts'),
    `declare module '*.scss';\ndeclare module '*?inline' { const css: string; export default css; }\ndeclare module '*.module.scss' { const classes: Record<string, string>; export default classes; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'main.ts'),
    `/// <reference path="./vite-env.d.ts" />\nimport './global.scss';\nimport inlineCss from './global.scss?inline';\nimport cardStyles from './card.module.scss';\nimport { AppComponent } from './app/app.component';\nconsole.log(AppComponent, inlineCss, cardStyles.cardBox);\n`,
  );

  const scssConfig = {
    preprocessorOptions: {
      scss: {
        loadPaths: ['src/styles'],
        additionalData: `@use '@acme/tokens' as acme;\n`,
      },
    },
  };

  // 1. Verify `createServer` (`?direct`, JS style module, `?inline`, and `.module.scss`)
  const server = await createServer({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    optimizeDeps: { noDiscovery: true, include: [] },
    css: scssConfig,
    plugins: [angular({ tsconfig: 'tsconfig.app.json' })],
  });
  t.after(() => server.close());

  const directRes = await server.transformRequest('/src/global.scss?direct');
  assert.ok(directRes, 'Expected compiled CSS for /src/global.scss?direct');
  assert.match(directRes.code, /#4f46e5/i);
  assert.match(directRes.code, /padding:\s*20px/);
  assert.match(directRes.code, /Inter\.woff2/);

  const inlineRes = await server.transformRequest('/src/global.scss?inline');
  assert.ok(inlineRes?.code.includes('export default'));
  assert.match(inlineRes.code, /#4f46e5/i);

  const cssModRes = await server.transformRequest('/src/card.module.scss');
  assert.ok(cssModRes?.code.includes('cardBox'), `Expected CSS Modules export in:\n${cssModRes?.code}`);
  assert.match(cssModRes.code, /#4f46e5/i);

  await server.close();

  // 2. Verify production `vite.build` extracts both global.scss, rebased font asset, and card.module.scss
  const bundlerOptsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
  const buildOut = await viteBuild({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    css: scssConfig,
    plugins: [angular({ tsconfig: 'tsconfig.app.json' })],
    build: {
      write: false,
      minify: false,
      assetsInlineLimit: 0,
      [bundlerOptsKey]: {
        input: path.join(dir, 'src', 'main.ts'),
      },
    },
  });
  const outputs = (Array.isArray(buildOut) ? buildOut : [buildOut]).flatMap((r) => r.output);
  const cssAsset = outputs.find((o) => o.type === 'asset' && o.fileName.endsWith('.css'));
  assert.ok(cssAsset, `Expected extracted CSS asset in [${outputs.map((o) => o.fileName).join(', ')}]`);
  const cssText = String(cssAsset.source);
  assert.match(cssText, /#4f46e5/i);
  assert.match(cssText, /Inter-[A-Za-z0-9_-]+\.woff2/);
  assert.match(cssText, /_cardBox_/);
});

test('Dev server handles @use with explicit .css/.scss extensions, tsconfig baseUrl, and emitOnError for non-fatal TS diagnostics', async (t) => {
  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await mkdir(path.join(dir, 'node_modules', 'primeicons', 'fonts'), { recursive: true });
  await writeFile(path.join(dir, 'node_modules', 'primeicons', 'fonts', 'primeicons.woff2'), 'FAKEWOFF2');
  await writeFile(
    path.join(dir, 'node_modules', 'primeicons', 'primeicons.css'),
    `@font-face { font-family: 'primeicons'; src: url('./fonts/primeicons.woff2') format('woff2'); }\n.pi { display: inline-block; }\n`,
  );
  await mkdir(path.join(dir, 'node_modules', 'primeflex'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', 'primeflex', 'primeflex.scss'),
    `.flex-row { display: flex; }\n`,
  );

  await writeFile(
    path.join(dir, 'src', 'styles.scss'),
    `@use 'primeicons/primeicons.css';\n@use 'primeflex/primeflex.scss';\n`,
  );

  await mkdir(path.join(dir, 'src', 'app', 'services'), { recursive: true });
  await writeFile(
    path.join(dir, 'src', 'app', 'services', 'storage.service.ts'),
    `import { Injectable } from '@angular/core';\n@Injectable({ providedIn: 'root' })\nexport class StorageService {\n  get<T>(): T {\n    return 'non-fatal-ts-error';\n  }\n}\n`,
  );

  await writeFile(
    path.join(dir, 'src', 'main.ts'),
    `import { AppComponent } from 'src/app/app.component';\nimport { StorageService } from 'src/app/services/storage.service';\nconsole.log(AppComponent, StorageService);\n`,
  );

  const rawTsconfig = JSON.parse(await readFile(path.join(dir, 'tsconfig.app.json'), 'utf8'));
  rawTsconfig.compilerOptions = {
    ...(rawTsconfig.compilerOptions || {}),
    baseUrl: './',
  };
  await writeFile(path.join(dir, 'tsconfig.app.json'), JSON.stringify(rawTsconfig, null, 2));

  let capturedDiags = [];
  const server = await createServer({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    optimizeDeps: { noDiscovery: true, include: [] },
    plugins: angular({
      tsconfig: 'tsconfig.app.json',
      workspaceRoot: dir,
      stylePreprocessorOptions: {
        includePaths: ['src/styles'],
      },
      suppressViteDiagnosticsLog: true,
      onDiagnostics(diags) {
        capturedDiags = diags || [];
      },
    }),
    server: { port: 0, watch: null },
  });
  await server.listen();
  t.after(() => server.close());

  const mainMod = await server.transformRequest('/src/main.ts');
  assert.ok(mainMod?.code, 'Expected /src/main.ts to emit JS despite non-fatal TS error');
  const appMod = await server.transformRequest('/src/app/app.component.ts');
  assert.match(appMod?.code || '', /ɵcmp/, 'Expected compiled Ivy ɵcmp in dev server');
  assert.ok(
    capturedDiags.some((d) => d.code === 2322),
    `Expected TS2322 diagnostic to still be reported, got: ${JSON.stringify(capturedDiags)}`,
  );

  const stylesMod = await server.transformRequest('/src/styles.scss?direct');
  assert.match(stylesMod?.code || '', /\.pi\s*\{/);
  assert.match(stylesMod?.code || '', /\.flex-row\s*\{/);
  assert.match(stylesMod?.code || '', /primeicons\.woff2/);
});

test('stripJsoncForTsconfig & tsconfig paths preserve /* inside JSON strings alongside **/* globs (Issue #2)', async (t) => {
  const { stripJsoncForTsconfig } = await import('../src/index.mjs');
  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await mkdir(path.join(dir, 'src', 'assets'), { recursive: true });
  await writeFile(path.join(dir, 'src', 'assets', 'brand.ts'), `export const BRAND = 'ngrs';\n`);

  const trickyTsconfig = `{
  // Line comment with http://example.com/* inside comment
  /* Block comment before compilerOptions */
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "paths": {
      "@assets/*": ["./src/assets/*"],
    },
  },
  "files": ["src/main.ts"],
  "exclude": ["**/*+(.module|.spec).ts"],
}
`;
  const parsed = JSON.parse(stripJsoncForTsconfig(trickyTsconfig));
  assert.deepEqual(parsed.compilerOptions.paths['@assets/*'], ['./src/assets/*']);
  assert.deepEqual(parsed.exclude, ['**/*+(.module|.spec).ts']);

  await writeFile(path.join(dir, 'tsconfig.app.json'), trickyTsconfig, 'utf8');
  await writeFile(
    path.join(dir, 'src', 'main.ts'),
    `import { BRAND } from '@assets/brand';\nimport { AppComponent } from './app/app.component';\nconsole.log(BRAND, AppComponent);\n`,
    'utf8',
  );

  const server = await createServer({
    configFile: false,
    root: dir,
    logLevel: 'silent',
    optimizeDeps: { noDiscovery: true, include: [] },
    plugins: angular({
      tsconfig: 'tsconfig.app.json',
      workspaceRoot: dir,
      stylePreprocessorOptions: { includePaths: ['src/styles'] },
    }),
    server: { port: 0, watch: null },
  });
  await server.listen();
  t.after(() => server.close());

  const resolved = await server.pluginContainer.resolveId('@assets/brand');
  assert.ok(resolved?.id?.endsWith('/src/assets/brand.ts'), `Expected @assets/brand to resolve, got: ${JSON.stringify(resolved)}`);
});

test('angularTesting uses non-\\0 setup paths for isolate:false invalidation, patches relative vi.mock, detects jsdom, and compiles unimported coverage files (Issues #5, #7, #8, #11, #12)', async (t) => {
  const {
    angularTesting,
    detectDefaultTestEnvironment,
    VIRTUAL_INIT_COMPILER_FILE,
    VIRTUAL_INIT_TESTBED_FILE,
    VIRTUAL_MOCK_PATCH_FILE,
  } = await import('../src/testing.mjs');
  const { angularLinkerPlugin } = await import('../src/index.mjs');

  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  // 1. Verify jsdom auto-detection when happy-dom is absent in isolated dir
  const jsdomOnlyDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-jsdom-detect-'));
  t.after(() => rm(jsdomOnlyDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await writeFile(path.join(jsdomOnlyDir, 'package.json'), JSON.stringify({ name: 'jsdom-only' }));
  await mkdir(path.join(jsdomOnlyDir, 'node_modules', 'jsdom'), { recursive: true });
  await writeFile(
    path.join(jsdomOnlyDir, 'node_modules', 'jsdom', 'package.json'),
    JSON.stringify({ name: 'jsdom', version: '26.0.0', main: 'index.js' }),
  );
  await writeFile(path.join(jsdomOnlyDir, 'node_modules', 'jsdom', 'index.js'), 'module.exports = {};\n');
  assert.equal(detectDefaultTestEnvironment([jsdomOnlyDir]), 'jsdom');

  // 2. Verify non-\0 setup file IDs match resolveId() 1:1 so Vitest invalidates setup modules on every spec file
  const plugins = angularTesting({ workspaceRoot: dir, projectRoot: '.' });
  const setupPlugin = plugins.find((p) => p.name === 'ngrs:vitest-setup');
  assert.ok(setupPlugin);
  const cfg = setupPlugin.config({});
  const setupFiles = cfg.test.setupFiles;
  assert.equal(setupFiles.length, 3);
  for (const sf of setupFiles) {
    assert.equal(sf.startsWith('\0'), false, `Setup file "${sf}" must NOT start with \\0`);
    assert.equal(
      setupPlugin.resolveId(sf),
      sf,
      `resolveId("${sf}") must equal setupFiles entry 1:1 for Vitest module invalidation`,
    );
    assert.equal(typeof setupPlugin.load(sf), 'string');
  }

  const testBedInitCode = setupPlugin.load(
    setupFiles.find((s) => s.endsWith(VIRTUAL_INIT_TESTBED_FILE)),
  );
  assert.match(testBedInitCode, /getTestBed\(\)\.resetTestingModule\(\)/);
  assert.match(testBedInitCode, /testBed\.initTestEnvironment\s*=/);
  assert.match(testBedInitCode, /testBed\.resetTestEnvironment\(\)/);
  const mockPatchCode = setupPlugin.load(
    setupFiles.find((s) => s.endsWith(VIRTUAL_MOCK_PATCH_FILE)),
  );
  assert.match(mockPatchCode, /@angular\/cli\/vitest-mock-patch/);
  assert.doesNotMatch(mockPatchCode, /not supported for relative imports/);
  assert.ok(setupFiles.some((s) => s.endsWith(VIRTUAL_INIT_COMPILER_FILE)));

  // 3. Verify unimported `.ts` component compiles on-demand with real AST VLQ source maps in test mode
  await writeFile(
    path.join(dir, 'tsconfig.spec.json'),
    JSON.stringify({
      extends: './tsconfig.app.json',
      files: ['src/main.spec.ts'],
    }),
  );
  await writeFile(path.join(dir, 'src', 'main.spec.ts'), `export const SPEC_OK = 1;\n`);
  const unimportedTs = path.join(dir, 'src', 'app', 'unimported.widget.ts');
  await writeFile(path.join(dir, 'src', 'app', 'unimported.widget.html'), `<p>unimported</p>\n`);
  await writeFile(
    unimportedTs,
    `export interface UnimportedCfg {\n  a: string;\n  b: number;\n  c: boolean;\n}\nimport { Component } from '@angular/core';\n@Component({ selector: 'app-unimported', standalone: true, templateUrl: './unimported.widget.html' })\nexport class UnimportedWidget {\n  value = 42;\n}\n`,
  );

  const compilerPlugin = plugins.find((p) => p.name === 'ngrs:angular-compiler');
  compilerPlugin.configResolved({
    command: 'serve',
    mode: 'test',
    root: dir,
    test: {},
    plugins: [],
  });
  await compilerPlugin.buildStart.call({ meta: { rolldownVersion: '1.0.0' } });
  t.after(() => compilerPlugin.closeBundle?.());
  const fallbackLoaded = await compilerPlugin.transform.handler.call(
    { addWatchFile() {} },
    '',
    unimportedTs,
  );
  assert.ok(fallbackLoaded?.code, 'Expected unimported .ts file to compile on-demand in test mode');
  assert.match(fallbackLoaded.code, /ɵɵdefineComponent/);
  assert.ok(fallbackLoaded.map?.mappings, 'Expected AST VLQ source map for coverage remapping');

  // 4. Verify dynamic Rolldown detection via `this.meta` on Vite 7 vs Vite 8 plugin contexts
  const linker = angularLinkerPlugin();
  const vite7Cfg = linker.config.call({ meta: { rollupVersion: '4.0.0' } }, {}, { command: 'serve' });
  assert.ok(vite7Cfg.optimizeDeps?.esbuildOptions?.plugins?.length === 1, 'Vite 7 context must use esbuildOptions');
  assert.equal(vite7Cfg.optimizeDeps?.rolldownOptions, undefined);

  const vite8Cfg = linker.config.call({ meta: { rolldownVersion: '1.0.0' } }, {}, { command: 'serve' });
  assert.ok(vite8Cfg.optimizeDeps?.rolldownOptions?.plugins?.length === 1, 'Vite 8 context must use rolldownOptions');
  assert.equal(vite8Cfg.optimizeDeps?.esbuildOptions, undefined);
});

test('angularTesting handles circular NgModule imports (#6), cooperative TestBed re-init (#7), and relative vi.mock (#8)', async (t) => {
  const {
    angularTesting,
    VIRTUAL_INIT_TESTBED_FILE,
    VIRTUAL_MOCK_PATCH_FILE,
  } = await import('../src/testing.mjs');
  const { createServer } = await import('vite');

  const dir = await createTempAngularFixture();
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  // Extend @angular/core stub with NgModule, forwardRef, ɵɵdefineNgModule, ɵɵdefineInjector, ɵɵsetNgModuleScope
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.d.ts'),
    `export interface Component { selector?: string; standalone?: boolean; template?: string; templateUrl?: string; styleUrl?: string; styleUrls?: string[]; imports?: any[]; }
export declare function Component(meta?: Component): ClassDecorator;
export interface NgModule { declarations?: any[]; imports?: any[]; exports?: any[]; providers?: any[]; }
export declare function NgModule(meta?: NgModule): ClassDecorator;
export declare function forwardRef(fn: () => any): any;
export declare function ɵɵdefineComponent(def: any): any;
export declare function ɵɵdefineNgModule(def: any): any;
export declare function ɵɵdefineInjector(def: any): any;
export declare function ɵɵsetNgModuleScope(type: any, scope: any): void;
`,
  );
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'index.mjs'),
    `export function Component() { return (cls) => cls; }
export function NgModule() { return (cls) => cls; }
export function forwardRef(fn) { fn.__forward_ref__ = forwardRef; return fn; }
export function ɵɵdefineComponent(def) { return def; }
export function ɵɵdefineNgModule(def) { return def; }
export function ɵɵdefineInjector(def) { return def; }
export function ɵsetClassMetadata() {}
export function ɵɵsetClassMetadata() {}
export function ɵɵsetNgModuleScope(type, scope) {
  if (type && type.ɵmod) {
    type.ɵmod.imports = scope.imports;
  }
}
`,
  );

  // 1. Issue #6: Both barrel-mediated AND direct non-barrel circular NgModule imports
  await writeFile(
    path.join(dir, 'src', 'mod-a.ts'),
    `import { NgModule } from '@angular/core';
import { ModuleB } from './index';
@NgModule({ imports: [ModuleB] })
export class ModuleA {}
`,
  );
  await writeFile(
    path.join(dir, 'src', 'mod-b.ts'),
    `import { NgModule } from '@angular/core';
@NgModule({})
export class ModuleB {}
`,
  );
  await writeFile(
    path.join(dir, 'src', 'index.ts'),
    `export * from './mod-a';
export * from './mod-b';
`,
  );
  await writeFile(
    path.join(dir, 'src', 'direct-a.ts'),
    `import { NgModule } from '@angular/core';
import { DirectB } from './direct-b';
@NgModule({ imports: [DirectB] })
export class DirectA {}
`,
  );
  await writeFile(
    path.join(dir, 'src', 'direct-b.ts'),
    `import { NgModule } from '@angular/core';
import { DirectA } from './direct-a';
export const DIRECT_A_REF = () => DirectA;
@NgModule({})
export class DirectB {}
`,
  );
  await writeFile(
    path.join(dir, 'tsconfig.spec.json'),
    JSON.stringify({
      extends: './tsconfig.app.json',
      files: ['src/index.ts', 'src/direct-a.ts', 'src/direct-b.ts'],
    }),
  );

  const plugins = angularTesting({ tsconfig: 'tsconfig.spec.json', workspaceRoot: dir, projectRoot: '.' });
  const server = await createServer({
    configFile: false,
    root: dir,
    mode: 'test',
    logLevel: 'silent',
    optimizeDeps: { noDiscovery: true, include: [] },
    plugins,
    server: { port: 0, watch: null },
  });
  try {
    await server.listen();
    const barrel = await server.ssrLoadModule('/src/index.ts');
    assert.equal(typeof barrel.ModuleA?.ɵinj?.imports?.[0], 'function', 'Barrel cycle ModuleA.ɵinj.imports[0] must be a forwardRef function');
    assert.equal(barrel.ModuleA.ɵinj.imports[0](), barrel.ModuleB);

    const directA = await server.ssrLoadModule('/src/direct-a.ts');
    const directB = await server.ssrLoadModule('/src/direct-b.ts');
    assert.equal(typeof directA.DirectA?.ɵinj?.imports?.[0], 'function', 'Direct cycle DirectA.ɵinj.imports[0] must be a forwardRef function');
    assert.equal(directA.DirectA.ɵinj.imports[0](), directB.DirectB);
  } finally {
    await server.close();
  }

  // 2. Issue #7 & #8: Verify cooperative initTestEnvironment wrapper & no relative vi.mock block
  const setupPlugin = plugins.find((p) => p.name === 'ngrs:vitest-setup');
  const setupFiles = setupPlugin.config({}).test.setupFiles;
  const mockPatchCode = setupPlugin.load(setupFiles.find((s) => s.endsWith(VIRTUAL_MOCK_PATCH_FILE)));
  assert.doesNotMatch(mockPatchCode, /not supported for relative imports/);

  const initTestBedCode = setupPlugin.load(setupFiles.find((s) => s.endsWith(VIRTUAL_INIT_TESTBED_FILE)));
  // Simulate TestBed runtime: second initTestEnvironment without reset throws NG0400 unless wrapper resets first
  let initialized = false;
  let initCalls = [];
  const fakeTestBed = {
    resetTestingModule() {},
    resetTestEnvironment() {
      initialized = false;
    },
    initTestEnvironment(mod, plat, opts) {
      if (initialized) {
        throw new Error('NG0400: Cannot set base providers because it has already been called');
      }
      initialized = true;
      initCalls.push({ mod, plat, opts });
    },
  };
  const body = initTestBedCode
    .replace(/^import .*$/gm, '')
    .replace('const providers = [];', 'const providers = [];')
    .replace('beforeEach(getCleanupHook(false));', '')
    .replace('afterEach(getCleanupHook(true));', '');
  const prevKey = globalThis[Symbol.for('@angular/cli/testbed-setup')];
  delete globalThis[Symbol.for('@angular/cli/testbed-setup')];
  try {
    const runInit = new Function(
      'i0',
      'getTestBed',
      'TestComponentRenderer',
      'BrowserTestingModule',
      'platformBrowserTesting',
      'ɵgetDOM',
      body,
    );
    runInit(
      { ɵɵdefineNgModule: (d) => d, ɵɵdefineInjector: (d) => d },
      () => fakeTestBed,
      class TestComponentRenderer {},
      class BrowserTestingModule {},
      () => ({ name: 'platform' }),
      () => ({ getDefaultDocument: () => null, remove: () => {} }),
    );
    assert.doesNotThrow(() => {
      fakeTestBed.initTestEnvironment(class UserTestingModule {}, { name: 'user-platform' });
    }, 'User setupFiles calling initTestEnvironment again must not throw NG0400');
    assert.equal(initCalls.length, 2);
    assert.ok(Array.isArray(initCalls[1].mod) && initCalls[1].mod.length === 2, 'NgrsTestProvidersModule must be preserved');
  } finally {
    if (prevKey === undefined) {
      delete globalThis[Symbol.for('@angular/cli/testbed-setup')];
    } else {
      globalThis[Symbol.for('@angular/cli/testbed-setup')] = prevKey;
    }
  }
});

test('angularTesting defaults test.isolate to false (@angular/build parity), uses threads pool + lazy compiler + scratch cache outside .angular/cache, and discoverLocalLinkedPackages detects folder-linked CJS packages', async (t) => {
  const {
    angularTesting,
    VIRTUAL_INIT_COMPILER_FILE,
    resolveVitestScratchCacheDir,
  } = await import('../src/testing.mjs');
  const { angular, discoverLocalLinkedPackages } = await import('../src/index.mjs');

  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-linked-pkg-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  // 1. Default `isolate` is `false` + `pool: 'threads'` (1:1 parity with `@angular/build:unit-test`),
  // while explicit `isolate: true` (via options or user vite config) and adaptive `maxWorkers` are respected
  const defaultPlugins = angularTesting({
    workspaceRoot: dir,
    projectRoot: '.',
    discoveredSpecCount: 45,
  });
  const defaultSetup = defaultPlugins.find((p) => p.name === 'ngrs:vitest-setup');
  const defaultCfg = defaultSetup.config({});
  assert.equal(defaultCfg.test.isolate, false);
  assert.equal(defaultCfg.test.pool, 'threads');
  assert.ok(
    typeof defaultCfg.test.maxWorkers === 'number' &&
      defaultCfg.test.maxWorkers >= 1 &&
      defaultCfg.test.maxWorkers <= 8,
  );
  assert.equal(
    defaultCfg.test.fsModuleCachePath.includes('.angular/cache'),
    false,
    'Vitest fsModuleCachePath must never pollute .angular/cache (reserved for ngrs-cache.bin)',
  );
  assert.equal(
    resolveVitestScratchCacheDir(dir, 'app').includes('.angular/cache'),
    false,
    'resolveVitestScratchCacheDir must never point inside .angular/cache',
  );
  // Node mode must NOT eagerly import 1.2 MB `@angular/compiler`, relying on zero-eval TurboCompilerFacade
  const nodeInitCompilerCode = defaultSetup.load(VIRTUAL_INIT_COMPILER_FILE);
  assert.doesNotMatch(nodeInitCompilerCode, /import\s+['"]@angular\/compiler['"]/);
  assert.match(nodeInitCompilerCode, /installTurboCompilerFacade/);

  // Browser mode (`browsers: ['chromium']`) must still emit eager `import '@angular/compiler'`
  const browserPlugins = angularTesting({
    workspaceRoot: dir,
    projectRoot: '.',
    browsers: ['chromium'],
  });
  const browserSetup = browserPlugins.find((p) => p.name === 'ngrs:vitest-setup');
  browserSetup.config({});
  assert.match(
    browserSetup.load(VIRTUAL_INIT_COMPILER_FILE),
    /import\s+['"]@angular\/compiler['"]/,
  );

  assert.equal(defaultSetup.config({ test: { isolate: true } }).test.isolate, true);
  assert.equal(defaultSetup.config({ test: { pool: 'forks' } }).test.pool, 'forks');

  const explicitTruePlugins = angularTesting({
    workspaceRoot: dir,
    projectRoot: '.',
    isolate: true,
  });
  const explicitTrueSetup = explicitTruePlugins.find((p) => p.name === 'ngrs:vitest-setup');
  assert.equal(explicitTrueSetup.config({}).test.isolate, true);

  // 2. Folder-linked CJS package `"custom-ckeditor": "packages/ckeditor"` + raw TS lib `"@local/ts-lib": "file:libs/ts-lib"`
  const ckDir = path.join(dir, 'packages', 'ckeditor');
  await mkdir(ckDir, { recursive: true });
  await writeFile(
    path.join(ckDir, 'package.json'),
    JSON.stringify({
      name: 'custom-ckeditor',
      version: '1.0.0',
      main: './build/ckeditor.js',
      exports: {
        '.': './build/ckeditor.js',
        './plugins': './build/plugins.js',
      },
    }),
  );
  await mkdir(path.join(ckDir, 'build'), { recursive: true });
  await writeFile(path.join(ckDir, 'build', 'ckeditor.js'), 'module.exports = class ClassicEditor {};\n');
  await writeFile(path.join(ckDir, 'build', 'plugins.js'), 'exports.Bold = true;\n');

  const tsLibDir = path.join(dir, 'libs', 'ts-lib');
  await mkdir(path.join(tsLibDir, 'src'), { recursive: true });
  await writeFile(
    path.join(tsLibDir, 'package.json'),
    JSON.stringify({
      name: '@local/ts-lib',
      version: '0.0.1',
      main: './src/index.ts',
    }),
  );
  await writeFile(path.join(tsLibDir, 'src', 'index.ts'), 'export const LIB = 1;\n');

  await writeFile(
    path.join(dir, 'package.json'),
    JSON.stringify({
      name: 'host-app',
      dependencies: {
        'custom-ckeditor': 'packages/ckeditor',
        '@local/ts-lib': 'file:libs/ts-lib',
      },
    }),
  );

  const discovered = discoverLocalLinkedPackages([dir]);
  assert.ok(discovered.jsPackageNames.includes('custom-ckeditor'));
  assert.ok(discovered.jsPackageNames.includes('custom-ckeditor/plugins'));
  assert.ok(
    !discovered.jsPackageNames.includes('@local/ts-lib'),
    'Raw .ts source library must not be forced into JS CJS optimizeDeps.include',
  );
  assert.ok(discovered.allowDirs.some((d) => d.endsWith(path.join('packages', 'ckeditor'))));
  assert.ok(discovered.missingNodeModulesAliases.some((a) => a.pkgName === 'custom-ckeditor'));

  const ngPlugins = angular({ workspaceRoot: dir });
  const compPlugin = ngPlugins.find((p) => p.name === 'ngrs:angular-compiler');
  const linkerPlugin = ngPlugins.find((p) => p.name === 'ngrs:ivy-linker');
  const compPatch = compPlugin.config.call({ meta: { rolldownVersion: '1.0.0' } }, { root: dir }, { command: 'serve' });
  const linkerPatch = linkerPlugin.config.call({ meta: { rolldownVersion: '1.0.0' } }, { root: dir }, { command: 'serve' });

  assert.ok(
    compPatch.server?.fs?.allow?.some((d) => d.includes(path.join('packages', 'ckeditor'))),
    'angularCompilerPlugin must add linked package directory to server.fs.allow',
  );
  assert.ok(
    compPatch.resolve?.alias?.some((a) => a.find === 'custom-ckeditor'),
    'angularCompilerPlugin must alias missing node_modules entry for bare folder spec',
  );
  assert.ok(
    linkerPatch.optimizeDeps?.include?.includes('custom-ckeditor'),
    'angularLinkerPlugin must auto-include folder-linked JS/CJS package in optimizeDeps.include',
  );
});

test('stripStyles, oneShot unit-test mode, sourceMap skipping without coverage, experimental-local when typeCheck:false, and native cache fingerprint + readSnapshotEmittedJs', async (t) => {
  const { createRequire } = await import('node:module');
  const require = createRequire(import.meta.url);
  const { NgrsProgram, transformAngularFiles, readSnapshotEmittedJs } = require('@ngrs/compiler');
  const { angularTesting } = await import('../src/testing.mjs');
  const { angular } = await import('../src/index.mjs');

  // 1. transformAngularFiles with stripStyles omits CSS payload while keeping component metadata
  const strippedRes = transformAngularFiles(
    [
      {
        path: '/app/card.component.ts',
        content: `import { Component } from '@angular/core';
@Component({ selector: 'app-card', standalone: true, template: '<p>ok</p>', styles: ['.x { color: red; }'] })
export class CardComponent {}`,
      },
    ],
    { compilationMode: 'experimental-local', stripStyles: true },
  );
  assert.equal(strippedRes.exitCode, 0);
  const cardJs = strippedRes.files[0].js;
  assert.match(cardJs, /ɵɵdefineComponent/);
  assert.doesNotMatch(cardJs, /color:\s*red/);

  // 2. Project open with stripStyles skips broken SCSS file I/O + exposes fingerprint & NGRSNAP2 snapshot read
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-test-opt-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await mkdir(path.join(dir, 'src'), { recursive: true });
  await writeFile(
    path.join(dir, 'tsconfig.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
      },
      include: ['src/**/*.ts'],
    }),
  );
  await writeFile(
    path.join(dir, 'src/widget.component.ts'),
    `import { Component } from '@angular/core';
@Component({ selector: 'app-w', standalone: true, template: '<span>hi</span>', styleUrl: './missing-in-test.scss' })
export class WidgetComponent {}`,
  );
  await writeFile(
    path.join(dir, 'src/widget.component.spec.ts'),
    `import { WidgetComponent } from './widget.component';
console.log(WidgetComponent);`,
  );

  const prog = NgrsProgram.open(path.join(dir, 'tsconfig.json'), {
    workspaceRoot: dir,
    compilationMode: 'experimental-local',
    sourceMap: false,
    skipTypecheck: true,
    emitOnError: true,
    oneShot: true,
    stripStyles: true,
  });
  const widgetAbs = path.join(dir, 'src/widget.component.ts');
  const fp = prog.getEmittedJsFingerprint(widgetAbs);
  assert.ok(typeof fp === 'string' && fp.length === 32, `Expected 32-char hex fingerprint, got ${fp}`);
  assert.match(prog.getEmittedJs(widgetAbs), /ɵɵdefineComponent/);

  const cacheKey = prog.getCacheKey();
  const cacheRoot = prog.getCacheRootDir();
  assert.ok(cacheKey.length === 32);
  const snapEntries = readSnapshotEmittedJs(cacheRoot, cacheKey);
  assert.ok(
    snapEntries.some((e) => e.path.endsWith('widget.component.ts') && e.js.includes('ɵɵdefineComponent')),
    'readSnapshotEmittedJs must return persisted compiled files without TS initialization',
  );

  // 3. Vitest angularTesting configureVitest prefers native getEmittedJsFingerprint
  const plugins = angularTesting({
    workspaceRoot: dir,
    projectRoot: '.',
    typeCheck: false,
    stripStyles: true,
  });
  const setup = plugins.find((p) => p.name === 'ngrs:vitest-setup');
  const ngComp = plugins.find((p) => p.name === 'ngrs:angular-compiler');
  assert.ok(setup && ngComp);
  const testCfg = {
    root: dir,
    command: 'serve',
    mode: 'test',
    test: { watch: false, coverage: { enabled: false } },
  };
  let keyGenFn = null;
  setup.configureVitest({
    defineCacheKeyGenerator(fn) {
      keyGenFn = fn;
    },
  });
  ngComp.config(testCfg, { command: 'serve', mode: 'test' });
  ngComp.configResolved(testCfg);
  await ngComp.buildStart();
  t.after(() => ngComp.closeBundle?.());
  const emitted =
    (typeof ngComp.load === 'function'
      ? await ngComp.load(widgetAbs)
      : await ngComp.load?.handler?.(widgetAbs)) ||
    (await ngComp.transform?.handler?.('', widgetAbs));
  assert.ok(emitted?.code?.includes('ɵɵdefineComponent'));
  assert.equal(emitted.map ?? null, null, 'Non-watch non-coverage test run omits sourcemap by default');
  assert.equal(keyGenFn({ id: widgetAbs }), fp, 'configureVitest must return native 32-char fingerprint');
});

test('Dev SSR auto-discovers non-@angular/* Partial-Ivy APF packages in ssr.noExternal', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-vite-ssr-noext-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await mkdir(path.join(dir, 'node_modules/@acme/ui-kit/fesm2022'), { recursive: true });
  await mkdir(path.join(dir, 'node_modules/ngx-thirdparty'), { recursive: true });
  await mkdir(path.join(dir, 'node_modules/plain-lodash'), { recursive: true });

  await writeFile(
    path.join(dir, 'node_modules/@acme/ui-kit/package.json'),
    JSON.stringify({ name: '@acme/ui-kit', module: './fesm2022/ui-kit.mjs' }),
  );
  await writeFile(
    path.join(dir, 'node_modules/ngx-thirdparty/package.json'),
    JSON.stringify({ name: 'ngx-thirdparty', peerDependencies: { '@angular/core': '^21.0.0' } }),
  );
  await writeFile(
    path.join(dir, 'node_modules/plain-lodash/package.json'),
    JSON.stringify({ name: 'plain-lodash', version: '1.0.0' }),
  );

  const [compilerPlugin] = angular({ workspaceRoot: dir });
  const cfg = compilerPlugin.config({}, { command: 'serve', mode: 'development' });
  const noExt = cfg?.ssr?.noExternal;
  assert.ok(Array.isArray(noExt), 'Expected ssr.noExternal array');
  const matches = (pkg) => noExt.some((p) => (p instanceof RegExp ? p.test(pkg) : p === pkg));

  assert.equal(matches('@angular/common'), true);
  assert.equal(matches('@acme/ui-kit'), true);
  assert.equal(matches('ngx-thirdparty'), true);
  assert.equal(matches('plain-lodash'), false);
});
