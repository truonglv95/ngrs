#!/usr/bin/env node
import { getVersion, startLanguageServerStdio } from '../src/index.mjs';

const args = process.argv.slice(2);
if (args.includes('--version') || args.includes('-v')) {
  process.stdout.write(`${getVersion()}\n`);
  process.exit(0);
}
if (args.includes('--help') || args.includes('-h')) {
  process.stdout.write(
    `ngrs-lsp v${getVersion()} — 100% Rust Angular Language Server\n\nUsage:\n  ngrs-lsp [--stdio]\n  npx @ngrs/language-server --stdio\n`,
  );
  process.exit(0);
}

process.exit(startLanguageServerStdio());
