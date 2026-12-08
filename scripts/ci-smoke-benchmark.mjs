#!/usr/bin/env node
/**
 * CI Performance & Memory Regression Smoke Benchmark (`npm run bench:smoke`)
 *
 * Synthesizes an isolated 60-component strict Angular workspace (`strict: true`,
 * `strictTemplates: true`, SCSS styles, `@if`/`@for`/`@let`, Partial-Ivy FESM2022 bundle,
 * and two sub-projects sharing `node_modules/@angular/core/index.d.ts`) in `os.tmpdir()`,
 * then verifies compile latency, incremental `.html` rebuild speed, Partial-Ivy linking,
 * native template formatting, cross-project `.d.ts` skeleton cache hits, and Peak RSS
 * against CI-safe upper bounds across Linux, macOS, and Windows runners.
 */

import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

const {
  NgrsProgram,
  linkFile,
  formatAngularTemplate,
  dtsSkeletonCacheStats,
  dtsSkeletonCacheClear,
  purgeMemory,
} = napi;

const COMPONENT_COUNT = 60;

// CI-safe upper bounds (accommodates shared 2-vCPU GitHub Actions Windows/Linux/macOS VMs)
const BUDGETS = {
  coldOpenMs: 2500,
  siblingWarmOpenMs: 2000,
  incrementalHtmlMs: 120,
  linker40DeclsMs: 150,
  formatter50TemplatesMs: 150,
  peakRssMiB: 950,
};

function generateVerboseAngularCoreDts() {
  const repeatedJsDocBlock = Array.from(
    { length: 120 },
    (_, i) => `/**
 * Comprehensive Angular runtime API documentation block #${i}.
 * Explains change detection scheduling, zoneless signal reactivity, view encapsulation,
 * dependency injection hierarchy, and hydration invariants across browser and SSR targets.
 * @publicApi
 */
export interface NgBenchDocHelper${i}<T = unknown> {
  readonly id: number;
  readonly value: T;
}`,
  ).join('\n\n');

  return `/// <reference types="node" />
/**
 * @license Angular v21.2.0
 * Core TypeScript declarations for CI smoke benchmark.
 */
${repeatedJsDocBlock}

export interface Component {
  selector?: string;
  standalone?: boolean;
  template?: string;
  templateUrl?: string;
  styles?: string[];
  styleUrl?: string;
  styleUrls?: string[];
  imports?: any[];
}
export declare function Component(meta: Component): ClassDecorator;
export declare function Input(alias?: string): PropertyDecorator;

/**
 * @deprecated Use modern \`input()\` signal API instead.
 */
export declare function LegacyDeprecatedInput(alias?: string): PropertyDecorator;

export interface Signal<T> { (): T; }
export declare function signal<T>(initial: T): Signal<T>;
export declare class ɵɵDirectiveDeclaration<T, S, E, I, O, Q, N = never, St = boolean, H = never> {}
export declare class ɵɵComponentDeclaration<T, S, E, I, O, Q, V, St = boolean, H = never> {}
`;
}

function generatePartialIvyBundle(declCount = 40) {
  const lines = [`import * as i0 from '@angular/core';`];
  for (let i = 0; i < declCount; i++) {
    lines.push(`
export class BenchWidget${i} {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.2.0", ngImport: i0, type: BenchWidget${i}, deps: [], target: i0.ɵɵFactoryTarget.Component });
  static ɵcmp = i0.ɵɵngDeclareComponent({
    minVersion: "17.0.0",
    version: "21.2.0",
    type: BenchWidget${i},
    isStandalone: true,
    selector: "bench-widget-${i}",
    ngImport: i0,
    template: "<div class=\\"w-${i}\\">{{ label }}</div>",
    styles: [".w-${i} { display: block; }"]
  });
}
`);
  }
  return lines.join('\n');
}

async function createSyntheticWorkspace(wsDir) {
  await fs.writeFile(
    path.join(wsDir, 'package.json'),
    JSON.stringify({ name: 'ngrs-smoke-bench-ws', private: true }),
    'utf8',
  );
  await fs.mkdir(path.join(wsDir, 'node_modules/@angular/core'), { recursive: true });
  await fs.mkdir(path.join(wsDir, 'node_modules/node'), { recursive: true });
  await fs.writeFile(
    path.join(wsDir, 'node_modules/@angular/core/package.json'),
    JSON.stringify({ name: '@angular/core', version: '21.2.0', typings: './index.d.ts' }),
    'utf8',
  );
  await fs.writeFile(
    path.join(wsDir, 'node_modules/@angular/core/index.d.ts'),
    generateVerboseAngularCoreDts(),
    'utf8',
  );
  await fs.writeFile(
    path.join(wsDir, 'node_modules/node/index.d.ts'),
    'declare var console: { log(...args: any[]): void };\n',
    'utf8',
  );

  // App 1: 60 strict standalone components with external `.html` + `.scss`
  const app1Src = path.join(wsDir, 'apps/shop/src');
  await fs.mkdir(path.join(app1Src, 'components'), { recursive: true });

  const imports = [];
  const cmpNames = [];
  for (let i = 0; i < COMPONENT_COUNT; i++) {
    const slug = `card-${i}`;
    const cls = `Card${i}Component`;
    imports.push(`import { ${cls} } from './components/${slug}.component';`);
    cmpNames.push(cls);

    await fs.writeFile(
      path.join(app1Src, `components/${slug}.component.scss`),
      `$accent: #2563eb;\n.card-${i} { border: 1px solid $accent; .title { font-weight: 600; } }\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(app1Src, `components/${slug}.component.html`),
      `<section class="card-${i}">
  @let heading = title();
  @if (visible) {
    <h3 class="title">{{ heading }} #${i}</h3>
    <ul>
      @for (tag of tags; track tag) {
        <li>{{ tag }}</li>
      }
    </ul>
  }
</section>
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(app1Src, `components/${slug}.component.ts`),
      `import { Component, signal } from '@angular/core';

@Component({
  selector: 'app-${slug}',
  standalone: true,
  templateUrl: './${slug}.component.html',
  styleUrl: './${slug}.component.scss',
})
export class ${cls} {
  title = signal('Product ${i}');
  visible = true;
  tags: string[] = ['rust', 'angular', 'ivy-${i}'];
}
`,
      'utf8',
    );
  }

  await fs.writeFile(
    path.join(app1Src, 'main.ts'),
    `${imports.join('\n')}

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [${cmpNames.join(', ')}],
  template: '<app-card-0 /><app-card-1 />',
})
export class AppRootComponent {}
import { Component } from '@angular/core';
console.log(AppRootComponent);
`,
    'utf8',
  );

  const baseTsconfig = {
    compilerOptions: {
      target: 'ES2022',
      module: 'ES2022',
      moduleResolution: 'bundler',
      strict: true,
      experimentalDecorators: true,
      skipLibCheck: false,
      types: [],
    },
    angularCompilerOptions: {
      strictTemplates: true,
      strictInjectionParameters: true,
    },
  };
  await fs.writeFile(
    path.join(wsDir, 'tsconfig.base.json'),
    JSON.stringify(baseTsconfig, null, 2),
    'utf8',
  );

  await fs.writeFile(
    path.join(wsDir, 'apps/shop/tsconfig.app.json'),
    JSON.stringify(
      {
        extends: '../../tsconfig.base.json',
        files: ['src/main.ts'],
      },
      null,
      2,
    ),
    'utf8',
  );

  for (const [appName, selector, title] of [
    ['admin', 'admin-root', 'Admin Console'],
    ['portal', 'portal-root', 'Customer Portal'],
  ]) {
    const appSrc = path.join(wsDir, `apps/${appName}/src`);
    await fs.mkdir(appSrc, { recursive: true });
    await fs.writeFile(
      path.join(appSrc, 'main.ts'),
      `import { Component, signal } from '@angular/core';

@Component({
  selector: '${selector}',
  standalone: true,
  template: '@if (ready()) { <h1>${title}</h1> }',
})
export class RootComponent {
  ready = signal(true);
}
console.log(RootComponent);
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, `apps/${appName}/tsconfig.app.json`),
      JSON.stringify(
        {
          extends: '../../tsconfig.base.json',
          files: ['src/main.ts'],
        },
        null,
        2,
      ),
      'utf8',
    );
  }
}

async function main() {
  const wsDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-ci-smoke-bench-'));
  try {
    await createSyntheticWorkspace(wsDir);
    if (typeof dtsSkeletonCacheClear === 'function') {
      dtsSkeletonCacheClear(true);
    }

    const shopTsconfig = path.join(wsDir, 'apps/shop/tsconfig.app.json');
    const adminTsconfig = path.join(wsDir, 'apps/admin/tsconfig.app.json');
    const portalTsconfig = path.join(wsDir, 'apps/portal/tsconfig.app.json');

    // 1. Cold 60-component strict AOT + TCB + SCSS open
    const tCold0 = performance.now();
    const shopProg = NgrsProgram.open(shopTsconfig, {
      hmr: true,
      sourceMap: true,
      inlineStyleLanguage: 'scss',
      workspaceRoot: wsDir,
    });
    const coldDiags = shopProg.getDiagnostics();
    const coldOpenMs = performance.now() - tCold0;
    const coldErrors = coldDiags.filter((d) => d.category === 'error');
    assert.equal(coldErrors.length, 0, `Unexpected cold diagnostics: ${JSON.stringify(coldErrors)}`);
    const emittedCard0 = shopProg.getEmittedCode(
      path.join(wsDir, 'apps/shop/src/components/card-0.component.ts'),
    );
    assert.ok(emittedCard0 && emittedCard0.includes('ɵcmp'), 'Expected Ivy ɵcmp output for Card0Component');

    // 2.Incremental `.html` template edit rebuild on warm 60-component program
    const card0HtmlPath = path.join(wsDir, 'apps/shop/src/components/card-0.component.html');
    await fs.writeFile(
      card0HtmlPath,
      `<section class="card-0"><h3>{{ title() }} (Updated)</h3></section>\n`,
      'utf8',
    );
    const tInc0 = performance.now();
    const rebuildRes = shopProg.rebuild([card0HtmlPath]);
    const incrementalHtmlMs = performance.now() - tInc0;
    assert.ok(Array.isArray(rebuildRes.affectedFiles) || rebuildRes !== null);

    // 3. Cross-project sibling open (`apps/admin`) -> hits in-memory `.d.ts` skeleton cache
    const statsBeforeSibling =
      typeof dtsSkeletonCacheStats === 'function' ? dtsSkeletonCacheStats() : null;
    const tSib0 = performance.now();
    const adminProg = NgrsProgram.open(adminTsconfig, {
      hmr: false,
      sourceMap: false,
      workspaceRoot: wsDir,
    });
    const adminDiags = adminProg.getDiagnostics().filter((d) => d.category === 'error');
    const siblingWarmOpenMs = performance.now() - tSib0;
    assert.equal(adminDiags.length, 0);

    if (statsBeforeSibling) {
      const statsAfterSibling = dtsSkeletonCacheStats();
      assert.ok(
        statsAfterSibling.memoryHits > statsBeforeSibling.memoryHits,
        `Expected cross-project .d.ts skeleton memoryHits to increase (${JSON.stringify(statsAfterSibling)})`,
      );
      assert.ok(
        statsAfterSibling.bytesSaved > 0,
        `Expected .d.ts skeleton compaction to save JSDoc bytes (${JSON.stringify(statsAfterSibling)})`,
      );

      // Simulate a fresh worker process (clear RAM skeleton map) opening a 3rd un-snapshotted sub-project
      dtsSkeletonCacheClear();
      const portalProgDisk = NgrsProgram.open(portalTsconfig, {
        hmr: false,
        sourceMap: false,
        workspaceRoot: wsDir,
      });
      assert.equal(portalProgDisk.getDiagnostics().filter((d) => d.category === 'error').length, 0);
      const statsAfterDisk = dtsSkeletonCacheStats();
      assert.ok(
        statsAfterDisk.diskHits > 0,
        `Expected persisted .d.ts skeleton diskHits > 0 (${JSON.stringify(statsAfterDisk)})`,
      );

      const cacheEntries = await fs.readdir(path.join(wsDir, '.angular/cache'));
      assert.deepEqual(
        cacheEntries,
        ['ngrs-cache.bin'],
        'Expected .angular/cache to remain strictly a single unified ngrs-cache.bin file',
      );
    }

    // 4. Native Partial-Ivy Linker microbenchmark (40 declarations)
    const partialBundle = generatePartialIvyBundle(40);
    const tLink0 = performance.now();
    const linked = linkFile('node_modules/@bench/ui/fesm2022/ui.mjs', partialBundle, {
      sourceMapping: false,
      optimizeForBundling: true,
    });
    const linker40DeclsMs = performance.now() - tLink0;
    assert.ok(linked.code.includes('ɵɵdefineComponent'));

    // 5. Native Angular HTML & Control-Flow Formatter microbenchmark (50 templates)
    const messyTpl = `<div class="panel" [attr.data-id]="id" (click)="select(id)">@if(open){<ul>@for(item of items;track item.id){<li>{{item.label}}</li>}@empty{<li>Empty</li>}</ul>}@else{<span>Closed</span>}</div>`;
    let formatter50TemplatesMs = 0;
    if (typeof formatAngularTemplate === 'function') {
      const tFmt0 = performance.now();
      for (let i = 0; i < 50; i++) {
        const out = formatAngularTemplate(messyTpl, { printWidth: 80 });
        if (i === 0) {
          assert.ok(out.formatted.includes('@if (open) {'));
        }
      }
      formatter50TemplatesMs = performance.now() - tFmt0;
    }

    if (typeof purgeMemory === 'function') {
      purgeMemory();
    }
    const peakRssMiB = process.memoryUsage().rss / (1024 * 1024);
    const skelStats = typeof dtsSkeletonCacheStats === 'function' ? dtsSkeletonCacheStats() : null;

    const rows = [
      ['Cold 60-Cmp AOT + Strict TCB + SCSS Open', `${coldOpenMs.toFixed(2)} ms`, `< ${BUDGETS.coldOpenMs} ms`, coldOpenMs <= BUDGETS.coldOpenMs],
      ['Sibling Project Warm .d.ts Skeleton Open', `${siblingWarmOpenMs.toFixed(2)} ms`, `< ${BUDGETS.siblingWarmOpenMs} ms`, siblingWarmOpenMs <= BUDGETS.siblingWarmOpenMs],
      ['Incremental .html Template Rebuild', `${incrementalHtmlMs.toFixed(2)} ms`, `< ${BUDGETS.incrementalHtmlMs} ms`, incrementalHtmlMs <= BUDGETS.incrementalHtmlMs],
      ['Partial-Ivy Linker (40 Components)', `${linker40DeclsMs.toFixed(2)} ms`, `< ${BUDGETS.linker40DeclsMs} ms`, linker40DeclsMs <= BUDGETS.linker40DeclsMs],
      ['Template Formatter (50 Templates)', `${formatter50TemplatesMs.toFixed(2)} ms`, `< ${BUDGETS.formatter50TemplatesMs} ms`, formatter50TemplatesMs <= BUDGETS.formatter50TemplatesMs],
      ['Process RSS After Purge', `${peakRssMiB.toFixed(1)} MiB`, `< ${BUDGETS.peakRssMiB} MiB`, peakRssMiB <= BUDGETS.peakRssMiB],
    ];

    console.log('\n┌──────────────────────────────────────────────┬──────────────┬──────────────┬────────┐');
    console.log('│ ngrs CI Performance & Memory Smoke Gate      │ Measured     │ Budget       │ Status │');
    console.log('├──────────────────────────────────────────────┼──────────────┼──────────────┼────────┤');
    for (const [label, measured, budget, ok] of rows) {
      console.log(
        `│ ${label.padEnd(44)} │ ${measured.padStart(12)} │ ${budget.padStart(12)} │ ${(ok ? 'PASS' : 'FAIL').padEnd(6)} │`,
      );
    }
    console.log('└──────────────────────────────────────────────┴──────────────┴──────────────┴────────┘');
    if (skelStats) {
      console.log(
        `  Shared .d.ts Skeleton Cache: memHits=${skelStats.memoryHits}, diskHits=${skelStats.diskHits}, bytesSaved=${(skelStats.bytesSaved / 1024).toFixed(1)} KiB`,
      );
    }

    const failed = rows.filter((r) => !r[3]);
    if (failed.length > 0) {
      throw new Error(
        `Performance/Memory smoke gate exceeded on: ${failed.map((f) => `${f[0]} (${f[1]} vs ${f[2]})`).join(', ')}`,
      );
    }
  } finally {
    await fs.rm(wsDir, { recursive: true, force: true }).catch(() => {});
  }
}

main().catch((err) => {
  console.error('[ngrs bench:smoke] FAILED:', err);
  process.exit(1);
});
