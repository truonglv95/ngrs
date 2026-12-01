import { executeUnitTestBuilder } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

/**
 * Normalizes Nx `@nx/vite:test` / `@analogjs/vitest-angular:test` / `@nx/jest:jest` style options
 * (`configFile`, `testFile`, `testFiles`, `reportsDirectory`, `passWithNoTests`, `testPathPattern`)
 * seamlessly onto `@ngrs/build:unit-test` options so migrated Nx `project.json` files work without
 * manual option edits.
 */
function normalizeNxUnitTestOptions(rawOptions = {}) {
  const out = { ...rawOptions };

  // `@nx/vite:test` `configFile` -> `runnerConfig`
  if (out.runnerConfig === undefined && typeof out.configFile === 'string' && out.configFile.trim()) {
    out.runnerConfig = out.configFile.trim();
  }

  // Nx `testFile` / `testFiles` -> `include`
  if (!Array.isArray(out.include) || out.include.length === 0) {
    if (typeof out.testFile === 'string' && out.testFile.trim()) {
      out.include = [out.testFile.trim()];
    } else if (Array.isArray(out.testFiles) && out.testFiles.length > 0) {
      out.include = out.testFiles.filter((f) => typeof f === 'string' && f.trim());
    }
  }

  // Nx `testNamePattern` / `grep` -> `filter`
  if (out.filter === undefined) {
    if (typeof out.testNamePattern === 'string' && out.testNamePattern.trim()) {
      out.filter = out.testNamePattern.trim();
    } else if (typeof out.grep === 'string' && out.grep.trim()) {
      out.filter = out.grep.trim();
    }
  }

  // Nx `codeCoverage` alias -> `coverage`
  if (out.coverage === undefined && typeof out.codeCoverage === 'boolean') {
    out.coverage = out.codeCoverage;
  }

  return out;
}

export async function* unitTestExecutor(options = {}, context = {}) {
  const { builderContext, options: resolvedOptions } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:unit-test',
  );
  const mappedOptions = normalizeNxUnitTestOptions(resolvedOptions);
  try {
    yield* executeUnitTestBuilder(mappedOptions, builderContext);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default unitTestExecutor;
