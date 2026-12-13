import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { formatLintReport, lintAngularProject, runLintTarget } from '../src/index.mjs';

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LINT_BIN = path.resolve(__dirname, '..', 'bin', 'ngrs-lint.mjs');

const ANGULAR_CORE_STUB_DTS = `export declare enum ChangeDetectionStrategy { OnPush = 0, Default = 1 }
export declare function Component(meta: any): ClassDecorator;
export declare function Directive(meta: any): ClassDecorator;
export declare function Injectable(meta?: any): ClassDecorator;
export declare function Input(opts?: any): PropertyDecorator;
export declare function Output(alias?: string): PropertyDecorator;
export declare function ViewChild(selector: any, opts?: any): PropertyDecorator;
export declare class EventEmitter<T = any> { emit(v?: T): void; }
export declare class ElementRef<T = any> { nativeElement: T; }
export declare function inject<T>(token: new (...args: any[]) => T): T;
export declare function input<T = any>(initial?: T, opts?: any): () => T;
export declare namespace input { function required<T = any>(opts?: any): () => T; }
export declare function viewChild<T = any>(locator: any, opts?: any): () => T | undefined;
`;

async function createLintWorkspace(prefix = 'ngrs-js-lint-') {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), prefix));
  await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
  await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/package.json'),
    JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: './index.d.ts' }),
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
    ANGULAR_CORE_STUB_DTS,
    'utf8',
  );
  await fs.writeFile(
    path.join(tmpDir, 'tsconfig.json'),
    JSON.stringify({
      compilerOptions: {
        target: 'ES2022',
        module: 'ES2022',
        moduleResolution: 'bundler',
        experimentalDecorators: true,
        strict: true,
      },
      angularCompilerOptions: { strictTemplates: true },
      include: ['src/**/*.ts'],
    }),
    'utf8',
  );
  return tmpDir;
}

test('@ngrs/lint detects full component, lifecycle, output, control-flow, and template a11y rules and applies safe --fix', async () => {
  const tmpDir = await createLintWorkspace('ngrs-lint-rules-');
  try {
    await fs.writeFile(
      path.join(tmpDir, 'src/app/badge.component.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-badge',
  standalone: true,
  template: \`<span>Badge</span>\`
})
export class BadgeComponent {}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/bad.service.ts'),
      `import { Injectable } from '@angular/core';
@Injectable({ providedIn: 'root' })
export class BadService {
  ngOnInit() {}
}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/card.component.html'),
      `<div (click)="select()">
  <img src="/hero.png">
  <button></button>
  <label>Email</label>
  <p *ngIf="visible">Legacy If</p>
  <app-badge></app-badge>
</div>
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/card.component.ts'),
      `import { Component, EventEmitter, Output } from '@angular/core';
import { BadgeComponent } from './badge.component';

@Component({
  selector: 'app-card',
  standalone: true,
  imports: [BadgeComponent],
  templateUrl: './card.component.html'
})
export class CardComponent {
  visible = true;
  @Output() click = new EventEmitter<void>();
  ngOnInit() {}
  select() {}
}
`,
      'utf8',
    );

    const report = lintAngularProject({ workspaceRoot: tmpDir });
    const triggeredRules = new Set(report.diagnostics.map((d) => d.rule));

    for (const expectedRule of [
      '@angular-eslint/prefer-on-push-component-change-detection',
      '@angular-eslint/contextual-lifecycle',
      '@angular-eslint/no-empty-lifecycle-method',
      '@angular-eslint/no-output-native',
      '@angular-eslint/template/prefer-control-flow',
      '@angular-eslint/template/prefer-self-closing-tags',
      '@angular-eslint/template/alt-text',
      '@angular-eslint/template/elements-content',
      '@angular-eslint/template/click-events-have-key-events',
      '@angular-eslint/template/label-has-associated-control',
    ]) {
      assert.ok(
        triggeredRules.has(expectedRule),
        `Expected rule ${expectedRule} in ${[...triggeredRules].join(', ')}`,
      );
    }

    // Verify stylish, json, and SARIF 2.1.0 formatting
    const stylish = formatLintReport(report, 'stylish');
    assert.match(stylish, /@angular-eslint\/template\/alt-text/);
    assert.match(stylish, /Checked \d+ file\(s\):/);

    const jsonReport = JSON.parse(formatLintReport(report, 'json'));
    assert.equal(jsonReport.errorCount, report.errorCount);
    assert.equal(jsonReport.warningCount, report.warningCount);

    const sarifReport = JSON.parse(formatLintReport(report, 'sarif'));
    assert.equal(sarifReport.version, '2.1.0');
    assert.equal(sarifReport.runs[0].tool.driver.name, '@ngrs/lint');
    assert.ok(sarifReport.runs[0].results.length >= 8);

    // Verify `--fix` rewrites OnPush, removes empty ngOnInit, and self-closes `<app-badge />`
    const fixedReport = lintAngularProject({ workspaceRoot: tmpDir, fix: true });
    assert.ok(fixedReport.fixedFiles.length >= 2);
    assert.match(formatLintReport(fixedReport, 'stylish'), /Fixed \d+ file\(s\) automatically/);

    const fixedCardTs = await fs.readFile(path.join(tmpDir, 'src/app/card.component.ts'), 'utf8');
    assert.match(fixedCardTs, /ChangeDetectionStrategy\.OnPush/);
    assert.equal(fixedCardTs.includes('ngOnInit() {}'), false);

    const fixedCardHtml = await fs.readFile(
      path.join(tmpDir, 'src/app/card.component.html'),
      'utf8',
    );
    assert.match(fixedCardHtml, /<app-badge \/>/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/lint respects rule severity overrides (off/warn/error), quiet mode, maxWarnings, force, and tsconfig auto-discovery across Nx & Architect', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-lint-monorepo-'));
  try {
    const appSrc = path.join(tmpDir, 'apps/portal/src');
    await fs.mkdir(appSrc, { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      ANGULAR_CORE_STUB_DTS,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'apps/portal/tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
        },
        angularCompilerOptions: { strictTemplates: true },
        include: ['src/**/*.ts'],
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(appSrc, 'hero.component.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-hero',
  standalone: true,
  template: \`<img src="/logo.png">\`
})
export class HeroComponent {}
`,
      'utf8',
    );

    // 1. Override alt-text -> 'off' and prefer-on-push -> 'error'
    const overridden = lintAngularProject({
      workspaceRoot: tmpDir,
      project: 'apps/portal/tsconfig.app.json',
      rules: {
        '@angular-eslint/template/alt-text': 'off',
        '@angular-eslint/prefer-on-push-component-change-detection': 'error',
      },
    });
    assert.equal(
      overridden.diagnostics.some((d) => d.rule === '@angular-eslint/template/alt-text'),
      false,
    );
    const onPushDiag = overridden.diagnostics.find(
      (d) => d.rule === '@angular-eslint/prefer-on-push-component-change-detection',
    );
    assert.ok(onPushDiag);
    assert.equal(String(onPushDiag.severity).toLowerCase(), 'error');
    assert.equal(overridden.errorCount, 1);

    // 2. Quiet mode strips warnings while preserving errors
    const quiet = lintAngularProject({
      workspaceRoot: tmpDir,
      project: 'apps/portal/tsconfig.app.json',
      quiet: true,
    });
    assert.equal(quiet.warningCount, 0);
    assert.equal(
      quiet.diagnostics.every((d) => String(d.severity).toLowerCase() === 'error'),
      true,
    );

    // 3. `runLintTarget` auto-discovers `apps/portal/tsconfig.app.json` from `lintFilePatterns`
    const logged = [];
    const viaPatterns = await runLintTarget(
      {
        lintFilePatterns: ['apps/portal/src/**/*.ts'],
        rules: { '@angular-eslint/template/alt-text': 'off' },
        maxWarnings: 0,
      },
      {
        workspaceRoot: tmpDir,
        logger: { info: (msg) => logged.push(msg) },
      },
    );
    // Exceeds maxWarnings: 0 because prefer-on-push is a warning!
    assert.equal(viaPatterns.success, false);
    assert.equal(logged.length, 1);

    // With `force: true`, returns success: true even when warnings/errors exist
    const forced = await runLintTarget(
      {
        lintFilePatterns: ['apps/portal/src/hero.component.ts'],
        force: true,
        silent: true,
      },
      { workspaceRoot: tmpDir },
    );
    assert.equal(forced.success, true);

    // 4. `runLintTarget` auto-discovers tsconfig via Nx `projectsConfigurations` AND Architect `getProjectMetadata`
    const builder = require('../src/builder.cjs');
    const executor = require('../src/executor.cjs');
    assert.equal(typeof builder.execute, 'function');
    assert.equal(typeof executor, 'function');

    const nxRes = await executor(
      {
        rules: { '@angular-eslint/template/alt-text': 'off' },
        maxWarnings: 5,
        silent: true,
      },
      {
        root: tmpDir,
        projectName: 'portal',
        projectsConfigurations: {
          projects: { portal: { root: 'apps/portal' } },
        },
      },
    );
    assert.equal(nxRes.success, true);

    const archRes = await builder.execute(
      {
        rules: { '@angular-eslint/template/alt-text': 'off' },
        maxWarnings: 5,
        silent: true,
      },
      {
        workspaceRoot: tmpDir,
        target: { project: 'portal' },
        getProjectMetadata: async () => ({ root: 'apps/portal' }),
      },
    );
    assert.equal(archRes.success, true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('ngrs-lint CLI binary handles --help, --format json/sarif, -o, --rule, --max-warnings, and exit codes', async () => {
  const tmpDir = await createLintWorkspace('ngrs-lint-cli-');
  try {
    await fs.writeFile(
      path.join(tmpDir, 'src/app/item.component.ts'),
      `import { Component } from '@angular/core';
@Component({
  selector: 'app-item',
  standalone: true,
  template: \`<img src="/a.png">\`
})
export class ItemComponent {}
`,
      'utf8',
    );

    const helpRes = spawnSync(process.execPath, [LINT_BIN, '--help'], { encoding: 'utf8' });
    assert.equal(helpRes.status, 0);
    assert.match(helpRes.stdout, /Usage: ngrs-lint/);

    // Error present -> exit code 1
    const errRes = spawnSync(
      process.execPath,
      [LINT_BIN, '-p', 'tsconfig.json', '--format', 'json'],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(errRes.status, 1);
    const parsedErr = JSON.parse(errRes.stdout);
    assert.ok(parsedErr.errorCount >= 1);

    // Disable alt-text error, enforce `--max-warnings 0` -> exit code 1 on prefer-on-push warning
    const maxWarnRes = spawnSync(
      process.execPath,
      [
        LINT_BIN,
        '--rule',
        '@angular-eslint/template/alt-text=off',
        '--max-warnings',
        '0',
      ],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(maxWarnRes.status, 1);
    assert.match(maxWarnRes.stderr, /exceeded --max-warnings/);

    // Disable alt-text and run `--fix` + `-o out/report.sarif` -> fixes OnPush warning -> exit code 0!
    const fixCliRes = spawnSync(
      process.execPath,
      [
        LINT_BIN,
        '--fix',
        '--rule',
        '@angular-eslint/template/alt-text=off',
        '--format',
        'sarif',
        '-o',
        'out/report.sarif',
      ],
      { cwd: tmpDir, encoding: 'utf8' },
    );
    assert.equal(fixCliRes.status, 0);
    const sarifDisk = JSON.parse(
      await fs.readFile(path.join(tmpDir, 'out/report.sarif'), 'utf8'),
    );
    assert.equal(sarifDisk.version, '2.1.0');
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/compiler migrateProject supports dryRun preview and full schematic="all" codemods (inject, signal-inputs, signal-queries, control-flow)', async () => {
  const tmpDir = await createLintWorkspace('ngrs-migrate-all-');
  try {
    await fs.writeFile(
      path.join(tmpDir, 'src/app/api.service.ts'),
      `import { Injectable } from '@angular/core';
export class HttpClient {}

@Injectable({ providedIn: 'root' })
export class ApiService {
  constructor(private http: HttpClient) {}
}
`,
      'utf8',
    );

    const origHtml = `<div *ngIf="active">
  <h3>{{ title }}</h3>
</div>
<ul>
  <li *ngFor="let tag of tags; index as idx">{{ idx }}: {{ tag }}</li>
</ul>
`;
    await fs.writeFile(path.join(tmpDir, 'src/app/profile.component.html'), origHtml, 'utf8');

    const origTs = `import { Component, ElementRef, Input, ViewChild } from '@angular/core';

@Component({
  selector: 'app-profile',
  standalone: true,
  templateUrl: './profile.component.html'
})
export class ProfileComponent {
  @Input({ required: true }) title!: string;
  @Input() active = true;
  @ViewChild('box') boxEl?: ElementRef;
  tags = ['rust', 'angular'];

  summary(): string {
    return this.title.toUpperCase();
  }
}
`;
    await fs.writeFile(path.join(tmpDir, 'src/app/profile.component.ts'), origTs, 'utf8');

    const compiler = require('@ngrs/compiler');

    // 1. dryRun: true computes edits without modifying files on disk
    const preview = compiler.migrateProject({
      schematic: 'all',
      workspaceRoot: tmpDir,
      dryRun: true,
    });
    assert.ok(preview.totalEdits >= 5);
    assert.equal(
      await fs.readFile(path.join(tmpDir, 'src/app/profile.component.ts'), 'utf8'),
      origTs,
    );
    assert.equal(
      await fs.readFile(path.join(tmpDir, 'src/app/profile.component.html'), 'utf8'),
      origHtml,
    );

    // 2. dryRun: false applies all migrations cleanly
    const applied = compiler.migrateProject({
      schematic: 'all',
      workspaceRoot: tmpDir,
      dryRun: false,
    });
    assert.ok(applied.totalEdits >= 5);

    const migratedSvc = await fs.readFile(path.join(tmpDir, 'src/app/api.service.ts'), 'utf8');
    assert.match(migratedSvc, /private readonly http = inject\(HttpClient\);/);

    const migratedTs = await fs.readFile(path.join(tmpDir, 'src/app/profile.component.ts'), 'utf8');
    assert.match(migratedTs, /readonly title = input\.required<string>\(\);/);
    assert.match(migratedTs, /readonly active = input\(true\);/);
    assert.match(migratedTs, /readonly boxEl = viewChild<ElementRef>\('box'\);/);
    assert.match(migratedTs, /this\.title\(\)\.toUpperCase\(\)/);

    const migratedHtml = await fs.readFile(
      path.join(tmpDir, 'src/app/profile.component.html'),
      'utf8',
    );
    assert.match(migratedHtml, /@if \(active\(\)\)/);
    assert.match(migratedHtml, /@for \(tag of tags; track /);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/lint auto-discovers .eslintrc.json & eslint.config.mjs, honors eslint-disable comments, fixes unused-standalone-imports, caches incrementally, and runs signal-outputs & standalone codemods', async () => {
  const tmpDir = await createLintWorkspace('ngrs-lint-eslint-cache-');
  try {
    // 1. `.eslintrc.json` with JSONC comments disables `prefer-on-push` and elevates `unused-standalone-imports` to error
    await fs.writeFile(
      path.join(tmpDir, '.eslintrc.json'),
      `{
  // Auto-discovered workspace ESLint rules
  "overrides": [
    {
      "files": ["*.ts"],
      "rules": {
        "@angular-eslint/prefer-on-push-component-change-detection": "off",
        "@angular-eslint/unused-standalone-imports": ["error"],
      }
    }
  ]
}
`,
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/app/used-pill.component.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-used-pill', standalone: true, template: '<span>Pill</span>' })
export class UsedPillComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/unused-pill.component.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-unused-pill', standalone: true, template: '<span>Unused</span>' })
export class UnusedPillComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/page.component.html'),
      `<!-- eslint-disable-next-line @angular-eslint/template/alt-text -->
<img src="/suppressed-banner.png">
<app-used-pill />
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/page.component.ts'),
      `import { Component, EventEmitter, Output } from '@angular/core';
import { UsedPillComponent } from './used-pill.component';
import { UnusedPillComponent } from './unused-pill.component';

@Component({
  selector: 'app-page',
  standalone: true,
  imports: [UsedPillComponent, UnusedPillComponent],
  templateUrl: './page.component.html'
})
export class PageComponent {
  // eslint-disable-next-line @angular-eslint/no-output-native -- backward compat
  @Output() click = new EventEmitter<void>();
}
`,
      'utf8',
    );

    // Cold lint run: `prefer-on-push` off via .eslintrc.json, `alt-text` & `no-output-native` suppressed via eslint-disable,
    // only `unused-standalone-imports` reported as `error`!
    const cold = lintAngularProject({ workspaceRoot: tmpDir });
    assert.equal(cold.cached, false);
    assert.equal(
      cold.diagnostics.some((d) => d.rule.includes('prefer-on-push')),
      false,
      '.eslintrc.json rule=off must disable prefer-on-push',
    );
    assert.equal(
      cold.diagnostics.some((d) => d.rule.includes('alt-text')),
      false,
      'HTML eslint-disable-next-line must suppress alt-text',
    );
    assert.equal(
      cold.diagnostics.some((d) => d.rule.includes('no-output-native')),
      false,
      'TS eslint-disable-next-line must suppress no-output-native',
    );
    const unusedDiag = cold.diagnostics.find(
      (d) => d.rule === '@angular-eslint/unused-standalone-imports',
    );
    assert.ok(unusedDiag, 'expected unused-standalone-imports diagnostic');
    assert.equal(unusedDiag.severity, 'error');
    assert.equal(unusedDiag.fixable, true);

    // Second identical run hits incremental `ngrs-cache.bin` `"lint"` cache!
    const warm = lintAngularProject({ workspaceRoot: tmpDir });
    assert.equal(warm.cached, true);
    assert.equal(warm.errorCount, cold.errorCount);

    // `--fix` removes `UnusedPillComponent` from `@Component.imports` AND prunes its unused ES import!
    const fixed = lintAngularProject({ workspaceRoot: tmpDir, fix: true });
    assert.equal(fixed.errorCount, 0);
    const fixedPageTs = await fs.readFile(path.join(tmpDir, 'src/app/page.component.ts'), 'utf8');
    assert.match(fixedPageTs, /imports:\s*\[UsedPillComponent\]/);
    assert.equal(fixedPageTs.includes('UnusedPillComponent'), false);

    // 2. Test `migrateProject` `standalone` + `signal-outputs` codemods via N-API!
    const compiler = require('@ngrs/compiler');
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `${ANGULAR_CORE_STUB_DTS}\nexport declare function NgModule(meta: any): ClassDecorator;\nexport declare function output<T = void>(opts?: any): { emit(v: T): void };\n`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/legacy-item.component.ts'),
      `import { Component, EventEmitter, Output } from '@angular/core';
@Component({
  selector: 'app-legacy-item',
  standalone: false,
  template: '<app-used-pill />'
})
export class LegacyItemComponent {
  @Output('itemSelected') selected = new EventEmitter<number>();
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/app/legacy.module.ts'),
      `import { NgModule } from '@angular/core';
import { UsedPillComponent } from './used-pill.component';
import { LegacyItemComponent } from './legacy-item.component';

@NgModule({
  declarations: [LegacyItemComponent],
  imports: [UsedPillComponent],
  exports: [LegacyItemComponent]
})
export class LegacyModule {}
`,
      'utf8',
    );

    const standaloneRep = compiler.migrateProject({
      schematic: 'standalone',
      workspaceRoot: tmpDir,
    });
    assert.ok(standaloneRep.totalEdits >= 2);

    const sigOutRep = compiler.migrateProject({
      schematic: 'signal-outputs',
      workspaceRoot: tmpDir,
    });
    assert.ok(sigOutRep.totalEdits >= 1);

    const migratedItem = await fs.readFile(
      path.join(tmpDir, 'src/app/legacy-item.component.ts'),
      'utf8',
    );
    assert.match(migratedItem, /standalone:\s*true/);
    assert.match(migratedItem, /imports:\s*\[UsedPillComponent\]/);
    assert.match(
      migratedItem,
      /readonly selected = output<number>\(\{ alias: 'itemSelected' \}\);/,
    );

    const migratedMod = await fs.readFile(path.join(tmpDir, 'src/app/legacy.module.ts'), 'utf8');
    assert.match(migratedMod, /declarations:\s*\[\]/);
    assert.match(migratedMod, /imports:\s*\[UsedPillComponent,\s*LegacyItemComponent\]/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
