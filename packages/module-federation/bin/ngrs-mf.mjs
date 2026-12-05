#!/usr/bin/env node
/**
 * `ngrs-mf init` — Scaffolds Native Federation for an Angular CLI or Nx Host/Shell or Remote/MFE.
 */

import { initNativeFederationWorkspace } from '../src/init.mjs';

function parseArgs(argv) {
  const args = { cmd: argv[0] || 'init', type: 'host', port: null, project: null, remotes: null };
  for (let i = 1; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--type' && argv[i + 1]) args.type = argv[++i];
    else if (a.startsWith('--type=')) args.type = a.slice('--type='.length);
    else if (a === '--port' && argv[i + 1]) args.port = Number(argv[++i]);
    else if (a.startsWith('--port=')) args.port = Number(a.slice('--port='.length));
    else if (a === '--project' && argv[i + 1]) args.project = argv[++i];
    else if (a.startsWith('--project=')) args.project = a.slice('--project='.length);
    else if (a === '--remotes' && argv[i + 1]) args.remotes = argv[++i];
    else if (a.startsWith('--remotes=')) args.remotes = a.slice('--remotes='.length);
  }
  return args;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.cmd !== 'init') {
    console.log(
      'Usage: ngrs-mf init [--type host|shell|dynamic-host|remote|mfe] [--port 4200|4201] [--project <name>] [--remotes mfe1=http://localhost:4201/remoteEntry.json]',
    );
    process.exit(0);
  }

  try {
    initNativeFederationWorkspace({
      workspaceRoot: process.cwd(),
      type: args.type,
      port: args.port,
      project: args.project,
      remotes: args.remotes,
    });
  } catch (err) {
    console.error(err?.message || err);
    process.exit(1);
  }
}

main();
