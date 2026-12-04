#!/usr/bin/env node
/**
 * Real-World Dev-Server & Production Build Benchmark:
 *   @ngrs/build (Rust + tsrs + grass + Rust Ivy Linker + Vite 8 Rolldown)
 *     vs
 *   @angular/build (Official Angular 21 CLI + ngtsc + sass + Babel Linker + esbuild/Vite)
 *
 * Generates a realistic 500-component SCSS Enterprise Angular 21 application (50 lazy routes,
 * shared @use _tokens.scss partials, @if/@for/@switch, signals, services, pipes, directives)
 * and measures true wall-clock time, OS kernel Peak RSS (/usr/bin/time -l), steady-state RSS,
 * and HMR edit latency in clean isolated subprocesses.
 */

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, '..');
const BENCH_NODE_MODULES = path.join(__dirname, 'node_modules');
const ARCHITECT_BIN = path.join(BENCH_NODE_MODULES, '.bin', 'architect');
const NGRS_BUILD_BIN = path.join(ROOT_DIR, 'packages', 'build', 'bin', 'ngrs-build.mjs');

const COMPONENTS = Number(process.env.BENCH_COMPONENTS || 500);
const FEATURES = Math.max(5, Math.floor(COMPONENTS / 10));
const APP_DIR = fs.mkdtempSync(path.join(os.tmpdir(), `ngrs-bench-${COMPONENTS}-`));

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}

function writeText(filePath, content) {
  ensureDir(path.dirname(filePath));
  fs.writeFileSync(filePath, content, 'utf8');
}

function generateEnterpriseApp(dir, { featureCount, totalComponents }) {
  ensureDir(dir);
  fs.symlinkSync(BENCH_NODE_MODULES, path.join(dir, 'node_modules'), 'dir');

  writeText(
    path.join(dir, 'package.json'),
    JSON.stringify(
      {
        name: 'enterprise-bench-app',
        version: '0.0.0',
        private: true,
        dependencies: {
          '@angular/common': '21.2.26',
          '@angular/compiler': '21.2.26',
          '@angular/core': '21.2.26',
          '@angular/forms': '21.2.26',
          '@angular/platform-browser': '21.2.26',
          '@angular/router': '21.2.26',
          rxjs: '^7.8.1',
          tslib: '^2.8.1',
          'zone.js': '~0.15.0',
        },
      },
      null,
      2,
    ),
  );

  writeText(
    path.join(dir, 'tsconfig.json'),
    JSON.stringify(
      {
        compileOnSave: false,
        compilerOptions: {
          strict: true,
          noImplicitOverride: true,
          noPropertyAccessFromIndexSignature: true,
          noImplicitReturns: true,
          noFallthroughCasesInSwitch: true,
          skipLibCheck: true,
          isolatedModules: true,
          experimentalDecorators: true,
          importHelpers: true,
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          lib: ['ES2022', 'dom'],
        },
        angularCompilerOptions: {
          enableI18nLegacyMessageIdFormat: false,
          strictInjectionParameters: true,
          strictInputAccessModifiers: true,
          strictTemplates: true,
        },
      },
      null,
      2,
    ),
  );

  writeText(
    path.join(dir, 'tsconfig.app.json'),
    JSON.stringify(
      {
        extends: './tsconfig.json',
        compilerOptions: { outDir: './out-tsc/app', types: [] },
        files: ['src/main.ts'],
        include: ['src/**/*.d.ts'],
      },
      null,
      2,
    ),
  );

  writeText(
    path.join(dir, 'angular.json'),
    JSON.stringify(
      {
        $schema: './node_modules/@angular/cli/lib/config/schema.json',
        version: 1,
        newProjectRoot: 'projects',
        projects: {
          'enterprise-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@angular/build:application',
                options: {
                  outputPath: 'dist/enterprise-app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  polyfills: ['zone.js'],
                  tsConfig: 'tsconfig.app.json',
                  inlineStyleLanguage: 'scss',
                  assets: [],
                  styles: ['src/styles.scss'],
                  stylePreprocessorOptions: { includePaths: ['src/styles'] },
                  scripts: [],
                },
                configurations: {
                  production: {
                    outputHashing: 'all',
                    optimization: true,
                    sourceMap: false,
                  },
                  development: {
                    optimization: false,
                    extractLicenses: false,
                    sourceMap: true,
                  },
                },
                defaultConfiguration: 'production',
              },
              serve: {
                builder: '@angular/build:dev-server',
                configurations: {
                  production: { buildTarget: 'enterprise-app:build:production' },
                  development: { buildTarget: 'enterprise-app:build:development' },
                },
                defaultConfiguration: 'development',
              },
            },
          },
        },
      },
      null,
      2,
    ),
  );

  writeText(
    path.join(dir, 'src/index.html'),
    `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Enterprise Bench App</title>
  <base href="/" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
</head>
<body>
  <app-root></app-root>
</body>
</html>
`,
  );

  // Shared SCSS design tokens & mixins imported by every component
  writeText(
    path.join(dir, 'src/styles/_tokens.scss'),
    `$brand-primary: #2563eb;
$brand-accent: #7c3aed;
$surface-bg: #f8fafc;
$border-subtle: #e2e8f0;
$radius-md: 8px;
$space-sm: 8px;
$space-md: 16px;

@mixin card-surface($bg: $surface-bg) {
  background: $bg;
  border: 1px solid $border-subtle;
  border-radius: $radius-md;
  padding: $space-md;
  display: flex;
  flex-direction: column;
  gap: $space-sm;
}

@mixin badge-pill($color: $brand-primary) {
  color: $color;
  border: 1px solid rgba($color, 0.25);
  border-radius: 999px;
  padding: 2px 8px;
  font-size: 12px;
}
`,
  );

  writeText(
    path.join(dir, 'src/styles.scss'),
    `@use 'tokens' as t;
body {
  margin: 0;
  font-family: system-ui, -apple-system, sans-serif;
  background: t.$surface-bg;
}
`,
  );

  // Shared service, pipe, directive
  writeText(
    path.join(dir, 'src/app/shared/metrics.service.ts'),
    `import { Injectable, signal } from '@angular/core';

export interface MetricItem {
  id: number;
  label: string;
  value: number;
  status: 'ok' | 'warn' | 'crit';
}

@Injectable({ providedIn: 'root' })
export class MetricsService {
  readonly count = signal(0);
  increment(): void {
    this.count.update((n) => n + 1);
  }
  getItems(seed: number): MetricItem[] {
    return [
      { id: seed * 10 + 1, label: 'Latency', value: 42 + seed, status: 'ok' },
      { id: seed * 10 + 2, label: 'Throughput', value: 1200 + seed * 3, status: 'warn' },
      { id: seed * 10 + 3, label: 'Errors', value: seed % 5, status: 'crit' },
    ];
  }
}
`,
  );

  writeText(
    path.join(dir, 'src/app/shared/format-metric.pipe.ts'),
    `import { Pipe, PipeTransform } from '@angular/core';

@Pipe({ name: 'formatMetric', standalone: true })
export class FormatMetricPipe implements PipeTransform {
  transform(value: number, unit = 'ms'): string {
    return \`\${value.toFixed(1)} \${unit}\`;
  }
}
`,
  );

  writeText(
    path.join(dir, 'src/app/shared/highlight.directive.ts'),
    `import { Directive, input } from '@angular/core';

@Directive({
  selector: '[appHighlight]',
  standalone: true,
  host: { '[attr.data-highlight]': 'appHighlight()' },
})
export class HighlightDirective {
  readonly appHighlight = input<string>('default');
}
`,
  );

  const perFeature = Math.ceil(totalComponents / featureCount);
  let created = 0;
  const routeEntries = [];
  let firstCompHtml = '';

  for (let f = 0; f < featureCount && created < totalComponents; f++) {
    const featName = `feature-${String(f).padStart(3, '0')}`;
    const featClass = `Feature${String(f).padStart(3, '0')}`;
    const compImports = [];
    const compSelectors = [];

    for (let c = 0; c < perFeature && created < totalComponents; c++) {
      const idx = created++;
      const compName = `widget-${String(idx).padStart(4, '0')}`;
      const compClass = `Widget${String(idx).padStart(4, '0')}Component`;
      const base = path.join(dir, 'src/app/features', featName, compName);

      writeText(
        `${base}.component.ts`,
        `import { Component, computed, inject, input, output, signal } from '@angular/core';
import { FormatMetricPipe } from '../../shared/format-metric.pipe';
import { HighlightDirective } from '../../shared/highlight.directive';
import { MetricItem, MetricsService } from '../../shared/metrics.service';

@Component({
  selector: 'app-${compName}',
  standalone: true,
  imports: [FormatMetricPipe, HighlightDirective],
  templateUrl: './${compName}.component.html',
  styleUrl: './${compName}.component.scss',
})
export class ${compClass} {
  private readonly metrics = inject(MetricsService);
  readonly title = input<string>('${compClass}');
  readonly selected = output<number>();
  readonly expanded = signal(false);
  readonly items = signal<MetricItem[]>(this.metrics.getItems(${idx}));
  readonly total = computed(() => this.items().reduce((acc, it) => acc + it.value, 0));

  toggle(): void {
    this.expanded.update((v) => !v);
    this.metrics.increment();
    this.selected.emit(${idx});
  }
}
`,
      );

      const htmlPath = `${base}.component.html`;
      if (!firstCompHtml) firstCompHtml = htmlPath;
      writeText(
        htmlPath,
        `<section class="widget-card" [appHighlight]="expanded() ? 'active' : 'idle'">
  <header class="widget-header">
    <h3>{{ title() }}</h3>
    <span class="badge">{{ total() | formatMetric:'ops' }}</span>
    <button type="button" (click)="toggle()">Toggle</button>
  </header>
  @if (expanded()) {
    <ul class="metric-list">
      @for (item of items(); track item.id) {
        <li class="metric-row">
          <span>{{ item.label }}</span>
          @switch (item.status) {
            @case ('ok') { <strong class="ok">{{ item.value | formatMetric }}</strong> }
            @case ('warn') { <strong class="warn">{{ item.value | formatMetric }}</strong> }
            @default { <strong class="crit">{{ item.value | formatMetric }}</strong> }
          }
        </li>
      }
    </ul>
  }
</section>
`,
      );

      writeText(
        `${base}.component.scss`,
        `@use 'tokens' as t;

:host {
  display: block;
}
.widget-card {
  @include t.card-surface();
}
.widget-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: t.$space-sm;
}
.badge {
  @include t.badge-pill(t.$brand-accent);
}
.metric-list {
  list-style: none;
  margin: 0;
  padding: 0;
  .metric-row {
    display: flex;
    justify-content: space-between;
    padding: 4px 0;
    border-top: 1px solid t.$border-subtle;
  }
}
`,
      );

      compImports.push(`import { ${compClass} } from './${compName}.component';`);
      compSelectors.push(`    <app-${compName} [title]="'Panel ${idx}'" />`);
    }

    writeText(
      path.join(dir, 'src/app/features', featName, `${featName}.page.ts`),
      `import { Component } from '@angular/core';
${compImports.join('\n')}

@Component({
  selector: 'app-${featName}-page',
  standalone: true,
  imports: [${compImports.map((l) => l.match(/\{\s*(\w+)\s*\}/)[1]).join(', ')}],
  template: \`<div class="feature-grid">\n${compSelectors.join('\n')}\n  </div>\`,
})
export class ${featClass}PageComponent {}
`,
    );

    routeEntries.push(
      `  { path: '${featName}', loadComponent: () => import('./features/${featName}/${featName}.page').then((m) => m.${featClass}PageComponent) },`,
    );
  }

  writeText(
    path.join(dir, 'src/app/app.routes.ts'),
    `import { Routes } from '@angular/router';

export const routes: Routes = [
${routeEntries.join('\n')}
  { path: '', redirectTo: 'feature-000', pathMatch: 'full' },
];
`,
  );

  writeText(
    path.join(dir, 'src/app/app.component.ts'),
    `import { Component, inject } from '@angular/core';
import { RouterLink, RouterOutlet } from '@angular/router';
import { MetricsService } from './shared/metrics.service';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink],
  template: \`
    <nav class="top-nav">
      <a routerLink="/feature-000">Dashboard</a>
      <span>Clicks: {{ metrics.count() }}</span>
    </nav>
    <main><router-outlet /></main>
  \`,
})
export class AppComponent {
  readonly metrics = inject(MetricsService);
}
`,
  );

  writeText(
    path.join(dir, 'src/main.ts'),
    `import { bootstrapApplication } from '@angular/platform-browser';
import { provideRouter } from '@angular/router';
import { AppComponent } from './app/app.component';
import { routes } from './app/app.routes';

bootstrapApplication(AppComponent, {
  providers: [provideRouter(routes)],
}).catch((err) => console.error(err));
`,
  );

  return { totalComponents: created, featureCount, firstCompHtml };
}

function parseMaxRssMiB(stderrText) {
  // macOS `/usr/bin/time -l` reports `maximum resident set size` in bytes
  const m = stderrText.match(/(\d+)\s+maximum resident set size/);
  if (m) return Number(m[1]) / (1024 * 1024);
  return null;
}

function runTimedCommand(cmd, args, { cwd, env = {} }) {
  const start = performance.now();
  const res = spawnSync('/usr/bin/time', ['-l', cmd, ...args], {
    cwd,
    env: { ...process.env, ...env },
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  const ms = performance.now() - start;
  if (res.status !== 0) {
    throw new Error(
      `Command failed (${res.status}): ${cmd} ${args.join(' ')}\nSTDOUT:\n${res.stdout}\nSTDERR:\n${res.stderr}`,
    );
  }
  return {
    ms,
    peakRssMiB: parseMaxRssMiB(res.stderr || ''),
  };
}

function getProcessTreeRssMiB(pid) {
  const res = spawnSync('ps', ['-o', 'rss=', '-p', String(pid)], { encoding: 'utf8' });
  const kb = Number((res.stdout || '').trim());
  return Number.isFinite(kb) && kb > 0 ? kb / 1024 : null;
}

function runDevServerBench({ label, cmd, args, cwd, env = {}, editHtmlPath }) {
  return new Promise((resolve, reject) => {
    const start = performance.now();
    // Wrap with `/usr/bin/time -l` so the OS kernel reports exact Peak RSS on exit!
    const child = spawn('/usr/bin/time', ['-l', cmd, ...args], {
      cwd,
      env: { ...process.env, ...env },
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    let stdout = '';
    let stderr = '';
    let readyMs = null;
    let steadyRssMiB = null;
    let hmrMs = null;
    let editStart = null;
    let origHtml = null;
    let settling = false;

    const finish = () => {
      if (origHtml !== null) {
        try {
          fs.writeFileSync(editHtmlPath, origHtml, 'utf8');
        } catch {}
        origHtml = null;
      }
      try {
        const pg = spawnSync('pgrep', ['-P', String(child.pid)], { encoding: 'utf8' });
        for (const p of (pg.stdout || '').trim().split(/\s+/).filter(Boolean)) {
          try {
            process.kill(Number(p), 'SIGINT');
          } catch {}
        }
        child.kill('SIGINT');
        setTimeout(() => {
          try {
            const pg2 = spawnSync('pgrep', ['-P', String(child.pid)], { encoding: 'utf8' });
            for (const p of (pg2.stdout || '').trim().split(/\s+/).filter(Boolean)) {
              try {
                process.kill(Number(p), 'SIGKILL');
              } catch {}
            }
            child.kill('SIGKILL');
          } catch {}
        }, 1500).unref();
      } catch {}
    };

    const timeout = setTimeout(() => {
      finish();
      reject(new Error(`Timeout in ${label}\nSTDOUT:\n${stdout}\nSTDERR:\n${stderr}`));
    }, 180_000);

    const checkOutput = () => {
      const combined = stdout + '\n' + stderr;
      if (readyMs === null && /Local:\s+http:\/\/localhost:\d+/.test(combined)) {
        readyMs = performance.now() - start;
        // Wait 1.5s for any async background typecheck / GC settle, sample steady RSS, then test HMR
        if (!settling) {
          settling = true;
          setTimeout(() => {
            const pg = spawnSync('pgrep', ['-P', String(child.pid)], { encoding: 'utf8' });
            const targetPid = Number((pg.stdout || '').trim().split(/\s+/)[0]) || child.pid;
            steadyRssMiB = getProcessTreeRssMiB(targetPid);

            if (editHtmlPath && fs.existsSync(editHtmlPath)) {
              origHtml = fs.readFileSync(editHtmlPath, 'utf8');
              editStart = performance.now();
              fs.writeFileSync(
                editHtmlPath,
                origHtml.replace('Toggle', 'Toggle Bench Updated'),
                'utf8',
              );
              setTimeout(() => {
                if (hmrMs === null) {
                  finish();
                }
              }, 15_000).unref();
            } else {
              finish();
            }
          }, 1500);
        }
      } else if (editStart !== null && hmrMs === null) {
        const recent = combined.slice(-800);
        const completeCount = (combined.match(/Application bundle generation complete/gi) || []).length;
        if (
          completeCount >= 2 ||
          /Component update sent/i.test(recent) ||
          /Page reload sent/i.test(recent) ||
          /✔ Changes detected\. Rebuilding\.\.\./.test(recent)
        ) {
          hmrMs = performance.now() - editStart;
          setTimeout(finish, 300);
        }
      }
    };

    child.stdout.on('data', (chunk) => {
      stdout += chunk.toString('utf8');
      checkOutput();
    });
    child.stderr.on('data', (chunk) => {
      stderr += chunk.toString('utf8');
      checkOutput();
    });

    child.on('close', () => {
      clearTimeout(timeout);
      const peakRssMiB = parseMaxRssMiB(stderr);
      resolve({
        label,
        readyMs,
        hmrMs,
        peakRssMiB,
        steadyRssMiB,
      });
    });
  });
}

function fmtMs(v) {
  return v == null ? 'N/A' : `${(v / 1000).toFixed(2)}s (${Math.round(v)}ms)`;
}

function fmtMiB(v) {
  return v == null ? 'N/A' : `${Math.round(v)} MiB`;
}

async function main() {
  console.log(`\nGenerating ${COMPONENTS}-component SCSS Enterprise Angular 21 app (${FEATURES} lazy routes) in ${APP_DIR}...`);
  const info = generateEnterpriseApp(APP_DIR, {
    featureCount: FEATURES,
    totalComponents: COMPONENTS,
  });
  console.log(`Generated ${info.totalComponents} standalone SCSS components.\n`);

  const results = { prod: [], dev: [] };

  // =========================================================================
  // 1. PRODUCTION BUILD BENCHMARK
  // =========================================================================
  console.log('=== 1. PRODUCTION BUILD BENCHMARK ===');

  // @angular/build Cold
  fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
  fs.rmSync(path.join(APP_DIR, 'dist'), { recursive: true, force: true });
  const ngProdCold = runTimedCommand(
    ARCHITECT_BIN,
    ['enterprise-app:build:production', '--output-path=dist/ng-prod'],
    { cwd: APP_DIR },
  );
  console.log(`@angular/build (Cold): ${fmtMs(ngProdCold.ms)} | Peak RSS: ${fmtMiB(ngProdCold.peakRssMiB)}`);
  results.prod.push({ name: '@angular/build (Cold)', ...ngProdCold });

  // @angular/build Warm
  fs.rmSync(path.join(APP_DIR, 'dist'), { recursive: true, force: true });
  const ngProdWarm = runTimedCommand(
    ARCHITECT_BIN,
    ['enterprise-app:build:production', '--output-path=dist/ng-prod'],
    { cwd: APP_DIR },
  );
  console.log(`@angular/build (Warm): ${fmtMs(ngProdWarm.ms)} | Peak RSS: ${fmtMiB(ngProdWarm.peakRssMiB)}`);
  results.prod.push({ name: '@angular/build (Warm)', ...ngProdWarm });

  // @ngrs/build Cold
  fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
  fs.rmSync(path.join(APP_DIR, 'dist'), { recursive: true, force: true });
  const ngrsProdCold = runTimedCommand(
    process.execPath,
    [NGRS_BUILD_BIN, 'build', '--configuration', 'production', '--output-path', 'dist/ngrs-prod'],
    { cwd: APP_DIR },
  );
  console.log(
    `@ngrs/build    (Cold): ${fmtMs(ngrsProdCold.ms)} | Peak RSS: ${fmtMiB(ngrsProdCold.peakRssMiB)} | Speedup vs ng: ${(ngProdCold.ms / ngrsProdCold.ms).toFixed(2)}x`,
  );
  results.prod.push({ name: '@ngrs/build (Cold)', ...ngrsProdCold });

  // @ngrs/build Warm
  fs.rmSync(path.join(APP_DIR, 'dist'), { recursive: true, force: true });
  const ngrsProdWarm = runTimedCommand(
    process.execPath,
    [NGRS_BUILD_BIN, 'build', '--configuration', 'production', '--output-path', 'dist/ngrs-prod'],
    { cwd: APP_DIR },
  );
  console.log(
    `@ngrs/build    (Warm): ${fmtMs(ngrsProdWarm.ms)} | Peak RSS: ${fmtMiB(ngrsProdWarm.peakRssMiB)} | Speedup vs ng: ${(ngProdWarm.ms / ngrsProdWarm.ms).toFixed(2)}x`,
  );
  results.prod.push({ name: '@ngrs/build (Warm)', ...ngrsProdWarm });

  // =========================================================================
  // 2. DEV-SERVER BENCHMARK
  // =========================================================================
  console.log('\n=== 2. DEV-SERVER BENCHMARK (Ready Time, Peak RSS, Steady RSS, HMR) ===');

  const devCases = [
    {
      label: '@angular/build:dev-server (Cold)',
      cleanCache: true,
      cmd: ARCHITECT_BIN,
      args: ['enterprise-app:serve:development', '--port=0'],
      env: {},
    },
    {
      label: '@angular/build:dev-server (Warm)',
      cleanCache: false,
      cmd: ARCHITECT_BIN,
      args: ['enterprise-app:serve:development', '--port=0'],
      env: {},
    },
    {
      label: '@ngrs/build:dev-server typeCheck=true (Cold)',
      cleanCache: true,
      cmd: process.execPath,
      args: [NGRS_BUILD_BIN, 'serve', '--port', '0'],
      env: { NGRS_TYPECHECK: '1' },
    },
    {
      label: '@ngrs/build:dev-server typeCheck=true (Warm)',
      cleanCache: false,
      cmd: process.execPath,
      args: [NGRS_BUILD_BIN, 'serve', '--port', '0'],
      env: { NGRS_TYPECHECK: '1' },
    },
    {
      label: '@ngrs/build:dev-server typeCheck=async (Warm)',
      cleanCache: false,
      cmd: process.execPath,
      args: [NGRS_BUILD_BIN, 'serve', '--port', '0'],
      env: { NGRS_TYPECHECK: 'async' },
    },
    {
      label: '@ngrs/build:dev-server typeCheck=false (Warm)',
      cleanCache: false,
      cmd: process.execPath,
      args: [NGRS_BUILD_BIN, 'serve', '--port', '0'],
      env: { NGRS_TYPECHECK: '0' },
    },
  ];

  for (const c of devCases) {
    if (c.cleanCache) {
      fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
    }
    const r = await runDevServerBench({
      label: c.label,
      cmd: c.cmd,
      args: c.args,
      cwd: APP_DIR,
      env: c.env,
      editHtmlPath: info.firstCompHtml,
    });
    console.log(
      `${r.label.padEnd(48)} | Ready: ${fmtMs(r.readyMs).padEnd(18)} | Peak RSS: ${fmtMiB(r.peakRssMiB).padEnd(10)} | Steady RSS: ${fmtMiB(r.steadyRssMiB).padEnd(10)} | HMR: ${fmtMs(r.hmrMs)}`,
    );
    results.dev.push(r);
  }

  fs.rmSync(APP_DIR, { recursive: true, force: true });
}

main().catch((err) => {
  console.error(err);
  try {
    fs.rmSync(APP_DIR, { recursive: true, force: true });
  } catch {}
  process.exit(1);
});
