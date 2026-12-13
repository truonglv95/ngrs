import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

function normalizeDiagnosticsForNapi(diagnostics) {
  const normalized = [];
  let firstError;
  for (const diag of diagnostics || []) {
    if (!diag) continue;
    const code = typeof diag.code === 'number' ? diag.code : 0;
    if (code === 5101 || code === 5107) {
      continue;
    }
    const category = String(diag.category || 'error');
    if (category === 'error' && !firstError) {
      firstError = diag;
    }
    normalized.push(
      typeof diag.code === 'number' && typeof diag.category === 'string' && typeof diag.message === 'string'
        ? diag
        : {
            ...diag,
            code,
            category,
            message: String(diag.message || ''),
          },
    );
  }
  return { normalized, firstError };
}

/**
 * Formats `@ngrs/compiler` diagnostics in 1:1 `@angular/build` / `esbuild.formatMessages` style
 * via native Rust (`@ngrs/compiler` `formatEsbuildDiagnostics`).
 *
 * @param {import('@ngrs/compiler').NgrsDiagnostic[]} diagnostics
 * @param {{ rootDir?: string, colors?: boolean }} [opts]
 * @returns {{ warnings: string[], errors: string[], firstError?: import('@ngrs/compiler').NgrsDiagnostic }}
 */
export function formatEsbuildDiagnostics(diagnostics, opts = {}) {
  const rootDir = opts.rootDir || process.cwd();
  const colors = Boolean(opts.colors);
  const { normalized, firstError } = normalizeDiagnosticsForNapi(diagnostics);
  if (normalized.length === 0) {
    return { warnings: [], errors: [], firstError: undefined };
  }
  const formatted = napi.formatEsbuildDiagnostics(normalized, { rootDir, colors });
  return {
    warnings: formatted.warnings,
    errors: formatted.errors,
    firstError,
  };
}

/**
 * Formats an array of `@ngrs/compiler` diagnostics into human-readable summary lines via native Rust.
 *
 * @param {import('@ngrs/compiler').NgrsDiagnostic[]} diagnostics
 * @param {string} [rootDir]
 * @returns {{ warnings: string[], errors: string[], firstError?: import('@ngrs/compiler').NgrsDiagnostic }}
 */
export function formatDiagnostics(diagnostics, rootDir = process.cwd()) {
  const { normalized, firstError } = normalizeDiagnosticsForNapi(diagnostics);
  if (normalized.length === 0) {
    return { warnings: [], errors: [], firstError: undefined };
  }
  const formatted = napi.formatDiagnosticsSummary(normalized, rootDir);
  return {
    warnings: formatted.warnings,
    errors: formatted.errors,
    firstError,
  };
}
