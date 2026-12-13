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

test('conformance/unit-test [utils/resolve-conditions & behavior/vitest-conditions]: applies default development, custom build conditions, and empty conditions: [] across direct & transitive dependencies', async (t) => {
  const { getPackageConditions } = await import('../../packages/build/src/resolve-conditions.mjs');

  assert.deepEqual(getPackageConditions({ customConditions: undefined, optimization: false }), [
    'es2015',
    'es2020',
    'module',
    'development',
  ]);
  assert.deepEqual(getPackageConditions({ customConditions: undefined, optimization: true }), [
    'es2015',
    'es2020',
    'module',
    'production',
  ]);
  assert.deepEqual(getPackageConditions({ customConditions: ['my-condition'], optimization: false }), [
    'es2015',
    'es2020',
    'my-condition',
  ]);
  assert.deepEqual(getPackageConditions({ customConditions: [], optimization: false }), [
    'es2015',
    'es2020',
  ]);
  assert.deepEqual(
    getPackageConditions({ platform: 'browser', customConditions: [], optimization: false }),
    ['es2015', 'es2020', 'browser'],
  );
  assert.deepEqual(
    getPackageConditions({
      frameworkVersion: '21.0.0',
      customConditions: undefined,
      optimization: true,
    }),
    ['es2015', 'es2020', 'angular:linked-21.0.0', 'module', 'production'],
  );

  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  const pkgFiles = {
    'node_modules/cond-pkg/package.json': {
      name: 'cond-pkg',
      version: '1.0.0',
      type: 'module',
      exports: {
        '.': {
          types: './index.d.ts',
          development: './development.mjs',
          'my-condition': './custom.mjs',
          default: './default.mjs',
        },
      },
    },
    'node_modules/cond-pkg/index.d.ts': 'export declare const VALUE: string;',
    'node_modules/cond-pkg/development.mjs': "export const VALUE = 'development-value';",
    'node_modules/cond-pkg/custom.mjs': "export const VALUE = 'custom-value';",
    'node_modules/cond-pkg/default.mjs': "export const VALUE = 'default-value';",
    'node_modules/wrapper-pkg/package.json': {
      name: 'wrapper-pkg',
      version: '1.0.0',
      type: 'module',
      exports: {
        '.': { types: './index.d.ts', default: './index.mjs' },
      },
    },
    'node_modules/wrapper-pkg/index.d.ts': 'export declare const WRAPPED_VALUE: string;',
    'node_modules/wrapper-pkg/index.mjs': "export { VALUE as WRAPPED_VALUE } from 'cond-pkg';",
    'src/main.ts': 'export {};',
  };

  const makeSpec = (expected) => `
    import { describe, expect, test } from 'vitest';
    import { VALUE } from 'cond-pkg';
    import { WRAPPED_VALUE } from 'wrapper-pkg';

    describe('cond-pkg conditions', () => {
      test('resolves direct & transitive exports with expected condition', () => {
        expect(VALUE).toBe('${expected}');
        expect(WRAPPED_VALUE).toBe('${expected}');
      });
    });
  `;

  for (const [buildConditions, expectedValue] of [
    [undefined, 'development-value'],
    [['my-condition'], 'custom-value'],
    [[], 'default-value'],
  ]) {
    await withAngularWorkspace(
      {
        ...pkgFiles,
        'src/app/cond.spec.ts': makeSpec(expectedValue),
      },
      {
        buildOptions: buildConditions !== undefined ? { conditions: buildConditions } : {},
      },
      async (ws) => {
        const { result } = await runUnitTest(ws, { runner: 'vitest' });
        assert.equal(
          result?.success,
          true,
          `Expected Vitest to resolve "${expectedValue}" for conditions=${JSON.stringify(buildConditions)}`,
        );
      },
    );
  }
});
