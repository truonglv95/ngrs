import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);

/**
 * Starts the native Rust Angular Language Server (`ngrs lsp`) over JSON-RPC `stdio`.
 *
 * Uses the in-process `@ngrs/compiler` N-API binding (`runLspStdio()`) so zero Rust toolchain
 * or extra binary downloads are needed, falling back to a `ngrs` binary on `PATH` if present.
 *
 * @returns {number} Exit code returned when the LSP session closes.
 */
export function startLanguageServerStdio() {
  try {
    const compiler = require('@ngrs/compiler');
    if (typeof compiler.runLspStdio === 'function') {
      return compiler.runLspStdio();
    }
  } catch {
    // Fall back to standalone `ngrs` binary if N-API addon is not loaded
  }

  const res = spawnSync('ngrs', ['lsp'], { stdio: 'inherit' });
  if (res.error) {
    process.stderr.write(
      `[@ngrs/language-server] Failed to launch Rust LSP: ${res.error.message}\n`,
    );
    return 1;
  }
  return res.status ?? 0;
}

export function getVersion() {
  try {
    const compiler = require('@ngrs/compiler');
    if (typeof compiler.version === 'function') {
      return compiler.version();
    }
  } catch {
    // Ignore
  }
  const pkg = require('../package.json');
  return pkg.version;
}
