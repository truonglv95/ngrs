import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { formatLintReport, lintAngularProject } from '../src/index.mjs';

const require = createRequire(import.meta.url);

test('@ngrs/lint and @ngrs/compiler migrateProject execute native Rust linting, --fix, and codemods', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-js-lint-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'src/app'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', typings: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      `export declare enum ChangeDetectionStrategy { OnPush = 0, Default = 1 }
export declare function Component(meta: any): ClassDecorator;
export declare function Input(opts?: any): PropertyDecorator;
export declare function input<T = any>(initial?: T, opts?: any): () => T;
export declare namespace input { function required<T = any>(opts?: any): () => T; }
`,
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
    await fs.writeFile(
      path.join(tmpDir, 'src/app/hero.component.ts'),
      `import { Component, Input } from '@angular/core';

@Component({
  selector: 'app-hero',
  standalone: true,
  template: \`<img src="/logo.png"><h1>{{ heading }}</h1>\`
})
export class HeroComponent {
  @Input() heading = 'Hello';
  ngOnInit() {}
}
`,
      'utf8',
    );

    const initialReport = lintAngularProject({ workspaceRoot: tmpDir });
    assert.ok(initialReport.errorCount >= 1); // missing alt-text on <img>
    assert.ok(initialReport.warningCount >= 2); // OnPush + empty ngOnInit
    const formatted = formatLintReport(initialReport, 'stylish');
    assert.equal(formatted.includes('@angular-eslint/template/alt-text'), true);

    const fixedReport = lintAngularProject({ workspaceRoot: tmpDir, fix: true });
    assert.ok(fixedReport.fixedFiles.length >= 1);

    const compiler = require('@ngrs/compiler');
    const mig = compiler.migrateProject({
      schematic: 'signal-inputs',
      workspaceRoot: tmpDir,
      dryRun: false,
    });
    assert.ok(mig.totalEdits >= 2);

    const afterTs = await fs.readFile(path.join(tmpDir, 'src/app/hero.component.ts'), 'utf8');
    assert.equal(afterTs.includes('ChangeDetectionStrategy.OnPush'), true);
    assert.equal(afterTs.includes("readonly heading = input('Hello');"), true);
    assert.equal(afterTs.includes('{{ heading() }}'), true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true });
  }
});
