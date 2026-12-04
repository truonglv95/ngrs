#!/usr/bin/env node
/**
 * Realistic NgModule + SharedModule + ReactiveFormsModule + RxJS Enterprise Benchmark:
 *   @ngrs/build vs @angular/build
 *
 * Specifically models real-world legacy/enterprise Angular apps:
 *   - Large SharedModule declaring & exporting 120 shared UI components/directives/pipes
 *     + re-exporting CommonModule, FormsModule, ReactiveFormsModule, RouterModule
 *   - 50 lazy-loaded Feature NgModules, each importing SharedModule & declaring 10 feature
 *     components (total ~620 NgModule components) with ReactiveForms, RxJS BehaviorSubject/pipe,
 *     *ngIf/*ngFor, ngModel, formControlName, and shared UI selectors in every template!
 *   - Heavy multi-file SCSS (@use tokens, mixins, grid, typography, theme)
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

const SHARED_COMPS = Number(process.env.BENCH_SHARED || 120);
const FEATURE_MODULES = Number(process.env.BENCH_FEATURES || 50);
const COMPS_PER_FEATURE = Number(process.env.BENCH_PER_FEATURE || 10);
const TOTAL_COMPS = SHARED_COMPS + FEATURE_MODULES * COMPS_PER_FEATURE;
const APP_DIR = fs.mkdtempSync(path.join(os.tmpdir(), `ngrs-ngmodule-${TOTAL_COMPS}-`));

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}
function writeText(filePath, content) {
  ensureDir(path.dirname(filePath));
  fs.writeFileSync(filePath, content, 'utf8');
}

function generateNgModuleApp(dir) {
  ensureDir(dir);
  fs.symlinkSync(BENCH_NODE_MODULES, path.join(dir, 'node_modules'), 'dir');

  writeText(
    path.join(dir, 'package.json'),
    JSON.stringify(
      {
        name: 'enterprise-ngmodule-app',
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
          skipLibCheck: true,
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
        version: 1,
        newProjectRoot: 'projects',
        projects: {
          'ngmodule-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@angular/build:application',
                options: {
                  outputPath: 'dist/ngmodule-app',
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
                  production: { outputHashing: 'all', optimization: true, sourceMap: false },
                  development: { optimization: false, extractLicenses: false, sourceMap: true },
                },
                defaultConfiguration: 'production',
              },
              serve: {
                builder: '@angular/build:dev-server',
                configurations: {
                  production: { buildTarget: 'ngmodule-app:build:production' },
                  development: { buildTarget: 'ngmodule-app:build:development' },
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
    `<!doctype html><html><head><meta charset="utf-8"><title>NgModule Bench</title><base href="/"></head><body><app-root></app-root></body></html>`,
  );

  // Heavy multi-partial SCSS system
  writeText(
    path.join(dir, 'src/styles/_palette.scss'),
    `$colors: (primary: #2563eb, secondary: #64748b, success: #16a34a, warn: #d97706, danger: #dc2626, surface: #f8fafc, border: #e2e8f0);`,
  );
  writeText(
    path.join(dir, 'src/styles/_mixins.scss'),
    `@use 'sass:map';
@use 'palette' as p;
@mixin panel($pad: 16px) {
  background: map.get(p.$colors, surface);
  border: 1px solid map.get(p.$colors, border);
  border-radius: 8px;
  padding: $pad;
}
@mixin btn($key: primary) {
  background: map.get(p.$colors, $key);
  color: #fff;
  border: none;
  border-radius: 6px;
  padding: 6px 12px;
  cursor: pointer;
}
`,
  );
  writeText(
    path.join(dir, 'src/styles/_tokens.scss'),
    `@forward 'palette';
@forward 'mixins';
$space-xs: 4px;
$space-sm: 8px;
$space-md: 16px;
$space-lg: 24px;
`,
  );
  writeText(
    path.join(dir, 'src/styles.scss'),
    `@use 'tokens' as t;
body { margin: 0; font-family: system-ui, sans-serif; }
.global-panel { @include t.panel(); }
`,
  );

  // Shared RxJS store service
  writeText(
    path.join(dir, 'src/app/shared/state.service.ts'),
    `import { Injectable } from '@angular/core';
import { BehaviorSubject, Observable, map } from 'rxjs';

export interface RowRecord {
  id: number;
  name: string;
  amount: number;
  active: boolean;
}

@Injectable({ providedIn: 'root' })
export class StateService {
  private readonly rows$ = new BehaviorSubject<RowRecord[]>([
    { id: 1, name: 'Alpha', amount: 120.5, active: true },
    { id: 2, name: 'Beta', amount: 450.0, active: false },
    { id: 3, name: 'Gamma', amount: 890.25, active: true },
  ]);

  getRows(seed: number): Observable<RowRecord[]> {
    return this.rows$.pipe(
      map((list) => list.map((r) => ({ ...r, id: r.id + seed * 10, amount: r.amount + seed }))),
    );
  }
}
`,
  );

  // Shared pipe & directive
  writeText(
    path.join(dir, 'src/app/shared/currency-fmt.pipe.ts'),
    `import { Pipe, PipeTransform } from '@angular/core';
@Pipe({ name: 'currencyFmt', standalone: false })
export class CurrencyFmtPipe implements PipeTransform {
  transform(value: number | null | undefined, code = 'USD'): string {
    return \`\${(value ?? 0).toFixed(2)} \${code}\`;
  }
}
`,
  );

  writeText(
    path.join(dir, 'src/app/shared/role-badge.directive.ts'),
    `import { Directive, Input } from '@angular/core';
@Directive({ selector: '[appRoleBadge]', standalone: false, host: { '[attr.data-role]': 'appRoleBadge' } })
export class RoleBadgeDirective {
  @Input() appRoleBadge = 'viewer';
}
`,
  );

  // Generate SHARED_COMPS non-standalone components in SharedModule (classic NgModule fan-out!)
  const sharedImports = [
    `import { CurrencyFmtPipe } from './currency-fmt.pipe';`,
    `import { RoleBadgeDirective } from './role-badge.directive';`,
  ];
  const sharedDecls = ['CurrencyFmtPipe', 'RoleBadgeDirective'];

  for (let s = 0; s < SHARED_COMPS; s++) {
    const sName = `ui-box-${String(s).padStart(3, '0')}`;
    const sClass = `UiBox${String(s).padStart(3, '0')}Component`;
    const base = path.join(dir, 'src/app/shared/ui', sName);

    writeText(
      `${base}.component.ts`,
      `import { Component, EventEmitter, Input, Output } from '@angular/core';

@Component({
  selector: 'app-${sName}',
  standalone: false,
  templateUrl: './${sName}.component.html',
  styleUrl: './${sName}.component.scss',
})
export class ${sClass} {
  @Input() label = '${sClass}';
  @Input() value = 0;
  @Output() clicked = new EventEmitter<number>();
  onClick(): void { this.clicked.emit(this.value); }
}
`,
    );
    writeText(
      `${base}.component.html`,
      `<div class="ui-box" [appRoleBadge]="'ui'">
  <span>{{ label }}</span>
  <strong>{{ value | currencyFmt }}</strong>
  <button type="button" (click)="onClick()">Select</button>
</div>
`,
    );
    writeText(
      `${base}.component.scss`,
      `@use 'tokens' as t;
.ui-box { @include t.panel(t.$space-sm); display: flex; gap: t.$space-sm; align-items: center; }
button { @include t.btn(primary); }
`,
    );

    sharedImports.push(`import { ${sClass} } from './ui/${sName}.component';`);
    sharedDecls.push(sClass);
  }

  writeText(
    path.join(dir, 'src/app/shared/shared.module.ts'),
    `import { NgModule } from '@angular/core';
import { CommonModule } from '@angular/common';
import { FormsModule, ReactiveFormsModule } from '@angular/forms';
import { RouterModule } from '@angular/router';
${sharedImports.join('\n')}

const DECLARATIONS = [
  ${sharedDecls.join(',\n  ')}
];

@NgModule({
  declarations: DECLARATIONS,
  imports: [CommonModule, FormsModule, ReactiveFormsModule, RouterModule],
  exports: [CommonModule, FormsModule, ReactiveFormsModule, RouterModule, ...DECLARATIONS],
})
export class SharedModule {}
`,
  );

  // Generate FEATURE_MODULES lazy NgModules, each importing SharedModule & declaring COMPS_PER_FEATURE components
  const routeEntries = [];
  let firstFeatureHtml = '';

  for (let f = 0; f < FEATURE_MODULES; f++) {
    const fName = `mod-${String(f).padStart(3, '0')}`;
    const fClass = `Mod${String(f).padStart(3, '0')}`;
    const compImports = [];
    const compClasses = [];
    const pageTags = [];

    for (let c = 0; c < COMPS_PER_FEATURE; c++) {
      const idx = f * COMPS_PER_FEATURE + c;
      const cName = `panel-${String(idx).padStart(4, '0')}`;
      const cClass = `Panel${String(idx).padStart(4, '0')}Component`;
      const base = path.join(dir, 'src/app/features', fName, cName);
      const uiBoxA = `app-ui-box-${String(idx % SHARED_COMPS).padStart(3, '0')}`;
      const uiBoxB = `app-ui-box-${String((idx + 1) % SHARED_COMPS).padStart(3, '0')}`;

      writeText(
        `${base}.component.ts`,
        `import { Component, Input, inject } from '@angular/core';
import { FormBuilder, Validators } from '@angular/forms';
import { Observable } from 'rxjs';
import { RowRecord, StateService } from '../../shared/state.service';

@Component({
  selector: 'app-${cName}',
  standalone: false,
  templateUrl: './${cName}.component.html',
  styleUrl: './${cName}.component.scss',
})
export class ${cClass} {
  private readonly fb = inject(FormBuilder);
  private readonly state = inject(StateService);

  @Input() heading = '${cClass}';
  filterText = '';
  readonly rows$: Observable<RowRecord[]> = this.state.getRows(${idx});
  readonly form = this.fb.group({
    title: ['Item ${idx}', [Validators.required, Validators.minLength(2)]],
    amount: [${idx * 10 + 5}, [Validators.required]],
    enabled: [true],
  });

  onBoxClick(val: number): void {
    this.form.patchValue({ amount: val + 1 });
  }
  submit(): void {
    if (this.form.valid) {
      this.filterText = this.form.value.title ?? '';
    }
  }
}
`,
      );

      const htmlPath = `${base}.component.html`;
      if (!firstFeatureHtml) firstFeatureHtml = htmlPath;
      writeText(
        htmlPath,
        `<section class="feature-panel" [appRoleBadge]="'editor'">
  <h4>{{ heading }}</h4>
  <${uiBoxA} [label]="heading" [value]="${idx}" (clicked)="onBoxClick($event)"></${uiBoxA}>
  <${uiBoxB} [label]="filterText || 'Default'" [value]="${idx + 1}" (clicked)="onBoxClick($event)"></${uiBoxB}>
  <form [formGroup]="form" (ngSubmit)="submit()">
    <input type="text" formControlName="title" />
    <input type="number" formControlName="amount" />
    <input type="checkbox" formControlName="enabled" />
    <button type="submit" [disabled]="form.invalid">Save</button>
  </form>
  <input type="search" [(ngModel)]="filterText" placeholder="Filter..." />
  <div *ngIf="rows$ | async as rows">
    <ul>
      <li *ngFor="let row of rows">
        <span>{{ row.name }}</span> - <strong>{{ row.amount | currencyFmt:'EUR' }}</strong>
      </li>
    </ul>
  </div>
</section>
`,
      );

      writeText(
        `${base}.component.scss`,
        `@use 'tokens' as t;
.feature-panel {
  @include t.panel(t.$space-md);
  display: grid;
  gap: t.$space-sm;
  form { display: flex; gap: t.$space-xs; flex-wrap: wrap; }
  button { @include t.btn(success); }
}
`,
      );

      compImports.push(`import { ${cClass} } from './${cName}.component';`);
      compClasses.push(cClass);
      pageTags.push(`    <app-${cName} [heading]="'Section ${idx}'"></app-${cName}>`);
    }

    writeText(
      path.join(dir, 'src/app/features', fName, `${fName}-page.component.ts`),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-${fName}-page',
  standalone: false,
  template: \`<div class="mod-page">\n${pageTags.join('\n')}\n  </div>\`,
})
export class ${fClass}PageComponent {}
`,
    );

    writeText(
      path.join(dir, 'src/app/features', fName, `${fName}.module.ts`),
      `import { NgModule } from '@angular/core';
import { RouterModule } from '@angular/router';
import { SharedModule } from '../../shared/shared.module';
import { ${fClass}PageComponent } from './${fName}-page.component';
${compImports.join('\n')}

@NgModule({
  declarations: [${fClass}PageComponent, ${compClasses.join(', ')}],
  imports: [
    SharedModule,
    RouterModule.forChild([{ path: '', component: ${fClass}PageComponent }]),
  ],
})
export class ${fClass}Module {}
`,
    );

    routeEntries.push(
      `  { path: '${fName}', loadChildren: () => import('./features/${fName}/${fName}.module').then((m) => m.${fClass}Module) },`,
    );
  }

  writeText(
    path.join(dir, 'src/app/app.component.ts'),
    `import { Component } from '@angular/core';
@Component({
  selector: 'app-root',
  standalone: false,
  template: \`<nav><a routerLink="/mod-000">Home</a></nav><main><router-outlet></router-outlet></main>\`,
})
export class AppComponent {}
`,
  );

  writeText(
    path.join(dir, 'src/app/app.module.ts'),
    `import { NgModule } from '@angular/core';
import { BrowserModule } from '@angular/platform-browser';
import { RouterModule, Routes } from '@angular/router';
import { SharedModule } from './shared/shared.module';
import { AppComponent } from './app.component';

const routes: Routes = [
${routeEntries.join('\n')}
  { path: '', redirectTo: 'mod-000', pathMatch: 'full' },
];

@NgModule({
  declarations: [AppComponent],
  imports: [BrowserModule, SharedModule, RouterModule.forRoot(routes)],
  bootstrap: [AppComponent],
})
export class AppModule {}
`,
  );

  writeText(
    path.join(dir, 'src/main.ts'),
    `import { platformBrowser } from '@angular/platform-browser';
import { AppModule } from './app/app.module';

platformBrowser()
  .bootstrapModule(AppModule)
  .catch((err: unknown) => console.error(err));
`,
  );

  return { totalComponents: TOTAL_COMPS, firstFeatureHtml };
}

function parseMaxRssMiB(stderrText) {
  const m = stderrText.match(/(\d+)\s+maximum resident set size/);
  return m ? Number(m[1]) / (1024 * 1024) : null;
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
    throw new Error(`Command failed (${res.status}): ${cmd} ${args.join(' ')}\n${res.stdout}\n${res.stderr}`);
  }
  return { ms, peakRssMiB: parseMaxRssMiB(res.stderr || '') };
}

function getProcessRssMiB(pid) {
  const res = spawnSync('ps', ['-o', 'rss=', '-p', String(pid)], { encoding: 'utf8' });
  const kb = Number((res.stdout || '').trim());
  return Number.isFinite(kb) && kb > 0 ? kb / 1024 : null;
}

function runDevServerBench({ label, cmd, args, cwd, env = {}, editHtmlPath }) {
  return new Promise((resolve, reject) => {
    const start = performance.now();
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
        try { fs.writeFileSync(editHtmlPath, origHtml, 'utf8'); } catch {}
        origHtml = null;
      }
      try {
        const pg = spawnSync('pgrep', ['-P', String(child.pid)], { encoding: 'utf8' });
        for (const p of (pg.stdout || '').trim().split(/\s+/).filter(Boolean)) {
          try { process.kill(Number(p), 'SIGINT'); } catch {}
        }
        child.kill('SIGINT');
        setTimeout(() => {
          try {
            const pg2 = spawnSync('pgrep', ['-P', String(child.pid)], { encoding: 'utf8' });
            for (const p of (pg2.stdout || '').trim().split(/\s+/).filter(Boolean)) {
              try { process.kill(Number(p), 'SIGKILL'); } catch {}
            }
            child.kill('SIGKILL');
          } catch {}
        }, 1500).unref();
      } catch {}
    };

    const timeout = setTimeout(() => {
      finish();
      reject(new Error(`Timeout in ${label}\n${stdout.slice(-1000)}\n${stderr.slice(-1000)}`));
    }, 180_000);

    const checkOutput = () => {
      const combined = stdout + '\n' + stderr;
      if (readyMs === null && /Local:\s+http:\/\/localhost:\d+/.test(combined)) {
        readyMs = performance.now() - start;
        if (!settling) {
          settling = true;
          setTimeout(() => {
            const pg = spawnSync('pgrep', ['-P', String(child.pid)], { encoding: 'utf8' });
            const targetPid = Number((pg.stdout || '').trim().split(/\s+/)[0]) || child.pid;
            steadyRssMiB = getProcessRssMiB(targetPid);
            if (editHtmlPath && fs.existsSync(editHtmlPath)) {
              origHtml = fs.readFileSync(editHtmlPath, 'utf8');
              editStart = performance.now();
              fs.writeFileSync(editHtmlPath, origHtml.replace('Save', 'Save Bench'), 'utf8');
              setTimeout(() => { if (hmrMs === null) finish(); }, 20_000).unref();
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

    child.stdout.on('data', (c) => { stdout += c.toString('utf8'); checkOutput(); });
    child.stderr.on('data', (c) => { stderr += c.toString('utf8'); checkOutput(); });
    child.on('close', () => {
      clearTimeout(timeout);
      resolve({ label, readyMs, hmrMs, peakRssMiB: parseMaxRssMiB(stderr), steadyRssMiB });
    });
  });
}

const fmtMs = (v) => (v == null ? 'N/A' : `${(v / 1000).toFixed(2)}s (${Math.round(v)}ms)`);
const fmtMiB = (v) => (v == null ? 'N/A' : `${Math.round(v)} MiB`);

async function main() {
  console.log(`\nGenerating NgModule Enterprise App: SharedModule (${SHARED_COMPS} UI comps) + ${FEATURE_MODULES} lazy Feature NgModules x ${COMPS_PER_FEATURE} comps = ${TOTAL_COMPS} NgModule components + ReactiveForms + RxJS + SCSS...`);
  const info = generateNgModuleApp(APP_DIR);

  console.log('\n=== 1. NGMODULE PRODUCTION BUILD BENCHMARK ===');
  fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
  const ngProdCold = runTimedCommand(ARCHITECT_BIN, ['ngmodule-app:build:production', '--output-path=dist/ng-prod'], { cwd: APP_DIR });
  console.log(`@angular/build (Cold): ${fmtMs(ngProdCold.ms)} | Peak RSS: ${fmtMiB(ngProdCold.peakRssMiB)}`);
  const ngProdWarm = runTimedCommand(ARCHITECT_BIN, ['ngmodule-app:build:production', '--output-path=dist/ng-prod'], { cwd: APP_DIR });
  console.log(`@angular/build (Warm): ${fmtMs(ngProdWarm.ms)} | Peak RSS: ${fmtMiB(ngProdWarm.peakRssMiB)}`);

  fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
  const ngrsProdCold = runTimedCommand(process.execPath, [NGRS_BUILD_BIN, 'build', '--configuration', 'production', '--output-path', 'dist/ngrs-prod'], { cwd: APP_DIR });
  console.log(`@ngrs/build    (Cold): ${fmtMs(ngrsProdCold.ms)} | Peak RSS: ${fmtMiB(ngrsProdCold.peakRssMiB)} | Speedup: ${(ngProdCold.ms / ngrsProdCold.ms).toFixed(2)}x`);
  const ngrsProdWarm = runTimedCommand(process.execPath, [NGRS_BUILD_BIN, 'build', '--configuration', 'production', '--output-path', 'dist/ngrs-prod'], { cwd: APP_DIR });
  console.log(`@ngrs/build    (Warm): ${fmtMs(ngrsProdWarm.ms)} | Peak RSS: ${fmtMiB(ngrsProdWarm.peakRssMiB)} | Speedup: ${(ngProdWarm.ms / ngrsProdWarm.ms).toFixed(2)}x`);

  console.log('\n=== 2. NGMODULE DEV-SERVER BENCHMARK ===');
  const devCases = [
    { label: '@angular/build:dev-server (Cold)', clean: true, cmd: ARCHITECT_BIN, args: ['ngmodule-app:serve:development', '--port=0'], env: {} },
    { label: '@angular/build:dev-server (Warm)', clean: false, cmd: ARCHITECT_BIN, args: ['ngmodule-app:serve:development', '--port=0'], env: {} },
    { label: '@ngrs/build:dev-server typeCheck=true (Cold)', clean: true, cmd: process.execPath, args: [NGRS_BUILD_BIN, 'serve', '--port', '0'], env: { NGRS_TYPECHECK: '1' } },
    { label: '@ngrs/build:dev-server typeCheck=true (Warm)', clean: false, cmd: process.execPath, args: [NGRS_BUILD_BIN, 'serve', '--port', '0'], env: { NGRS_TYPECHECK: '1' } },
    { label: '@ngrs/build:dev-server typeCheck=async (Warm)', clean: false, cmd: process.execPath, args: [NGRS_BUILD_BIN, 'serve', '--port', '0'], env: { NGRS_TYPECHECK: 'async' } },
    { label: '@ngrs/build:dev-server typeCheck=false (Warm)', clean: false, cmd: process.execPath, args: [NGRS_BUILD_BIN, 'serve', '--port', '0'], env: { NGRS_TYPECHECK: '0' } },
  ];

  for (const c of devCases) {
    if (c.clean) fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
    const r = await runDevServerBench({ label: c.label, cmd: c.cmd, args: c.args, cwd: APP_DIR, env: c.env, editHtmlPath: info.firstFeatureHtml });
    console.log(
      `${r.label.padEnd(48)} | Ready: ${fmtMs(r.readyMs).padEnd(18)} | Peak RSS: ${fmtMiB(r.peakRssMiB).padEnd(10)} | Steady RSS: ${fmtMiB(r.steadyRssMiB).padEnd(10)} | HMR: ${fmtMs(r.hmrMs)}`,
    );
  }

  fs.rmSync(APP_DIR, { recursive: true, force: true });
}

main().catch((err) => {
  console.error(err);
  try { fs.rmSync(APP_DIR, { recursive: true, force: true }); } catch {}
  process.exit(1);
});
