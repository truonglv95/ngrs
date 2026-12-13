import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import * as vite from 'vite';
import {
  applicationBuilder,
  buildApplication,
  BuilderSymbol,
  checkBudgets,
  devServerBuilder,
  executeApplicationBuild,
  executeUnitTestBuilder,
  extractI18nBuilder,
  initWorkspaceWithNgrsBuild,
  loadProxyConfiguration,
  loadWorkspace,
  ngAdd,
  normalizeApplicationOptions,
  normalizeDevServerOptions,
  resolveProjectName,
  resolveTargetOptions,
  serveApplication,
  transformIndexHtmlContent,
} from '../src/index.mjs';

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
const CLI_BIN = path.resolve(__dirname, '..', 'bin', 'ngrs-build.mjs');
const UPSTREAM_SYNC_SCRIPT = path.resolve(REPO_ROOT, 'scripts', 'upstream-sync.sh');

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
  host?: Record<string, string>;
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
export type ɵɵFactoryDeclaration<T, CtorDependencies> = unknown;
export type ɵɵComponentDeclaration<T, Selector, ExportAs, InputMap, OutputMap, QueryFields, NgContentSelectors, IsStandalone, HostDirectives> = unknown;
export type ɵɵDirectiveDeclaration<T, Selector, ExportAs, InputMap, OutputMap, QueryFields, Never, IsStandalone, HostDirectives> = unknown;
export declare function ɵɵdefineComponent( def: any ): any;
export declare function ɵɵngDeclareComponent( decl: any ): any;
export declare function ɵɵdefineDirective( def: any ): any;
export declare function ɵɵngDeclareDirective( decl: any ): any;
export declare function ɵɵdefineFactory( def: any ): any;
export declare function ɵɵngDeclareFactory( decl: any ): any;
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
export function ɵɵdomTemplate(...a) { globalThis.__ng = a; return ɵɵdomTemplate; }
export function ɵɵtemplate(...a) { globalThis.__ng = a; return ɵɵtemplate; }
export function ɵɵconditional(...a) { globalThis.__ng = a; return ɵɵconditional; }
export function ɵɵconditionalCreate(...a) { globalThis.__ng = a; return ɵɵconditionalCreate; }
export function ɵɵconditionalBranchCreate(...a) { globalThis.__ng = a; return ɵɵconditionalBranchCreate; }
export function ɵɵrepeaterCreate(...a) { globalThis.__ng = a; return ɵɵrepeaterCreate; }
export function ɵɵrepeater(...a) { globalThis.__ng = a; return ɵɵrepeater; }
export function ɵɵrepeaterTrackByIdentity(v) { return v; }
export function ɵɵrepeaterTrackByIndex(i) { return i; }
export function ɵɵnextContext(...a) { return globalThis.__ng; }
export function ɵɵtext(...a) { globalThis.__ng = a; }
export function ɵɵtextInterpolate(...a) { globalThis.__ng = a; }
export function ɵɵtextInterpolate1(...a) { globalThis.__ng = a; }
export function ɵɵtextInterpolate2(...a) { globalThis.__ng = a; }
export function ɵɵi18n(...a) { globalThis.__ng = a; }
export function ɵɵi18nStart(...a) { globalThis.__ng = a; }
export function ɵɵi18nEnd(...a) { globalThis.__ng = a; }
export function ɵɵi18nExp(...a) { globalThis.__ng = a; return ɵɵi18nExp; }
export function ɵɵi18nApply(...a) { globalThis.__ng = a; }
export function ɵɵsetComponentScope(...a) { globalThis.__ng = a; }
export function ɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
export function ɵɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
export function ɵɵadvance(...a) { globalThis.__ng = a; }
export function ɵɵreplaceMetadata(...a) { globalThis.__ng = a; }
export function ɵɵgetReplaceMetadataURL(id, t) { return '/@ng/component?c=' + id + '&t=' + t; }
`;

async function createAngularWorkspaceFixture(dir) {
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

  // Partial-Ivy library `node_modules/my-ng-lib/index.mjs` (`ɵɵngDeclareComponent` + `ɵɵngDeclareDirective`)
  await mkdir(path.join(dir, 'node_modules', 'my-ng-lib'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', 'my-ng-lib', 'package.json'),
    JSON.stringify({
      name: 'my-ng-lib',
      version: '2.0.0',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
  );
  await writeFile(
    path.join(dir, 'node_modules', 'my-ng-lib', 'index.d.ts'),
    `import * as i0 from '@angular/core';
export declare class LibTooltipDirective {
  static ɵfac: i0.ɵɵFactoryDeclaration<LibTooltipDirective, never>;
  static ɵdir: i0.ɵɵDirectiveDeclaration<LibTooltipDirective, "[libTooltip]", never, {}, {}, never, never, true, never>;
}
export declare class LibBannerComponent {
  static ɵfac: i0.ɵɵFactoryDeclaration<LibBannerComponent, never>;
  static ɵcmp: i0.ɵɵComponentDeclaration<LibBannerComponent, "lib-banner", never, {}, {}, never, never, true, never>;
}
`,
  );
  await writeFile(
    path.join(dir, 'node_modules', 'my-ng-lib', 'index.mjs'),
    `import * as i0 from '@angular/core';
export class LibTooltipDirective {}
LibTooltipDirective.ɵfac = i0.ɵɵngDeclareFactory({
  minVersion: "12.0.0",
  version: "21.0.0",
  ngImport: i0,
  type: LibTooltipDirective,
  deps: [],
  target: i0.ɵɵFactoryTarget.Directive
});
LibTooltipDirective.ɵdir = i0.ɵɵngDeclareDirective({
  minVersion: "14.0.0",
  version: "21.0.0",
  type: LibTooltipDirective,
  isStandalone: true,
  selector: "[libTooltip]",
  ngImport: i0
});
export class LibBannerComponent {}
LibBannerComponent.ɵfac = i0.ɵɵngDeclareFactory({
  minVersion: "12.0.0",
  version: "21.0.0",
  ngImport: i0,
  type: LibBannerComponent,
  deps: [],
  target: i0.ɵɵFactoryTarget.Component
});
LibBannerComponent.ɵcmp = i0.ɵɵngDeclareComponent({
  minVersion: "14.0.0",
  version: "21.0.0",
  type: LibBannerComponent,
  isStandalone: true,
  selector: "lib-banner",
  ngImport: i0,
  template: "<aside class=\\"lib-banner\\">Linked From my-ng-lib</aside>",
  isInline: true
});
`,
  );

  // Mock `zone.js` polyfill package in node_modules
  await mkdir(path.join(dir, 'node_modules', 'zone.js'), { recursive: true });
  await writeFile(
    path.join(dir, 'node_modules', 'zone.js', 'package.json'),
    JSON.stringify({
      name: 'zone.js',
      version: '0.15.0',
      main: './index.js',
    }),
  );
  await writeFile(
    path.join(dir, 'node_modules', 'zone.js', 'index.js'),
    `globalThis.__ZONE_LOADED__ = true;\n`,
  );

  await mkdir(path.join(dir, 'public'), { recursive: true });
  await mkdir(path.join(dir, 'src', 'assets'), { recursive: true });
  await mkdir(path.join(dir, 'src', 'styles'), { recursive: true });
  await mkdir(path.join(dir, 'src', 'environments'), { recursive: true });
  await mkdir(path.join(dir, 'src', 'app'), { recursive: true });

  await writeFile(path.join(dir, 'public', 'favicon.ico'), 'ICONDATA');
  await writeFile(path.join(dir, 'src', 'assets', 'config.json'), '{"ok":true}');
  await writeFile(path.join(dir, 'src', 'styles', '_vars.scss'), '$primary: #1a73e8;\n');
  await writeFile(
    path.join(dir, 'src', 'styles.scss'),
    `@use 'vars';\n$local-gap: 12px;\nbody { border-color: vars.$primary; padding: $local-gap; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'theme-dark.scss'),
    `.dark-theme { background: #111; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'vendor-init.js'),
    `window.__VENDOR_SCRIPT__ = 42;\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'index.html'),
    `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Demo Angular App</title>
  <base href="/">
</head>
<body>
  <app-root></app-root>
</body>
</html>
`,
  );
  await writeFile(
    path.join(dir, 'src', 'environments', 'environment.ts'),
    `export const envName = 'development-env-token';\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'environments', 'environment.prod.ts'),
    `export const envName = 'production-env-token';\n`,
  );

  // Standalone child component using modern `@if` and `@for` control flow
  await writeFile(
    path.join(dir, 'src', 'app', 'feature-list.component.ts'),
    `import { Component } from '@angular/core';

@Component({
  selector: 'app-feature-list',
  standalone: true,
  template: \`
    @if (items.length > 0) {
      <ul class="feature-list">
        @for (item of items; track item) {
          <li>{{ item }}</li>
        }
      </ul>
    }
  \`,
})
export class FeatureListComponent {
  items = ['Rolldown', 'IvyLinker', 'IncrementalNapi'];
}
`,
  );

  // Root AppComponent with `templateUrl`, `styleUrl` (`:host` CSS shimming), child component, and Partial-Ivy lib
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.html'),
    `<main libTooltip i18n="@@greetingId">Running in {{ env }}</main><lib-banner></lib-banner><app-feature-list></app-feature-list>\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.scss'),
    `@use 'vars';\n:host { display: block; border-top: 2px solid vars.$primary; }\nmain { color: vars.$primary; }\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import { LibBannerComponent, LibTooltipDirective } from 'my-ng-lib';
import { envName } from '../environments/environment';
import { FeatureListComponent } from './feature-list.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [FeatureListComponent, LibBannerComponent, LibTooltipDirective],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = envName;
}
`,
  );
  await writeFile(
    path.join(dir, 'src', 'main.ts'),
    `import { AppComponent } from './app/app.component';\nconsole.log(new AppComponent().env);\n`,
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

  // `angular.json` with BOTH a modern `@angular/build:application` project (`outputPath` object)
  // AND a legacy `@angular-devkit/build-angular:browser` project (`main`, `src/assets`, string `outputPath`)!
  const angularJson = {
    $schema: './node_modules/@angular/cli/lib/config/schema.json',
    version: 1,
    projects: {
      'modern-app': {
        projectType: 'application',
        root: '',
        sourceRoot: 'src',
        architect: {
          build: {
            builder: '@angular/build:application',
            options: {
              outputPath: {
                base: 'dist/modern-app',
                browser: 'browser',
                server: 'server',
                media: 'media',
              },
              index: 'src/index.html',
              browser: 'src/main.ts',
              polyfills: ['zone.js'],
              tsConfig: 'tsconfig.app.json',
              inlineStyleLanguage: 'scss',
              stylePreprocessorOptions: {
                includePaths: ['src/styles'],
              },
              assets: [
                'public',
                { glob: '**/*', input: 'src/assets', output: '/assets' },
              ],
              styles: [
                'src/styles.scss',
                { input: 'src/theme-dark.scss', bundleName: 'dark-theme', inject: false },
              ],
              scripts: ['src/vendor-init.js'],
            },
            configurations: {
              production: {
                fileReplacements: [
                  {
                    replace: 'src/environments/environment.ts',
                    with: 'src/environments/environment.prod.ts',
                  },
                ],
                outputHashing: 'all',
                subresourceIntegrity: true,
                budgets: [
                  { type: 'initial', maximumWarning: '500kB', maximumError: '1MB' },
                  { type: 'anyComponentStyle', maximumWarning: '4kB', maximumError: '8kB' },
                ],
              },
              development: {
                optimization: false,
                sourceMap: true,
              },
            },
            defaultConfiguration: 'production',
          },
          serve: {
            builder: '@angular/build:dev-server',
            options: {
              headers: { 'X-Ngrs-Dev': 'active' },
            },
            configurations: {
              production: { buildTarget: 'modern-app:build:production' },
              development: { buildTarget: 'modern-app:build:development' },
            },
            defaultConfiguration: 'development',
          },
        },
      },
      'legacy-app': {
        projectType: 'application',
        root: '',
        sourceRoot: 'src',
        architect: {
          build: {
            builder: '@angular-devkit/build-angular:browser',
            options: {
              outputPath: 'dist/legacy-app',
              index: 'src/index.html',
              main: 'src/main.ts',
              polyfills: 'zone.js',
              tsConfig: 'tsconfig.app.json',
              assets: ['src/favicon.ico', 'src/assets'],
              stylePreprocessorOptions: {
                includePaths: ['src/styles'],
              },
            },
            configurations: {
              production: {
                fileReplacements: [
                  {
                    replace: 'src/environments/environment.ts',
                    replaceWith: 'src/environments/environment.prod.ts',
                  },
                ],
              },
            },
          },
          serve: {
            builder: '@angular-devkit/build-angular:dev-server',
            options: {
              browserTarget: 'legacy-app:build',
            },
          },
        },
      },
    },
  };

  await writeFile(path.join(dir, 'angular.json'), JSON.stringify(angularJson, null, 2));
}

test('Vite 8 Rolldown engine check & angular.json workspace resolution (modern application + legacy browser)', async (t) => {
  assert.equal(Boolean(vite.rolldownVersion), true, 'Expected Vite 8 native Rust Rolldown engine');
  assert.equal(applicationBuilder[BuilderSymbol], true);
  assert.equal(devServerBuilder[BuilderSymbol], true);
  assert.equal(extractI18nBuilder[BuilderSymbol], true);

  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-build-ws-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await createAngularWorkspaceFixture(dir);

  const { workspace, workspaceRoot } = await loadWorkspace(dir);
  assert.equal(resolveProjectName(workspace), 'modern-app');
  assert.equal(resolveProjectName(workspace, 'legacy-app'), 'legacy-app');

  // Modern `@angular/build:application`: production vs development configuration merging, outputPath object, styles & fileReplacements
  const modernProdRaw = resolveTargetOptions(
    workspace,
    { project: 'modern-app', target: 'build', configuration: 'production' },
  );
  const modernProdNorm = normalizeApplicationOptions(
    modernProdRaw,
    workspace.projects['modern-app'],
    workspaceRoot,
    'modern-app',
  );
  assert.equal(modernProdNorm.outputOptions.browserDir, path.join(dir, 'dist', 'modern-app', 'browser'));
  assert.equal(modernProdNorm.outputHashing, 'all');
  assert.equal(modernProdNorm.optimization.scripts, true);
  assert.equal(modernProdNorm.fileReplacements.length, 1);
  assert.equal(modernProdNorm.budgets.length, 2);
  assert.equal(modernProdNorm.globalStyles.length, 2);
  assert.deepEqual(
    modernProdNorm.globalStyles.map((b) => ({ name: b.name, initial: b.initial })),
    [
      { name: 'styles', initial: true },
      { name: 'dark-theme', initial: false },
    ],
  );

  const modernDevRaw = resolveTargetOptions(
    workspace,
    { project: 'modern-app', target: 'build', configuration: 'development' },
  );
  const modernDevNorm = normalizeApplicationOptions(
    modernDevRaw,
    workspace.projects['modern-app'],
    workspaceRoot,
    'modern-app',
  );
  assert.equal(modernDevNorm.optimization.scripts, false);
  assert.equal(modernDevNorm.sourceMap.scripts, true);
  assert.equal(modernDevNorm.fileReplacements.length, 0);

  // Legacy `browser` builder: `main` + string `polyfills` + `src/assets` + legacy `replaceWith` + `browserTarget`
  const legacyRaw = resolveTargetOptions(
    workspace,
    { project: 'legacy-app', target: 'build', configuration: 'production' },
  );
  const legacyNorm = normalizeApplicationOptions(
    legacyRaw,
    workspace.projects['legacy-app'],
    workspaceRoot,
    'legacy-app',
  );
  assert.equal(legacyNorm.browserEntry, path.join(dir, 'src', 'main.ts'));
  assert.deepEqual(legacyNorm.polyfills, ['zone.js']);
  assert.equal(legacyNorm.outputOptions.browserDir, path.join(dir, 'dist', 'legacy-app', 'browser'));
  assert.equal(legacyNorm.fileReplacements.length, 1);
  assert.ok(legacyNorm.assets.some((a) => a.input === 'src/assets' && a.output === 'assets'));

  const legacyServeRaw = resolveTargetOptions(workspace, { project: 'legacy-app', target: 'serve' });
  const legacyServeNorm = normalizeDevServerOptions(
    legacyServeRaw,
    workspace,
    'legacy-app',
    workspaceRoot,
  );
  assert.equal(legacyServeNorm.buildTarget.project, 'legacy-app');
  assert.equal(legacyServeNorm.host, 'localhost');

  // Direct `transformIndexHtmlContent` check (`baseHref`, styles, scripts, SRI)
  const transformedHtml = transformIndexHtmlContent({
    html: '<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>',
    baseHref: '/app/',
    sri: true,
    styles: [{ href: 'styles.css', content: 'body{margin:0}' }],
    scripts: [{ src: 'main.js', isModule: true, content: 'console.log(1);' }],
  });
  assert.match(transformedHtml, /<base href="\/app\/">/);
  assert.match(transformedHtml, /<link rel="stylesheet" href="styles\.css" crossorigin="anonymous" integrity="sha384-/);
  assert.match(transformedHtml, /<script src="main\.js" type="module" crossorigin="anonymous" integrity="sha384-/);
});

test('Real Vite 8 Rolldown production build (buildApplication & bins/ngrs CLI) compiles multi-component @if/@for app, links my-ng-lib, shims :host SCSS, copies assets & enforces budgets', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-build-e2e-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await createAngularWorkspaceFixture(dir);

  // 1. Programmatic `buildApplication` with non-minified output first so we can inspect exact Ivy & Rolldown output
  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  const buildOutputs = [];
  for await (const out of buildApplication(
    {
      configuration: 'production',
      optimization: { scripts: false, styles: true },
      baseHref: '/app-root/',
    },
    { workspaceRoot: dir, target: { project: 'modern-app', target: 'build' }, logger: silentLogger },
  )) {
    buildOutputs.push(out);
  }
  assert.equal(buildOutputs.length, 1);
  assert.equal(buildOutputs[0].success, true);
  assert.equal(buildOutputs[0].budgetResults.length, 0, 'Expected default production budgets to pass');

  const browserDir = path.join(dir, 'dist', 'modern-app', 'browser');
  const unminifiedMainFile = fs.readdirSync(browserDir).find((f) => /^main-[A-Za-z0-9_-]+\.js$/.test(f));
  assert.ok(unminifiedMainFile);
  const unminifiedMainJs = await readFile(path.join(browserDir, unminifiedMainFile), 'utf8');

  // Verify AppComponent + FeatureListComponent (`@if` / `@for`) compiled to Ivy `ɵɵdefineComponent`
  assert.match(unminifiedMainJs, /ɵɵdefineComponent/);
  assert.match(unminifiedMainJs, /ɵɵconditional/);
  assert.match(unminifiedMainJs, /ɵɵrepeaterCreate/);
  assert.match(unminifiedMainJs, /IncrementalNapi/);
  // Verify `:host` CSS shimmed to `[_nghost-...]` + `$primary` (`#1a73e8`) resolved via SCSS includePaths
  assert.match(unminifiedMainJs, /\[_nghost-/);
  assert.match(unminifiedMainJs, /#1a73e8/i);
  // Verify Partial-Ivy `my-ng-lib` linked (`ɵɵdefineComponent` + `ɵɵdefineDirective`, zero `ɵɵngDeclare*` left!)
  assert.match(unminifiedMainJs, /Linked From my-ng-lib/);
  assert.match(unminifiedMainJs, /ɵɵdefineDirective/);
  assert.doesNotMatch(unminifiedMainJs, /ɵɵngDeclare/);
  // Verify `fileReplacements` (`production-env-token` instead of `development-env-token`)
  assert.match(unminifiedMainJs, /production-env-token/);
  assert.doesNotMatch(unminifiedMainJs, /development-env-token/);

  // 2. Full minified production CLI build (`ngrs-build build modern-app --base-href /subpath/`)
  const { stdout } = await execFileAsync(
    process.execPath,
    [CLI_BIN, 'build', 'modern-app', '--base-href', '/subpath/', '--no-color'],
    { cwd: dir },
  );
  assert.match(
    stdout,
    /Initial chunk files\s*\|\s*Names\s*\|\s*Raw size\s*\|\s*Estimated transfer size/,
  );
  assert.match(stdout, /\|\s*Initial total\s*\|/);
  assert.match(stdout, /Lazy chunk files\s*\|\s*Names\s*\|\s*Raw size\s*\|\s*Estimated transfer size/);
  assert.match(
    stdout,
    /Application bundle generation complete\. \[\d+\.\d{3} seconds\]/,
  );
  assert.match(stdout, /Output location: .*dist[\\/]modern-app/);
  assert.doesNotMatch(stdout, /vite v\d+/i, 'Must not print raw Vite build banner');

  const files = fs.readdirSync(browserDir);
  const mainFile = files.find((f) => /^main-[A-Za-z0-9_-]+\.js$/.test(f));
  const polyfillsFile = files.find((f) => /^polyfills-[A-Za-z0-9_-]+\.js$/.test(f));
  const stylesFile = files.find((f) => /^styles-[A-Za-z0-9_-]+\.css$/.test(f));
  const darkThemeFile = files.find((f) => f === 'dark-theme.css');
  const scriptsFile = files.find((f) => /^scripts-[A-Za-z0-9_-]+\.js$/.test(f));

  assert.ok(mainFile, `Expected hashed main-*.js in [${files.join(', ')}]`);
  assert.ok(polyfillsFile, `Expected hashed polyfills-*.js in [${files.join(', ')}]`);
  assert.ok(stylesFile, `Expected hashed styles-*.css in [${files.join(', ')}]`);
  assert.ok(
    darkThemeFile,
    `Expected unhashed dark-theme.css for inject: false in [${files.join(', ')}]`,
  );
  assert.ok(scriptsFile, `Expected hashed scripts-*.js in [${files.join(', ')}]`);
  assert.ok(
    fs.existsSync(path.join(dir, 'dist', 'modern-app', '3rdpartylicenses.txt')),
    'Expected 3rdpartylicenses.txt in output base directory',
  );

  const prodMainJs = await readFile(path.join(browserDir, mainFile), 'utf8');
  assert.match(prodMainJs, /production-env-token/);
  assert.doesNotMatch(prodMainJs, /development-env-token/);
  assert.match(prodMainJs, /Linked From my-ng-lib/);
  assert.doesNotMatch(prodMainJs, /ɵɵngDeclare/);

  // Global SCSS compiled & minified with LightningCSS (`$primary: #1a73e8`)
  const globalStylesCss = await readFile(path.join(browserDir, stylesFile), 'utf8');
  assert.match(globalStylesCss, /#1a73e8/i);

  // Verify assets copied from both `"public"` and `{ glob: "**/*", input: "src/assets", output: "/assets" }`
  assert.equal(await readFile(path.join(browserDir, 'favicon.ico'), 'utf8'), 'ICONDATA');
  assert.equal(
    await readFile(path.join(browserDir, 'assets', 'config.json'), 'utf8'),
    '{"ok":true}',
  );

  // Verify index.html `<base href="/subpath/">`, SRI hashes, injected styles/scripts, and non-injected dark-theme exclusion
  const indexHtml = await readFile(path.join(browserDir, 'index.html'), 'utf8');
  assert.match(indexHtml, /<base href="\/subpath\/">/);
  assert.ok(indexHtml.includes(stylesFile));
  assert.ok(!indexHtml.includes(darkThemeFile), 'inject: false style must not be in index.html');
  assert.ok(indexHtml.includes(scriptsFile));
  assert.ok(indexHtml.includes(polyfillsFile));
  assert.ok(indexHtml.includes(mainFile));
  assert.match(indexHtml, /integrity="sha384-/);

  // 3. Verify extract-i18n subcommand
  await execFileAsync(
    process.execPath,
    [CLI_BIN, 'extract-i18n', 'modern-app', '--format', 'xlf2', '--out-file', 'extracted.xlf'],
    { cwd: dir },
  );
  const extractedXlf = await readFile(path.join(dir, 'extracted.xlf'), 'utf8');
  assert.match(extractedXlf, /greetingId/);

  // 4. Verify budget warning (build still succeeds) AND budget error (build fails)
  const { workspace, workspaceRoot } = await loadWorkspace(dir);
  const warnBudgetOpts = normalizeApplicationOptions(
    {
      ...resolveTargetOptions(workspace, { project: 'modern-app', target: 'build' }, 'production'),
      budgets: [{ type: 'initial', maximumWarning: '1b', maximumError: '10MB' }],
    },
    workspace.projects['modern-app'],
    workspaceRoot,
    'modern-app',
  );
  const warnBuild = await executeApplicationBuild(warnBudgetOpts, silentLogger);
  assert.equal(warnBuild.success, true);
  assert.ok(warnBuild.budgetResults.some((b) => b.severity === 'warning'));

  const errorBudgetOpts = normalizeApplicationOptions(
    {
      ...resolveTargetOptions(workspace, { project: 'modern-app', target: 'build' }, 'production'),
      budgets: [{ type: 'anyComponentStyle', maximumError: '1b' }],
    },
    workspace.projects['modern-app'],
    workspaceRoot,
    'modern-app',
  );
  const failedBuild = await executeApplicationBuild(errorBudgetOpts, silentLogger);
  assert.equal(failedBuild.success, false);
  assert.ok(failedBuild.budgetResults.some((b) => b.severity === 'error'));

  // 5. Verify `ngrs` CLI delegation (`bins/ngrs` when compiled locally, or `packages/build/bin/ngrs.mjs` in N-API-only CI/smoke-test runs)
  const nativeExeName = process.platform === 'win32' ? 'ngrs.exe' : 'ngrs';
  const nativeNgrsCandidates = [
    path.resolve(REPO_ROOT, 'target', 'release', nativeExeName),
    path.resolve(REPO_ROOT, 'target', 'debug', nativeExeName),
  ];
  const nativeNgrs = nativeNgrsCandidates.find((p) => fs.existsSync(p));
  const jsNgrsBin = path.resolve(REPO_ROOT, 'packages', 'build', 'bin', 'ngrs.mjs');
  const runNgrsCli = (args) =>
    nativeNgrs
      ? execFileAsync(nativeNgrs, args, { cwd: dir })
      : execFileAsync(process.execPath, [jsNgrsBin, ...args], { cwd: dir });

  const { stdout: serveHelpOut } = await runNgrsCli(['serve', '--help']);
  assert.match(serveHelpOut, /SERVE OPTIONS/);

  const { stdout: nativeBuildOut } = await runNgrsCli(['build', 'legacy-app', '-c', 'production']);
  assert.match(nativeBuildOut, /Application bundle generation complete/);
  const legacyMainJs = await readFile(
    path.join(dir, 'dist', 'legacy-app', 'browser', 'main.js'),
    'utf8',
  );
  assert.match(legacyMainJs, /production-env-token/);
  assert.doesNotMatch(legacyMainJs, /ɵɵngDeclare/);
});

test('Live Vite 8 Dev-Server (serveApplication) serves SPA HTML, live Ivy compilation, Rust Ivy linking, and incremental template rebuilds cleanly', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-serve-e2e-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await createAngularWorkspaceFixture(dir);

  // Test JSONC & MJS proxy configurations
  await writeFile(
    path.join(dir, 'proxy.conf.json'),
    `{
      // JSONC comment
      "/api/**": {
        "target": "http://localhost:9000",
        "secure": false,
        "pathRewrite": { "^/api": "" },
      }
    }`,
  );
  const parsedJsonProxy = await loadProxyConfiguration(dir, 'proxy.conf.json');
  const proxyKeys = Object.keys(parsedJsonProxy);
  assert.equal(proxyKeys.length, 1);
  assert.equal(parsedJsonProxy[proxyKeys[0]].rewrite('/api/users'), '/users');

  await writeFile(
    path.join(dir, 'proxy.conf.mjs'),
    `export default [{ context: ['/v1', '/v2'], target: 'http://localhost:9001' }];\n`,
  );
  const parsedMjsProxy = await loadProxyConfiguration(dir, 'proxy.conf.mjs');
  assert.ok('/v1' in parsedMjsProxy && '/v2' in parsedMjsProxy);

  const serveInfoLogs = [];
  const captureLogger = {
    info(msg) {
      serveInfoLogs.push(String(msg));
    },
    warn() {},
    error() {},
    debug() {},
  };

  // Start `serveApplication` on an ephemeral localhost (`port: 0`), run live HTTP requests,
  // verify incremental rebuild, and break out of `for await` so `finally` closes the server cleanly!
  let closedHttpServer = null;
  for await (const srv of serveApplication(
    {
      port: 0,
      watch: true,
      prebundle: false,
      colors: false,
    },
    {
      workspaceRoot: dir,
      target: { project: 'modern-app', target: 'serve', configuration: 'development' },
      logger: captureLogger,
    },
  )) {
    assert.equal(srv.success, true);
    assert.ok(srv.port > 0);
    closedHttpServer = srv.server.httpServer;

    const joinedServeStartup = serveInfoLogs.join('\n');
    assert.match(joinedServeStartup, /Initial chunk files\s*\|\s*Names\s*\|\s*Raw size/);
    assert.doesNotMatch(joinedServeStartup, /Estimated transfer size/);
    assert.match(joinedServeStartup, /\|\s*Initial total\s*\|/);
    assert.match(
      joinedServeStartup,
      /Application bundle generation complete\. \[\d+\.\d{3} seconds\]/,
    );
    assert.match(joinedServeStartup, /Watch mode enabled\. Watching for file changes\.\.\./);
    assert.match(
      joinedServeStartup,
      /NOTE: Raw file sizes do not reflect development server per-request transformations\./,
    );
    assert.match(joinedServeStartup, /Local:\s+http:\/\/localhost:/);

    // 1. Real HTTP fetch to `/` -> transformed index.html + custom header + global styles.scss link
    const indexRes = await fetch(srv.baseUrl);
    assert.equal(indexRes.status, 200);
    assert.equal(indexRes.headers.get('x-ngrs-dev'), 'active');
    const indexHtml = await indexRes.text();
    assert.match(indexHtml, /\/@ngrs\/entry\.js/);
    assert.match(indexHtml, /\/@ngrs\/scripts\/scripts\.js/);

    // 1b. Fetch injected `<link rel="stylesheet" href="styles.css">` with `Accept: text/css`
    // (served at root `/styles.css` 1:1 with `@angular/build`, NEVER via `/@fs/.../src/styles.scss`!)
    assert.doesNotMatch(indexHtml, /\/@fs\/[^"]*styles\.scss/i);
    const styleHrefMatch = indexHtml.match(/<link\s+rel="stylesheet"\s+href="([^"]*styles\.css)"/i);
    assert.ok(styleHrefMatch, `Expected styles.css <link> in index.html:\n${indexHtml}`);
    const styleUrl = new URL(styleHrefMatch[1], srv.baseUrl).href;
    const globalStyleRes1 = await fetch(styleUrl, {
      headers: { Accept: 'text/css,*/*;q=0.1' },
    });
    assert.equal(globalStyleRes1.status, 200);
    assert.match(globalStyleRes1.headers.get('content-type') || '', /text\/css/i);
    const globalStyleCss1 = await globalStyleRes1.text();
    assert.match(globalStyleCss1, /border-color:\s*#1a73e8/i);
    assert.match(globalStyleCss1, /padding:\s*12px/i);

    // 1c. Fetch lazy (`inject: false`) named global SCSS bundle `/dark-theme.css`
    const darkThemeRes = await fetch(`${srv.baseUrl}dark-theme.css`, {
      headers: { Accept: 'text/css,*/*;q=0.1' },
    });
    assert.equal(darkThemeRes.status, 200);
    assert.match(darkThemeRes.headers.get('content-type') || '', /text\/css/i);
    assert.match(await darkThemeRes.text(), /\.dark-theme\s*\{/);

    // 2. Real HTTP fetch to `/src/app/app.component.ts` -> live Ivy `ɵɵdefineComponent` + `:host` shimming
    const appCompRes1 = await fetch(`${srv.baseUrl}src/app/app.component.ts`);
    assert.equal(appCompRes1.status, 200);
    const appCompJs1 = await appCompRes1.text();
    assert.match(appCompJs1, /ɵɵdefineComponent/);
    assert.match(appCompJs1, /\[_nghost-/);
    assert.match(appCompJs1, /Running in/);

    // 3. Real HTTP fetch to Partial-Ivy `node_modules/my-ng-lib/index.mjs` -> live Rust Ivy linking!
    const libRes = await fetch(`${srv.baseUrl}node_modules/my-ng-lib/index.mjs`);
    assert.equal(libRes.status, 200);
    const libJs = await libRes.text();
    assert.match(libJs, /ɵɵdefineComponent/);
    assert.match(libJs, /ɵɵdefineDirective/);
    assert.match(libJs, /Linked From my-ng-lib/);
    assert.doesNotMatch(libJs, /ɵɵngDeclare/);

    // 4. Fetch static assets & global script
    const iconRes = await fetch(`${srv.baseUrl}favicon.ico`);
    assert.equal(iconRes.status, 200);
    assert.equal(await iconRes.text(), 'ICONDATA');

    const assetJsonRes = await fetch(`${srv.baseUrl}assets/config.json`);
    assert.equal(assetJsonRes.status, 200);
    assert.equal(await assetJsonRes.text(), '{"ok":true}');

    const scriptRes = await fetch(`${srv.baseUrl}@ngrs/scripts/scripts.js`);
    assert.equal(scriptRes.status, 200);
    assert.match(await scriptRes.text(), /__VENDOR_SCRIPT__ = 42/);

    // 5. Intercept HMR WebSocket payloads AFTER `/src/app/app.component.ts` was transformed
    // (so `this.addWatchFile` has registered synthetic watched ModuleNodes for `.html`/`.scss`/partials),
    // then modify `.html` twice, `.scss`, and `_vars.scss` partial — verifying `angular:component-update`
    // fires WITHOUT any spurious Vite `full-reload`!
    const hmrEvents = [];
    const recordWsPayload = (payload) => {
      hmrEvents.push(payload);
    };
    const origWsSend = srv.server.ws.send.bind(srv.server.ws);
    srv.server.ws.send = (...args) => {
      recordWsPayload(args[0]);
      return origWsSend(...args);
    };
    if (srv.server.environments?.client?.hot) {
      const origHotSend = srv.server.environments.client.hot.send.bind(
        srv.server.environments.client.hot,
      );
      srv.server.environments.client.hot.send = (...args) => {
        recordWsPayload(args[0]);
        return origHotSend(...args);
      };
    }

    const waitForComponentUpdate = async (prevCount) => {
      const deadline = Date.now() + 5000;
      while (Date.now() < deadline) {
        const compUpdates = hmrEvents.filter(
          (e) => e && typeof e === 'object' && e.type === 'custom' && e.event === 'angular:component-update',
        );
        if (compUpdates.length > prevCount) {
          await new Promise((r) => setTimeout(r, 80));
          return compUpdates[compUpdates.length - 1];
        }
        await new Promise((r) => setTimeout(r, 30));
      }
      assert.fail(`Timed out waiting for angular:component-update (events=${JSON.stringify(hmrEvents)})`);
    };

    const htmlPath = path.join(dir, 'src', 'app', 'app.component.html');
    await writeFile(
      htmlPath,
      `<main libTooltip>Hot Reloaded Banner 1: {{ env }}</main><lib-banner></lib-banner><app-feature-list></app-feature-list>\n`,
    );
    const upd1 = await waitForComponentUpdate(0);
    assert.ok(upd1.data?.id);

    const prevUpdates1 = hmrEvents.filter(
      (e) => e?.type === 'custom' && e?.event === 'angular:component-update',
    ).length;
    await writeFile(
      htmlPath,
      `<main libTooltip>Hot Reloaded Banner 2: {{ env }}</main><lib-banner></lib-banner><app-feature-list></app-feature-list>\n`,
    );
    const upd2 = await waitForComponentUpdate(prevUpdates1);
    const hmrModRes = await fetch(
      `${srv.baseUrl}src/app/@ng/component?c=${upd2.data.id}&t=${upd2.data.timestamp}`,
    );
    assert.equal(hmrModRes.status, 200);
    assert.match(await hmrModRes.text(), /Hot Reloaded Banner 2:/);

    const prevUpdates2 = hmrEvents.filter(
      (e) => e?.type === 'custom' && e?.event === 'angular:component-update',
    ).length;
    await writeFile(
      path.join(dir, 'src', 'app', 'app.component.scss'),
      `@use 'vars';\n:host { display: block; border-top: 4px solid vars.$primary; }\nmain { color: rgb(11, 22, 33); }\n`,
    );
    const upd3 = await waitForComponentUpdate(prevUpdates2);
    const hmrStyleRes = await fetch(
      `${srv.baseUrl}src/app/@ng/component?c=${upd3.data.id}&t=${upd3.data.timestamp}`,
    );
    assert.match(await hmrStyleRes.text(), /rgb\(11,\s*22,\s*33\)/);

    // 5b. Modify shared `_vars.scss` partial imported by BOTH global `src/styles.scss` AND
    // `src/app/app.component.scss` — verifying BOTH `css-update` (Vite global CSS HMR) AND
    // `angular:component-update` fire simultaneously with ZERO `full-reload`!
    const prevUpdates3 = hmrEvents.filter(
      (e) => e?.type === 'custom' && e?.event === 'angular:component-update',
    ).length;
    await writeFile(path.join(dir, 'src', 'styles', '_vars.scss'), '$primary: rgb(220, 38, 38);\n');
    const upd4 = await waitForComponentUpdate(prevUpdates3);
    const hmrSharedPartialCompRes = await fetch(
      `${srv.baseUrl}src/app/@ng/component?c=${upd4.data.id}&t=${upd4.data.timestamp}`,
    );
    assert.match(await hmrSharedPartialCompRes.text(), /rgb\(220,\s*38,\s*38\)/);

    const cssHmrUpdates = hmrEvents.filter(
      (e) =>
        e &&
        typeof e === 'object' &&
        e.type === 'update' &&
        Array.isArray(e.updates) &&
        e.updates.some((u) => u.type === 'css-update' && u.path === '/styles.css'),
    );
    assert.ok(
      cssHmrUpdates.length >= 1,
      `Expected Vite css-update HMR event for /styles.css when shared _vars.scss changes, got: ${JSON.stringify(hmrEvents)}`,
    );

    const globalStyleRes2 = await fetch(`${styleUrl}?t=${Date.now()}`, {
      headers: { Accept: 'text/css,*/*;q=0.1' },
    });
    assert.equal(globalStyleRes2.status, 200);
    assert.match(await globalStyleRes2.text(), /rgb\(220,\s*38,\s*38\)/);

    const fullReloads = hmrEvents.filter((e) => e && typeof e === 'object' && e.type === 'full-reload');
    assert.equal(
      fullReloads.length,
      0,
      `Component .html / .scss HMR must NEVER trigger full-reload, got: ${JSON.stringify(fullReloads)}`,
    );
    assert.ok(
      serveInfoLogs.some((l) => l.includes('Component update sent to client(s).')),
      'Expected dev-server logger to report Component update sent to client(s).',
    );

    const appCompRes2 = await fetch(`${srv.baseUrl}src/app/app.component.ts`);
    assert.equal(appCompRes2.status, 200);
    const appCompJs2 = await appCompRes2.text();
    assert.match(appCompJs2, /Hot Reloaded Banner 2:/);
    assert.doesNotMatch(appCompJs2, /Running in/);

    break;
  }

  assert.ok(closedHttpServer);
  assert.equal(closedHttpServer.listening, false, 'Expected dev server HTTP socket to close cleanly');
});

test('checkBudgets computes initial, bundle, anyScript, and anyComponentStyle thresholds accurately', () => {
  const results = checkBudgets(
    [
      { type: 'initial', maximumWarning: '10kB', maximumError: '20kB' },
      { type: 'anyComponentStyle', maximumWarning: '1kB', maximumError: '2kB' },
    ],
    {
      chunks: [{ files: ['main.js'], names: ['main'], initial: true }],
      assets: [
        { name: 'main.js', size: 15_000 },
        { name: 'app.component.scss', size: 2_500, componentStyle: true },
      ],
    },
  );
  assert.equal(results.length, 3);
  assert.equal(results.filter((r) => r.severity === 'warning').length, 2);
  assert.equal(results.filter((r) => r.severity === 'error').length, 1);
});

test('Production buildApplication surfaces Angular template type errors (NG9 / TS2339) cleanly under concurrent deferred type-checking', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-build-typeerr-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await createAngularWorkspaceFixture(dir);

  // Enable strictTemplates and introduce a template property error in AppComponent's template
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
      angularCompilerOptions: {
        strictTemplates: true,
      },
      files: ['src/main.ts'],
    }),
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.html'),
    `<main>{{ nonExistentTemplateProp }}</main>\n`,
  );

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  const results = [];
  for await (const out of buildApplication(
    { configuration: 'production' },
    { workspaceRoot: dir, target: { project: 'modern-app', target: 'build' }, logger: silentLogger },
  )) {
    results.push(out);
  }

  assert.equal(results.length, 1);
  assert.equal(results[0].success, false, 'Expected production build to fail on template type error');
  assert.ok(Array.isArray(results[0].errors) && results[0].errors.length > 0);
  assert.match(results[0].errors.join('\n'), /nonExistentTemplateProp/);
});

test('Upstream sync script (`./scripts/upstream-sync.sh ensure`) succeeds with exit code 0', async () => {
  const { stdout } = await execFileAsync('bash', [UPSTREAM_SYNC_SCRIPT, 'ensure'], {
    cwd: REPO_ROOT,
  });
  assert.match(stdout, /\[angular\] Ready at/);
  assert.match(stdout, /\[angular-cli\] Ready at/);
});

test('`ng add @ngrs/build` schematic & `ngrs-build init` migrate angular.json while preserving JSONC comments', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-ng-add-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  const jsoncWithComments = `{
  // Top-level workspace comment preserved by jsonc-parser
  "version": 1,
  "projects": {
    "app-one": {
      "projectType": "application",
      "architect": {
        "build": {
          "builder": "@angular/build:application",
          "options": { "tsConfig": "tsconfig.app.json" }
        },
        "serve": {
          "builder": "@angular/build:dev-server"
        },
        "extract-i18n": {
          "builder": "@angular/build:extract-i18n"
        },
        "test": {
          "builder": "@angular/build:unit-test"
        }
      }
    },
    "legacy-two": {
      "projectType": "application",
      "architect": {
        "build": {
          "builder": "@angular-devkit/build-angular:browser",
          "options": { "tsConfig": "tsconfig.app.json" }
        },
        "serve": {
          "builder": "@angular-devkit/build-angular:dev-server"
        }
      }
    }
  }
}
`;

  // 1. Test `ngAdd({ project: 'app-one' })` against an Angular Schematics-compatible virtual Tree
  const initialPkgJson = JSON.stringify(
    {
      name: 'demo-ws',
      devDependencies: {
        jsdom: '^28.0.0',
        '@types/jsdom': '^21.0.0',
        vitest: '^4.0.8',
      },
    },
    null,
    2,
  );
  const virtualFiles = new Map([
    ['/angular.json', Buffer.from(jsoncWithComments, 'utf8')],
    ['/package.json', Buffer.from(initialPkgJson, 'utf8')],
  ]);
  const logs = [];
  const tree = {
    exists: (p) => virtualFiles.has(p),
    read: (p) => virtualFiles.get(p) ?? null,
    overwrite: (p, content) =>
      virtualFiles.set(p, Buffer.isBuffer(content) ? content : Buffer.from(content, 'utf8')),
  };
  const rule = ngAdd({ project: 'app-one' });
  rule(tree, { logger: { info: (m) => logs.push(m), warn: (m) => logs.push(m) } });

  const updatedPkg = JSON.parse(virtualFiles.get('/package.json').toString('utf8'));
  assert.equal(updatedPkg.devDependencies.jsdom, '^28.0.0', 'existing jsdom must be preserved');
  assert.equal(updatedPkg.devDependencies['@types/jsdom'], '^21.0.0', '@types/jsdom must be preserved');
  assert.equal(
    'happy-dom' in (updatedPkg.devDependencies || {}),
    false,
    'happy-dom must not be forced when jsdom is already installed',
  );
  assert.match(
    updatedPkg.devDependencies['@ngrs/build'],
    /^\d+\.\d+\.\d+$/,
    '@ngrs/build 0.x version must be pinned without caret',
  );

  // Also verify that when neither jsdom nor happy-dom is present, happy-dom IS added
  const ngAddMod = await import('../schematics/ng-add/index.cjs');
  const migratePackageJsonForHappyDom =
    ngAddMod.migratePackageJsonForHappyDom ?? ngAddMod.default?.migratePackageJsonForHappyDom;
  const barePkgRes = migratePackageJsonForHappyDom(
    JSON.stringify({ name: 'bare-ws', devDependencies: { vitest: '^4.0.8' } }, null, 2),
  );
  const barePkg = JSON.parse(barePkgRes.updatedText);
  assert.equal(barePkg.devDependencies['happy-dom'], '^20.0.0');

  const afterSingleProject = virtualFiles.get('/angular.json').toString('utf8');
  assert.match(afterSingleProject, /\/\/ Top-level workspace comment preserved/);
  const parsedSingle = JSON.parse(afterSingleProject.replace(/^\s*\/\/.*$/gm, ''));
  assert.equal(parsedSingle.projects['app-one'].architect.build.builder, '@ngrs/build:application');
  assert.equal(parsedSingle.projects['app-one'].architect.serve.builder, '@ngrs/build:dev-server');
  assert.equal(
    parsedSingle.projects['app-one'].architect['extract-i18n'].builder,
    '@ngrs/build:extract-i18n',
  );
  // `test` target is ALSO migrated to `@ngrs/build:unit-test`!
  assert.equal(parsedSingle.projects['app-one'].architect.test.builder, '@ngrs/build:unit-test');
  // `legacy-two` was not targeted yet
  assert.equal(
    parsedSingle.projects['legacy-two'].architect.build.builder,
    '@angular-devkit/build-angular:browser',
  );

  // 2. Test `ngrs-build init` on disk (migrates all remaining projects & is idempotent on second run)
  await writeFile(path.join(dir, 'angular.json'), afterSingleProject, 'utf8');
  const { stdout: initOut1 } = await execFileAsync(process.execPath, [CLI_BIN, 'init'], {
    cwd: dir,
  });
  assert.match(initOut1, /legacy-two:build.*@ngrs\/build:browser/);
  assert.match(initOut1, /legacy-two:serve.*@ngrs\/build:dev-server/);
  assert.match(initOut1, /UPDATE angular\.json/);

  const diskFinal = await readFile(path.join(dir, 'angular.json'), 'utf8');
  assert.match(diskFinal, /\/\/ Top-level workspace comment preserved/);
  const parsedFinal = JSON.parse(diskFinal.replace(/^\s*\/\/.*$/gm, ''));
  assert.equal(parsedFinal.projects['legacy-two'].architect.build.builder, '@ngrs/build:browser');
  assert.equal(
    parsedFinal.projects['legacy-two'].architect.serve.builder,
    '@ngrs/build:dev-server',
  );

  // Idempotent re-run
  const res2 = await initWorkspaceWithNgrsBuild({ workspaceRoot: dir });
  assert.equal(res2.changed, false);
  assert.equal(res2.alreadyConfiguredCount, 6);
});

test('`executeUnitTestBuilder` ignores empty arrays injected by Angular CLI `addUndefinedDefaults` (`reporters: []`, `polyfills: []`, `include: []`)', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-unit-test-defaults-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await mkdir(path.join(dir, 'src', 'app'), { recursive: true });
  await mkdir(path.join(dir, 'node_modules', 'vitest'), { recursive: true });
  await writeFile(
    path.join(dir, 'package.json'),
    JSON.stringify({ name: 'test-app', private: true }, null, 2),
    'utf8',
  );
  await writeFile(
    path.join(dir, 'angular.json'),
    JSON.stringify(
      {
        version: 1,
        projects: {
          'test-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  tsConfig: 'tsconfig.app.json',
                  polyfills: ['zone.js'],
                },
              },
              test: {
                builder: '@ngrs/build:unit-test',
              },
            },
          },
        },
      },
      null,
      2,
    ),
    'utf8',
  );
  await writeFile(
    path.join(dir, 'tsconfig.json'),
    JSON.stringify({ compilerOptions: { target: 'ES2022', module: 'ES2022' } }, null, 2),
    'utf8',
  );
  await writeFile(path.join(dir, 'src', 'app', 'app.spec.ts'), 'export {};\n', 'utf8');

  // Lightweight local `vitest/node` stub to inspect exact `cliOptions` & `viteServerOverrides`
  await writeFile(
    path.join(dir, 'node_modules', 'vitest', 'package.json'),
    JSON.stringify({
      name: 'vitest',
      version: '5.0.0',
      type: 'module',
      exports: { './node': './node.mjs' },
    }),
    'utf8',
  );
  await writeFile(
    path.join(dir, 'node_modules', 'vitest', 'node.mjs'),
    `\
export async function startVitest(mode, cliFilters, cliOptions, viteServerOverrides) {
  globalThis.__NGRS_CAPTURED_VITEST_CALL__ = { mode, cliFilters, cliOptions, viteServerOverrides };
  return {
    state: {
      getTestModules() {
        return [{ ok: () => true }];
      },
    },
    async close() {},
    onClose() {},
  };
}
`,
    'utf8',
  );

  delete globalThis.__NGRS_CAPTURED_VITEST_CALL__;
  const outputs = [];
  for await (const out of executeUnitTestBuilder(
    {
      watch: false,
      // Simulate `@angular/cli` `addUndefinedDefaults` mutating omitted schema arrays into `[]`
      include: [],
      exclude: [],
      polyfills: [],
      reporters: [],
      setupFiles: [],
      coverage: true,
      coverageReporters: [],
      coverageInclude: [],
      coverageExclude: [],
      coverageThresholds: {},
    },
    { workspaceRoot: dir, target: { project: 'test-app', target: 'test' } },
  )) {
    outputs.push(out);
  }

  assert.equal(outputs.length, 1);
  assert.equal(outputs[0].success, true);

  const captured = globalThis.__NGRS_CAPTURED_VITEST_CALL__;
  delete globalThis.__NGRS_CAPTURED_VITEST_CALL__;
  assert.ok(captured, 'Expected startVitest to be invoked');
  assert.equal(
    'reporters' in captured.cliOptions,
    false,
    'Empty `reporters: []` must NOT be forwarded to Vitest (which silences all console output!)',
  );
  assert.deepEqual(captured.cliOptions.coverage, {
    enabled: true,
    excludeAfterRemap: true,
    reportOnFailure: true,
    reportsDirectory: 'coverage/test-app',
  });

  // Verify `polyfills: []` fell back to `buildTarget` `polyfills: ['zone.js']` + auto `zone.js/testing`!
  const setupPlugin = captured.viteServerOverrides.plugins.find(
    (p) => p && p.name === 'ngrs:vitest-setup',
  );
  assert.ok(setupPlugin);
  const initCompilerCode = setupPlugin.load('__ngrs_init_compiler__.mjs');
  assert.match(initCompilerCode, /zone\.js/);
  assert.match(initCompilerCode, /zone\.js\/testing/);
});

test(
  'Dev-server (`@ngrs/build:dev-server`) matches `@angular/build` terminal output, code frames, warnings, and failed-to-clean recovery',
  { timeout: 45_000 },
  async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-serve-terminal-parity-'));
  let activeClose = null;
  t.after(async () => {
    if (activeClose) {
      await activeClose().catch(() => {});
    }
    await rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  });

  await createAngularWorkspaceFixture(dir);

  // Simulate Angular 19 `@angular/core` package version so NG8107 is active
  await writeFile(
    path.join(dir, 'node_modules', '@angular', 'core', 'package.json'),
    JSON.stringify({
      name: '@angular/core',
      version: '19.2.15',
      type: 'module',
      main: './index.mjs',
      module: './index.mjs',
      types: './index.d.ts',
    }),
    'utf8',
  );

  // Add an unused standalone component + optional chaining on non-nullable prop + Sass darken() + initial TS2322 error
  await writeFile(
    path.join(dir, 'src', 'app', 'unused.component.ts'),
    `import { Component } from '@angular/core';
@Component({ selector: 'app-unused', standalone: true, template: '<span>u</span>' })
export class UnusedComponent {}
`,
    'utf8',
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.html'),
    `<main><lib-banner></lib-banner>{{ selectedImage?.id }}</main>\n`,
    'utf8',
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.scss'),
    `$primary: #0252c6;\n.btn {\n  background: darken($primary, 8%);\n}\n`,
    'utf8',
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import { LibBannerComponent } from 'my-ng-lib';
import { UnusedComponent } from './unused.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [LibBannerComponent, UnusedComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = 'dev';
  selectedImage!: { id: string };
  badAssign: string = 123;
}
`,
    'utf8',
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
      angularCompilerOptions: {
        strictTemplates: true,
      },
      files: ['src/main.ts'],
    }),
    'utf8',
  );

  const infoLogs = [];
  const warnLogs = [];
  const errorLogs = [];
  const progressWrites = [];
  const wsPayloads = [];
  const captureLogger = {
    _progressStream: {
      isTTY: false,
      write(chunk) {
        progressWrites.push(String(chunk));
      },
    },
    createChild() {
      return this;
    },
    info(m) {
      infoLogs.push(String(m));
    },
    warn(m) {
      warnLogs.push(String(m));
    },
    error(m) {
      errorLogs.push(String(m));
    },
    debug() {},
  };

  let step = 0;
  let wsHooked = false;
  for await (const srv of serveApplication(
    { port: 0, colors: false, progress: true },
    {
      workspaceRoot: dir,
      target: { project: 'modern-app', target: 'serve', configuration: 'development' },
      logger: captureLogger,
    },
  )) {
    if (!wsHooked && srv.server?.ws?.send) {
      activeClose = () => srv.close();
      wsHooked = true;
      const origSend = srv.server.ws.send.bind(srv.server.ws);
      srv.server.ws.send = (...args) => {
        wsPayloads.push(args[0]);
        return origSend(...args);
      };
    }

    step += 1;
    if (step === 1) {
      // 1. Initial build failed: spinner `Building...` ran, NO chunk table, NO `NOTE: Raw file sizes...`, `success: false`
      assert.equal(srv.success, false);
      assert.equal(srv.baseUrl, '');
      assert.match(progressWrites.join(''), /❯ Building\.\.\./);
      assert.match(progressWrites.join(''), /✔ Building\.\.\./);
      assert.match(
        warnLogs.join('\n'),
        /Component HMR has been enabled, see https:\/\/angular\.dev\/hmr for more info\./,
      );
      assert.match(warnLogs.join('\n'), /▲ \[WARNING\] TS-998113: UnusedComponent is not used/);
      assert.match(warnLogs.join('\n'), /▲ \[WARNING\] NG8107:.*\[plugin angular-compiler\]/);
      assert.match(warnLogs.join('\n'), /occurs in the template of component AppComponent\./);
      assert.match(warnLogs.join('\n'), /▲ \[WARNING\] Deprecation \[plugin angular-sass\]/);
      assert.match(errorLogs.join('\n'), /✘ \[ERROR\] TS2322:.*\[plugin angular-compiler\]/);
      assert.doesNotMatch(infoLogs.join('\n'), /Initial chunk files/);
      assert.doesNotMatch(
        infoLogs.join('\n'),
        /NOTE: Raw file sizes do not reflect development server per-request transformations\./,
      );
      assert.match(infoLogs.join('\n'), /Application bundle generation failed\. \[\d+\.\d{3} seconds\]/);
      assert.match(infoLogs.join('\n'), /Watch mode enabled\. Watching for file changes\.\.\./);

      progressWrites.length = 0;
      wsPayloads.length = 0;

      // Fix the TS2322 error and save!
      await new Promise((r) => setTimeout(r, 120));
      await writeFile(
        path.join(dir, 'src', 'app', 'app.component.ts'),
        `import { Component } from '@angular/core';
import { LibBannerComponent } from 'my-ng-lib';
import { UnusedComponent } from './unused.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [LibBannerComponent, UnusedComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = 'dev';
  selectedImage!: { id: string };
  badAssign: string = 'fixed';
}
`,
        'utf8',
      );
    } else if (step === 2) {
      // 2. Clean recovery: shows `Changes detected. Rebuilding...` spinner -> prints full chunk table + `NOTE: Raw file sizes...` + `Local:` URL!
      assert.equal(
        srv.success,
        true,
        `Unexpected rebuild failure:\nINFO:\n${infoLogs.join('\n')}\nERRORS:\n${errorLogs.join('\n')}`,
      );
      assert.ok(srv.baseUrl.startsWith('http://localhost:'));
      assert.match(progressWrites.join(''), /❯ Changes detected\. Rebuilding\.\.\./);
      assert.match(progressWrites.join(''), /✔ Changes detected\. Rebuilding\.\.\./);
      const joinedInfo = infoLogs.join('\n');
      assert.match(joinedInfo, /Initial chunk files\s*\|\s*Names\s*\|\s*Raw size/);
      assert.match(joinedInfo, /Initial total/);
      assert.match(joinedInfo, /Application bundle generation complete\. \[\d+\.\d{3} seconds\]/);
      assert.match(
        joinedInfo,
        /NOTE: Raw file sizes do not reflect development server per-request transformations\./,
      );
      assert.ok(wsPayloads.some((p) => p?.type === 'full-reload'));

      infoLogs.length = 0;
      progressWrites.length = 0;
      wsPayloads.length = 0;

      // 3. Edit `.ts` runtime value (`env = 'dev-v2'`): only `main.js` changed!
      await new Promise((r) => setTimeout(r, 120));
      await writeFile(
        path.join(dir, 'src', 'app', 'app.component.ts'),
        `import { Component } from '@angular/core';
import { LibBannerComponent } from 'my-ng-lib';
import { UnusedComponent } from './unused.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [LibBannerComponent, UnusedComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = 'dev-v2';
  selectedImage!: { id: string };
  badAssign: string = 'fixed';
}
`,
        'utf8',
      );
    } else if (step === 3) {
      assert.equal(srv.success, true);
      assert.match(progressWrites.join(''), /❯ Changes detected\. Rebuilding\.\.\./);
      assert.match(progressWrites.join(''), /✔ Changes detected\. Rebuilding\.\.\./);
      const joinedInfo = infoLogs.join('\n');
      assert.match(joinedInfo, /main\.js\s*\|\s*main/);
      assert.doesNotMatch(joinedInfo, /polyfills\.js/);
      assert.doesNotMatch(joinedInfo, /Initial total/);
      assert.match(joinedInfo, /Application bundle generation complete\. \[\d+\.\d{3} seconds\]/);
      assert.match(joinedInfo, /Page reload sent to client\(s\)\./);
      assert.equal(
        wsPayloads.filter((p) => p?.type === 'full-reload').length,
        1,
        'Expected exactly one full-reload WS message',
      );

      infoLogs.length = 0;
      progressWrites.length = 0;
      wsPayloads.length = 0;

      // 4. Edit `.ts` with a type-only change at EOF (`export interface TypeOnlyCheck`): `No output file changes.` & NO browser reload!
      await new Promise((r) => setTimeout(r, 120));
      await writeFile(
        path.join(dir, 'src', 'app', 'app.component.ts'),
        `import { Component } from '@angular/core';
import { LibBannerComponent } from 'my-ng-lib';
import { UnusedComponent } from './unused.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [LibBannerComponent, UnusedComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = 'dev-v2';
  selectedImage!: { id: string };
  badAssign: string = 'fixed';
}

export interface TypeOnlyCheck {
  ready: boolean;
}
`,
        'utf8',
      );
    } else if (step === 4) {
      assert.equal(srv.success, true);
      assert.match(progressWrites.join(''), /❯ Changes detected\. Rebuilding\.\.\./);
      const joinedInfo = infoLogs.join('\n');
      assert.match(joinedInfo, /No output file changes\./);
      assert.match(joinedInfo, /Application bundle generation complete\. \[\d+\.\d{3} seconds\]/);
      assert.doesNotMatch(joinedInfo, /Page reload sent to client\(s\)\./);
      assert.equal(wsPayloads.filter((p) => p?.type === 'full-reload').length, 0);

      infoLogs.length = 0;
      progressWrites.length = 0;
      wsPayloads.length = 0;

      // 5. Edit `.html` template (HMR): shows spinner -> changed `main.js` -> `Component update sent to client(s).` + WS `angular:component-update`!
      await new Promise((r) => setTimeout(r, 120));
      await writeFile(
        path.join(dir, 'src', 'app', 'app.component.html'),
        `<main><lib-banner></lib-banner>{{ selectedImage.id }} live-hmr</main>\n`,
        'utf8',
      );
    } else if (step === 5) {
      assert.equal(srv.success, true);
      assert.match(progressWrites.join(''), /❯ Changes detected\. Rebuilding\.\.\./);
      const joinedInfo = infoLogs.join('\n');
      assert.match(joinedInfo, /main\.js\s*\|\s*main/);
      assert.match(joinedInfo, /Application bundle generation complete\. \[\d+\.\d{3} seconds\]/);
      assert.match(joinedInfo, /Component update sent to client\(s\)\./);
      assert.ok(
        wsPayloads.some((p) => p?.type === 'custom' && p?.event === 'angular:component-update'),
      );
      assert.equal(wsPayloads.filter((p) => p?.type === 'full-reload').length, 0);

      infoLogs.length = 0;
      errorLogs.length = 0;
      progressWrites.length = 0;
      wsPayloads.length = 0;

      // 6. Introduce a `.ts` error: pushes WS `error` overlay and NEVER sends `full-reload` on top of it!
      await new Promise((r) => setTimeout(r, 120));
      await writeFile(
        path.join(dir, 'src', 'app', 'app.component.ts'),
        `import { Component } from '@angular/core';
import { LibBannerComponent } from 'my-ng-lib';
import { UnusedComponent } from './unused.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [LibBannerComponent, UnusedComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = 'dev-v2';
  selectedImage!: { id: string };
  badAssign: string = 999;
}
`,
        'utf8',
      );
    } else if (step === 6) {
      assert.equal(srv.success, false);
      assert.match(progressWrites.join(''), /❯ Changes detected\. Rebuilding\.\.\./);
      assert.match(infoLogs.join('\n'), /Application bundle generation failed\. \[\d+\.\d{3} seconds\]/);
      assert.match(errorLogs.join('\n'), /✘ \[ERROR\] TS2322:.*\[plugin angular-compiler\]/);
      assert.ok(wsPayloads.some((p) => p?.type === 'error'));
      assert.equal(
        wsPayloads.filter((p) => p?.type === 'full-reload').length,
        0,
        'Must not send full-reload over Vite error overlay',
      );
      activeClose = null;
      await srv.close();
      break;
    }
  }
  assert.equal(step, 6);
},
);

test('Production build & unit-test regression suite: JSDoc-typed .mjs linking, CSS @import + media/ url() bundling, inject:false names, modulepreload, 3rdpartylicenses.txt, vitest-base.config.ts, and optional happy-dom/jsdom peers (Issues #1, #4, #6, #7, #9, #12)', async (t) => {
  const { findExternalVitestConfig } = await import('../src/builders/unit-test/index.mjs');
  const dir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-prod-regressions-'));
  t.after(() => rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await createAngularWorkspaceFixture(dir);

  // 1. Issue #1: Create `keycloak-angular`-style partial library with JSDoc `@return`, `@template`, `@param`
  const kcDir = path.join(dir, 'node_modules', 'keycloak-angular');
  await mkdir(path.join(kcDir, 'fesm2022'), { recursive: true });
  await writeFile(
    path.join(kcDir, 'package.json'),
    JSON.stringify({
      name: 'keycloak-angular',
      version: '21.0.0',
      license: 'MIT',
      type: 'module',
      fesm2022: './fesm2022/keycloak-angular.mjs',
      module: './fesm2022/keycloak-angular.mjs',
      typings: './index.d.ts',
      exports: {
        '.': {
          types: './index.d.ts',
          default: './fesm2022/keycloak-angular.mjs',
        },
      },
    }),
  );
  await writeFile(path.join(kcDir, 'LICENSE'), 'MIT License - Copyright Keycloak Contributors\n');
  await writeFile(
    path.join(kcDir, 'index.d.ts'),
    `import * as i0 from '@angular/core';
export declare const typeEventArgs: <T>(args: T) => T;
export declare function _makeNull<T>(value: T): T;
export declare class KeycloakActivityService {
  get lastActivityTime(): number;
}
export declare class DropdownLoaderDirective<T, R> {
  static ɵfac: i0.ɵɵFactoryDeclaration<DropdownLoaderDirective<any, any>, never>;
  static ɵdir: i0.ɵɵDirectiveDeclaration<DropdownLoaderDirective<any, any>, '[kcDropdown]', never, {}, {}, never, never, true, never>;
}
`,
  );
  await writeFile(
    path.join(kcDir, 'fesm2022', 'keycloak-angular.mjs'),
    `import * as i0 from '@angular/core';
/**
 * @template T
 * @param {T} args
 */
export const typeEventArgs = (args) => args;

/**
 * @template T
 * @param {T} value
 * @return {T}
 */
export function _makeNull(value) { return value; }

export class KeycloakActivityService {
  /** @return {number} */
  get lastActivityTime() { return 12345; }
}

/** @template T, R */
export class DropdownLoaderDirective {
  static { this.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: DropdownLoaderDirective, deps: [], target: i0.ɵɵFactoryTarget.Directive }); }
  static { this.ɵdir = i0.ɵɵngDeclareDirective({ minVersion: "14.0.0", version: "21.0.0", type: DropdownLoaderDirective, isStandalone: true, selector: "[kcDropdown]", ngImport: i0 }); }
}
`,
  );

  // 2. Issue #4 & #9: Create CSS theme library in `node_modules` with `@import` + relative `url('./fonts/theme.woff2')`
  const themePkgDir = path.join(dir, 'node_modules', 'fake-primeng-theme');
  await mkdir(path.join(themePkgDir, 'fonts'), { recursive: true });
  await writeFile(
    path.join(themePkgDir, 'package.json'),
    JSON.stringify({ name: 'fake-primeng-theme', version: '1.2.0', license: 'Apache-2.0' }),
  );
  await writeFile(path.join(themePkgDir, 'LICENSE.txt'), 'Apache License 2.0 - Theme\n');
  await writeFile(path.join(themePkgDir, 'fonts', 'theme.woff2'), 'FAKE_WOFF2_BINARY_PAYLOAD');
  await writeFile(
    path.join(themePkgDir, 'lara-light.css'),
    `@font-face { font-family: 'Lara'; src: url('./fonts/theme.woff2') format('woff2'); }\n.p-lara-light { color: #0253c6; display: flex; }\n`,
  );

  await mkdir(path.join(dir, 'src', 'themes'), { recursive: true });
  await writeFile(
    path.join(dir, 'src', 'themes', 'theme-lara-light.css'),
    `@import '../../node_modules/fake-primeng-theme/lara-light.css';\n.theme-override { font-weight: 600; }\n`,
  );

  // 3. Issue #9: Add a shared runtime module imported by BOTH `main.ts` and a lazy dynamic chunk so Rolldown
  // splits a static initial `chunk-*.js` -> `<link rel="modulepreload">` in `index.html`!
  await writeFile(
    path.join(dir, 'src', 'app', 'shared-util.ts'),
    `import { KeycloakActivityService, typeEventArgs, _makeNull } from 'keycloak-angular';\nexport function getSharedBanner() {\n  const svc = new KeycloakActivityService();\n  return typeEventArgs('shared-' + svc.lastActivityTime + '-' + _makeNull('ok'));\n}\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'app', 'lazy-feature.ts'),
    `import { getSharedBanner } from './shared-util';\nexport const LAZY_TEXT = getSharedBanner() + '-lazy';\n`,
  );
  await writeFile(
    path.join(dir, 'src', 'main.ts'),
    `import { AppComponent } from './app/app.component';\nimport { DropdownLoaderDirective } from 'keycloak-angular';\nimport { getSharedBanner } from './app/shared-util';\nconsole.log(AppComponent, DropdownLoaderDirective, getSharedBanner());\nif ((globalThis as any).__LOAD_LAZY__) { import('./app/lazy-feature').then(console.log); }\n`,
  );

  // Add `theme-lara-light.css` with `inject: false` into `angular.json`
  const angularJsonPath = path.join(dir, 'angular.json');
  const angularJson = JSON.parse(await readFile(angularJsonPath, 'utf8'));
  await writeFile(
    path.join(dir, 'src', 'polyfill-init.ts'),
    `import { getSharedBanner } from './app/shared-util';\n(globalThis as any).__POLY_BANNER__ = getSharedBanner();\n`,
  );
  angularJson.projects['modern-app'].architect.build.options.styles.push({
    input: 'src/themes/theme-lara-light.css',
    bundleName: 'theme-lara-light',
    inject: false,
  });
  angularJson.projects['modern-app'].architect.build.options.polyfills = [
    'zone.js',
    'src/polyfill-init.ts',
  ];
  const existingFiles = angularJson.projects['modern-app'].architect.build.options.tsConfig;
  const appTsconfigPath = path.join(dir, existingFiles);
  const appTsconfig = JSON.parse(await readFile(appTsconfigPath, 'utf8'));
  if (Array.isArray(appTsconfig.files) && !appTsconfig.files.includes('src/polyfill-init.ts')) {
    appTsconfig.files.push('src/polyfill-init.ts');
    await writeFile(appTsconfigPath, JSON.stringify(appTsconfig, null, 2));
  }
  await writeFile(angularJsonPath, JSON.stringify(angularJson, null, 2));

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  const results = [];
  for await (const out of buildApplication(
    { configuration: 'production', baseHref: '/subpath/' },
    {
      workspaceRoot: dir,
      target: { project: 'modern-app', target: 'build', configuration: 'production' },
      logger: silentLogger,
    },
  )) {
    results.push(out);
  }
  assert.equal(results.length, 1);
  assert.equal(results[0].success, true, 'Production build with JSDoc-typed .mjs and CSS @import must succeed');

  const browserDir = path.join(dir, 'dist', 'modern-app', 'browser');
  const outFiles = fs.readdirSync(browserDir);

  // Verify `theme-lara-light.css` is unhashed (`inject: false`), has `@import` bundled, and rewrote `url(...)` to `./media/theme-*.woff2`
  assert.ok(outFiles.includes('theme-lara-light.css'), `Expected unhashed theme-lara-light.css in [${outFiles.join(', ')}]`);
  const themeCss = await readFile(path.join(browserDir, 'theme-lara-light.css'), 'utf8');
  assert.doesNotMatch(themeCss, /@import\b/, 'Expected CSS @import to be bundled');
  assert.match(themeCss, /\.p-lara-light/);
  assert.match(themeCss, /\.theme-override/);
  assert.match(themeCss, /\.\/media\/theme-[A-Za-z0-9_-]+\.woff2/);

  const mediaFiles = fs.readdirSync(path.join(browserDir, 'media'));
  assert.ok(
    mediaFiles.some((f) => /^theme-[A-Za-z0-9_-]+\.woff2$/.test(f)),
    `Expected hashed media asset in browser/media: [${mediaFiles.join(', ')}]`,
  );

  // Verify `<link rel="modulepreload" ...>` for shared initial chunk in `index.html`
  const indexHtml = await readFile(path.join(browserDir, 'index.html'), 'utf8');
  assert.match(indexHtml, /<link rel="modulepreload" href="chunk-[A-Za-z0-9_-]+\.js"/);
  assert.ok(!indexHtml.includes('theme-lara-light.css'), 'inject:false theme must not be in index.html');

  // Verify `3rdpartylicenses.txt` contains both JS (`keycloak-angular`) and CSS (`fake-primeng-theme`) package licenses
  const licensesTxt = await readFile(path.join(dir, 'dist', 'modern-app', '3rdpartylicenses.txt'), 'utf8');
  assert.match(licensesTxt, /Package: keycloak-angular/);
  assert.match(licensesTxt, /MIT License - Copyright Keycloak Contributors/);
  assert.match(licensesTxt, /Package: fake-primeng-theme/);
  assert.match(licensesTxt, /Apache License 2\.0 - Theme/);

  // 4. Issue #6: Verify `findExternalVitestConfig` prioritizes `vitest-base.config.*` over `vitest.config.*`
  const cfgDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-vitest-base-cfg-'));
  t.after(() => rm(cfgDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await writeFile(path.join(cfgDir, 'vitest.config.ts'), 'export default {};\n');
  await writeFile(path.join(cfgDir, 'vitest-base.config.ts'), 'export default {};\n');
  assert.equal(findExternalVitestConfig([cfgDir]), path.join(cfgDir, 'vitest-base.config.ts'));

  // 5. Issue #7: Verify schema allows `jsdom` and `@ngrs/build/package.json` keeps `happy-dom` out of `dependencies`
  const unitSchema = JSON.parse(
    await readFile(new URL('../schemas/unit-test.schema.json', import.meta.url), 'utf8'),
  );
  assert.equal(unitSchema.properties.environment.enum, undefined);
  assert.equal(unitSchema.properties.environment.default, undefined);
  const buildPkg = JSON.parse(
    await readFile(new URL('../package.json', import.meta.url), 'utf8'),
  );
  assert.equal('happy-dom' in (buildPkg.dependencies || {}), false);
  assert.equal('vite' in (buildPkg.dependencies || {}), false);
  assert.equal(buildPkg.peerDependencies.vite, '^8.0.0');
  assert.equal(buildPkg.peerDependenciesMeta['happy-dom'].optional, true);
  assert.equal(buildPkg.peerDependenciesMeta.jsdom.optional, true);
});

test('v0.3.8 regressions: V8 coverage parity vs @angular/compiler-cli, native Rust critical CSS + @use _global.scss inlining, ng add ^0.x pinning + vite@^8, and package.json jsdom preference', async (t) => {
  const inspector = await import('node:inspector/promises');
  const { pathToFileURL } = await import('node:url');
  const { createRequire } = await import('node:module');
  const req = createRequire(import.meta.url);
  const { NgrsProgram } = req('../../../napi/index.js');
  const { detectDefaultTestEnvironment } = await import('../../vite/src/testing.mjs');
  const ngAddMod = await import('../schematics/ng-add/index.cjs');
  const migratePackageJsonForHappyDom =
    ngAddMod.migratePackageJsonForHappyDom ?? ngAddMod.default?.migratePackageJsonForHappyDom;

  // 1. `ng add` rewrites pre-existing `"^0.3.7"` (saved by Angular CLI `packageManager.add`) to exact version AND adds `vite: "^8.3.8"`
  const preInstalledRes = migratePackageJsonForHappyDom(
    JSON.stringify(
      {
        name: 'cli-ng-add-app',
        devDependencies: {
          '@ngrs/build': '^0.3.7',
          jsdom: '^25.0.0',
        },
      },
      null,
      2,
    ),
  );
  assert.equal(preInstalledRes.changed, true);
  assert.equal(preInstalledRes.pinnedNgrsBuild, true);
  assert.equal(preInstalledRes.addedVite, true);
  assert.equal(preInstalledRes.keptJsdom, true);
  const preInstalledPkg = JSON.parse(preInstalledRes.updatedText);
  assert.doesNotMatch(preInstalledPkg.devDependencies['@ngrs/build'], /^[~^]/);
  assert.equal(preInstalledPkg.devDependencies.vite, '^8.3.8');
  assert.equal('happy-dom' in preInstalledPkg.devDependencies, false);

  // 2. DOM environment prefers `jsdom` declared in project's `package.json` even when leftover `happy-dom` exists in `node_modules`
  const domPrefDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-dom-pref-'));
  t.after(() => rm(domPrefDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await mkdir(path.join(domPrefDir, 'node_modules', 'happy-dom'), { recursive: true });
  await mkdir(path.join(domPrefDir, 'node_modules', 'jsdom'), { recursive: true });
  await writeFile(
    path.join(domPrefDir, 'node_modules', 'happy-dom', 'package.json'),
    JSON.stringify({ name: 'happy-dom', main: 'index.js' }),
  );
  await writeFile(path.join(domPrefDir, 'node_modules', 'happy-dom', 'index.js'), 'module.exports = {};\n');
  await writeFile(
    path.join(domPrefDir, 'node_modules', 'jsdom', 'package.json'),
    JSON.stringify({ name: 'jsdom', main: 'index.js' }),
  );
  await writeFile(path.join(domPrefDir, 'node_modules', 'jsdom', 'index.js'), 'module.exports = {};\n');
  await writeFile(
    path.join(domPrefDir, 'package.json'),
    JSON.stringify({ name: 'app-with-jsdom', devDependencies: { jsdom: '^25.0.0' } }),
  );
  assert.equal(
    detectDefaultTestEnvironment([domPrefDir]),
    'jsdom',
    'Expected declared jsdom in package.json to win over leftover happy-dom in node_modules',
  );

  // 3. Production `index.html` critical-CSS inlining (native Rust `inlineCriticalCss` + `bundleGlobalStyle`) + `style.scss` `@use 'global'` (`_global.scss`) + nested `@import`
  const appDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-critical-css-'));
  t.after(() => rm(appDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  await createAngularWorkspaceFixture(appDir);
  await writeFile(
    path.join(appDir, 'src', 'tokens.css'),
    `:root { --surface-bg: #f0f9fc; --brand-primary: #0055aa; }\n`,
  );
  await writeFile(
    path.join(appDir, 'src', '_global.scss'),
    `@import './tokens.css';\nhtml, body { margin: 0; background-color: var(--surface-bg); color: var(--brand-primary); }\n.non-critical-modal { position: fixed; z-index: 9999; }\n`,
  );
  await writeFile(
    path.join(appDir, 'src', 'styles.scss'),
    `@use 'global';\napp-root { display: block; min-height: 100vh; }\n`,
  );

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  const buildOuts = [];
  for await (const out of buildApplication(
    { configuration: 'production' },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'build', configuration: 'production' },
      logger: silentLogger,
    },
  )) {
    buildOuts.push(out);
  }
  assert.equal(buildOuts[0]?.success, true);
  const prodBrowserDir = path.join(appDir, 'dist', 'modern-app', 'browser');
  const prodHtml = await readFile(path.join(prodBrowserDir, 'index.html'), 'utf8');
  assert.match(prodHtml, /<style>.*--surface-bg:#f0f9fc.*<\/style>/s, 'Expected critical CSS from _global.scss + tokens.css inlined into index.html');
  assert.match(prodHtml, /<style>.*app-root\{[^}]*display:block.*<\/style>/s, 'Expected app-root critical rule inlined into index.html');
  assert.doesNotMatch(prodHtml, /\.non-critical-modal/, 'Non-critical modal selector must stay external, not inlined');
  assert.match(prodHtml, /media="print"/, 'Expected async print-media stylesheet preload from native critical CSS inliner');
  assert.match(prodHtml, /<noscript><link rel="stylesheet" href="styles-[A-Za-z0-9_-]+\.css"[^>]*><\/noscript>/);

  // 4. V8 Precise Coverage parity test against `@angular/compiler-cli` on a component with external template, output/click listener, comments, and constructor
  const ngModPath = path.resolve(
    __dirname,
    '../../../benchmarks/node_modules/@angular/compiler-cli/bundles/index.js',
  );
  if (fs.existsSync(ngModPath)) {
    const ng = await import(pathToFileURL(ngModPath).href);
    const covDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-v8-cov-parity-'));
    t.after(() => rm(covDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

    const benchNodeModules = path.resolve(path.dirname(ngModPath), '../../..');
    fs.symlinkSync(
      benchNodeModules,
      path.join(covDir, 'node_modules'),
      process.platform === 'win32' ? 'junction' : 'dir',
    );
    await writeFile(
      path.join(covDir, 'counter.component.html'),
      `<div class="box"><button (click)="increment()">Inc</button><button (click)="reset()">Reset</button></div>\n`,
    );
    const cmpTs = [
      `// Header license comment`,
      `import { Component, EventEmitter, Output } from '@angular/core';`,
      ``,
      `@Component({`,
      `  selector: 'app-counter',`,
      `  standalone: true,`,
      `  templateUrl: './counter.component.html',`,
      `})`,
      `export class CounterComponent {`,
      `  @Output() readonly changed = new EventEmitter<number>();`,
      `  value = 0;`,
      `  constructor() {`,
      `    this.value = 1;`,
      `  }`,
      `  // Method comment`,
      `  increment() {`,
      `    this.value += 1;`,
      `    this.changed.emit(this.value);`,
      `  }`,
      `  reset() {`,
      `    this.value = 0;`,
      `  }`,
      `}`,
      ``,
    ].join('\n');
    const tsFile = path.join(covDir, 'counter.component.ts');
    const tsconfigFile = path.join(covDir, 'tsconfig.json');
    await writeFile(tsFile, cmpTs);
    await writeFile(
      tsconfigFile,
      JSON.stringify(
        {
          compilerOptions: {
            target: 'ES2022',
            module: 'ES2022',
            moduleResolution: 'bundler',
            experimentalDecorators: true,
            useDefineForClassFields: false,
            sourceMap: true,
            outDir: './out-ng',
          },
          files: ['counter.component.ts'],
        },
        null,
        2,
      ),
    );

    const parsed = ng.readConfiguration(tsconfigFile);
    const host = ng.createCompilerHost({ options: parsed.options });
    const ngProg = new ng.NgtscProgram(parsed.rootNames, parsed.options, host);
    ngProg.emit();
    const ngJsPath = path.join(covDir, 'out-ng', 'counter.component.js');
    const ngMap = JSON.parse(await readFile(`${ngJsPath}.map`, 'utf8'));

    const ngrsProg = NgrsProgram.open(tsconfigFile, { sourceMap: true });
    const ngrsEmit = ngrsProg.getEmittedModule(tsFile);
    const ngrsJsPath = path.join(covDir, 'out-ngrs-counter.mjs');
    await writeFile(ngrsJsPath, ngrsEmit.code);
    const ngrsMap = JSON.parse(ngrsEmit.map);

    function decodeTsMappedLinesAndFns(jsCode, rawMap) {
      const CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
      const tsSrcIdx = rawMap.sources.findIndex((s) => s.endsWith('counter.component.ts'));
      let srcIdx = 0;
      let srcLine = 0;
      let srcCol = 0;
      const genLineToTsLines = new Map();
      rawMap.mappings.split(';').forEach((lineStr, genLine0) => {
        if (!lineStr) return;
        let genCol = 0;
        for (const seg of lineStr.split(',')) {
          let i = 0;
          const vals = [];
          while (i < seg.length) {
            let shift = 0;
            let val = 0;
            let cont = true;
            while (cont) {
              const d = CHARS.indexOf(seg[i++]);
              cont = (d & 32) !== 0;
              val += (d & 31) << shift;
              shift += 5;
            }
            vals.push(val & 1 ? -(val >> 1) : val >> 1);
          }
          genCol += vals[0];
          if (vals.length >= 4) {
            srcIdx += vals[1];
            srcLine += vals[2];
            srcCol += vals[3];
            if (srcIdx === tsSrcIdx) {
              if (!genLineToTsLines.has(genLine0)) genLineToTsLines.set(genLine0, new Set());
              genLineToTsLines.get(genLine0).add(srcLine + 1);
            }
          }
        }
      });
      return genLineToTsLines;
    }

    const session = new inspector.Session();
    session.connect();
    await session.post('Profiler.enable');
    await session.post('Profiler.startPreciseCoverage', { callCount: true, detailed: true });

    const ngrsLoaded = await import(pathToFileURL(fs.realpathSync(ngrsJsPath)).href);
    const ngrsInst = new ngrsLoaded.CounterComponent();
    ngrsInst.increment();

    const { result: v8Scripts } = await session.post('Profiler.takePreciseCoverage');
    await session.post('Profiler.stopPreciseCoverage');
    session.disconnect();

    const ngrsV8 = v8Scripts.find((s) => s.url.endsWith('/out-ngrs-counter.mjs'));
    assert.ok(ngrsV8, 'Expected V8 coverage script entry for ngrs module');
    const ngrsGenMap = decodeTsMappedLinesAndFns(ngrsEmit.code, ngrsMap);
    const lineStarts = [0];
    for (let i = 0; i < ngrsEmit.code.length; i++) {
      if (ngrsEmit.code.charCodeAt(i) === 10) lineStarts.push(i + 1);
    }
    const byteToGenLine = (offset) => {
      let lo = 0;
      let hi = lineStarts.length - 1;
      while (lo <= hi) {
        const mid = (lo + hi) >> 1;
        if (lineStarts[mid] <= offset) lo = mid + 1;
        else hi = mid - 1;
      }
      return Math.max(0, hi);
    };

    // Every V8 function whose start maps into `counter.component.ts` MUST be a real user function (never `*_listener`, `*_Factory`, `*_Template`, or `ɵsetClassMetadata`)!
    const tsMappedFunctions = [];
    for (const fnCov of ngrsV8.functions) {
      if (!fnCov.functionName || fnCov.functionName === '<static_initializer>') continue;
      const startGenLine = byteToGenLine(fnCov.ranges[0].startOffset);
      if (ngrsGenMap.has(startGenLine)) {
        tsMappedFunctions.push({ name: fnCov.functionName, count: fnCov.ranges[0].count });
      }
    }
    assert.equal(
      tsMappedFunctions.some((f) => /_Template|_Factory|_listener|ɵ/.test(f.name)),
      false,
      `Compiler-generated functions must not map to .ts: ${JSON.stringify(tsMappedFunctions)}`,
    );
    assert.deepEqual(
      tsMappedFunctions.map((f) => ({ name: f.name, covered: f.count > 0 })),
      [
        { name: 'CounterComponent', covered: true },
        { name: 'increment', covered: true },
        { name: 'reset', covered: false },
      ],
      `Expected exact user functions [CounterComponent, increment, reset] in .ts coverage, got: ${JSON.stringify(tsMappedFunctions)}`,
    );

    // Every `.ts` line mapped in `ngrsMap` must be an executable code line (never decorator/comment/blank/EOF)
    const allTsLines = new Set();
    for (const set of ngrsGenMap.values()) {
      for (const ln of set) allTsLines.add(ln);
    }
    for (const forbiddenLine of [1, 3, 4, 5, 6, 7, 8, 15, 24]) {
      assert.equal(
        allTsLines.has(forbiddenLine),
        false,
        `Decorator/comment/blank/EOF line ${forbiddenLine} must not appear in .ts coverage lines: [${[...allTsLines].join(', ')}]`,
      );
    }

    const ngGenMap = decodeTsMappedLinesAndFns(await readFile(ngJsPath, 'utf8'), ngMap);
    const ngUserBodyLines = [...new Set([...ngGenMap.values()].flatMap((s) => [...s]))]
      .filter((ln) => ln >= 9 && ln <= 23 && ln !== 15)
      .sort((a, b) => a - b);
    const ngrsUserBodyLines = [...allTsLines].filter((ln) => ln >= 9 && ln <= 23).sort((a, b) => a - b);
    assert.deepEqual(
      ngrsUserBodyLines,
      ngUserBodyLines,
      'Class body executable source-map lines must match @angular/compiler-cli 1:1',
    );
  }
});

test('Dev-server & buildApplication serve global styles at /styles.css (zero /@fs/) with @use global.scss (_global.scss) + angular.json assets/style.css', async (t) => {
  const appDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-dev-global-assets-'));
  t.after(() => rm(appDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await createAngularWorkspaceFixture(appDir);
  await mkdir(path.join(appDir, 'public', 'assets', 'images'), { recursive: true });
  await writeFile(path.join(appDir, 'public', 'assets', 'images', 'hero.png'), 'FAKE_PNG_DATA');
  await writeFile(
    path.join(appDir, 'public', 'assets', 'style.css'),
    `:root { --asset-accent: #0a58ca; }\n.asset-hero { background-image: url('./images/hero.png'); color: #00aa55; }\n`,
  );
  await writeFile(
    path.join(appDir, 'src', '_global.scss'),
    `@import 'assets/style.css';\nhtml, body { margin: 0; background-color: #f4f7fb; }\n`,
  );
  await writeFile(
    path.join(appDir, 'src', 'styles.scss'),
    `@use 'global.scss';\napp-root { display: block; }\n`,
  );

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  const ac = new AbortController();
  const serveGen = serveApplication(
    { port: 0, host: '127.0.0.1' },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'serve' },
      logger: silentLogger,
    },
    { signal: ac.signal },
  );

  try {
    const { value: srv } = await serveGen.next();
    assert.equal(srv?.success, true);

    const htmlRes = await fetch(srv.baseUrl);
    assert.equal(htmlRes.status, 200);
    const html = await htmlRes.text();
    assert.doesNotMatch(html, /\/@fs\//, `Dev index.html must not serve styles via Vite /@fs/:\n${html}`);
    assert.match(html, /<link\s+rel="stylesheet"\s+href="styles\.css"\s*>/i);

    // `/styles.css` inlines `_global.scss` + `assets/style.css` and rebases `./images/hero.png` -> `./assets/images/hero.png`
    const stylesRes = await fetch(new URL('styles.css', srv.baseUrl));
    assert.equal(stylesRes.status, 200);
    const stylesText = await stylesRes.text();
    assert.doesNotMatch(stylesText, /@import\b/);
    assert.match(stylesText, /\.asset-hero\s*\{/);
    assert.match(stylesText, /#00aa55/);
    assert.match(stylesText, /\.\/assets\/images\/hero\.png/);

    // Direct asset route `/assets/style.css` and `/assets/images/hero.png` are also served from `angular.json` `assets`
    const assetCssRes = await fetch(new URL('assets/style.css', srv.baseUrl));
    assert.equal(assetCssRes.status, 200);
    assert.match(await assetCssRes.text(), /\.asset-hero/);
    const heroImgRes = await fetch(new URL('assets/images/hero.png', srv.baseUrl));
    assert.equal(heroImgRes.status, 200);
    assert.equal(await heroImgRes.text(), 'FAKE_PNG_DATA');

    // Editing `_global.scss` updates `/styles.css` immediately on next request
    await writeFile(
      path.join(appDir, 'src', '_global.scss'),
      `@import 'assets/style.css';\nhtml, body { margin: 0; background-color: #112233; }\n`,
    );
    const updatedStylesRes = await fetch(new URL(`styles.css?t=${Date.now()}`, srv.baseUrl));
    assert.equal(updatedStylesRes.status, 200);
    assert.match(await updatedStylesRes.text(), /#112233/);
  } finally {
    ac.abort();
    await serveGen.return?.();
  }

  // Production `buildApplication` also bundles `assets/style.css` + `_global.scss` and inlines critical rules
  const buildOuts = [];
  for await (const out of buildApplication(
    { configuration: 'production' },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'build', configuration: 'production' },
      logger: silentLogger,
    },
  )) {
    buildOuts.push(out);
  }
  assert.equal(buildOuts[0]?.success, true);
  const prodHtml = await readFile(path.join(appDir, 'dist', 'modern-app', 'browser', 'index.html'), 'utf8');
  assert.match(prodHtml, /<style>.*--asset-accent:#0a58ca.*<\/style>/s);
  assert.match(prodHtml, /<style>.*background-color:#(?:123|112233).*<\/style>/s);
});

test('Component styles, [style.--*] bindings, and linked Partial-Ivy libraries preserve CSS custom properties without %NS% on Angular <= 21', async (t) => {
  const appDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-css-vars-no-ns-'));
  t.after(() => rm(appDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await createAngularWorkspaceFixture(appDir);

  // Create a Partial-Ivy library in node_modules mirroring `.tcb-website-header-profile`
  const libDir = path.join(appDir, 'node_modules', '@tcb', 'header-profile');
  await mkdir(libDir, { recursive: true });
  await writeFile(
    path.join(libDir, 'package.json'),
    JSON.stringify({
      name: '@tcb/header-profile',
      version: '1.0.0',
      type: 'module',
      module: './index.mjs',
      exports: { '.': { types: './index.d.ts', default: './index.mjs' } },
    }),
  );
  await writeFile(
    path.join(libDir, 'index.d.ts'),
    `import * as i0 from '@angular/core';
export declare class TcbHeaderProfileComponent {
  accent: string;
  static ɵfac: i0.ɵɵFactoryDeclaration<TcbHeaderProfileComponent, never>;
  static ɵcmp: i0.ɵɵComponentDeclaration<TcbHeaderProfileComponent, "tcb-website-header-profile", never, {}, {}, never, never, true, never>;
}
`,
  );
  await writeFile(
    path.join(libDir, 'index.mjs'),
    `import * as i0 from '@angular/core';
export class TcbHeaderProfileComponent {
  constructor() { this.accent = '#1a1a1a'; }
}
TcbHeaderProfileComponent.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.2.0", ngImport: i0, type: TcbHeaderProfileComponent, deps: [], target: i0.ɵɵFactoryTarget.Component });
TcbHeaderProfileComponent.ɵcmp = i0.ɵɵngDeclareComponent({
  minVersion: "14.0.0",
  version: "19.2.0",
  type: TcbHeaderProfileComponent,
  isStandalone: true,
  selector: "tcb-website-header-profile",
  host: { properties: { "style.--tcb-host-radius": "'8px'" } },
  ngImport: i0,
  template: '<div class="tcb-website-header-profile" [style.--tcb-accent]="accent">Profile</div>',
  isInline: true,
  styles: [".tcb-website-header-profile{gap:var(--comp-website-header-size-gap-horizontal-1, 8px);color:var(--comp-website-header-color-icon-primary)}"]
});
`,
  );

  // App component also uses CSS custom properties in styles, template `[style.--*]`, and `host`
  await writeFile(
    path.join(appDir, 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import { TcbHeaderProfileComponent } from '@tcb/header-profile';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [TcbHeaderProfileComponent],
  host: { '[style.--app-shell-gap]': 'shellGap' },
  template: '<div class="shell" [style.--app-accent]="accent"><tcb-website-header-profile /></div>',
  styles: ['.shell { padding: 0 var(--comp-shell-padding-x, 12px); background: var(--alias-color-bg-neutral, #fff); }'],
})
export class AppComponent {
  shellGap = '16px';
  env = 'test';
  accent = '#0055ff';
}
`,
  );

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  const buildOuts = [];
  for await (const out of buildApplication(
    { configuration: 'production' },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'build', configuration: 'production' },
      logger: silentLogger,
    },
  )) {
    buildOuts.push(out);
  }
  assert.equal(buildOuts[0]?.success, true);

  const outBrowserDir = path.join(appDir, 'dist', 'modern-app', 'browser');
  const jsFiles = (await readdir(outBrowserDir)).filter((f) => f.endsWith('.js'));
  assert.ok(jsFiles.length > 0, 'Expected emitted JS bundles');
  const combinedJs = (
    await Promise.all(jsFiles.map((f) => readFile(path.join(outBrowserDir, f), 'utf8')))
  ).join('\n');

  assert.doesNotMatch(
    combinedJs,
    /%NS%/,
    'Emitted JS bundles must not contain %NS% CSS variable placeholders on Angular <= 21',
  );
  assert.match(combinedJs, /--comp-website-header-size-gap-horizontal-1/);
  assert.match(combinedJs, /--comp-website-header-color-icon-primary/);
  assert.match(combinedJs, /--tcb-accent/);
  assert.match(combinedJs, /--tcb-host-radius/);
  assert.match(combinedJs, /--comp-shell-padding-x/);
  assert.match(combinedJs, /--app-accent/);
  assert.match(combinedJs, /--app-shell-gap/);
});

test('Dev-server bundles eager app TS into /@ngrs/entry.js, splits lazy routes into /@ngrs/chunk-*.js, supports prebundle.include, and pre-bundles folder-linked CJS packages ("packages/ckeditor")', async (t) => {
  const appDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-dev-bundled-'));
  t.after(() => rm(appDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  await createAngularWorkspaceFixture(appDir);

  // 1. Create a local folder-linked CJS package (`"custom-ckeditor": "packages/ckeditor"`)
  //    symlinked from `node_modules/custom-ckeditor` -> `packages/ckeditor` (whose realpath is
  //    outside `node_modules/`, previously bypassing Vite CJS-to-ESM pre-bundling & `fs.allow`).
  const ckPkgDir = path.join(appDir, 'packages', 'ckeditor');
  await mkdir(ckPkgDir, { recursive: true });
  await writeFile(
    path.join(ckPkgDir, 'package.json'),
    JSON.stringify({
      name: 'custom-ckeditor',
      version: '41.0.0',
      main: './index.js',
      types: './index.d.ts',
    }),
  );
  await writeFile(
    path.join(ckPkgDir, 'index.d.ts'),
    `export default class ClassicEditor {\n  static readonly editorBrand: string;\n}\n`,
  );
  await writeFile(
    path.join(ckPkgDir, 'index.js'),
    `'use strict';\nclass ClassicEditor {}\nClassicEditor.editorBrand = 'CKEditorFolderLinked';\nmodule.exports = ClassicEditor;\n`,
  );
  await fs.promises.symlink(
    ckPkgDir,
    path.join(appDir, 'node_modules', 'custom-ckeditor'),
    'dir',
  );

  await writeFile(
    path.join(appDir, 'package.json'),
    JSON.stringify({
      name: 'modern-app-workspace',
      private: true,
      dependencies: {
        '@angular/core': '21.0.0',
        'my-ng-lib': '2.0.0',
        'custom-ckeditor': 'packages/ckeditor',
        'zone.js': '0.15.0',
      },
    }),
  );

  // 2. Add a lazy-loaded component (`import('./lazy-admin.component')`) alongside eager `FeatureListComponent`
  await writeFile(
    path.join(appDir, 'src', 'app', 'lazy-admin.component.ts'),
    `import { Component } from '@angular/core';\n@Component({\n  selector: 'app-lazy-admin',\n  standalone: true,\n  template: '<section class="lazy-admin">Lazy Admin Panel Ready</section>',\n})\nexport class LazyAdminComponent {}\n`,
  );
  await writeFile(
    path.join(appDir, 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import ClassicEditor from 'custom-ckeditor';
import { LibBannerComponent, LibTooltipDirective } from 'my-ng-lib';
import { envName } from '../environments/environment';
import { FeatureListComponent } from './feature-list.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [FeatureListComponent, LibBannerComponent, LibTooltipDirective],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env = envName + ':' + ClassicEditor.editorBrand;
  loadAdmin = () => import('./lazy-admin.component');
}
`,
  );

  const silentLogger = { info() {}, warn() {}, error() {}, debug() {} };
  for await (const srv of serveApplication(
    {
      port: 0,
      watch: true,
      prebundle: { include: ['my-ng-lib'] },
      colors: false,
    },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'serve', configuration: 'development' },
      logger: silentLogger,
    },
  )) {
    assert.equal(srv.success, true);

    // 3. `index.html` injects `/@ngrs/polyfills.js` before `/@ngrs/entry.js`
    const htmlRes = await fetch(srv.baseUrl);
    assert.equal(htmlRes.status, 200);
    const htmlText = await htmlRes.text();
    const polyIdx = htmlText.indexOf('/@ngrs/polyfills.js');
    const entryIdx = htmlText.indexOf('/@ngrs/entry.js');
    assert.ok(polyIdx !== -1 && entryIdx !== -1 && polyIdx < entryIdx, htmlText);

    // 4. `/@ngrs/entry.js` bundles all eager app TS (`AppComponent` + `FeatureListComponent` + `environment.ts`)
    //    with ZERO `/src/**/*.ts` module requests, while splitting `LazyAdminComponent` into `/@ngrs/chunk-*.js`!
    const entryRes = await fetch(`${srv.baseUrl}@ngrs/entry.js`);
    assert.equal(entryRes.status, 200);
    const entryJs = await entryRes.text();
    assert.match(entryJs, /app-root/, 'Expected AppComponent bundled inside /@ngrs/entry.js');
    assert.match(
      entryJs,
      /app-feature-list/,
      'Expected eager FeatureListComponent bundled inside /@ngrs/entry.js',
    );
    assert.doesNotMatch(
      entryJs,
      /Lazy Admin Panel Ready/,
      'LazyAdminComponent must remain code-split out of /@ngrs/entry.js',
    );
    assert.doesNotMatch(
      entryJs,
      /from\s+["']\/src\//,
      'Bundled /@ngrs/entry.js must not emit individual /src/*.ts imports',
    );
    assert.doesNotMatch(
      entryJs,
      /sourceMappingURL=data:application\/json/,
      'Bundled /@ngrs/entry.js must serve external .js.map rather than base64-inlining megabytes of sourcemaps',
    );
    assert.match(entryJs, /\/\/# sourceMappingURL=entry\.js\.map/);
    const entryMapRes = await fetch(`${srv.baseUrl}@ngrs/entry.js.map`);
    assert.equal(entryMapRes.status, 200);
    const entryMapJson = await entryMapRes.json();
    assert.equal(entryMapJson.version, 3);
    assert.ok(
      entryMapJson.sources.some((s) => s.endsWith('app.component.ts')),
      `Expected app.component.ts in external entry.js.map sources: ${JSON.stringify(entryMapJson.sources)}`,
    );

    const chunkMatch = entryJs.match(/import\(\s*["']([^"']*\/@ngrs\/chunk-[^"']+\.js)["']\s*\)/);
    assert.ok(chunkMatch, `Expected dynamic /@ngrs/chunk-*.js import in entry.js:\n${entryJs}`);
    const chunkRes = await fetch(new URL(chunkMatch[1], srv.baseUrl).href);
    assert.equal(chunkRes.status, 200);
    const chunkJs = await chunkRes.text();
    assert.match(chunkJs, /Lazy Admin Panel Ready/);

    // 5. Folder-linked CJS package `custom-ckeditor` (`packages/ckeditor`) is pre-bundled into ESM `.../deps/custom-ckeditor.js`!
    const ckImportMatch = entryJs.match(/from\s+["']([^"']*custom-ckeditor[^"']*)["']/);
    assert.ok(ckImportMatch, `Expected custom-ckeditor import in entry.js:\n${entryJs}`);
    assert.match(
      ckImportMatch[1],
      /\/deps\/custom-ckeditor\.js\?v=/,
      `Expected custom-ckeditor to be rewritten to pre-bundled deps/, got: ${ckImportMatch[1]}`,
    );
    const ckDepRes = await fetch(new URL(ckImportMatch[1], srv.baseUrl).href);
    assert.equal(ckDepRes.status, 200);
    const ckDepJs = await ckDepRes.text();
    assert.match(ckDepJs, /CKEditorFolderLinked/);
    assert.match(ckDepJs, /export\s+default/);

    // 6. Live `.html` edit triggers `angular:component-update` without `full-reload`, and lazy-updates `/@ngrs/entry.js`!
    const hmrEvents = [];
    const origSend = srv.server.ws.send.bind(srv.server.ws);
    srv.server.ws.send = (...args) => {
      hmrEvents.push(args[0]);
      return origSend(...args);
    };
    if (srv.server.environments?.client?.hot) {
      const origHot = srv.server.environments.client.hot.send.bind(
        srv.server.environments.client.hot,
      );
      srv.server.environments.client.hot.send = (...args) => {
        hmrEvents.push(args[0]);
        return origHot(...args);
      };
    }

    await writeFile(
      path.join(appDir, 'src', 'app', 'app.component.html'),
      `<main libTooltip>Bundled HMR Updated: {{ env }}</main><lib-banner></lib-banner><app-feature-list></app-feature-list>\n`,
    );

    const deadline = Date.now() + 5000;
    let compUpd = null;
    while (Date.now() < deadline) {
      compUpd = hmrEvents.find(
        (e) => e?.type === 'custom' && e?.event === 'angular:component-update',
      );
      if (compUpd) break;
      await new Promise((r) => setTimeout(r, 30));
    }
    assert.ok(compUpd, `Expected angular:component-update HMR event, got: ${JSON.stringify(hmrEvents)}`);
    assert.equal(
      hmrEvents.filter((e) => e?.type === 'full-reload').length,
      0,
      'Template HMR must not trigger full-reload',
    );

    // Fetch HMR update relative to `/@ngrs/entry.js` (`/@ngrs/@ng/component?c=...`)
    const hmrFetchRes = await fetch(
      `${srv.baseUrl}@ngrs/@ng/component?c=${compUpd.data.id}&t=${compUpd.data.timestamp}`,
    );
    assert.equal(hmrFetchRes.status, 200);
    assert.match(await hmrFetchRes.text(), /Bundled HMR Updated:/);

    // Subsequent browser reload of `/@ngrs/entry.js` lazily rebuilds the bundle with the updated template
    const entryResAfterHmr = await fetch(`${srv.baseUrl}@ngrs/entry.js`);
    assert.equal(entryResAfterHmr.status, 200);
    assert.match(await entryResAfterHmr.text(), /Bundled HMR Updated:/);

    break;
  }

  // 7. Verify `typeCheck: false` skips semantic/.ngtypecheck.ts checking cleanly for maximum dev speed & lowest RAM
  await writeFile(
    path.join(appDir, 'src', 'app', 'app.component.ts'),
    `import { Component } from '@angular/core';
import ClassicEditor from 'custom-ckeditor';
import { LibBannerComponent, LibTooltipDirective } from 'my-ng-lib';
import { envName } from '../environments/environment';
import { FeatureListComponent } from './feature-list.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [FeatureListComponent, LibBannerComponent, LibTooltipDirective],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  env: string = 12345 as unknown as string;
  semanticErr: string = 99999;
  brand = envName + ':' + ClassicEditor.editorBrand;
}
`,
  );
  for await (const srv of serveApplication(
    {
      port: 0,
      watch: false,
      prebundle: false,
      typeCheck: false,
      colors: false,
    },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'serve', configuration: 'development' },
      logger: silentLogger,
    },
  )) {
    assert.equal(srv.success, true, 'typeCheck:false must succeed despite TS2322 semantic error');
    const res = await fetch(`${srv.baseUrl}@ngrs/entry.js`);
    assert.equal(res.status, 200);
    assert.match(await res.text(), /99999/);
    break;
  }

  // 8. Verify relative font `url('../assets/font/...')` inside `src/styles/style.scss` is rewritten
  //    to `/@ngrs/media/...` and served 200 OK in dev-server even when not listed in `angular.json` `assets`.
  const fontBytes = Buffer.from('wOF2-mock-font-payload-123456');
  await mkdir(path.join(appDir, 'src', 'assets', 'font'), { recursive: true });
  await mkdir(path.join(appDir, 'src', 'styles'), { recursive: true });
  await writeFile(path.join(appDir, 'src', 'assets', 'font', 'brand.woff2'), fontBytes);
  await writeFile(
    path.join(appDir, 'src', 'styles', 'style.scss'),
    `@font-face {
  font-family: 'BrandFont';
  src: url('../assets/font/brand.woff2?v=2#iefix') format('woff2');
}
body { font-family: 'BrandFont', sans-serif; }
`,
  );
  const ngJsonPath = path.join(appDir, 'angular.json');
  const ngJson = JSON.parse(await readFile(ngJsonPath, 'utf8'));
  ngJson.projects['modern-app'].architect.build.options.styles = ['src/styles/style.scss'];
  ngJson.projects['modern-app'].architect.build.options.assets = [];
  await writeFile(ngJsonPath, JSON.stringify(ngJson, null, 2));

  for await (const srv of serveApplication(
    {
      port: 0,
      watch: false,
      prebundle: false,
      typeCheck: false,
      colors: false,
    },
    {
      workspaceRoot: appDir,
      target: { project: 'modern-app', target: 'serve', configuration: 'development' },
      logger: silentLogger,
    },
  )) {
    assert.equal(srv.success, true);
    const cssRes = await fetch(`${srv.baseUrl}styles.css`);
    assert.equal(cssRes.status, 200);
    const cssText = await cssRes.text();
    const m = cssText.match(/url\(["'](\/@ngrs\/media\/[^"'?#]+)(\?v=2#iefix)?["']\)/);
    assert.ok(m, `Expected /@ngrs/media/ rewritten font URL in styles.css, got:\n${cssText}`);
    assert.equal(m[2], '?v=2#iefix', 'Expected query & hash suffix to be preserved');
    const fontRes = await fetch(`${srv.baseUrl}${m[1].replace(/^\/+/, '')}`);
    assert.equal(fontRes.status, 200);
    assert.equal(fontRes.headers.get('content-type'), 'font/woff2');
    assert.deepEqual(Buffer.from(await fontRes.arrayBuffer()), fontBytes);
    break;
  }
});
