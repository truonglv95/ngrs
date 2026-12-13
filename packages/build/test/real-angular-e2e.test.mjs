import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fsSync from 'node:fs';
import fs from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
const BENCH_NODE_MODULES = path.join(REPO_ROOT, 'benchmarks', 'node_modules');

function hasRealAngularDeps() {
  return (
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'core')) &&
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'platform-browser')) &&
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'router'))
  );
}

function hasRealAngularSsrDeps() {
  return (
    hasRealAngularDeps() &&
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'platform-server')) &&
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'ssr'))
  );
}

function hasRealAngularMaterialDeps() {
  return (
    hasRealAngularDeps() &&
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'material')) &&
    fsSync.existsSync(path.join(BENCH_NODE_MODULES, '@angular', 'cdk'))
  );
}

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

async function symlinkNodeModules(targetDir) {
  await fs.symlink(
    BENCH_NODE_MODULES,
    path.join(targetDir, 'node_modules'),
    process.platform === 'win32' ? 'junction' : 'dir',
  );
}

test('Real Angular 21 app: buildApplication + serveApplication HTTP E2E with @angular/router, @if/@for, Signal inputs & SCSS', async (t) => {
  if (!hasRealAngularDeps()) {
    t.skip('benchmarks/node_modules/@angular/* not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-real-ng-e2e-'));
  try {
    await symlinkNodeModules(tmpDir);
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><head><title>RealNgE2E</title></head><body><app-root></app-root></body></html>',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/styles.scss'),
      '$brand: #005fcc; body { color: $brand; }\n',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/badge.component.ts'),
      `import { Component, input } from '@angular/core';
@Component({
  selector: 'app-badge',
  standalone: true,
  template: '<span class="badge">{{ label() }}</span>',
  styles: ['.badge { font-weight: 700; }'],
})
export class BadgeComponent {
  readonly label = input.required<string>();
}
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.ts'),
      `import { Component } from '@angular/core';
import { BadgeComponent } from './badge.component';
@Component({
  selector: 'app-root',
  standalone: true,
  imports: [BadgeComponent],
  template: \`
    <main>
      @if (items.length > 0) {
        @for (item of items; track item) {
          <app-badge [label]="item" />
        }
      }
    </main>
  \`,
})
export class AppComponent {
  items = ['alpha', 'beta'];
}
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { bootstrapApplication } from '@angular/platform-browser';
import { provideRouter } from '@angular/router';
import { AppComponent } from './app/app.component';
bootstrapApplication(AppComponent, { providers: [provideRouter([])] }).catch(console.error);
`,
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
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  styles: ['src/styles.scss'],
                  polyfills: [],
                },
              },
              serve: {
                builder: '@ngrs/build:dev-server',
                options: { buildTarget: 'app:build' },
              },
            },
          },
        },
      }),
    );

    const { buildApplication, serveApplication } = await import('../../build/src/index.mjs');

    // 1. Production build
    const buildRes = (
      await buildApplication({ workspaceRoot: tmpDir, project: 'app', optimization: false }).next()
    ).value;
    assert.equal(buildRes?.success, true, `buildApplication failed: ${JSON.stringify(buildRes)}`);

    const browserDir = path.join(tmpDir, 'dist/app/browser');
    const outFiles = await fs.readdir(browserDir);
    assert.ok(outFiles.some((f) => f === 'index.html'), 'index.html emitted');
    assert.ok(outFiles.some((f) => f.endsWith('.js')), 'JS bundle emitted');
    assert.ok(outFiles.some((f) => f.endsWith('.css')), 'CSS bundle emitted');

    const cssFile = outFiles.find((f) => f.endsWith('.css'));
    const cssText = await fs.readFile(path.join(browserDir, cssFile), 'utf8');
    assert.match(cssText, /#005fcc|0,\s*95,\s*204/, 'SCSS variable compiled into CSS');

    // 2. Live dev-server HTTP check
    const serveGen = serveApplication({
      workspaceRoot: tmpDir,
      project: 'app',
      port: 0,
      hmr: true,
    });
    const first = await serveGen.next();
    assert.equal(first.value?.success, true, 'serveApplication started');
    const baseUrl = `http://localhost:${first.value.port}`;
    try {
      const htmlRes = await fetch(`${baseUrl}/`);
      assert.equal(htmlRes.status, 200);
      const html = await htmlRes.text();
      assert.ok(html.includes('<app-root></app-root>'), 'served SPA index.html');

      const entryRes = await fetch(`${baseUrl}/@ngrs/entry.js`);
      assert.equal(entryRes.status, 200);
      const entryJs = await entryRes.text();
      assert.ok(entryJs.includes('AppComponent') || entryJs.includes('ɵcmp'), 'served compiled entry JS');
    } finally {
      await serveGen.return();
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Real Angular 21 @ngrs/bun unit-test: flushes pending JIT NgModule scopes across sequential isolate:false specs (angular-cli #72266)', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin || !hasRealAngularDeps()) {
    t.skip('Bun binary or benchmarks/node_modules/@angular/* not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-real-ng-jit-scope-'));
  try {
    await symlinkNodeModules(tmpDir);
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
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
      path.join(tmpDir, 'src/app/shared.module.ts'),
      `import { Component, NgModule } from '@angular/core';

@Component({
  selector: 'app-child-tag',
  standalone: false,
  template: '<span class="child-ok">CHILD-OK</span>',
})
export class ChildTagComponent {}

@Component({
  selector: 'app-host-tag',
  standalone: false,
  template: '<app-child-tag />',
})
export class HostTagComponent {}

@NgModule({
  declarations: [ChildTagComponent, HostTagComponent],
  exports: [ChildTagComponent, HostTagComponent],
})
export class SharedUiModule {}
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/a-first.spec.ts'),
      `import { Component } from '@angular/core';
import { TestBed } from '@angular/core/testing';

@Component({ selector: 'app-smoke', standalone: true, template: '<i>1</i>' })
class SmokeCmp {}

describe('First spec triggers initial TestBed usage', () => {
  it('mounts standalone component', () => {
    const f = TestBed.createComponent(SmokeCmp);
    f.detectChanges();
    expect(f.nativeElement.textContent).toContain('1');
  });
});
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/b-ngmodule.spec.ts'),
      `import { TestBed } from '@angular/core/testing';
import { SharedUiModule, HostTagComponent } from './shared.module';

describe('Second spec imports @NgModule sequentially under isolate:false', () => {
  it('resolves ChildTagComponent declared in SharedUiModule without NG0304', async () => {
    await TestBed.configureTestingModule({
      imports: [SharedUiModule],
    }).compileComponents();
    const f = TestBed.createComponent(HostTagComponent);
    f.detectChanges();
    expect(f.nativeElement.textContent).toContain('CHILD-OK');
  });
});
`,
    );

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const res = (
        await executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false }).next()
      ).value;
      assert.equal(res?.success, true, 'Sequential NgModule spec must pass under isolate:false');
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Real Angular 21 Module Federation: builds Remote & serves remoteEntry.json over HTTP', async (t) => {
  if (!hasRealAngularDeps()) {
    t.skip('benchmarks/node_modules/@angular/* not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-real-mf-http-'));
  try {
    await symlinkNodeModules(tmpDir);
    await fs.mkdir(path.join(tmpDir, 'projects/mfe-remote/src'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'projects/mfe-remote/tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'projects/mfe-remote/src/index.html'),
      '<!doctype html><html><body><mf-widget></mf-widget></body></html>',
    );
    await fs.writeFile(
      path.join(tmpDir, 'projects/mfe-remote/src/widget.component.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'mf-widget',
  standalone: true,
  template: '<div class="mf-widget">MF-REMOTE-OK</div>',
})
export class WidgetComponent {}
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'projects/mfe-remote/src/main.ts'),
      `import { bootstrapApplication } from '@angular/platform-browser';
import { WidgetComponent } from './widget.component';
bootstrapApplication(WidgetComponent).catch(console.error);
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'projects/mfe-remote/federation.config.cjs'),
      `module.exports = {
  name: 'mfeRemote',
  exposes: {
    './Widget': './src/widget.component.ts',
  },
  shared: {
    '@angular/core': { singleton: true, strictVersion: false },
  },
};
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'angular.json'),
      JSON.stringify({
        version: 1,
        defaultProject: 'mfe-remote',
        projects: {
          'mfe-remote': {
            root: 'projects/mfe-remote',
            sourceRoot: 'projects/mfe-remote/src',
            projectType: 'application',
            architect: {
              build: {
                builder: '@ngrs/module-federation:build',
                options: {
                  outputPath: 'dist/remote',
                  index: 'projects/mfe-remote/src/index.html',
                  browser: 'projects/mfe-remote/src/main.ts',
                  tsConfig: 'projects/mfe-remote/tsconfig.app.json',
                  federationConfig: 'projects/mfe-remote/federation.config.cjs',
                  polyfills: [],
                },
              },
            },
          },
        },
      }),
    );

    const { buildFederation } = await import('../../module-federation/src/index.mjs');
    const buildResult = await buildFederation({
      workspaceRoot: tmpDir,
      project: 'mfe-remote',
      progress: false,
    });
    assert.equal(buildResult?.success, true, 'buildFederation failed');
    assert.ok(buildResult?.remoteEntry, 'remoteEntry manifest returned');

    const remoteOutDir = path.join(tmpDir, 'dist/remote/browser');
    const server = http.createServer(async (req, res) => {
      const reqPath = (req.url || '/').split('?')[0].replace(/^\/+/, '');
      const full = path.join(remoteOutDir, reqPath);
      if (!full.startsWith(remoteOutDir) || !fsSync.existsSync(full)) {
        res.writeHead(404);
        res.end('Not Found');
        return;
      }
      const ctype = full.endsWith('.json') ? 'application/json' : 'application/javascript; charset=utf-8';
      res.writeHead(200, { 'Content-Type': ctype });
      res.end(await fs.readFile(full, 'utf8'));
    });

    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    const { port } = server.address();
    try {
      const remoteEntryRes = await fetch(`http://127.0.0.1:${port}/remoteEntry.json`);
      assert.equal(remoteEntryRes.status, 200);
      const manifest = await remoteEntryRes.json();
      assert.equal(manifest.name, 'mfeRemote');
      assert.ok(
        manifest.exposes?.some((e) => e.key === './Widget'),
        'remoteEntry.json exposes ./Widget',
      );
    } finally {
      await new Promise((resolve) => server.close(resolve));
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Real Angular 21 SSR + Hydration: builds server + browser bundles and renders HTML over Node HTTP', async (t) => {
  if (!hasRealAngularSsrDeps()) {
    t.skip('benchmarks/node_modules/@angular/{platform-server,ssr} not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-real-ssr-e2e-'));
  try {
    await symlinkNodeModules(tmpDir);
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><head><title>RealSsrE2E</title></head><body><app-root></app-root></body></html>',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.ts'),
      `import { Component, signal } from '@angular/core';
@Component({
  selector: 'app-root',
  standalone: true,
  template: '<section data-ssr="1"><h1>{{ title() }}</h1></section>',
})
export class AppComponent {
  readonly title = signal('SSR-HYDRATE-OK');
}
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication, provideClientHydration } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';
bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection(), provideClientHydration()],
}).catch(console.error);
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.server.ts'),
      `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication, BootstrapContext } from '@angular/platform-browser';
import { provideServerRendering, withRoutes, RenderMode } from '@angular/ssr';
import { AppComponent } from './app/app.component';

export default function bootstrap(context: BootstrapContext) {
  return bootstrapApplication(
    AppComponent,
    {
      providers: [
        provideZonelessChangeDetection(),
        provideServerRendering(withRoutes([{ path: '**', renderMode: RenderMode.Server }])),
      ],
    },
    context,
  );
}
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/server.ts'),
      `import { AngularAppEngine } from '@angular/ssr';
export const angularAppEngine = new AngularAppEngine();
export async function renderUrl(url: string): Promise<Response | null> {
  return angularAppEngine.handle(new Request(url));
}
`,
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
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  outputMode: 'server',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  server: 'src/main.server.ts',
                  ssr: { entry: 'src/server.ts' },
                  security: { allowedHosts: ['127.0.0.1', 'localhost'] },
                  tsConfig: 'tsconfig.app.json',
                  polyfills: [],
                },
              },
            },
          },
        },
      }),
    );

    const { buildApplication } = await import('../../build/src/index.mjs');
    const buildRes = (
      await buildApplication({ workspaceRoot: tmpDir, project: 'app', optimization: false }).next()
    ).value;
    assert.equal(buildRes?.success, true, `SSR buildApplication failed: ${JSON.stringify(buildRes)}`);

    const serverEntryPath = path.join(tmpDir, 'dist/app/server/server.mjs');
    assert.equal(fsSync.existsSync(serverEntryPath), true, 'dist/app/server/server.mjs emitted');

    const { pathToFileURL } = await import('node:url');
    const serverMod = await import(pathToFileURL(serverEntryPath).href);
    assert.equal(typeof serverMod.renderUrl, 'function', 'server.mjs exports renderUrl');

    const httpServer = http.createServer(async (req, res) => {
      try {
        const ssrRes = await serverMod.renderUrl(`http://127.0.0.1${req.url || '/'}`);
        if (!ssrRes) {
          res.writeHead(404);
          res.end('Not Found');
          return;
        }
        res.writeHead(ssrRes.status, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(await ssrRes.text());
      } catch (err) {
        res.writeHead(500);
        res.end(String(err));
      }
    });

    await new Promise((resolve) => httpServer.listen(0, '127.0.0.1', resolve));
    const { port } = httpServer.address();
    try {
      const resp = await fetch(`http://127.0.0.1:${port}/`);
      const html = await resp.text();
      assert.equal(resp.status, 200, `SSR returned ${resp.status}: ${html}`);
      assert.ok(html.includes('SSR-HYDRATE-OK'), 'SSR HTML contains rendered component text');
      assert.ok(html.includes('ng-server-context="ssr"'), 'SSR HTML includes Angular SSR context');
    } finally {
      await new Promise((resolve) => httpServer.close(resolve));
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Real Angular 21 Material + i18n/$localize: buildApplication compiles @angular/material components, SCSS theme, i18n & $localize', async (t) => {
  if (!hasRealAngularMaterialDeps()) {
    t.skip('benchmarks/node_modules/@angular/material not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-real-ng-material-'));
  try {
    await symlinkNodeModules(tmpDir);
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
        },
        include: ['src/**/*.ts'],
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/index.html'),
      '<!doctype html><html><head><title>MaterialE2E</title></head><body><app-root></app-root></body></html>',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/styles.scss'),
      `@use '@angular/material' as mat;
html {
  @include mat.theme((
    color: mat.$azure-palette,
    density: 0,
  ));
}
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/app.component.ts'),
      `import { Component } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatCardModule } from '@angular/material/card';

declare const $localize: (strings: TemplateStringsArray, ...values: unknown[]) => string;

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [MatButtonModule, MatCardModule],
  template: \`
    <mat-card>
      <mat-card-title i18n="@@heroTitle">Material Card Title</mat-card-title>
      <mat-card-actions>
        <button mat-raised-button type="button">{{ cta }}</button>
      </mat-card-actions>
    </mat-card>
  \`,
})
export class AppComponent {
  readonly cta = typeof $localize === 'function' ? $localize\`:@@ctaLabel:Launch\` : 'Launch';
}
`,
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/main.ts'),
      `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';
bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
`,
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
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.app.json',
                  polyfills: [],
                  styles: ['src/styles.scss'],
                  stylePreprocessorOptions: {
                    includePaths: [path.join(BENCH_NODE_MODULES)],
                  },
                },
              },
            },
          },
        },
      }),
    );

    const { buildApplication } = await import('../../build/src/index.mjs');
    const buildRes = (
      await buildApplication({ workspaceRoot: tmpDir, project: 'app', optimization: false }).next()
    ).value;
    assert.equal(buildRes?.success, true, `Material buildApplication failed: ${JSON.stringify(buildRes)}`);

    const browserDir = path.join(tmpDir, 'dist/app/browser');
    const files = await fs.readdir(browserDir);
    const mainJs = files.find((f) => /^main.*\.js$/.test(f));
    const stylesCss = files.find((f) => /^styles.*\.css$/.test(f));
    assert.ok(mainJs, `Expected main*.js in ${files.join(', ')}`);
    assert.ok(stylesCss, `Expected styles*.css in ${files.join(', ')}`);

    const jsContent = await fs.readFile(path.join(browserDir, mainJs), 'utf8');
    assert.ok(jsContent.includes('Material Card Title'), 'Bundle includes i18n template text');
    assert.ok(jsContent.includes('Launch'), 'Bundle includes $localize fallback/source text');
    const cssContent = await fs.readFile(path.join(browserDir, stylesCss), 'utf8');
    assert.ok(cssContent.includes('--mat-'), 'Compiled Material theme CSS variables');
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('Real Angular 21 @ngrs/bun unit-test: mounts @angular/material + @angular/cdk components (Dialog, Overlay, Menu, Checkbox, FormField/Input, LiveAnnouncer)', async (t) => {
  const bunBin = resolveBunBinary();
  if (!bunBin || !hasRealAngularMaterialDeps()) {
    t.skip('Bun binary or benchmarks/node_modules/@angular/material not installed');
    return;
  }

  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-material-cdk-'));
  try {
    await symlinkNodeModules(tmpDir);
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.spec.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
          skipLibCheck: true,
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
                  setupFiles: ['src/test-setup.ts'],
                },
              },
            },
          },
        },
      }),
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/test-setup.ts'),
      `import { NgModule, provideZonelessChangeDetection } from '@angular/core';
import { getTestBed } from '@angular/core/testing';
import { BrowserTestingModule, platformBrowserTesting } from '@angular/platform-browser/testing';

@NgModule({
  providers: [provideZonelessChangeDetection()],
})
class ZonelessSetupModule {}

getTestBed().initTestEnvironment(
  [BrowserTestingModule, ZonelessSetupModule],
  platformBrowserTesting(),
);
`,
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/material-cdk.spec.ts'),
      `import { describe, expect, it, afterEach } from 'vitest';
import { Component, inject } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { FormControl, ReactiveFormsModule, Validators } from '@angular/forms';
import { OverlayContainer } from '@angular/cdk/overlay';
import { LiveAnnouncer } from '@angular/cdk/a11y';
import { MatButtonModule } from '@angular/material/button';
import { MatCardModule } from '@angular/material/card';
import { MatCheckboxModule } from '@angular/material/checkbox';
import { MATERIAL_ANIMATIONS } from '@angular/material/core';
import { MAT_DIALOG_DATA, MatDialog, MatDialogModule, MatDialogRef } from '@angular/material/dialog';
import { MatFormFieldModule } from '@angular/material/form-field';
import { MatInputModule } from '@angular/material/input';
import { MatMenuModule } from '@angular/material/menu';

@Component({
  standalone: true,
  imports: [MatDialogModule, MatButtonModule],
  template: '<h2 mat-dialog-title>Dialog {{ data.title }}</h2><button mat-button (click)="ref.close(true)">Close</button>',
})
class ConfirmDialogComponent {
  readonly data = inject<{ title: string }>(MAT_DIALOG_DATA);
  readonly ref = inject(MatDialogRef<ConfirmDialogComponent>);
}

@Component({
  standalone: true,
  imports: [
    ReactiveFormsModule,
    MatButtonModule,
    MatCardModule,
    MatCheckboxModule,
    MatDialogModule,
    MatFormFieldModule,
    MatInputModule,
    MatMenuModule,
  ],
  template: \`
    <mat-card>
      <mat-card-title>Material CDK Form</mat-card-title>
      <mat-card-content>
        <mat-form-field>
          <mat-label>Project</mat-label>
          <input matInput [formControl]="nameCtrl" />
        </mat-form-field>
        <mat-checkbox [checked]="accepted" (change)="accepted = $event.checked">Accept</mat-checkbox>
        <button mat-raised-button type="button" (click)="openDialog()">Open</button>
        <button mat-button [matMenuTriggerFor]="menu">Menu</button>
        <mat-menu #menu="matMenu">
          <button mat-menu-item>Item 1</button>
        </mat-menu>
      </mat-card-content>
    </mat-card>
  \`,
})
class MaterialHostComponent {
  readonly dialog = inject(MatDialog);
  readonly nameCtrl = new FormControl('ngrs', { nonNullable: true, validators: [Validators.required] });
  accepted = false;
  lastResult: unknown;

  openDialog() {
    const ref = this.dialog.open(ConfirmDialogComponent, { data: { title: this.nameCtrl.value } });
    ref.afterClosed().subscribe((r) => (this.lastResult = r));
  }
}

describe('@angular/material + @angular/cdk with @ngrs/bun', () => {
  afterEach(() => {
    TestBed.inject(OverlayContainer).ngOnDestroy();
  });

  it('mounts MatCard, MatFormField/MatInput, MatCheckbox, MatMenu, MatDialog (CDK Overlay) and LiveAnnouncer', async () => {
    await TestBed.configureTestingModule({
      imports: [MaterialHostComponent, ConfirmDialogComponent],
      providers: [{ provide: MATERIAL_ANIMATIONS, useValue: { animationsDisabled: true } }],
    }).compileComponents();

    const fixture = TestBed.createComponent(MaterialHostComponent);
    fixture.detectChanges();

    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector('mat-card-title')?.textContent).toContain('Material CDK Form');

    // Update MatInput via DOM + ReactiveFormsModule
    const input = el.querySelector('input[matinput]') as HTMLInputElement;
    expect(input.value).toBe('ngrs');
    input.value = 'ngrs-prod';
    input.dispatchEvent(new Event('input'));
    fixture.detectChanges();
    expect(fixture.componentInstance.nameCtrl.value).toBe('ngrs-prod');

    // Toggle MatCheckbox
    const checkboxInput = el.querySelector('input[type="checkbox"]') as HTMLInputElement;
    checkboxInput.click();
    fixture.detectChanges();
    expect(fixture.componentInstance.accepted).toBe(true);

    // Open MatDialog via CDK OverlayContainer
    const openBtn = Array.from(el.querySelectorAll('button')).find((b) => b.textContent?.includes('Open'))!;
    openBtn.click();
    fixture.detectChanges();

    const overlayEl = TestBed.inject(OverlayContainer).getContainerElement();
    expect(overlayEl.textContent).toContain('Dialog ngrs-prod');

    // Close dialog via rendered button inside CDK overlay
    const closeBtn = overlayEl.querySelector('button') as HTMLButtonElement;
    closeBtn.click();
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 50));
    expect(fixture.componentInstance.lastResult).toBe(true);

    // Open MatMenu via MatMenuTrigger + CDK Overlay
    const menuBtn = Array.from(el.querySelectorAll('button')).find((b) => b.textContent?.includes('Menu'))!;
    menuBtn.click();
    fixture.detectChanges();
    expect(overlayEl.textContent).toContain('Item 1');

    // Exercise CDK LiveAnnouncer (creates aria-live region in document.body)
    const announcer = TestBed.inject(LiveAnnouncer);
    await announcer.announce('Saved successfully', 'polite');
    const liveEl = document.body.querySelector('.cdk-live-announcer-element');
    expect(liveEl).toBeTruthy();
  });
});
`,
    );

    const { executeUnitTestBuilder } = await import('../../build/src/index.mjs');
    const prevBunBin = process.env.BUN_BIN;
    process.env.BUN_BIN = bunBin;
    try {
      const res = (
        await executeUnitTestBuilder({ workspaceRoot: tmpDir, project: 'app', watch: false }).next()
      ).value;
      assert.equal(res?.success, true, 'Material + CDK bun unit-test failed');
    } finally {
      if (prevBunBin === undefined) delete process.env.BUN_BIN;
      else process.env.BUN_BIN = prevBunBin;
    }
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
