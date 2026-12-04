#!/usr/bin/env node
/**
 * Real-World Heavy Enterprise Benchmark:
 *   NgModule + SharedModule + 19 Angular Material Modules (@angular/material + @angular/cdk)
 *   + Material SCSS Theme (@use '@angular/material' as mat) + moment + lodash + RxJS + ReactiveForms
 *
 *   @ngrs/build vs @angular/build (Production Build + Dev-Server Cold/Warm + Peak RSS + Steady RSS + HMR)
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

const SHARED_COMPS = Number(process.env.BENCH_SHARED || 100);
const FEATURE_MODULES = Number(process.env.BENCH_FEATURES || 50);
const COMPS_PER_FEATURE = Number(process.env.BENCH_PER_FEATURE || 10);
const TOTAL_COMPS = SHARED_COMPS + FEATURE_MODULES * COMPS_PER_FEATURE;
const APP_DIR = fs.mkdtempSync(path.join(os.tmpdir(), `ngrs-mat-ent-${TOTAL_COMPS}-`));

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}
function writeText(filePath, content) {
  ensureDir(path.dirname(filePath));
  fs.writeFileSync(filePath, content, 'utf8');
}

function generateMaterialEnterpriseApp(dir) {
  ensureDir(dir);
  fs.symlinkSync(BENCH_NODE_MODULES, path.join(dir, 'node_modules'), 'dir');

  writeText(
    path.join(dir, 'package.json'),
    JSON.stringify(
      {
        name: 'enterprise-material-app',
        version: '0.0.0',
        private: true,
        dependencies: {
          '@angular/cdk': '^21.2.0',
          '@angular/common': '21.2.26',
          '@angular/compiler': '21.2.26',
          '@angular/core': '21.2.26',
          '@angular/forms': '21.2.26',
          '@angular/material': '^21.2.0',
          '@angular/platform-browser': '21.2.26',
          '@angular/router': '21.2.26',
          lodash: '^4.17.21',
          moment: '^2.30.1',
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
          esModuleInterop: true,
          allowSyntheticDefaultImports: true,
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
          'mat-app': {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@angular/build:application',
                options: {
                  outputPath: 'dist/mat-app',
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
                  production: { buildTarget: 'mat-app:build:production' },
                  development: { buildTarget: 'mat-app:build:development' },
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
    `<!doctype html><html><head><meta charset="utf-8"><title>Material Enterprise Bench</title><base href="/"></head><body class="mat-typography"><app-root></app-root></body></html>`,
  );

  // Heavy SCSS with real Angular Material M3 theme + shared design tokens
  writeText(
    path.join(dir, 'src/styles/_tokens.scss'),
    `$space-xs: 4px;
$space-sm: 8px;
$space-md: 16px;
$space-lg: 24px;
$border-color: #e2e8f0;
$surface: #ffffff;

@mixin card-shell($pad: $space-md) {
  background: $surface;
  border: 1px solid $border-color;
  border-radius: 10px;
  padding: $pad;
}
`,
  );

  writeText(
    path.join(dir, 'src/styles.scss'),
    `@use '@angular/material' as mat;
@use 'tokens' as t;

html {
  color-scheme: light;
  @include mat.theme((
    color: mat.$azure-palette,
    typography: Roboto,
    density: 0,
  ));
}

body {
  margin: 0;
  font-family: Roboto, system-ui, sans-serif;
  background: #f8fafc;
}
`,
  );

  // MaterialModule re-exporting 19 Angular Material modules (just like real enterprise Angular apps!)
  writeText(
    path.join(dir, 'src/app/shared/material.module.ts'),
    `import { NgModule } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatCardModule } from '@angular/material/card';
import { MatCheckboxModule } from '@angular/material/checkbox';
import { MatChipsModule } from '@angular/material/chips';
import { MatNativeDateModule } from '@angular/material/core';
import { MatDatepickerModule } from '@angular/material/datepicker';
import { MatDialogModule } from '@angular/material/dialog';
import { MatDividerModule } from '@angular/material/divider';
import { MatFormFieldModule } from '@angular/material/form-field';
import { MatIconModule } from '@angular/material/icon';
import { MatInputModule } from '@angular/material/input';
import { MatMenuModule } from '@angular/material/menu';
import { MatPaginatorModule } from '@angular/material/paginator';
import { MatSelectModule } from '@angular/material/select';
import { MatSortModule } from '@angular/material/sort';
import { MatTableModule } from '@angular/material/table';
import { MatTabsModule } from '@angular/material/tabs';
import { MatToolbarModule } from '@angular/material/toolbar';
import { MatTooltipModule } from '@angular/material/tooltip';

const MAT_MODULES = [
  MatButtonModule,
  MatCardModule,
  MatCheckboxModule,
  MatChipsModule,
  MatDatepickerModule,
  MatDialogModule,
  MatDividerModule,
  MatFormFieldModule,
  MatIconModule,
  MatInputModule,
  MatMenuModule,
  MatNativeDateModule,
  MatPaginatorModule,
  MatSelectModule,
  MatSortModule,
  MatTableModule,
  MatTabsModule,
  MatToolbarModule,
  MatTooltipModule,
];

@NgModule({
  imports: MAT_MODULES,
  exports: MAT_MODULES,
})
export class MaterialModule {}
`,
  );

  // Shared service using moment + lodash + RxJS
  writeText(
    path.join(dir, 'src/app/shared/enterprise-data.service.ts'),
    `import { Injectable } from '@angular/core';
import { BehaviorSubject, Observable, map } from 'rxjs';
import moment from 'moment';
import * as _ from 'lodash';

export interface OrderRow {
  id: number;
  customer: string;
  category: string;
  amount: number;
  createdAt: string;
  active: boolean;
}

@Injectable({ providedIn: 'root' })
export class EnterpriseDataService {
  private readonly orders$ = new BehaviorSubject<OrderRow[]>([
    { id: 1, customer: 'Acme Corp', category: 'cloud', amount: 1250.5, createdAt: moment().format('YYYY-MM-DD'), active: true },
    { id: 2, customer: 'Globex', category: 'security', amount: 3420.0, createdAt: moment().subtract(1, 'day').format('YYYY-MM-DD'), active: true },
    { id: 3, customer: 'Initech', category: 'cloud', amount: 890.75, createdAt: moment().subtract(3, 'days').format('YYYY-MM-DD'), active: false },
  ]);

  getOrders(seed: number): Observable<OrderRow[]> {
    return this.orders$.pipe(
      map((rows) => {
        const cloned = _.cloneDeep(rows).map((r) => ({
          ...r,
          id: r.id + seed * 10,
          amount: r.amount + seed * 5,
        }));
        return _.orderBy(cloned, ['amount'], ['desc']);
      }),
    );
  }

  summarize(rows: OrderRow[]): { total: number; byCategory: Record<string, number> } {
    const grouped = _.groupBy(rows, 'category');
    const byCategory: Record<string, number> = {};
    for (const [k, list] of Object.entries(grouped)) {
      byCategory[k] = _.sumBy(list, 'amount');
    }
    return { total: _.sumBy(rows, 'amount'), byCategory };
  }
}
`,
  );

  // Shared pipes using moment
  writeText(
    path.join(dir, 'src/app/shared/moment-date.pipe.ts'),
    `import { Pipe, PipeTransform } from '@angular/core';
import moment from 'moment';

@Pipe({ name: 'momentDate', standalone: false })
export class MomentDatePipe implements PipeTransform {
  transform(value: string | Date | null | undefined, fmt = 'MMM D, YYYY'): string {
    return value ? moment(value).format(fmt) : '';
  }
}
`,
  );

  // Shared UI components using Angular Material
  const sharedImports = [`import { MomentDatePipe } from './moment-date.pipe';`];
  const sharedDecls = ['MomentDatePipe'];

  for (let s = 0; s < SHARED_COMPS; s++) {
    const sName = `mat-widget-${String(s).padStart(3, '0')}`;
    const sClass = `MatWidget${String(s).padStart(3, '0')}Component`;
    const base = path.join(dir, 'src/app/shared/ui', sName);

    writeText(
      `${base}.component.ts`,
      `import { Component, EventEmitter, Input, Output } from '@angular/core';
import moment from 'moment';

@Component({
  selector: 'app-${sName}',
  standalone: false,
  templateUrl: './${sName}.component.html',
  styleUrl: './${sName}.component.scss',
})
export class ${sClass} {
  @Input() title = '${sClass}';
  @Input() amount = 0;
  @Input() updatedAt = moment().toISOString();
  @Output() action = new EventEmitter<number>();
  trigger(): void { this.action.emit(this.amount); }
}
`,
    );
    writeText(
      `${base}.component.html`,
      `<mat-card class="widget-card">
  <mat-card-header>
    <mat-card-title>{{ title }}</mat-card-title>
    <mat-card-subtitle>{{ updatedAt | momentDate }}</mat-card-subtitle>
  </mat-card-header>
  <mat-card-content>
    <mat-chip-set><mat-chip>{{ amount | number:'1.2-2' }}</mat-chip></mat-chip-set>
  </mat-card-content>
  <mat-card-actions>
    <button mat-raised-button color="primary" matTooltip="Select item" (click)="trigger()">Select</button>
  </mat-card-actions>
</mat-card>
`,
    );
    writeText(
      `${base}.component.scss`,
      `@use 'tokens' as t;
.widget-card { @include t.card-shell(t.$space-sm); margin-bottom: t.$space-sm; }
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
import { MaterialModule } from './material.module';
${sharedImports.join('\n')}

const DECLARATIONS = [
  ${sharedDecls.join(',\n  ')}
];

@NgModule({
  declarations: DECLARATIONS,
  imports: [CommonModule, FormsModule, ReactiveFormsModule, RouterModule, MaterialModule],
  exports: [CommonModule, FormsModule, ReactiveFormsModule, RouterModule, MaterialModule, ...DECLARATIONS],
})
export class SharedModule {}
`,
  );

  // Generate FEATURE_MODULES lazy NgModules with MatTableDataSource, Material forms/tabs, moment, lodash
  const routeEntries = [];
  let firstFeatureHtml = '';

  for (let f = 0; f < FEATURE_MODULES; f++) {
    const fName = `feature-${String(f).padStart(3, '0')}`;
    const fClass = `Feature${String(f).padStart(3, '0')}`;
    const compImports = [];
    const compClasses = [];
    const pageTags = [];

    for (let c = 0; c < COMPS_PER_FEATURE; c++) {
      const idx = f * COMPS_PER_FEATURE + c;
      const cName = `screen-${String(idx).padStart(4, '0')}`;
      const cClass = `Screen${String(idx).padStart(4, '0')}Component`;
      const base = path.join(dir, 'src/app/features', fName, cName);
      const widgetA = `app-mat-widget-${String(idx % SHARED_COMPS).padStart(3, '0')}`;
      const widgetB = `app-mat-widget-${String((idx + 1) % SHARED_COMPS).padStart(3, '0')}`;

      writeText(
        `${base}.component.ts`,
        `import { Component, Input, OnInit, inject } from '@angular/core';
import { FormBuilder, Validators } from '@angular/forms';
import { MatTableDataSource } from '@angular/material/table';
import moment from 'moment';
import * as _ from 'lodash';
import { EnterpriseDataService, OrderRow } from '../../shared/enterprise-data.service';

@Component({
  selector: 'app-${cName}',
  standalone: false,
  templateUrl: './${cName}.component.html',
  styleUrl: './${cName}.component.scss',
})
export class ${cClass} implements OnInit {
  private readonly fb = inject(FormBuilder);
  private readonly data = inject(EnterpriseDataService);

  @Input() title = '${cClass}';
  readonly displayedColumns = ['id', 'customer', 'category', 'amount', 'createdAt'];
  readonly dataSource = new MatTableDataSource<OrderRow>([]);
  readonly categories = ['cloud', 'security', 'analytics'];
  searchText = '';
  totalAmount = 0;
  readonly todayLabel = moment().format('LLLL');

  readonly form = this.fb.group({
    customer: ['Customer ${idx}', [Validators.required, Validators.minLength(2)]],
    category: ['cloud', [Validators.required]],
    amount: [${idx * 25 + 100}, [Validators.required, Validators.min(1)]],
    active: [true],
  });

  ngOnInit(): void {
    this.data.getOrders(${idx}).subscribe((rows) => {
      this.dataSource.data = rows;
      this.totalAmount = this.data.summarize(rows).total;
    });
  }

  onWidgetAction(val: number): void {
    this.form.patchValue({ amount: _.round(val + 10, 2) });
  }

  save(): void {
    if (this.form.valid) {
      this.searchText = this.form.value.customer ?? '';
    }
  }
}
`,
      );

      const htmlPath = `${base}.component.html`;
      if (!firstFeatureHtml) firstFeatureHtml = htmlPath;
      writeText(
        htmlPath,
        `<mat-card class="screen-card">
  <mat-toolbar color="primary">
    <span>{{ title }} ({{ todayLabel }})</span>
    <span class="spacer"></span>
    <span>Total: {{ totalAmount | number:'1.2-2' }}</span>
  </mat-toolbar>

  <mat-tab-group>
    <mat-tab label="Overview">
      <div class="widgets-row">
        <${widgetA} [title]="title" [amount]="totalAmount" (action)="onWidgetAction($event)"></${widgetA}>
        <${widgetB} [title]="searchText || 'Summary'" [amount]="${idx * 10}" (action)="onWidgetAction($event)"></${widgetB}>
      </div>
      <mat-divider></mat-divider>
      <table mat-table [dataSource]="dataSource" class="mat-elevation-z1">
        <ng-container matColumnDef="id">
          <th mat-header-cell *matHeaderCellDef>ID</th>
          <td mat-cell *matCellDef="let row">{{ row.id }}</td>
        </ng-container>
        <ng-container matColumnDef="customer">
          <th mat-header-cell *matHeaderCellDef>Customer</th>
          <td mat-cell *matCellDef="let row">{{ row.customer }}</td>
        </ng-container>
        <ng-container matColumnDef="category">
          <th mat-header-cell *matHeaderCellDef>Category</th>
          <td mat-cell *matCellDef="let row">{{ row.category }}</td>
        </ng-container>
        <ng-container matColumnDef="amount">
          <th mat-header-cell *matHeaderCellDef>Amount</th>
          <td mat-cell *matCellDef="let row">{{ row.amount | number:'1.2-2' }}</td>
        </ng-container>
        <ng-container matColumnDef="createdAt">
          <th mat-header-cell *matHeaderCellDef>Date</th>
          <td mat-cell *matCellDef="let row">{{ row.createdAt | momentDate }}</td>
        </ng-container>
        <tr mat-header-row *matHeaderRowDef="displayedColumns"></tr>
        <tr mat-row *matRowDef="let row; columns: displayedColumns;"></tr>
      </table>
    </mat-tab>

    <mat-tab label="Editor">
      <form [formGroup]="form" (ngSubmit)="save()" class="edit-form">
        <mat-form-field appearance="outline">
          <mat-label>Customer</mat-label>
          <input matInput formControlName="customer" />
        </mat-form-field>
        <mat-form-field appearance="outline">
          <mat-label>Category</mat-label>
          <mat-select formControlName="category">
            <mat-option *ngFor="let cat of categories" [value]="cat">{{ cat }}</mat-option>
          </mat-select>
        </mat-form-field>
        <mat-form-field appearance="outline">
          <mat-label>Amount</mat-label>
          <input matInput type="number" formControlName="amount" />
        </mat-form-field>
        <mat-checkbox formControlName="active">Active</mat-checkbox>
        <button mat-flat-button color="accent" type="submit" [disabled]="form.invalid">Save</button>
      </form>
      <mat-form-field appearance="fill">
        <mat-label>Quick Search</mat-label>
        <input matInput [(ngModel)]="searchText" />
      </mat-form-field>
    </mat-tab>
  </mat-tab-group>
</mat-card>
`,
      );

      writeText(
        `${base}.component.scss`,
        `@use 'tokens' as t;
.screen-card {
  @include t.card-shell(t.$space-md);
  margin-bottom: t.$space-md;
  .spacer { flex: 1 1 auto; }
  .widgets-row { display: grid; grid-template-columns: 1fr 1fr; gap: t.$space-sm; padding: t.$space-sm 0; }
  .edit-form { display: flex; flex-wrap: wrap; gap: t.$space-sm; align-items: center; padding: t.$space-md 0; }
}
`,
      );

      compImports.push(`import { ${cClass} } from './${cName}.component';`);
      compClasses.push(cClass);
      pageTags.push(`    <app-${cName} [title]="'Screen ${idx}'"></app-${cName}>`);
    }

    writeText(
      path.join(dir, 'src/app/features', fName, `${fName}-page.component.ts`),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-${fName}-page',
  standalone: false,
  template: \`<div class="feature-page">\n${pageTags.join('\n')}\n  </div>\`,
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
  template: \`<mat-toolbar color="primary"><a mat-button routerLink="/feature-000">Dashboard</a></mat-toolbar><main><router-outlet></router-outlet></main>\`,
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
  { path: '', redirectTo: 'feature-000', pathMatch: 'full' },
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
    }, 240_000);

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
              fs.writeFileSync(editHtmlPath, origHtml.replace('Quick Search', 'Quick Search Updated'), 'utf8');
              setTimeout(() => { if (hmrMs === null) finish(); }, 25_000).unref();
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
  console.log(`\nGenerating Material + NgModule Enterprise App: 19 Angular Material modules + SharedModule (${SHARED_COMPS} UI comps) + ${FEATURE_MODULES} lazy Feature NgModules x ${COMPS_PER_FEATURE} comps = ${TOTAL_COMPS} components + moment + lodash + Material SCSS theme...`);
  const info = generateMaterialEnterpriseApp(APP_DIR);

  console.log('\n=== 1. MATERIAL + NGMODULE PRODUCTION BUILD ===');
  fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
  const ngProdCold = runTimedCommand(ARCHITECT_BIN, ['mat-app:build:production', '--output-path=dist/ng-prod'], { cwd: APP_DIR });
  console.log(`@angular/build (Cold): ${fmtMs(ngProdCold.ms)} | Peak RSS: ${fmtMiB(ngProdCold.peakRssMiB)}`);
  const ngProdWarm = runTimedCommand(ARCHITECT_BIN, ['mat-app:build:production', '--output-path=dist/ng-prod'], { cwd: APP_DIR });
  console.log(`@angular/build (Warm): ${fmtMs(ngProdWarm.ms)} | Peak RSS: ${fmtMiB(ngProdWarm.peakRssMiB)}`);

  fs.rmSync(path.join(APP_DIR, '.angular'), { recursive: true, force: true });
  const ngrsProdCold = runTimedCommand(process.execPath, [NGRS_BUILD_BIN, 'build', '--configuration', 'production', '--output-path', 'dist/ngrs-prod'], { cwd: APP_DIR });
  console.log(`@ngrs/build    (Cold): ${fmtMs(ngrsProdCold.ms)} | Peak RSS: ${fmtMiB(ngrsProdCold.peakRssMiB)} | Speedup: ${(ngProdCold.ms / ngrsProdCold.ms).toFixed(2)}x`);
  const ngrsProdWarm = runTimedCommand(process.execPath, [NGRS_BUILD_BIN, 'build', '--configuration', 'production', '--output-path', 'dist/ngrs-prod'], { cwd: APP_DIR });
  console.log(`@ngrs/build    (Warm): ${fmtMs(ngrsProdWarm.ms)} | Peak RSS: ${fmtMiB(ngrsProdWarm.peakRssMiB)} | Speedup: ${(ngProdWarm.ms / ngrsProdWarm.ms).toFixed(2)}x`);

  console.log('\n=== 2. MATERIAL + NGMODULE DEV-SERVER ===');
  const devCases = [
    { label: '@angular/build:dev-server (Cold)', clean: true, cmd: ARCHITECT_BIN, args: ['mat-app:serve:development', '--port=0'], env: {} },
    { label: '@angular/build:dev-server (Warm)', clean: false, cmd: ARCHITECT_BIN, args: ['mat-app:serve:development', '--port=0'], env: {} },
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
