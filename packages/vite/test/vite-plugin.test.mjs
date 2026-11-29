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
  t.after(() => rm(dir, { recursive: true, force: true }));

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
  t.after(() => rm(dir, { recursive: true, force: true }));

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
  t.after(() => rm(dir, { recursive: true, force: true }));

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
  t.after(() => rm(dir, { recursive: true, force: true }));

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
  t.after(() => rm(dir, { recursive: true, force: true }));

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
