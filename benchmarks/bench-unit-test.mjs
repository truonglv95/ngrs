#!/usr/bin/env node
/**
 * Real-World Unit-Test Benchmark:
 *   @angular/build:unit-test (Official Angular 21 Vitest + ngtsc + Babel + Sass + happy-dom)
 *     vs
 *   @ngrs/build:unit-test (runner: 'vitest' default & fast no-typecheck/stripStyles)
 *     vs
 *   @ngrs/build:unit-test (runner: 'bun' default & stripStyles)
 *
 * Measures true clean-subprocess wall-clock time (ms) and OS kernel Peak RSS (/usr/bin/time -l)
 * across Cold (no cache) and Warm runs.
 */

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, '..');
const BENCH_NODE_MODULES = path.join(__dirname, 'node_modules');
const ARCHITECT_BIN = path.join(BENCH_NODE_MODULES, '.bin', 'architect');
const NGRS_BUILD_BIN = path.join(ROOT_DIR, 'packages', 'build', 'bin', 'ngrs-build.mjs');

const COMPONENTS = Number(process.env.BENCH_UNIT_COMPONENTS || 50);
const APP_DIR = fs.mkdtempSync(path.join(os.tmpdir(), `ngrs-unit-bench-${COMPONENTS}-`));

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}

function writeText(filePath, content) {
  ensureDir(path.dirname(filePath));
  fs.writeFileSync(filePath, content, 'utf8');
}

function generateTestApp(dir, totalComponents) {
  ensureDir(dir);
  fs.symlinkSync(BENCH_NODE_MODULES, path.join(dir, 'node_modules'), 'dir');

  writeText(
    path.join(dir, 'package.json'),
    JSON.stringify(
      {
        name: 'unit-test-bench-app',
        version: '0.0.0',
        private: true,
        dependencies: {
          '@angular/common': '21.2.26',
          '@angular/compiler': '21.2.26',
          '@angular/core': '21.2.26',
          '@angular/platform-browser': '21.2.26',
          rxjs: '^7.8.1',
          tslib: '^2.8.1',
          'zone.js': '~0.15.0',
        },
        devDependencies: {
          'happy-dom': '^20.0.0',
          vitest: '^4.0.8',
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
          isolatedModules: true,
          experimentalDecorators: true,
          importHelpers: true,
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          lib: ['ES2022', 'dom'],
        },
        angularCompilerOptions: {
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
    path.join(dir, 'tsconfig.spec.json'),
    JSON.stringify(
      {
        extends: './tsconfig.json',
        compilerOptions: { outDir: './out-tsc/spec', types: ['vitest/globals'] },
        include: ['src/**/*.spec.ts', 'src/**/*.d.ts'],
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
        projects: {
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@angular/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  polyfills: ['zone.js'],
                  tsConfig: 'tsconfig.app.json',
                  inlineStyleLanguage: 'scss',
                  stylePreprocessorOptions: { includePaths: ['src/styles'] },
                },
                configurations: {
                  development: { optimization: false, sourceMap: true },
                },
                defaultConfiguration: 'development',
              },
              'test-angular': {
                builder: '@angular/build:unit-test',
                options: {
                  buildTarget: 'app:build:development',
                  tsConfig: 'tsconfig.spec.json',
                  watch: false,
                  progress: false,
                },
              },
              test: {
                builder: '@ngrs/build:unit-test',
                options: {
                  buildTarget: 'app:build:development',
                  tsConfig: 'tsconfig.spec.json',
                  watch: false,
                  progress: false,
                },
                configurations: {
                  'vitest-default': {
                    runner: 'vitest',
                  },
                  'vitest-fast': {
                    runner: 'vitest',
                    typeCheck: false,
                    stripStyles: true,
                  },
                  'bun-default': {
                    runner: 'bun',
                  },
                  'bun-fast': {
                    runner: 'bun',
                    stripStyles: true,
                  },
                },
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
    '<!doctype html><html><body><app-card-0></app-card-0></body></html>\n',
  );
  writeText(path.join(dir, 'src/main.ts'), 'export const BENCH = true;\n');

  writeText(
    path.join(dir, 'src/styles/_tokens.scss'),
    `$brand: #2563eb;
$radius: 8px;
@mixin card-box($pad: 12px) {
  display: flex;
  padding: $pad;
  border-radius: $radius;
  border: 1px solid $brand;
}
`,
  );

  writeText(
    path.join(dir, 'src/app/shared-metrics.service.ts'),
    `import { Injectable, signal } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class SharedMetricsService {
  readonly prefix = signal('BENCH');
  formatItem(index: number, label: string): string {
    return \`\${this.prefix()}-\${index}:\${label}\`;
  }
}
`,
  );

  for (let i = 0; i < totalComponents; i++) {
    const dirName = `src/app/cmp-${i}`;
    writeText(
      path.join(dir, dirName, `card-${i}.component.scss`),
      `@use 'tokens' as t;
.card-${i} {
  @include t.card-box(${(i % 6) + 8}px);
  color: t.$brand;
}
`,
    );
    writeText(
      path.join(dir, dirName, `card-${i}.component.html`),
      `<section class="card-${i}">
  <h3>{{ title() }}</h3>
  <p>{{ summary() }}</p>
</section>
`,
    );
    writeText(
      path.join(dir, dirName, `card-${i}.component.ts`),
      `import { Component, computed, inject, input } from '@angular/core';
import { SharedMetricsService } from '../shared-metrics.service';

@Component({
  selector: 'app-card-${i}',
  standalone: true,
  templateUrl: './card-${i}.component.html',
  styleUrl: './card-${i}.component.scss',
})
export class Card${i}Component {
  readonly title = input('Card ${i}');
  private readonly metrics = inject(SharedMetricsService);
  readonly summary = computed(() => this.metrics.formatItem(${i}, this.title()));
}
`,
    );
    writeText(
      path.join(dir, dirName, `card-${i}.component.spec.ts`),
      `import { TestBed } from '@angular/core/testing';
import { Card${i}Component } from './card-${i}.component';

describe('Card${i}Component', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [Card${i}Component],
    }).compileComponents();
  });

  it('renders formatted metric for card ${i}', () => {
    const fixture = TestBed.createComponent(Card${i}Component);
    fixture.detectChanges();
    expect(fixture.nativeElement.textContent).toContain('BENCH-${i}:Card ${i}');
  });
});
`,
    );
  }
}

function parseMaxRssMiB(stderrText) {
  const m = stderrText.match(/(\d+)\s+maximum resident set size/);
  if (m) return Number(m[1]) / (1024 * 1024);
  return null;
}

function runTimedCommand(cmd, args, { cwd, env = {} }) {
  const start = performance.now();
  const res = spawnSync('/usr/bin/time', ['-l', cmd, ...args], {
    cwd,
    env: { ...process.env, CI: '1', ...env },
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  const ms = performance.now() - start;
  if (res.status !== 0) {
    throw new Error(
      `Command failed (${res.status}): ${cmd} ${args.join(' ')}\nSTDOUT:\n${res.stdout}\nSTDERR:\n${res.stderr}`,
    );
  }
  return { ms, peakRssMiB: parseMaxRssMiB(res.stderr || '') };
}

function clearCaches(dir) {
  fs.rmSync(path.join(dir, '.angular'), { recursive: true, force: true });
  fs.rmSync(path.join(dir, 'node_modules/.vite'), { recursive: true, force: true });
}

function fmtMs(v) {
  return v == null ? 'N/A' : `${(v / 1000).toFixed(2)}s (${Math.round(v)}ms)`;
}

function fmtMiB(v) {
  return v == null ? 'N/A' : `${Math.round(v)} MiB`;
}

function main() {
  console.log(`\nGenerating ${COMPONENTS}-component Angular 21 SCSS + DI unit-test app in ${APP_DIR}...`);
  generateTestApp(APP_DIR, COMPONENTS);

  const hasBun = spawnSync('bun', ['--version'], { encoding: 'utf8' }).status === 0;
  const results = [];

  try {
    const cases = [
      {
        name: '@angular/build:unit-test (Vitest default)',
        cmd: ARCHITECT_BIN,
        args: ['app:test-angular'],
      },
      {
        name: '@ngrs/build:unit-test (vitest default)',
        cmd: NGRS_BUILD_BIN,
        args: ['test', 'app', '--configuration=vitest-default'],
      },
      {
        name: '@ngrs/build:unit-test (vitest typeCheck:false + stripStyles)',
        cmd: NGRS_BUILD_BIN,
        args: ['test', 'app', '--configuration=vitest-fast'],
      },
    ];

    if (hasBun) {
      cases.push(
        {
          name: '@ngrs/build:unit-test (bun default)',
          cmd: NGRS_BUILD_BIN,
          args: ['test', 'app', '--configuration=bun-default'],
        },
        {
          name: '@ngrs/build:unit-test (bun stripStyles)',
          cmd: NGRS_BUILD_BIN,
          args: ['test', 'app', '--configuration=bun-fast'],
        },
      );
    }

    for (const c of cases) {
      clearCaches(APP_DIR);
      const cold = runTimedCommand(c.cmd, c.args, { cwd: APP_DIR });
      console.log(`COLD | ${c.name}: ${fmtMs(cold.ms)} | Peak RSS: ${fmtMiB(cold.peakRssMiB)}`);
      const warm = runTimedCommand(c.cmd, c.args, { cwd: APP_DIR });
      console.log(`WARM | ${c.name}: ${fmtMs(warm.ms)} | Peak RSS: ${fmtMiB(warm.peakRssMiB)}`);
      results.push({ name: c.name, cold, warm });
    }

    const base = results[0];
    console.log('\n=== SUMMARY (vs @angular/build:unit-test default) ===');
    for (const r of results) {
      const coldSpeedup = (base.cold.ms / r.cold.ms).toFixed(2);
      const warmSpeedup = (base.warm.ms / r.warm.ms).toFixed(2);
      console.log(
        `${r.name}: Cold ${fmtMs(r.cold.ms)} (${coldSpeedup}x) | Warm ${fmtMs(r.warm.ms)} (${warmSpeedup}x) | Peak RSS ${fmtMiB(r.cold.peakRssMiB)}`,
      );
    }
  } finally {
    fs.rmSync(APP_DIR, { recursive: true, force: true });
  }
}

main();
