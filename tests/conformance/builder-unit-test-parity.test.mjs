import assert from 'node:assert/strict';
import test from 'node:test';
import {
  hasRealAngular,
  runUnitTest,
  withAngularWorkspace,
} from '../integration/_harness.mjs';

test('conformance/unit-test [listTests, include, exclude]: discovers matching spec files without executing tests when listTests: true', async () => {
  await withAngularWorkspace(
    {
      'src/app/alpha.spec.ts': 'throw new Error("must not execute during listTests");',
      'src/app/beta.spec.ts': 'throw new Error("must not execute during listTests");',
      'src/app/skip.e2e.spec.ts': 'throw new Error("excluded");',
      'src/main.ts': 'export {};',
    },
    { linkNodeModules: false },
    async (ws) => {
      const { result, logs } = await runUnitTest(ws, {
        listTests: true,
        include: ['src/app/**/*.spec.ts'],
        exclude: ['**/*.e2e.spec.ts'],
      });
      assert.equal(result?.success, true);
      const joined = logs.infos.join('\n');
      assert.match(joined, /alpha\.spec\.ts/);
      assert.match(joined, /beta\.spec\.ts/);
      assert.ok(!joined.includes('skip.e2e.spec.ts'), 'Excluded spec must not appear in listTests');
    },
  );
});

test('conformance/unit-test [providersFile, polyfills, reporters/outputFile, vitest-barrel-side-effects]: injects global TestBed providersFile & writes JSON test report', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/test-providers.ts': `
        import { InjectionToken } from '@angular/core';
        export const API_ORIGIN = new InjectionToken<string>('API_ORIGIN');
        export default [{ provide: API_ORIGIN, useValue: 'https://api.conformance.local' }];
      `,
      'src/app/barrel/a.ts': `
        export const A_VAL = 'BARREL_A';
      `,
      'src/app/barrel/index.ts': `
        export * from './a';
      `,
      'src/app/providers.spec.ts': `
        import { TestBed } from '@angular/core/testing';
        import { describe, expect, it } from 'vitest';
        import { API_ORIGIN } from '../test-providers';
        import { A_VAL } from './barrel';

        describe('providersFile & barrel imports', () => {
          it('resolves providersFile token in TestBed without manual configureTestingModule', () => {
            expect(TestBed.inject(API_ORIGIN)).toBe('https://api.conformance.local');
            expect(A_VAL).toBe('BARREL_A');
          });
        });
      `,
      'src/main.ts': 'export {};',
    },
    async (ws) => {
      const { result } = await runUnitTest(ws, {
        runner: 'vitest',
        providersFile: 'src/test-providers.ts',
        reporters: ['json'],
        outputFile: 'test-results/report.json',
      });
      assert.equal(result?.success, true);
      assert.ok(ws.exists('test-results/report.json'), 'Expected JSON reporter outputFile to be written');
      const report = JSON.parse(await ws.readText('test-results/report.json'));
      assert.equal(report.success, true);
    },
  );
});
