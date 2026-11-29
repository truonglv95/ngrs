#!/usr/bin/env node
/**
 * Real-World Head-to-Head Performance Benchmark Suite:
 *   `ngrs` (Rust + tsrs + Rust Ivy Linker + Vite 8 Rolldown + Oxc + LightningCSS)
 *     vs
 *   Official Angular Toolchain (`@angular/compiler-cli` + `typescript` + `@babel/core` + `@angular/build`)
 *
 * Usage:
 *   node benchmarks/run-benchmarks.mjs           # Full benchmark suite (warmup + 5/10 iterations)
 *   node benchmarks/run-benchmarks.mjs --quick   # Fast 1-iteration verification pass
 */

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const __filename = fileURLToPath(import.meta.url);
const BENCH_DIR = path.dirname(__filename);
const REPO_ROOT = path.resolve(BENCH_DIR, '..');
const TMP_DIR = path.join(os.tmpdir(), 'ngrs-bench.noindex');
const RESULTS_PATH = path.join(BENCH_DIR, 'results.json');

const QUICK_MODE = process.argv.includes('--quick');
const WORKER_MODE = process.argv.find((a) => a.startsWith('--worker='))?.split('=')[1] ?? null;

const reqRoot = createRequire(path.join(REPO_ROOT, 'package.json'));
const reqBench = createRequire(path.join(BENCH_DIR, 'package.json'));

const NGRS_BIN = path.join(REPO_ROOT, 'target', 'release', 'ngrs');
const NGRS_BUILD_BIN = path.join(REPO_ROOT, 'packages', 'build', 'bin', 'ngrs-build.mjs');
const NGC_BIN = path.join(BENCH_DIR, 'node_modules', '.bin', 'ngc');
const ARCHITECT_BIN = path.join(BENCH_DIR, 'node_modules', '.bin', 'architect');

// ============================================================================
// Statistics & OS Measurement Helpers
// ============================================================================

function computeStats(samplesMs, rssSamplesMiB = []) {
  const sorted = [...samplesMs].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  const medianMs =
    sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
  const minMs = sorted[0];
  const maxMs = sorted[sorted.length - 1];
  const meanMs = sorted.reduce((s, x) => s + x, 0) / sorted.length;

  let peakRssMiB = null;
  if (rssSamplesMiB.length > 0) {
    const sortedRss = [...rssSamplesMiB].sort((a, b) => a - b);
    const rssMid = Math.floor(sortedRss.length / 2);
    peakRssMiB =
      sortedRss.length % 2 === 1
        ? sortedRss[rssMid]
        : (sortedRss[rssMid - 1] + sortedRss[rssMid]) / 2;
  }

  return {
    iterations: samplesMs.length,
    medianMs: round2(medianMs),
    minMs: round2(minMs),
    maxMs: round2(maxMs),
    meanMs: round2(meanMs),
    samplesMs: samplesMs.map(round2),
    peakRssMiB: peakRssMiB !== null ? round2(peakRssMiB) : null,
  };
}

function round2(n) {
  return Math.round(n * 100) / 100;
}

/**
 * Runs a command under `/usr/bin/time -l` (macOS) to capture exact kernel-reported
 * `maximum resident set size` (in bytes on macOS arm64 -> converted to MiB) and wall-clock ms.
 */
function runTimedSubprocess(cmd, args, options = {}) {
  const useMacTime = process.platform === 'darwin' && fs.existsSync('/usr/bin/time');
  const execCmd = useMacTime ? '/usr/bin/time' : cmd;
  const execArgs = useMacTime ? ['-l', cmd, ...args] : args;

  const t0 = performance.now();
  const res = spawnSync(execCmd, execArgs, {
    cwd: options.cwd ?? REPO_ROOT,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    env: { ...process.env, ...(options.env || {}) },
  });
  const wallMs = performance.now() - t0;

  if (res.status !== 0) {
    throw new Error(
      `Command failed (exit ${res.status}): ${cmd} ${args.join(' ')}\nSTDOUT:\n${res.stdout}\nSTDERR:\n${res.stderr}`,
    );
  }

  let peakRssMiB = null;
  if (useMacTime && res.stderr) {
    const match = res.stderr.match(/(\d+)\s+maximum resident set size/);
    if (match) {
      // On macOS (Darwin), `ru_maxrss` reported by `/usr/bin/time -l` is in bytes.
      peakRssMiB = Number(match[1]) / (1024 * 1024);
    }
  }

  return {
    wallMs,
    peakRssMiB,
    stdout: res.stdout,
    stderr: res.stderr,
  };
}

function collectSystemInfo() {
  const safeExec = (cmd) => {
    try {
      return execFileSync('/bin/sh', ['-c', cmd], { encoding: 'utf8' }).trim();
    } catch {
      return 'unknown';
    }
  };

  const vitePkg = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, 'node_modules', 'vite', 'package.json'), 'utf8'),
  );
  const ngCorePkg = JSON.parse(
    fs.readFileSync(
      path.join(BENCH_DIR, 'node_modules', '@angular', 'core', 'package.json'),
      'utf8',
    ),
  );
  const ngCompilerCliPkg = JSON.parse(
    fs.readFileSync(
      path.join(BENCH_DIR, 'node_modules', '@angular', 'compiler-cli', 'package.json'),
      'utf8',
    ),
  );
  const ngBuildPkg = JSON.parse(
    fs.readFileSync(
      path.join(BENCH_DIR, 'node_modules', '@angular', 'build', 'package.json'),
      'utf8',
    ),
  );
  const babelPkg = JSON.parse(
    fs.readFileSync(
      path.join(BENCH_DIR, 'node_modules', '@babel', 'core', 'package.json'),
      'utf8',
    ),
  );
  const tsPkg = JSON.parse(
    fs.readFileSync(
      path.join(BENCH_DIR, 'node_modules', 'typescript', 'package.json'),
      'utf8',
    ),
  );

  return {
    timestamp: new Date().toISOString(),
    arch: safeExec('uname -m'),
    osProductName: safeExec('sw_vers -productName'),
    osVersion: safeExec('sw_vers -productVersion'),
    osBuild: safeExec('sw_vers -buildVersion'),
    cpuBrand: safeExec('sysctl -n machdep.cpu.brand_string'),
    cpuTotalCores: Number(safeExec('sysctl -n hw.ncpu')) || os.cpus().length,
    cpuPerfCores: Number(safeExec('sysctl -n hw.perflevel0.logicalcpu')) || null,
    cpuEffCores: Number(safeExec('sysctl -n hw.perflevel1.logicalcpu')) || null,
    ramGiB: Math.round(os.totalmem() / (1024 * 1024 * 1024)),
    rustcVersion: safeExec('rustc --version'),
    nodeVersion: process.version,
    versions: {
      ngrs: reqRoot('@ngrs/compiler').version(),
      tsrs: '7.1.0-beta.tsrs5',
      vite: vitePkg.version,
      rolldown: safeExec(
        `node --input-type=module -e 'import * as v from "vite"; process.stdout.write(String(v.rolldownVersion || ""))'`,
      ),
      angularCore: ngCorePkg.version,
      angularCompilerCli: ngCompilerCliPkg.version,
      angularBuild: ngBuildPkg.version,
      typescript: tsPkg.version,
      babelCore: babelPkg.version,
    },
  };
}

function countFilesByExt(dir) {
  const counts = { ts: 0, js: 0, dts: 0, html: 0, css: 0, scss: 0, totalLines: 0, totalBytes: 0 };
  if (!fs.existsSync(dir)) return counts;

  const stack = [dir];
  while (stack.length > 0) {
    const cur = stack.pop();
    for (const entry of fs.readdirSync(cur, { withFileTypes: true })) {
      if (entry.name === 'node_modules' || entry.name.startsWith('dist') || entry.name === '.angular') {
        continue;
      }
      const full = path.join(cur, entry.name);
      if (entry.isDirectory()) {
        stack.push(full);
      } else if (entry.isFile()) {
        const content = fs.readFileSync(full, 'utf8');
        const lines = content.split('\n').length;
        counts.totalBytes += Buffer.byteLength(content, 'utf8');
        if (entry.name.endsWith('.d.ts')) {
          counts.dts += 1;
        } else if (entry.name.endsWith('.ts')) {
          counts.ts += 1;
          counts.totalLines += lines;
        } else if (entry.name.endsWith('.js')) {
          counts.js += 1;
        } else if (entry.name.endsWith('.html')) {
          counts.html += 1;
          counts.totalLines += lines;
        } else if (entry.name.endsWith('.css')) {
          counts.css += 1;
          counts.totalLines += lines;
        } else if (entry.name.endsWith('.scss')) {
          counts.scss += 1;
          counts.totalLines += lines;
        }
      }
    }
  }
  return counts;
}

function measureDistBundleSizes(browserDir) {
  let jsBytes = 0;
  let jsGzipBytes = 0;
  let cssBytes = 0;
  let cssGzipBytes = 0;
  let jsFiles = 0;
  let cssFiles = 0;

  if (fs.existsSync(browserDir)) {
    const stack = [browserDir];
    while (stack.length > 0) {
      const cur = stack.pop();
      for (const entry of fs.readdirSync(cur, { withFileTypes: true })) {
        const full = path.join(cur, entry.name);
        if (entry.isDirectory()) {
          stack.push(full);
        } else if (entry.isFile()) {
          const buf = fs.readFileSync(full);
          if (entry.name.endsWith('.js')) {
            jsFiles += 1;
            jsBytes += buf.byteLength;
            jsGzipBytes += gzipSync(buf).byteLength;
          } else if (entry.name.endsWith('.css')) {
            cssFiles += 1;
            cssBytes += buf.byteLength;
            cssGzipBytes += gzipSync(buf).byteLength;
          }
        }
      }
    }
  }

  return {
    jsFiles,
    cssFiles,
    jsKB: round2(jsBytes / 1000),
    cssKB: round2(cssBytes / 1000),
    totalKB: round2((jsBytes + cssBytes) / 1000),
    totalGzipKB: round2((jsGzipBytes + cssGzipBytes) / 1000),
  };
}

// ============================================================================
// Realistic Angular Project Generator (Suites 1, 3, and 4)
// ============================================================================

/**
 * Generates a realistic standalone Angular 21 application importing real `@angular/core`,
 * `@angular/common`, `@angular/router`, `@angular/forms`, and `@angular/platform-browser`.
 *
 * @param {object} cfg
 * @param {string} cfg.dir - Project root directory
 * @param {number} cfg.featureCount - Number of feature areas
 * @param {number} cfg.componentsPerFeature - Components per feature area (when hasRootShell=false, feature 0 has 1 fewer if exact total needed)
 * @param {number} cfg.totalComponents - Exact total number of `@Component` classes to generate
 * @param {boolean} [cfg.withAngularCli] - Generate `angular.json`, `index.html`, `styles.scss`, and lazy router config
 */
function generateAngularApp({
  dir,
  featureCount,
  totalComponents,
  withAngularCli = false,
  useScssComponents = false,
}) {
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(path.join(dir, 'src', 'app', 'shared'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'public'), { recursive: true });
  if (useScssComponents) {
    fs.mkdirSync(path.join(dir, 'src', 'styles'), { recursive: true });
    fs.writeFileSync(
      path.join(dir, 'src', 'styles', '_tokens.scss'),
      `$brand-accent: #0b57d0;\n$card-radius: 8px;\n@mixin card-surface {\n  border: 1px solid #d0d7de;\n  border-radius: $card-radius;\n  background: #ffffff;\n}\n`,
    );
  }

  // Symlink `benchmarks/node_modules` so real `@angular/*` packages resolve identically
  fs.symlinkSync(
    path.join(BENCH_DIR, 'node_modules'),
    path.join(dir, 'node_modules'),
    'dir',
  );

  // Shared DI Services, Attribute Directive, and Pipes
  fs.writeFileSync(
    path.join(dir, 'src', 'app', 'shared', 'metrics.service.ts'),
    `import { Injectable, computed, signal } from '@angular/core';

export type HealthStatus = 'healthy' | 'degraded' | 'critical';

export interface MetricRecord {
  readonly id: number;
  readonly code: string;
  readonly title: string;
  readonly latencyMs: number;
  readonly throughput: number;
  readonly updatedAt: string;
  readonly status: HealthStatus;
}

@Injectable({ providedIn: 'root' })
export class MetricsService {
  readonly region = signal<string>('us-west-2');
  readonly records = signal<MetricRecord[]>([
    {
      id: 1,
      code: 'API-01',
      title: 'Edge Gateway',
      latencyMs: 12.4,
      throughput: 18420,
      updatedAt: '2026-11-25T00:00:00Z',
      status: 'healthy',
    },
    {
      id: 2,
      code: 'DB-02',
      title: 'Primary Replica',
      latencyMs: 41.8,
      throughput: 6390,
      updatedAt: '2026-11-25T00:05:00Z',
      status: 'degraded',
    },
    {
      id: 3,
      code: 'QUEUE-03',
      title: 'Event Stream',
      latencyMs: 95.1,
      throughput: 2150,
      updatedAt: '2026-11-25T00:10:00Z',
      status: 'critical',
    },
  ]);

  readonly averageLatency = computed(() => {
    const list = this.records();
    if (list.length === 0) return 0;
    return list.reduce((sum, item) => sum + item.latencyMs, 0) / list.length;
  });

  readonly totalThroughput = computed(() =>
    this.records().reduce((sum, item) => sum + item.throughput, 0),
  );

  byStatus(status: HealthStatus): MetricRecord[] {
    return this.records().filter((item) => item.status === status);
  }
}
`,
  );

  fs.writeFileSync(
    path.join(dir, 'src', 'app', 'shared', 'highlight.directive.ts'),
    `import { Directive, computed, input } from '@angular/core';

@Directive({
  selector: '[appHighlight]',
  standalone: true,
  host: {
    '[attr.data-tone]': 'appHighlight()',
    '[class.is-elevated]': 'elevated()',
    '[style.border-left-width]': 'borderWidth()',
  },
})
export class HighlightDirective {
  readonly appHighlight = input<string>('neutral');
  readonly elevated = input<boolean>(false);
  readonly borderWidth = computed(() => (this.elevated() ? '4px' : '1px'));
}
`,
  );

  fs.writeFileSync(
    path.join(dir, 'src', 'app', 'shared', 'status-label.pipe.ts'),
    `import { Pipe, PipeTransform } from '@angular/core';
import { HealthStatus } from './metrics.service';

@Pipe({
  name: 'statusLabel',
  standalone: true,
})
export class StatusLabelPipe implements PipeTransform {
  transform(status: HealthStatus, prefix = 'STATE'): string {
    switch (status) {
      case 'healthy':
        return \`\${prefix}: OPERATIONAL\`;
      case 'degraded':
        return \`\${prefix}: DEGRADED\`;
      case 'critical':
        return \`\${prefix}: INCIDENT\`;
    }
  }
}
`,
  );

  fs.writeFileSync(
    path.join(dir, 'src', 'app', 'shared', 'short-num.pipe.ts'),
    `import { Pipe, PipeTransform } from '@angular/core';

@Pipe({
  name: 'shortNum',
  standalone: true,
})
export class ShortNumPipe implements PipeTransform {
  transform(value: number, unit = ''): string {
    const formatted = value >= 1000 ? \`\${(value / 1000).toFixed(1)}k\` : value.toFixed(1);
    return unit ? \`\${formatted} \${unit}\` : formatted;
  }
}
`,
  );

  // Distribute `totalComponents - 1` across `featureCount` feature directories (+ 1 root `AppComponent` = exact `totalComponents`)
  const remaining = totalComponents - 1;
  const basePerFeature = Math.floor(remaining / featureCount);
  const extraFeatures = remaining % featureCount;

  const featureEntryComponents = [];

  for (let f = 0; f < featureCount; f++) {
    const countInFeature = basePerFeature + (f < extraFeatures ? 1 : 0);
    if (countInFeature <= 0) continue;

    const featSlug = `feature-${String(f + 1).padStart(2, '0')}`;
    const featClassPrefix = `Feature${String(f + 1).padStart(2, '0')}`;
    const featDir = path.join(dir, 'src', 'app', 'features', featSlug);
    fs.mkdirSync(featDir, { recursive: true });

    // Generate from leaf (`countInFeature - 1`) up to feature dashboard (`0`)
    for (let c = countInFeature - 1; c >= 0; c--) {
      const compSlug = `widget-${String(c + 1).padStart(2, '0')}`;
      const compClass = `${featClassPrefix}Widget${String(c + 1).padStart(2, '0')}Component`;
      const compSelector = `app-${featSlug}-${compSlug}`;

      const isLeaf = c === countInFeature - 1;
      const isDeferHost = !isLeaf && c === countInFeature - 2;
      const childIdx = c + 1;
      const childSlug = `widget-${String(childIdx + 1).padStart(2, '0')}`;
      const childClass = `${featClassPrefix}Widget${String(childIdx + 1).padStart(2, '0')}Component`;
      const childSelector = `app-${featSlug}-${childSlug}`;

      const childImportLine = !isLeaf
        ? `import { ${childClass} } from './${childSlug}.component';\n`
        : '';
      const childImportsEntry = !isLeaf ? `, ${childClass}` : '';

      let childTemplateSnippet = '';
      if (isDeferHost) {
        childTemplateSnippet = `
  @defer (on viewport) {
    <${childSelector}
      [heading]="heading() + ' Detail'"
      [threshold]="threshold() + 5"
      (inspectRecord)="onChildInspect($event)" />
  } @placeholder {
    <div class="defer-placeholder">Preparing detail telemetry...</div>
  }`;
      } else if (!isLeaf) {
        childTemplateSnippet = `
  <div class="nested-slot">
    <${childSelector}
      [heading]="heading() + ' Subpanel'"
      [threshold]="threshold()"
      (inspectRecord)="onChildInspect($event)" />
  </div>`;
      }

      const htmlContent = `<section class="widget-card" [appHighlight]="tone()" [elevated]="expanded()">
  <header class="widget-header">
    <h3>{{ heading() | uppercase }}</h3>
    <span class="region-tag">{{ region() }} · {{ scaledAverage() | number:'1.1-2' }} ms</span>
    <button type="button" class="toggle-btn" (click)="toggleExpanded()">
      {{ expanded() ? 'Collapse' : 'Expand' }}
    </button>
  </header>

  @if (expanded()) {
    <div class="summary-bar">
      <span>Throughput: {{ totalThroughput() | shortNum:'req/s' }}</span>
      <span>Threshold: {{ threshold() | shortNum:'ms' }}</span>
      <span>Selected: {{ selectedCount() }}</span>
    </div>

    <ul class="record-list">
      @for (row of filteredRecords(); track row.id; let idx = $index) {
        <li class="record-row" (click)="selectRecord(row)">
          <span class="row-index">#{{ idx + 1 }}</span>
          <strong class="row-title">{{ row.code }} — {{ row.title }}</strong>
          <span class="row-metric">{{ row.latencyMs | shortNum:'ms' }}</span>
          @switch (row.status) {
            @case ('healthy') {
              <span class="badge badge-healthy">{{ row.status | statusLabel:'OK' }}</span>
            }
            @case ('degraded') {
              <span class="badge badge-degraded">{{ row.status | statusLabel:'WARN' }}</span>
            }
            @default {
              <span class="badge badge-critical">{{ row.status | statusLabel:'ALERT' }}</span>
            }
          }
        </li>
      } @empty {
        <li class="record-empty">No telemetry records match current filter.</li>
      }
    </ul>
  } @else {
    <p class="collapsed-hint">Panel collapsed ({{ filteredRecords().length }} records hidden)</p>
  }
${childTemplateSnippet}
</section>
`;

      const styleExt = useScssComponents ? 'scss' : 'css';
      const styleContent = useScssComponents
        ? `@use 'tokens' as *;
:host {
  display: block;
  margin-bottom: 12px;
}
.widget-card {
  @include card-surface;
  padding: 12px 16px;
  &:hover { border-color: $brand-accent; }
}
.widget-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.badge-healthy { color: #1a7f37; font-weight: 600; }
.badge-degraded { color: #9a6700; font-weight: 600; }
.badge-critical { color: #cf222e; font-weight: 700; }
@media (max-width: 768px) {
  .widget-header { flex-direction: column; align-items: flex-start; }
}
`
        : `:host {
  display: block;
  margin-bottom: 12px;
}
.widget-card {
  border: 1px solid #d0d7de;
  border-radius: 8px;
  padding: 12px 16px;
  background: #ffffff;
}
.widget-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.badge-healthy { color: #1a7f37; font-weight: 600; }
.badge-degraded { color: #9a6700; font-weight: 600; }
.badge-critical { color: #cf222e; font-weight: 700; }
@media (max-width: 768px) {
  .widget-header { flex-direction: column; align-items: flex-start; }
}
`;

      const tsContent = `import { Component, computed, inject, input, output, signal } from '@angular/core';
import { DecimalPipe, UpperCasePipe } from '@angular/common';
import { HighlightDirective } from '../../shared/highlight.directive';
import { MetricRecord, MetricsService } from '../../shared/metrics.service';
import { ShortNumPipe } from '../../shared/short-num.pipe';
import { StatusLabelPipe } from '../../shared/status-label.pipe';
${childImportLine}
@Component({
  selector: '${compSelector}',
  standalone: true,
  imports: [
    UpperCasePipe,
    DecimalPipe,
    HighlightDirective,
    ShortNumPipe,
    StatusLabelPipe${childImportsEntry},
  ],
  templateUrl: './${compSlug}.component.html',
  styleUrl: './${compSlug}.component.${styleExt}',
})
export class ${compClass} {
  private readonly metrics = inject(MetricsService);

  readonly heading = input<string>('${featClassPrefix} ${compSlug}');
  readonly threshold = input<number>(${15 + ((f * 7 + c * 3) % 60)});
  readonly inspectRecord = output<number>();

  readonly expanded = signal<boolean>(true);
  readonly selectedCount = signal<number>(0);
  readonly region = this.metrics.region;
  readonly totalThroughput = this.metrics.totalThroughput;

  readonly scaledAverage = computed(
    () => this.metrics.averageLatency() + this.selectedCount() * 0.25,
  );
  readonly tone = computed(() =>
    this.scaledAverage() > this.threshold() ? 'warning' : 'healthy',
  );
  readonly filteredRecords = computed(() =>
    this.metrics.records().filter((rec) => rec.latencyMs >= 0),
  );

  toggleExpanded(): void {
    this.expanded.update((prev) => !prev);
  }

  selectRecord(record: MetricRecord): void {
    this.selectedCount.update((n) => n + 1);
    this.inspectRecord.emit(record.id);
  }

  onChildInspect(recordId: number): void {
    this.inspectRecord.emit(recordId);
  }
}
`;

      fs.writeFileSync(path.join(featDir, `${compSlug}.component.html`), htmlContent);
      fs.writeFileSync(path.join(featDir, `${compSlug}.component.${styleExt}`), styleContent);
      fs.writeFileSync(path.join(featDir, `${compSlug}.component.ts`), tsContent);

      if (c === 0) {
        featureEntryComponents.push({
          featSlug,
          compSlug,
          compClass,
          compSelector,
          relImport: `./features/${featSlug}/${compSlug}.component`,
        });
      }
    }
  }

  // Root AppComponent
  if (withAngularCli) {
    // Use Angular Router lazy feature routes + eager dashboard overview for realistic production app bundling
    const routesLines = featureEntryComponents
      .map(
        (fe, idx) =>
          `  { path: '${fe.featSlug}', loadComponent: () => import('${fe.relImport}').then((m) => m.${fe.compClass}) },` +
          (idx === 0 ? `\n  { path: '', pathMatch: 'full', redirectTo: '${fe.featSlug}' },` : ''),
      )
      .join('\n');

    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.routes.ts'),
      `import { Routes } from '@angular/router';

export const appRoutes: Routes = [
${routesLines}
];
`,
    );

    const eagerEntry = featureEntryComponents[0];
    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.component.html'),
      `<div class="app-shell">
  <header class="app-topbar">
    <h1>{{ appTitle() }}</h1>
    <nav class="app-nav">
      @for (link of navLinks; track link.path) {
        <a [routerLink]="link.path">{{ link.label }}</a>
      }
    </nav>
  </header>
  <main class="app-content">
    <${eagerEntry.compSelector} [heading]="appTitle()" />
    <router-outlet />
  </main>
</div>
`,
    );
    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.component.css'),
      `:host { display: block; min-height: 100vh; }\n.app-shell { max-width: 1280px; margin: 0 auto; padding: 16px; }\n.app-nav { display: flex; gap: 12px; flex-wrap: wrap; }\n`,
    );
    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.component.ts'),
      `import { Component, signal } from '@angular/core';
import { RouterLink, RouterOutlet } from '@angular/router';
import { FormsModule } from '@angular/forms';
import { ${eagerEntry.compClass} } from '${eagerEntry.relImport}';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink, FormsModule, ${eagerEntry.compClass}],
  templateUrl: './app.component.html',
  styleUrl: './app.component.css',
})
export class AppComponent {
  readonly appTitle = signal('Enterprise Operations Console');
  readonly navLinks = [
${featureEntryComponents.map((fe) => `    { path: '/${fe.featSlug}', label: '${fe.featSlug.toUpperCase()}' },`).join('\n')}
  ];
}
`,
    );

    fs.writeFileSync(
      path.join(dir, 'src', 'main.ts'),
      `import { bootstrapApplication } from '@angular/platform-browser';
import { provideRouter } from '@angular/router';
import { AppComponent } from './app/app.component';
import { appRoutes } from './app/app.routes';

bootstrapApplication(AppComponent, {
  providers: [provideRouter(appRoutes)],
}).catch((err) => console.error(err));
`,
    );

    fs.writeFileSync(path.join(dir, 'public', 'favicon.ico'), 'ICON');
    fs.writeFileSync(
      path.join(dir, 'src', 'index.html'),
      `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Enterprise Operations Console</title>
  <base href="/">
  <meta name="viewport" content="width=device-width, initial-scale=1">
</head>
<body>
  <app-root></app-root>
</body>
</html>
`,
    );
    fs.writeFileSync(
      path.join(dir, 'src', 'styles.scss'),
      `$brand-primary: #0b57d0;
$surface-bg: #f6f8fa;

* { box-sizing: border-box; }
body {
  margin: 0;
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
  background: $surface-bg;
  color: #1f2328;
}
a { color: $brand-primary; text-decoration: none; }
`,
    );

    fs.writeFileSync(
      path.join(dir, 'tsconfig.app.json'),
      JSON.stringify(
        {
          compilerOptions: {
            target: 'ES2022',
            module: 'ES2022',
            moduleResolution: 'bundler',
            experimentalDecorators: true,
            strict: true,
            skipLibCheck: true,
            types: [],
          },
          angularCompilerOptions: {
            strictTemplates: true,
            strictInjectionParameters: true,
            strictInputAccessModifiers: true,
          },
          files: ['src/main.ts'],
        },
        null,
        2,
      ),
    );

    fs.writeFileSync(
      path.join(dir, 'angular.json'),
      JSON.stringify(
        {
          version: 1,
          projects: {
            'enterprise-app': {
              projectType: 'application',
              root: '',
              sourceRoot: 'src',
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
                    ...(useScssComponents
                      ? { stylePreprocessorOptions: { includePaths: ['src/styles'] } }
                      : {}),
                    assets: [{ glob: '**/*', input: 'public' }],
                    styles: ['src/styles.scss'],
                    scripts: [],
                  },
                  configurations: {
                    production: {
                      optimization: true,
                      outputHashing: 'all',
                      sourceMap: false,
                    },
                  },
                  defaultConfiguration: 'production',
                },
              },
            },
          },
        },
        null,
        2,
      ),
    );
  } else {
    // Direct static import tree from `AppComponent` so all `totalComponents` are reachable from `src/main.ts`
    const importLines = featureEntryComponents
      .map((fe) => `import { ${fe.compClass} } from '${fe.relImport}';`)
      .join('\n');
    const importsList = featureEntryComponents.map((fe) => fe.compClass).join(', ');
    const templateTags = featureEntryComponents
      .map(
        (fe, idx) =>
          `    <${fe.compSelector} [heading]="'Section ${idx + 1}'" (inspectRecord)="onInspect($event)" />`,
      )
      .join('\n');

    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.component.html'),
      `<main class="dashboard-root">
  <h1>{{ title() }} (Last Inspected: {{ lastInspected() }})</h1>
  <div class="feature-grid">
${templateTags}
  </div>
</main>
`,
    );
    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.component.css'),
      `:host { display: block; padding: 16px; }\n.feature-grid { display: grid; gap: 16px; }\n`,
    );
    fs.writeFileSync(
      path.join(dir, 'src', 'app', 'app.component.ts'),
      `import { Component, signal } from '@angular/core';
${importLines}

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [${importsList}],
  templateUrl: './app.component.html',
  styleUrl: './app.component.css',
})
export class AppComponent {
  readonly title = signal<string>('Telemetry Workspace');
  readonly lastInspected = signal<number>(0);

  onInspect(id: number): void {
    this.lastInspected.set(id);
  }
}
`,
    );

    fs.writeFileSync(
      path.join(dir, 'src', 'main.ts'),
      `import { bootstrapApplication } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';

bootstrapApplication(AppComponent).catch((err) => console.error(err));
`,
    );
  }

  for (const tool of ['ngrs', 'ngc']) {
    fs.writeFileSync(
      path.join(dir, `tsconfig.${tool}.json`),
      JSON.stringify(
        {
          compilerOptions: {
            target: 'ES2022',
            module: 'ES2022',
            moduleResolution: 'bundler',
            experimentalDecorators: true,
            strict: true,
            declaration: true,
            skipLibCheck: true,
            rootDir: './src',
            outDir: `./dist-${tool}`,
            types: [],
          },
          angularCompilerOptions: {
            strictTemplates: true,
            strictInjectionParameters: true,
            strictInputAccessModifiers: true,
          },
          files: ['src/main.ts'],
        },
        null,
        2,
      ),
    );
  }

  return countFilesByExt(path.join(dir, 'src'));
}

// ============================================================================
// Isolated Memory Subprocess Workers (Suites 2 & 3 RSS Measurement)
// ============================================================================

async function executeWorkerMode(mode) {
  if (mode === 'link-rust') {
    const napi = reqRoot('@ngrs/compiler');
    const bundles = loadAngularFesmBundles();
    const candidates = bundles
      .filter((b) => napi.needsLinking(b.fullPath, b.source))
      .map((b) => ({ path: b.fullPath, content: b.source }));
    const results = napi.linkFiles(candidates, { sourceMapping: true });
    const linked = results.filter((r) => r.linked).length;
    assert.ok(linked > 0);
    return;
  }

  if (mode === 'link-babel') {
    const babel = reqBench('@babel/core');
    const linkerMain = await import(reqBench.resolve('@angular/compiler-cli/linker'));
    const linkerBabel = await import(reqBench.resolve('@angular/compiler-cli/linker/babel'));
    const compilerCli = await import(reqBench.resolve('@angular/compiler-cli'));
    const fsInst = new compilerCli.NodeJSFileSystem();
    const logger = new compilerCli.ConsoleLogger(compilerCli.LogLevel.error);
    const bundles = loadAngularFesmBundles();
    let linked = 0;
    for (const b of bundles) {
      if (linkerMain.needsLinking(b.fullPath, b.source)) {
        const plugin = linkerBabel.createEs2015LinkerPlugin({
          fileSystem: fsInst,
          logger,
          sourceMapping: true,
        });
        const out = babel.transformSync(b.source, {
          filename: b.fullPath,
          plugins: [plugin],
          compact: false,
          configFile: false,
          babelrc: false,
          sourceMaps: true,
        });
        if (out?.code) linked += 1;
      }
    }
    assert.ok(linked > 0);
    return;
  }

  if (mode === 'incr-rust') {
    const napi = reqRoot('@ngrs/compiler');
    const appDir = path.join(TMP_DIR, 'suite1-medium-150');
    const comp = napi.NgrsProgram.open(path.join(appDir, 'tsconfig.ngrs.json'), {
      hmr: true,
      sourceMap: false,
    });
    const htmlFile = path.join(
      appDir,
      'src',
      'app',
      'features',
      'feature-01',
      'widget-01.component.html',
    );
    const orig = fs.readFileSync(htmlFile, 'utf8');
    try {
      fs.writeFileSync(htmlFile, orig.replace('Throughput:', 'Throughput [RSS]:'));
      const res = comp.rebuild([htmlFile]);
      assert.equal(res.exitCode, 0);
    } finally {
      fs.writeFileSync(htmlFile, orig);
    }
    return;
  }

  if (mode === 'incr-ts') {
    const compilerCli = await import(reqBench.resolve('@angular/compiler-cli'));
    const appDir = path.join(TMP_DIR, 'suite1-medium-150');
    const parsed = compilerCli.readConfiguration(path.join(appDir, 'tsconfig.ngc.json'));
    const host1 = compilerCli.createCompilerHost({ options: parsed.options });
    host1.writeFile = () => {};
    const prog1 = new compilerCli.NgtscProgram(parsed.rootNames, parsed.options, host1);
    await prog1.compiler.analyzeAsync();
    prog1.emit();

    const htmlFile = path.join(
      appDir,
      'src',
      'app',
      'features',
      'feature-01',
      'widget-01.component.html',
    );
    const orig = fs.readFileSync(htmlFile, 'utf8');
    try {
      fs.writeFileSync(htmlFile, orig.replace('Throughput:', 'Throughput [RSS]:'));
      const oldTsProg = prog1.getTsProgram();
      const host2 = compilerCli.createCompilerHost({ options: parsed.options });
      const origGetSf = host2.getSourceFile.bind(host2);
      host2.getSourceFile = (f, lang, onErr) =>
        oldTsProg.getSourceFile(f) ?? origGetSf(f, lang, onErr);
      host2.getModifiedResourceFiles = () => new Set([htmlFile]);
      host2.writeFile = () => {};
      const prog2 = new compilerCli.NgtscProgram(parsed.rootNames, parsed.options, host2, prog1);
      await prog2.compiler.analyzeAsync();
      prog2.emit();
    } finally {
      fs.writeFileSync(htmlFile, orig);
    }
    return;
  }

  throw new Error(`Unknown worker mode: ${mode}`);
}

function loadAngularFesmBundles() {
  const packages = ['core', 'common', 'router', 'forms', 'platform-browser'];
  const files = [];
  for (const pkg of packages) {
    const fesmDir = path.join(BENCH_DIR, 'node_modules', '@angular', pkg, 'fesm2022');
    for (const entry of fs.readdirSync(fesmDir).sort()) {
      if (entry.endsWith('.mjs')) {
        const fullPath = path.join(fesmDir, entry);
        const source = fs.readFileSync(fullPath, 'utf8');
        files.push({
          pkg: `@angular/${pkg}`,
          entry,
          fullPath,
          source,
          bytes: Buffer.byteLength(source, 'utf8'),
        });
      }
    }
  }
  return files;
}

// ============================================================================
// Suite 1: Full AOT Compilation + Strict Template Type-Checking (`ngrs` vs `ngc`)
// ============================================================================

function runSuite1() {
  console.log('\n======================================================================');
  console.log('Suite 1: Full AOT Compilation + Strict Template Type-Checking');
  console.log('======================================================================');

  const tiers = [
    {
      id: 'small-25',
      label: 'Small App (25 Components)',
      components: 25,
      features: 3,
      dir: path.join(TMP_DIR, 'suite1-small-25'),
    },
    {
      id: 'medium-150',
      label: 'Medium App (150 Components)',
      components: 150,
      features: 15,
      dir: path.join(TMP_DIR, 'suite1-medium-150'),
    },
    {
      id: 'large-500',
      label: 'Large Enterprise App (500 Components)',
      components: 500,
      features: 50,
      dir: path.join(TMP_DIR, 'suite1-large-500'),
    },
    {
      id: 'enterprise-1000',
      label: 'Enterprise App (1,000 Components)',
      components: 1000,
      features: 100,
      dir: path.join(TMP_DIR, 'suite1-enterprise-1000'),
    },
  ];

  const results = [];

  for (const tier of tiers) {
    console.log(`\n-> Generating ${tier.label}...`);
    const sourceStats = generateAngularApp({
      dir: tier.dir,
      featureCount: tier.features,
      totalComponents: tier.components,
      withAngularCli: false,
    });
    console.log(
      `   Files: ${sourceStats.ts} .ts, ${sourceStats.html} .html, ${sourceStats.css} .css (${sourceStats.totalLines.toLocaleString()} lines)`,
    );

    const ngrsTsconfig = path.join(tier.dir, 'tsconfig.ngrs.json');
    const ngcTsconfig = path.join(tier.dir, 'tsconfig.ngc.json');
    const ngrsOut = path.join(tier.dir, 'dist-ngrs');
    const ngcOut = path.join(tier.dir, 'dist-ngc');

    // Warmup 1 run each & verify identical `.js` + `.d.ts` file counts
    fs.rmSync(ngrsOut, { recursive: true, force: true });
    const ngrsWarm = runTimedSubprocess(NGRS_BIN, ['-p', ngrsTsconfig], { cwd: tier.dir });
    const ngrsEmitted = countFilesByExt(ngrsOut);

    fs.rmSync(ngcOut, { recursive: true, force: true });
    const ngcWarm = runTimedSubprocess(NGC_BIN, ['-p', ngcTsconfig], { cwd: tier.dir });
    const ngcEmitted = countFilesByExt(ngcOut);

    assert.equal(
      ngrsEmitted.js,
      sourceStats.ts,
      `Expected ngrs to emit ${sourceStats.ts} .js files, got ${ngrsEmitted.js}`,
    );
    assert.equal(
      ngrsEmitted.dts,
      sourceStats.ts,
      `Expected ngrs to emit ${sourceStats.ts} .d.ts files, got ${ngrsEmitted.dts}`,
    );
    assert.equal(
      ngrsEmitted.js,
      ngcEmitted.js,
      `Emitted .js count mismatch: ngrs=${ngrsEmitted.js} vs ngc=${ngcEmitted.js}`,
    );
    assert.equal(
      ngrsEmitted.dts,
      ngcEmitted.dts,
      `Emitted .d.ts count mismatch: ngrs=${ngrsEmitted.dts} vs ngc=${ngcEmitted.dts}`,
    );

    const ngrsIters = QUICK_MODE ? 1 : 5;
    const ngcIters = QUICK_MODE ? 1 : ngcWarm.wallMs > 10_000 ? 3 : 5;

    const ngrsTimes = [];
    const ngrsRss = [];
    for (let i = 0; i < ngrsIters; i++) {
      fs.rmSync(ngrsOut, { recursive: true, force: true });
      const r = runTimedSubprocess(NGRS_BIN, ['-p', ngrsTsconfig], { cwd: tier.dir });
      ngrsTimes.push(r.wallMs);
      if (r.peakRssMiB !== null) ngrsRss.push(r.peakRssMiB);
    }

    const ngcTimes = [];
    const ngcRss = [];
    for (let i = 0; i < ngcIters; i++) {
      fs.rmSync(ngcOut, { recursive: true, force: true });
      const r = runTimedSubprocess(NGC_BIN, ['-p', ngcTsconfig], { cwd: tier.dir });
      ngcTimes.push(r.wallMs);
      if (r.peakRssMiB !== null) ngcRss.push(r.peakRssMiB);
    }

    const ngrsStats = computeStats(ngrsTimes, ngrsRss);
    const ngcStats = computeStats(ngcTimes, ngcRss);
    const speedup = round2(ngcStats.medianMs / ngrsStats.medianMs);
    const memoryReduction =
      ngrsStats.peakRssMiB && ngcStats.peakRssMiB
        ? round2(ngcStats.peakRssMiB / ngrsStats.peakRssMiB)
        : null;

    console.log(
      `   [ngrs]  median=${ngrsStats.medianMs} ms (min=${ngrsStats.minMs}, max=${ngrsStats.maxMs}) | RSS=${ngrsStats.peakRssMiB} MiB`,
    );
    console.log(
      `   [ngc]   median=${ngcStats.medianMs} ms (min=${ngcStats.minMs}, max=${ngcStats.maxMs}) | RSS=${ngcStats.peakRssMiB} MiB`,
    );
    console.log(`   => Speedup: ${speedup}x faster | Memory: ${memoryReduction}x lower RSS`);

    results.push({
      id: tier.id,
      label: tier.label,
      components: tier.components,
      sourceStats,
      emittedJsFiles: ngrsEmitted.js,
      emittedDtsFiles: ngrsEmitted.dts,
      ngrs: ngrsStats,
      ngc: ngcStats,
      speedup,
      memoryReduction,
    });
  }

  return results;
}

// ============================================================================
// Suite 2: Partial Ivy Library Linking (`@ngrs/compiler` vs `@babel/core` Linker)
// ============================================================================

async function runSuite2() {
  console.log('\n======================================================================');
  console.log('Suite 2: Partial Ivy Library Linking (@angular/* FESM2022 Bundles)');
  console.log('======================================================================');

  const napi = reqRoot('@ngrs/compiler');
  const babel = reqBench('@babel/core');
  const linkerMain = await import(reqBench.resolve('@angular/compiler-cli/linker'));
  const linkerBabel = await import(reqBench.resolve('@angular/compiler-cli/linker/babel'));
  const compilerCli = await import(reqBench.resolve('@angular/compiler-cli'));

  const bundles = loadAngularFesmBundles();
  const totalBytes = bundles.reduce((s, b) => s + b.bytes, 0);
  const linkableCount = bundles.filter((b) =>
    linkerMain.needsLinking(b.fullPath, b.source),
  ).length;
  console.log(
    `   Loaded ${bundles.length} official @angular/* FESM2022 .mjs files (${round2(totalBytes / (1024 * 1024))} MiB, ${linkableCount} matching needsLinking)`,
  );

  const fsInst = new compilerCli.NodeJSFileSystem();
  const logger = new compilerCli.ConsoleLogger(compilerCli.LogLevel.error);

  // Measure isolated subprocess Peak RSS for Rust Linker vs Babel Linker
  const rustRssSub = runTimedSubprocess(process.execPath, [__filename, '--worker=link-rust']);
  const babelRssSub = runTimedSubprocess(process.execPath, [__filename, '--worker=link-babel']);

  const cases = [
    { id: 'sourcemap-off', label: 'Link @angular/* FESM2022 (sourceMapping: false)', sourceMapping: false },
    { id: 'sourcemap-on', label: 'Link @angular/* FESM2022 (sourceMapping: true)', sourceMapping: true },
  ];

  const results = [];

  for (const c of cases) {
    console.log(`\n-> Benchmarking ${c.label}...`);

    const runRustPass = (verify = false) => {
      const candidates = [];
      for (const b of bundles) {
        if (napi.needsLinking(b.fullPath, b.source)) {
          candidates.push({ path: b.fullPath, content: b.source });
        }
      }
      const outs = napi.linkFiles(candidates, {
        sourceMapping: c.sourceMapping,
      });
      let linkedFiles = 0;
      for (let idx = 0; idx < outs.length; idx++) {
        const out = outs[idx];
        const bPath = candidates[idx].path;
        if (verify) {
          const errs = (out.diagnostics || []).filter((d) => d.category === 'error');
          assert.equal(errs.length, 0, `Rust linker error in ${bPath}: ${JSON.stringify(errs)}`);
          assert.equal(
            /\.\s*ɵɵngDeclare\w+\s*\(/.test(out.code),
            false,
            `Unlinked ɵɵngDeclare call remaining in Rust output for ${bPath}`,
          );
          if (c.sourceMapping && out.linked) {
            assert.ok(out.sourceMap, `Expected sourceMap for linked ${bPath}`);
            const parsedMap = JSON.parse(out.sourceMap);
            assert.ok(
              Array.isArray(parsedMap.sources) && parsedMap.sources.length > 0,
              `Expected flattened TypeScript sources in sourceMap for ${bPath}`,
            );
          }
        }
        if (out.linked) linkedFiles += 1;
      }
      return linkedFiles;
    };

    const runRustSingleCorePass = () => {
      let linkedFiles = 0;
      for (const b of bundles) {
        if (napi.needsLinking(b.fullPath, b.source)) {
          const out = napi.linkFile(b.fullPath, b.source, {
            sourceMapping: c.sourceMapping,
          });
          if (out.linked) linkedFiles += 1;
        }
      }
      return linkedFiles;
    };

    const runBabelPass = (verify = false) => {
      let transformedFiles = 0;
      for (const b of bundles) {
        if (linkerMain.needsLinking(b.fullPath, b.source)) {
          const plugin = linkerBabel.createEs2015LinkerPlugin({
            fileSystem: fsInst,
            logger,
            sourceMapping: c.sourceMapping,
          });
          const out = babel.transformSync(b.source, {
            filename: b.fullPath,
            plugins: [plugin],
            compact: false,
            configFile: false,
            babelrc: false,
            sourceMaps: c.sourceMapping,
          });
          if (verify) {
            assert.ok(out?.code);
            assert.equal(
              /\.\s*ɵɵngDeclare\w+\s*\(/.test(out.code),
              false,
              `Unlinked ɵɵngDeclare call remaining in Babel output for ${b.fullPath}`,
            );
            if (c.sourceMapping) {
              assert.ok(out.map, `Expected Babel sourceMap for ${b.fullPath}`);
            }
          }
          transformedFiles += 1;
        }
      }
      return transformedFiles;
    };

    // Verify correctness on first warmup pass
    const rustLinkedCount = runRustPass(true);
    runBabelPass(true);
    assert.equal(rustLinkedCount, 20, `Expected 20 linked FESM2022 bundles, got ${rustLinkedCount}`);

    const rustWarmup = QUICK_MODE ? 1 : 5;
    const rustIters = QUICK_MODE ? 2 : 10;
    const babelWarmup = QUICK_MODE ? 0 : 2;
    const babelIters = QUICK_MODE ? 1 : 5;

    for (let i = 0; i < rustWarmup; i++) runRustPass(false);
    const rustTimes = [];
    for (let i = 0; i < rustIters; i++) {
      const t0 = performance.now();
      runRustPass(false);
      rustTimes.push(performance.now() - t0);
    }

    runRustSingleCorePass();
    const rustSingleTimes = [];
    const singleIters = QUICK_MODE ? 1 : 5;
    for (let i = 0; i < singleIters; i++) {
      const t0 = performance.now();
      runRustSingleCorePass();
      rustSingleTimes.push(performance.now() - t0);
    }

    for (let i = 0; i < babelWarmup; i++) runBabelPass(false);
    const babelTimes = [];
    for (let i = 0; i < babelIters; i++) {
      const t0 = performance.now();
      runBabelPass(false);
      babelTimes.push(performance.now() - t0);
    }

    const rustStats = computeStats(
      rustTimes,
      rustRssSub.peakRssMiB !== null ? [rustRssSub.peakRssMiB] : [],
    );
    const rustSingleCoreStats = computeStats(rustSingleTimes, []);
    const babelStats = computeStats(
      babelTimes,
      babelRssSub.peakRssMiB !== null ? [babelRssSub.peakRssMiB] : [],
    );
    const speedup = round2(babelStats.medianMs / rustStats.medianMs);
    const singleCoreSpeedup = round2(babelStats.medianMs / rustSingleCoreStats.medianMs);
    const memoryReduction =
      rustStats.peakRssMiB && babelStats.peakRssMiB
        ? round2(babelStats.peakRssMiB / rustStats.peakRssMiB)
        : null;

    console.log(
      `   [@ngrs/compiler multi-core] median=${rustStats.medianMs} ms (min=${rustStats.minMs}, max=${rustStats.maxMs}) | 1-core=${rustSingleCoreStats.medianMs} ms (${singleCoreSpeedup}x) | Subprocess RSS=${rustStats.peakRssMiB} MiB`,
    );
    console.log(
      `   [@babel/core]               median=${babelStats.medianMs} ms (min=${babelStats.minMs}, max=${babelStats.maxMs}) | Subprocess RSS=${babelStats.peakRssMiB} MiB`,
    );
    console.log(`   => Speedup: ${speedup}x faster | Memory: ${memoryReduction}x lower RSS`);

    results.push({
      id: c.id,
      label: c.label,
      sourceMapping: c.sourceMapping,
      totalFiles: bundles.length,
      linkedFiles: rustLinkedCount,
      totalBundleMiB: round2(totalBytes / (1024 * 1024)),
      ngrs: rustStats,
      ngrsSingleCore: rustSingleCoreStats,
      singleCoreSpeedup,
      babel: babelStats,
      speedup,
      memoryReduction,
    });
  }

  return results;
}

// ============================================================================
// Suite 3: Incremental Rebuild Latency (150-Component Medium App)
// ============================================================================

async function runSuite3() {
  console.log('\n======================================================================');
  console.log('Suite 3: Incremental Rebuild Latency (150-Component Medium App)');
  console.log('======================================================================');

  const appDir = path.join(TMP_DIR, 'suite1-medium-150');
  if (!fs.existsSync(appDir)) {
    generateAngularApp({
      dir: appDir,
      featureCount: 15,
      totalComponents: 150,
      withAngularCli: false,
    });
  }

  const napi = reqRoot('@ngrs/compiler');
  const compilerCli = await import(reqBench.resolve('@angular/compiler-cli'));

  // Measure isolated incremental session RSS in clean subprocesses
  const rustRssSub = runTimedSubprocess(process.execPath, [__filename, '--worker=incr-rust']);
  const tsRssSub = runTimedSubprocess(process.execPath, [__filename, '--worker=incr-ts']);

  const targetHtml = path.join(
    appDir,
    'src',
    'app',
    'features',
    'feature-08',
    'widget-05.component.html',
  );
  const targetTs = path.join(
    appDir,
    'src',
    'app',
    'features',
    'feature-08',
    'widget-05.component.ts',
  );
  const origHtml = fs.readFileSync(targetHtml, 'utf8');
  const origTs = fs.readFileSync(targetTs, 'utf8');

  // 1. Open stateful Rust NgrsProgram
  const rustOpenStart = performance.now();
  const rustCompiler = napi.NgrsProgram.open(path.join(appDir, 'tsconfig.ngrs.json'), {
    hmr: true,
    sourceMap: false,
  });
  const rustOpenMs = performance.now() - rustOpenStart;
  assert.equal(rustCompiler.getDiagnostics().length, 0);

  // 2. Open stateful TypeScript NgtscProgram
  const parsed = compilerCli.readConfiguration(path.join(appDir, 'tsconfig.ngc.json'));
  const createIncrementalTsHost = (prevTsProg, changedPathsSet, modifiedResourcesSet) => {
    const host = compilerCli.createCompilerHost({ options: parsed.options });
    const origGetSf = host.getSourceFile.bind(host);
    const normalizedChanged = new Set([...changedPathsSet].map((p) => path.resolve(p)));
    host.getSourceFile = (fileName, languageVersionOrOptions, onError) => {
      const resolved = path.resolve(fileName);
      if (prevTsProg && !normalizedChanged.has(resolved)) {
        const reused = prevTsProg.getSourceFile(fileName);
        if (reused) return reused;
      }
      return origGetSf(fileName, languageVersionOrOptions, onError);
    };
    if (modifiedResourcesSet && modifiedResourcesSet.size > 0) {
      host.getModifiedResourceFiles = () => modifiedResourcesSet;
    }
    const written = new Map();
    host.writeFile = (fileName, data) => {
      written.set(fileName, data);
    };
    return { host, written };
  };

  const tsOpenStart = performance.now();
  const initHost = createIncrementalTsHost(null, new Set(), null);
  let prevNgProgram = new compilerCli.NgtscProgram(
    parsed.rootNames,
    parsed.options,
    initHost.host,
  );
  await prevNgProgram.compiler.analyzeAsync();
  const initDiags = [
    ...prevNgProgram.getTsSyntacticDiagnostics(),
    ...prevNgProgram.getTsSemanticDiagnostics(),
    ...prevNgProgram.getNgStructuralDiagnostics(),
    ...prevNgProgram.getNgSemanticDiagnostics(),
  ];
  assert.equal(initDiags.length, 0);
  prevNgProgram.emit();
  const tsOpenMs = performance.now() - tsOpenStart;

  console.log(
    `   Initial in-memory cold open: @ngrs/compiler=${round2(rustOpenMs)} ms vs NgtscProgram=${round2(tsOpenMs)} ms`,
  );

  const warmupCount = QUICK_MODE ? 1 : 3;
  const iterCount = QUICK_MODE ? 2 : 10;

  // --- Case 3A: Single component `.html` template edit ---
  console.log('\n-> Case 3A: Single Component .html Template Edit (150-Component App)...');
  const rustHtmlTimes = [];
  const tsHtmlTimes = [];

  try {
    for (let i = 0; i < warmupCount + iterCount; i++) {
      const marker = `Throughput [HTML-Iter-${i}]:`;
      fs.writeFileSync(targetHtml, origHtml.replace('Throughput:', marker));

      const t0 = performance.now();
      const res = rustCompiler.rebuild([targetHtml]);
      const dt = performance.now() - t0;
      assert.equal(res.exitCode, 0);
      const emittedJs = rustCompiler.getEmittedJs(targetTs);
      assert.ok(emittedJs && emittedJs.includes(marker));
      if (i >= warmupCount) rustHtmlTimes.push(dt);
    }
  } finally {
    fs.writeFileSync(targetHtml, origHtml);
    rustCompiler.rebuild([targetHtml]);
  }

  try {
    for (let i = 0; i < warmupCount + iterCount; i++) {
      const marker = `Throughput [NGTSC-HTML-Iter-${i}]:`;
      fs.writeFileSync(targetHtml, origHtml.replace('Throughput:', marker));

      const t0 = performance.now();
      const { host, written } = createIncrementalTsHost(
        prevNgProgram.getTsProgram(),
        new Set(),
        new Set([targetHtml]),
      );
      const nextProg = new compilerCli.NgtscProgram(
        parsed.rootNames,
        parsed.options,
        host,
        prevNgProgram,
      );
      await nextProg.compiler.analyzeAsync();
      const diags = [
        ...nextProg.getTsSyntacticDiagnostics(),
        ...nextProg.getTsSemanticDiagnostics(),
        ...nextProg.getNgStructuralDiagnostics(),
        ...nextProg.getNgSemanticDiagnostics(),
      ];
      assert.equal(diags.length, 0);
      nextProg.emit();
      const dt = performance.now() - t0;

      prevNgProgram = nextProg;
      const anyUpdated = [...written.values()].some((code) => code.includes(marker));
      assert.ok(anyUpdated, 'Expected NgtscProgram incremental HTML emit to contain updated marker');
      if (i >= warmupCount) tsHtmlTimes.push(dt);
    }
  } finally {
    fs.writeFileSync(targetHtml, origHtml);
    const { host } = createIncrementalTsHost(
      prevNgProgram.getTsProgram(),
      new Set(),
      new Set([targetHtml]),
    );
    const restoreProg = new compilerCli.NgtscProgram(
      parsed.rootNames,
      parsed.options,
      host,
      prevNgProgram,
    );
    await restoreProg.compiler.analyzeAsync();
    restoreProg.emit();
    prevNgProgram = restoreProg;
  }

  // --- Case 3B: Single component `.ts` class edit ---
  console.log('\n-> Case 3B: Single Component .ts Class Edit (150-Component App)...');
  const rustTsTimes = [];
  const tsTsTimes = [];

  try {
    for (let i = 0; i < warmupCount + iterCount; i++) {
      const newVal = 1000 + i;
      fs.writeFileSync(
        targetTs,
        origTs.replace('selectedCount = signal<number>(0);', `selectedCount = signal<number>(${newVal});`),
      );

      const t0 = performance.now();
      const res = rustCompiler.rebuild([targetTs]);
      const dt = performance.now() - t0;
      assert.equal(res.exitCode, 0);
      const emittedJs = rustCompiler.getEmittedJs(targetTs);
      assert.ok(emittedJs && emittedJs.includes(`signal(${newVal}`));
      if (i >= warmupCount) rustTsTimes.push(dt);
    }
  } finally {
    fs.writeFileSync(targetTs, origTs);
    rustCompiler.rebuild([targetTs]);
  }

  try {
    for (let i = 0; i < warmupCount + iterCount; i++) {
      const newVal = 2000 + i;
      fs.writeFileSync(
        targetTs,
        origTs.replace('selectedCount = signal<number>(0);', `selectedCount = signal<number>(${newVal});`),
      );

      const t0 = performance.now();
      const { host, written } = createIncrementalTsHost(
        prevNgProgram.getTsProgram(),
        new Set([targetTs]),
        null,
      );
      const nextProg = new compilerCli.NgtscProgram(
        parsed.rootNames,
        parsed.options,
        host,
        prevNgProgram,
      );
      await nextProg.compiler.analyzeAsync();
      const diags = [
        ...nextProg.getTsSyntacticDiagnostics(),
        ...nextProg.getTsSemanticDiagnostics(),
        ...nextProg.getNgStructuralDiagnostics(),
        ...nextProg.getNgSemanticDiagnostics(),
      ];
      assert.equal(diags.length, 0);
      nextProg.emit();
      const dt = performance.now() - t0;

      prevNgProgram = nextProg;
      const anyUpdated = [...written.values()].some((code) => code.includes(`signal(${newVal}`));
      assert.ok(anyUpdated, 'Expected NgtscProgram incremental TS emit to contain updated signal value');
      if (i >= warmupCount) tsTsTimes.push(dt);
    }
  } finally {
    fs.writeFileSync(targetTs, origTs);
  }

  const rustHtmlStats = computeStats(
    rustHtmlTimes,
    rustRssSub.peakRssMiB !== null ? [rustRssSub.peakRssMiB] : [],
  );
  const tsHtmlStats = computeStats(
    tsHtmlTimes,
    tsRssSub.peakRssMiB !== null ? [tsRssSub.peakRssMiB] : [],
  );
  const htmlSpeedup = round2(tsHtmlStats.medianMs / rustHtmlStats.medianMs);

  const rustTsStats = computeStats(
    rustTsTimes,
    rustRssSub.peakRssMiB !== null ? [rustRssSub.peakRssMiB] : [],
  );
  const tsTsStats = computeStats(
    tsTsTimes,
    tsRssSub.peakRssMiB !== null ? [tsRssSub.peakRssMiB] : [],
  );
  const tsSpeedup = round2(tsTsStats.medianMs / rustTsStats.medianMs);

  const memoryReduction =
    rustHtmlStats.peakRssMiB && tsHtmlStats.peakRssMiB
      ? round2(tsHtmlStats.peakRssMiB / rustHtmlStats.peakRssMiB)
      : null;

  console.log(
    `   [HTML Edit] @ngrs/compiler=${rustHtmlStats.medianMs} ms vs NgtscProgram=${tsHtmlStats.medianMs} ms => ${htmlSpeedup}x faster`,
  );
  console.log(
    `   [TS Edit]   @ngrs/compiler=${rustTsStats.medianMs} ms vs NgtscProgram=${tsTsStats.medianMs} ms => ${tsSpeedup}x faster`,
  );
  console.log(
    `   [Memory]    @ngrs/compiler=${rustHtmlStats.peakRssMiB} MiB vs NgtscProgram=${tsHtmlStats.peakRssMiB} MiB => ${memoryReduction}x lower RSS`,
  );

  return {
    initialOpen: {
      ngrsMs: round2(rustOpenMs),
      ngtscMs: round2(tsOpenMs),
      speedup: round2(tsOpenMs / rustOpenMs),
    },
    cases: [
      {
        id: 'template-html-edit',
        label: 'Single Component .html Template Edit (150-Component App)',
        ngrs: rustHtmlStats,
        ngtsc: tsHtmlStats,
        speedup: htmlSpeedup,
        memoryReduction,
      },
      {
        id: 'component-ts-edit',
        label: 'Single Component .ts Class Edit (150-Component App)',
        ngrs: rustTsStats,
        ngtsc: tsTsStats,
        speedup: tsSpeedup,
        memoryReduction,
      },
    ],
  };
}

// ============================================================================
// Suite 4: Full Production Application Build (`@ngrs/build` vs `@angular/build`)
// ============================================================================

function runSingleProdBuildCase({ id, dirName, label, featureCount, totalComponents, useScssComponents }) {
  console.log(`\n-> Benchmarking ${label}...`);
  const appDir = path.join(TMP_DIR, dirName);
  const sourceStats = generateAngularApp({
    dir: appDir,
    featureCount,
    totalComponents,
    withAngularCli: true,
    useScssComponents,
  });
  console.log(
    `   Generated ${totalComponents}-component Angular CLI app: ${sourceStats.ts} .ts, ${sourceStats.html} .html, ${sourceStats.css} .css, ${sourceStats.scss} .scss (${sourceStats.totalLines.toLocaleString()} lines)`,
  );

  const ngrsOutDir = path.join(appDir, 'dist', 'ngrs-prod');
  const ngOutDir = path.join(appDir, 'dist', 'ng-prod');

  const runNgrsProdBuild = (cold = true) => {
    fs.rmSync(ngrsOutDir, { recursive: true, force: true });
    if (cold) {
      fs.rmSync(path.join(appDir, '.angular'), { recursive: true, force: true });
    }
    return runTimedSubprocess(
      process.execPath,
      [
        NGRS_BUILD_BIN,
        'build',
        '--configuration',
        'production',
        '--output-path',
        'dist/ngrs-prod',
      ],
      { cwd: appDir },
    );
  };

  const runAngularProdBuild = (cold = true) => {
    fs.rmSync(ngOutDir, { recursive: true, force: true });
    if (cold) {
      fs.rmSync(path.join(appDir, '.angular'), { recursive: true, force: true });
    }
    return runTimedSubprocess(
      ARCHITECT_BIN,
      ['enterprise-app:build:production', '--output-path=dist/ng-prod'],
      { cwd: appDir },
    );
  };

  // Warmup & verify output bundles
  const ngrsWarm = runNgrsProdBuild(true);
  const ngWarm = runAngularProdBuild(true);

  const ngrsBundles = measureDistBundleSizes(path.join(ngrsOutDir, 'browser'));
  const ngBundles = measureDistBundleSizes(path.join(ngOutDir, 'browser'));

  assert.ok(ngrsBundles.jsFiles >= 2, 'Expected @ngrs/build to emit production JS chunks');
  assert.ok(ngBundles.jsFiles >= 2, 'Expected @angular/build to emit production JS chunks');
  assert.ok(
    fs.existsSync(path.join(ngrsOutDir, 'browser', 'index.html')),
    'Expected @ngrs/build index.html',
  );
  assert.ok(
    fs.existsSync(path.join(ngOutDir, 'browser', 'index.html')),
    'Expected @angular/build index.html',
  );

  const ngrsIters = QUICK_MODE ? 1 : 5;
  const ngIters = QUICK_MODE ? 1 : ngWarm.wallMs > 10_000 ? 3 : 5;

  const ngrsTimes = [];
  const ngrsRss = [];
  for (let i = 0; i < ngrsIters; i++) {
    const r = runNgrsProdBuild(true);
    ngrsTimes.push(r.wallMs);
    if (r.peakRssMiB !== null) ngrsRss.push(r.peakRssMiB);
  }

  // Warm persistent linker cache (`.angular/cache/ngrs-linker`)
  runNgrsProdBuild(true);
  const ngrsWarmCacheTimes = [];
  const ngrsWarmCacheRss = [];
  for (let i = 0; i < ngrsIters; i++) {
    const r = runNgrsProdBuild(false);
    ngrsWarmCacheTimes.push(r.wallMs);
    if (r.peakRssMiB !== null) ngrsWarmCacheRss.push(r.peakRssMiB);
  }

  const ngTimes = [];
  const ngRss = [];
  for (let i = 0; i < ngIters; i++) {
    const r = runAngularProdBuild(true);
    ngTimes.push(r.wallMs);
    if (r.peakRssMiB !== null) ngRss.push(r.peakRssMiB);
  }

  const ngrsStats = computeStats(ngrsTimes, ngrsRss);
  const ngrsWarmCacheStats = computeStats(ngrsWarmCacheTimes, ngrsWarmCacheRss);
  const ngStats = computeStats(ngTimes, ngRss);
  const speedup = round2(ngStats.medianMs / ngrsStats.medianMs);
  const warmCacheSpeedup = round2(ngStats.medianMs / ngrsWarmCacheStats.medianMs);
  const memoryReduction =
    ngrsStats.peakRssMiB && ngStats.peakRssMiB
      ? round2(ngStats.peakRssMiB / ngrsStats.peakRssMiB)
      : null;

  console.log(
    `   [@ngrs/build cold] median=${ngrsStats.medianMs} ms (min=${ngrsStats.minMs}, max=${ngrsStats.maxMs}) | RSS=${ngrsStats.peakRssMiB} MiB | Bundle=${ngrsBundles.totalKB} kB (${ngrsBundles.totalGzipKB} kB gzip)`,
  );
  console.log(
    `   [@ngrs/build warm] median=${ngrsWarmCacheStats.medianMs} ms (min=${ngrsWarmCacheStats.minMs}, max=${ngrsWarmCacheStats.maxMs}) | RSS=${ngrsWarmCacheStats.peakRssMiB} MiB`,
  );
  console.log(
    `   [@angular/build]   median=${ngStats.medianMs} ms (min=${ngStats.minMs}, max=${ngStats.maxMs}) | RSS=${ngStats.peakRssMiB} MiB | Bundle=${ngBundles.totalKB} kB (${ngBundles.totalGzipKB} kB gzip)`,
  );
  console.log(
    `   => Cold Speedup: ${speedup}x faster (Warm cache: ${warmCacheSpeedup}x) | Memory: ${memoryReduction}x lower RSS`,
  );

  return {
    id,
    label,
    components: totalComponents,
    useScssComponents,
    sourceStats,
    ngrsBuild: {
      ...ngrsStats,
      bundles: ngrsBundles,
    },
    ngrsBuildWarmCache: {
      ...ngrsWarmCacheStats,
      bundles: ngrsBundles,
    },
    angularBuild: {
      ...ngStats,
      bundles: ngBundles,
    },
    speedup,
    warmCacheSpeedup,
    memoryReduction,
  };
}

function runSuite4() {
  console.log('\n======================================================================');
  console.log('Suite 4: Full Production Application Build (@ngrs/build vs @angular/build)');
  console.log('======================================================================');

  const case100 = runSingleProdBuildCase({
    id: 'prod-100-css',
    dirName: 'suite4-prod-100',
    label: '100-Component Production Application Build (10 lazy routes)',
    featureCount: 10,
    totalComponents: 100,
    useScssComponents: false,
  });

  const case250Scss = runSingleProdBuildCase({
    id: 'prod-250-scss',
    dirName: 'suite4-prod-250-scss',
    label: '250-.scss Component Production Application Build (@use partials + 25 lazy routes)',
    featureCount: 25,
    totalComponents: 250,
    useScssComponents: true,
  });

  return {
    ...case100,
    cases: [case100, case250Scss],
  };
}

// ============================================================================
// Main Orchestrator
// ============================================================================

async function main() {
  if (WORKER_MODE) {
    await executeWorkerMode(WORKER_MODE);
    return;
  }

  assert.ok(
    fs.existsSync(NGRS_BIN),
    `Release binary missing at ${NGRS_BIN}. Run "cargo build --release -p ngrs -p ngrs_napi" first.`,
  );

  fs.mkdirSync(TMP_DIR, { recursive: true });
  const system = collectSystemInfo();

  console.log('======================================================================');
  console.log('ngrs Real-World Head-to-Head Performance Benchmark Suite');
  console.log(`Hardware : ${system.cpuBrand} (${system.cpuTotalCores} cores, ${system.ramGiB} GiB RAM)`);
  console.log(`OS       : ${system.osProductName} ${system.osVersion} (${system.arch})`);
  console.log(`Rust     : ${system.rustcVersion}`);
  console.log(`Node.js  : ${system.nodeVersion}`);
  console.log(
    `Versions : @angular/* ${system.versions.angularCore} | TS ${system.versions.typescript} | Vite ${system.versions.vite} (Rolldown ${system.versions.rolldown})`,
  );
  console.log(`Mode     : ${QUICK_MODE ? 'QUICK (1-iter verification)' : 'FULL BENCHMARK'}`);
  console.log('======================================================================');

  const suite1 = runSuite1();
  const suite2 = await runSuite2();
  const suite3 = await runSuite3();
  const suite4 = runSuite4();

  const fullReport = {
    system,
    mode: QUICK_MODE ? 'quick' : 'full',
    suite1_aot_compilation: suite1,
    suite2_ivy_linking: suite2,
    suite3_incremental_rebuild: suite3,
    suite4_production_build: suite4,
  };

  if (!QUICK_MODE) {
    fs.writeFileSync(RESULTS_PATH, JSON.stringify(fullReport, null, 2) + '\n', 'utf8');
    console.log(`\nSaved machine-readable benchmark results to ${RESULTS_PATH}`);
  }

  // Clean up temporary generated fixtures so disk stays tidy
  fs.rmSync(TMP_DIR, { recursive: true, force: true });
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
