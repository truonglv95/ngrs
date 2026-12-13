import assert from 'node:assert/strict';
import test from 'node:test';
import {
  hasRealAngular,
  resolveBunBinary,
  runCli,
  runUnitTest,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [vitest/component, include, test-scripts, snapshot, tslib-resolution]: unit-test builder runs TestBed component specs with external HTML/SCSS, setupFiles & include/exclude globs', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/test-setup.ts': '(globalThis as any).__SETUP_HOOK_RAN = "SETUP_OK";\n',
      'src/app/card.component.html': '<article class="card">{{ heading() }} - {{ bootFlag }}</article>',
      'src/app/card.component.scss': '$fg: #123456; .card { color: $fg; }',
      'src/app/card.component.ts': `
        import { Component, input } from '@angular/core';
        @Component({
          selector: 'app-card',
          standalone: true,
          templateUrl: './card.component.html',
          styleUrl: './card.component.scss',
        })
        export class CardComponent {
          heading = input('Default Heading');
          bootFlag = (globalThis as any).__SETUP_HOOK_RAN || 'MISSING';
        }
      `,
      'src/app/card.component.spec.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { TestBed } from '@angular/core/testing';
        import { describe, expect, it } from 'vitest';
        import { CardComponent } from './card.component';

        describe('CardComponent', () => {
          it('renders external HTML template, SCSS & setupFiles globals', async () => {
            TestBed.configureTestingModule({
              imports: [CardComponent],
              providers: [provideZonelessChangeDetection()],
            });
            const fixture = TestBed.createComponent(CardComponent);
            fixture.componentRef.setInput('heading', 'Vitest Angular 21');
            await fixture.whenStable();
            expect(fixture.nativeElement.textContent).toContain('Vitest Angular 21 - SETUP_OK');
          });
        });
      `,
      'src/app/ignored.broken.spec.ts': `
        import { describe, expect, it } from 'vitest';
        describe('ExcludedSpec', () => {
          it('must be excluded by exclude glob', () => {
            expect(1).toBe(999);
          });
        });
      `,
      'src/main.ts': 'export {};',
    },
    async (ws) => {
      const { result } = await runUnitTest(ws, {
        runner: 'vitest',
        setupFiles: ['src/test-setup.ts'],
        include: ['src/app/**/*.spec.ts'],
        exclude: ['**/*.broken.spec.ts'],
      });
      assert.equal(result?.success, true);
    },
  );
});

test('angular-cli/e2e [test/test-fail-single-run & vitest/runner-config-path]: unit-test returns success:false (exit code 1) on failing spec and honors custom runnerConfig + filter', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'vitest.custom.mjs': `
        export default {
          test: {
            globals: true,
          },
        };
      `,
      'src/app/math.spec.ts': `
        import { describe, expect, it } from 'vitest';
        describe('MathSuite', () => {
          it('passes-addition', () => {
            expect(2 + 3).toBe(5);
          });
          it('fails-intentionally', () => {
            expect(2 + 2).toBe(5);
          });
        });
      `,
      'src/main.ts': 'export {};',
    },
    async (ws) => {
      // 1. Filtering to `passes-addition` with custom `runnerConfig` succeeds
      const filteredOk = await runUnitTest(ws, {
        runner: 'vitest',
        runnerConfig: 'vitest.custom.mjs',
        filter: 'passes-addition',
      });
      assert.equal(filteredOk.result?.success, true);

      // 2. Running unfiltered suite fails cleanly without hanging (`watch: false`)
      const unfilteredFail = runCli(ws, ['test', '--no-watch']);
      assert.notEqual(unfilteredFail.status, 0, 'Expected non-zero CLI exit code on failing spec');
    },
  );
});

test('angular-cli/e2e [vitest/library & bun runner parity]: executes Angular TestBed specs with Bun runner when bun is available', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');
  if (!resolveBunBinary()) return t.skip('bun binary not installed');

  await withAngularWorkspace(
    {
      'src/app/counter.service.ts': `
        import { Injectable, signal } from '@angular/core';
        @Injectable({ providedIn: 'root' })
        export class CounterService {
          value = signal(10);
          inc() { this.value.update((v) => v + 5); }
        }
      `,
      'src/app/counter.service.spec.ts': `
        import { TestBed } from '@angular/core/testing';
        import { CounterService } from './counter.service';

        describe('CounterService (Bun runner)', () => {
          it('increments signal via TestBed.inject', () => {
            const svc = TestBed.inject(CounterService);
            svc.inc();
            expect(svc.value()).toBe(15);
          });
        });
      `,
      'src/main.ts': 'export {};',
    },
    async (ws) => {
      const cliRes = runCli(ws, ['test', '--runner', 'bun']);
      assert.equal(cliRes.status, 0, `Bun test runner failed:\n${cliRes.stdout}\n${cliRes.stderr}`);
    },
  );
});
