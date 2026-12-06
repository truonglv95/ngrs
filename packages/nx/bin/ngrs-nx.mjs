#!/usr/bin/env node

import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadWorkspace, resolveProjectName } from '@ngrs/build';
import {
  applicationExecutor,
  devServerExecutor,
  extractI18nExecutor,
  packageExecutor,
  unitTestExecutor,
} from '../src/index.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);
const pkgJson = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'));
const { migrateNxWorkspaceOnDisk } = require('../src/generators/init/index.cjs');

const HELP_TEXT = `\
ngrs-nx v${pkgJson.version} — Rust-native Angular Plugin, Executors & CLI for Nx Monorepos

USAGE:
  npx nx add @ngrs/nx
  npx ngrs-nx init [options]
  npx ngrs-nx build [project] [-c <configuration>]
  npx ngrs-nx serve [project] [-p <port>] [--host <host>]
  npx ngrs-nx test [project] [--watch] [--coverage]
  npx ngrs-nx package <lib-project>
  npx ngrs-nx extract-i18n [project]

INIT OPTIONS:
      --project <name>        Migrate only a specific Nx project
      --no-plugin             Do not add '@ngrs/nx/plugin' to nx.json plugins
      --migrate-karma         Also migrate '@angular-devkit/build-angular:karma' targets
      --migrate-jest          Also migrate '@nx/jest:jest' targets on Angular projects
      --dry-run               Preview changes without writing files to disk
  -h, --help                  Show this help message
  -v, -V, --version           Show version number
`;

function parseArgs(argv) {
  let command = null;
  let project = undefined;
  let configuration = undefined;
  let help = false;
  let version = false;
  const options = {};

  let i = 0;
  if (argv[0] && !argv[0].startsWith('-')) {
    const cmd = argv[0];
    if (
      ['init', 'build', 'b', 'serve', 's', 'dev', 'test', 't', 'package', 'extract-i18n', 'xi18n'].includes(
        cmd,
      )
    ) {
      command =
        cmd === 'b'
          ? 'build'
          : cmd === 's' || cmd === 'dev'
            ? 'serve'
            : cmd === 't'
              ? 'test'
              : cmd === 'xi18n'
                ? 'extract-i18n'
                : cmd;
      i = 1;
      if (argv[1] && !argv[1].startsWith('-')) {
        project = argv[1];
        i = 2;
      }
    }
  }

  for (; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '-h' || arg === '--help') {
      help = true;
    } else if (arg === '-v' || arg === '-V' || arg === '--version') {
      version = true;
    } else if ((arg === '-c' || arg === '--configuration') && argv[i + 1]) {
      configuration = argv[++i];
    } else if (arg.startsWith('--configuration=')) {
      configuration = arg.slice('--configuration='.length);
    } else if (arg === '--project' && argv[i + 1]) {
      project = argv[++i];
    } else if (arg.startsWith('--project=')) {
      project = arg.slice('--project='.length);
    } else if (arg === '--no-plugin') {
      options.addPlugin = false;
    } else if (arg === '--migrate-karma') {
      options.migrateKarma = true;
    } else if (arg === '--migrate-jest') {
      options.migrateJest = true;
    } else if (arg === '--dry-run') {
      options.dryRun = true;
    } else if ((arg === '-p' || arg === '--port') && argv[i + 1]) {
      options.port = Number(argv[++i]);
    } else if (arg.startsWith('--port=')) {
      options.port = Number(arg.slice('--port='.length));
    } else if (arg === '--host' && argv[i + 1]) {
      options.host = argv[++i];
    } else if (arg.startsWith('--host=')) {
      options.host = arg.slice('--host='.length);
    } else if (arg === '-w' || arg === '--watch') {
      options.watch = true;
    } else if (arg === '--no-watch') {
      options.watch = false;
    } else if (arg === '--coverage') {
      options.coverage = true;
    } else if (arg === '--bun') {
      if (command === 'test') {
        options.runner = 'bun';
      } else {
        options.bundler = 'bun';
      }
    } else if (arg === '--bundler' && argv[i + 1]) {
      options.bundler = argv[++i];
    } else if (arg.startsWith('--bundler=')) {
      options.bundler = arg.slice('--bundler='.length);
    } else if (arg === '--runner' && argv[i + 1]) {
      options.runner = argv[++i];
    } else if (arg.startsWith('--runner=')) {
      options.runner = arg.slice('--runner='.length);
    } else if (arg === '--verbose') {
      options.verbose = true;
    }
  }

  return { command, project, configuration, help, version, options };
}

async function main() {
  const parsed = parseArgs(process.argv.slice(2));
  if (parsed.version) {
    console.log(pkgJson.version);
    return;
  }
  if (parsed.help || !parsed.command) {
    console.log(HELP_TEXT);
    return;
  }

  const cwd = process.cwd();
  if (parsed.command === 'init') {
    const { updates } = await migrateNxWorkspaceOnDisk(cwd, {
      ...parsed.options,
      ...(parsed.project ? { project: parsed.project } : {}),
      logger: console,
    });
    if (updates.length === 0) {
      console.log('[ngrs-nx] Workspace is already configured for @ngrs/nx.');
    } else {
      console.log(
        `[ngrs-nx] ${parsed.options.dryRun ? 'Dry-run previewed' : 'Applied'} ${updates.length} workspace update(s).`,
      );
    }
    return;
  }

  const loaded = await loadWorkspace(cwd);
  const projectName = resolveProjectName(loaded.workspace, parsed.project);
  const context = {
    root: loaded.workspaceRoot,
    projectName,
    targetName: parsed.command === 'package' ? 'build' : parsed.command,
    configurationName: parsed.configuration,
    projectsConfigurations: { version: 2, projects: loaded.workspace.projects },
    nxJsonConfiguration: loaded.workspace.nxJson,
  };

  if (parsed.command === 'package') {
    const res = await packageExecutor(parsed.options, context);
    if (!res?.success) process.exitCode = 1;
    return;
  }

  const executorMap = {
    build: applicationExecutor,
    serve: devServerExecutor,
    test: unitTestExecutor,
    'extract-i18n': extractI18nExecutor,
  };
  const executor = executorMap[parsed.command];
  const execResult = executor(parsed.options, context);
  if (execResult && typeof execResult[Symbol.asyncIterator] === 'function') {
    for await (const out of execResult) {
      if (!out?.success) {
        process.exitCode = 1;
      }
    }
  } else {
    const out = await execResult;
    if (!out?.success) {
      process.exitCode = 1;
    }
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
