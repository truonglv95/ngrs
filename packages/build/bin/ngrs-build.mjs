#!/usr/bin/env node

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  createConsoleLogger,
  createWorkspaceBuilderContext,
} from '../src/architect-compat.mjs';
import {
  loadWorkspace,
  normalizeApplicationOptions,
  normalizeDevServerOptions,
  resolveProjectName,
  resolveTargetOptions,
} from '../src/workspace.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const pkgJson = JSON.parse(
  fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'),
);

const HELP_TEXT = `\
ngrs-build v${pkgJson.version} — Rust-native Angular Application Builder & Vite Dev-Server

USAGE:
  ng add @ngrs/build [--project <name>]
  ngrs init [project] [--dry-run] [--bun] [--lint]
  ngrs build [project] [options]
  ngrs serve [project] [options]
  ngrs test [project] [options]
  ngrs-build init [project] [--dry-run] [--bun] [--lint]
  ngrs-build build [project] [options]
  ngrs-build serve [project] [options]
  ngrs-build test [project] [options]
  ngrs-build extract-i18n [project] [options]

BUILD OPTIONS:
  -c, --configuration <name>         Angular workspace configuration(s) (default: "production")
      --output-path <dir>            Override output directory path
      --base-href <url>              Base URL for the application being built
      --deploy-url <url>             URL where files will be deployed
      --source-map / --no-source-map Emit script & style source maps
      --optimization / --no-optimization
                                     Enable/disable bundle minification & optimizations
      --output-hashing <mode>        Output filename hashing: none | all | media | bundles
      --aot / --no-aot               Build using Ahead-of-Time compilation (default: true)
      --delete-output-path / --no-delete-output-path
                                     Delete output path before building (default: true)
      --named-chunks                 Use file name for lazy loaded chunks
      --subresource-integrity        Enable Subresource Integrity (SRI) hashes in index.html
      --stats-json                   Write bundle stats.json to output directory
      --analyze [path]               Write interactive zero-dep bundle treemap HTML report (stats.html)
  -w, --watch                        Rebuild when files change
      --poll <ms>                    Enable polling file watcher with interval in milliseconds
      --verbose                      Enable verbose build logging

SERVE OPTIONS:
  -c, --configuration <name>         Angular serve/build configuration (default: "development")
      --build-target <target>        Build target in "project:target[:configuration]" format
      --browser-target <target>      Legacy alias for --build-target
  -p, --port <port>                  Port to listen on (default: 4200, or $PORT)
      --host <host>                  Host to listen on (default: "localhost")
  -o, --open                         Open the application URL in default browser
      --ssl                          Serve using HTTPS
      --ssl-key <path>               SSL private key path
      --ssl-cert <path>              SSL certificate path
      --proxy-config <path>          Proxy configuration file (.json, .js, .mjs, .cjs)
      --bun, --bundler <vite|bun>    Use pure-Bun in-memory Dev-Server (@ngrs/bun/dev-server)
      --hmr / --no-hmr               Enable/disable Angular Hot Module Replacement (default: true)
      --live-reload / --no-live-reload
                                     Enable/disable live page reload on change (default: true)
      --serve-path <path>            URL pathname where the application will be served
      --allowed-hosts <hosts>        Comma-separated allowed hosts (or "true" for all)
      --poll <ms>                    Enable polling file watcher with interval in milliseconds
      --verbose                      Enable verbose server logging

GENERAL OPTIONS:
  -h, --help                         Show this help message
  -v, -V, --version                  Show version number
`;

function splitFlag(arg) {
  if (!arg.startsWith('--')) return null;
  const eq = arg.indexOf('=');
  if (eq === -1) return { flag: arg, value: undefined };
  return { flag: arg.slice(0, eq), value: arg.slice(eq + 1) };
}

function parseBooleanInline(val, defaultIfOmitted = true) {
  if (val === undefined) return defaultIfOmitted;
  const lower = val.trim().toLowerCase();
  if (lower === 'false' || lower === '0' || lower === 'no') return false;
  return true;
}

function parseCliArgs(argv) {
  let command = null;
  let project = undefined;
  let configuration = undefined;
  let help = false;
  let version = false;
  const overrides = {};

  let i = 0;
  if (argv[0] && !argv[0].startsWith('-')) {
    if (
      argv[0] === 'build' ||
      argv[0] === 'b' ||
      argv[0] === 'serve' ||
      argv[0] === 's' ||
      argv[0] === 'dev' ||
      argv[0] === 'extract-i18n' ||
      argv[0] === 'xi18n' ||
      argv[0] === 'test' ||
      argv[0] === 't' ||
      argv[0] === 'init' ||
      argv[0] === 'cache' ||
      argv[0] === 'generate' ||
      argv[0] === 'g' ||
      argv[0] === 'new' ||
      argv[0] === 'n' ||
      argv[0] === 'version'
    ) {
      command =
        argv[0] === 'b'
          ? 'build'
          : argv[0] === 's' || argv[0] === 'dev'
            ? 'serve'
            : argv[0] === 't'
              ? 'test'
              : argv[0] === 'xi18n'
                ? 'extract-i18n'
                : argv[0] === 'g'
                  ? 'generate'
                  : argv[0] === 'n'
                    ? 'new'
                    : argv[0];
      i = 1;
    }
  }

  const takeValue = (inlineVal) => {
    if (inlineVal !== undefined) return inlineVal;
    if (i + 1 >= argv.length) {
      throw new Error(`Missing value for option "${argv[i]}".`);
    }
    i += 1;
    return argv[i];
  };

  while (i < argv.length) {
    const raw = argv[i];
    if (raw === '-h' || raw === '--help') {
      help = true;
      i += 1;
      continue;
    }
    if (raw === '-v' || raw === '-V' || raw === '--version') {
      version = true;
      i += 1;
      continue;
    }
    if (raw === '-c') {
      configuration = takeValue(undefined);
      i += 1;
      continue;
    }
    if (raw === '-w') {
      overrides.watch = true;
      i += 1;
      continue;
    }
    if (raw === '-o') {
      overrides.open = true;
      i += 1;
      continue;
    }
    if (raw === '-p' && command === 'serve') {
      overrides.port = Number(takeValue(undefined));
      i += 1;
      continue;
    }

    const long = splitFlag(raw);
    if (long) {
      switch (long.flag) {
        case '--configuration':
          configuration = takeValue(long.value);
          break;
        case '--prod':
          configuration = 'production';
          break;
        case '--output-path':
        case '--outputPath':
          overrides.outputPath = takeValue(long.value);
          break;
        case '--base-href':
        case '--baseHref':
          overrides.baseHref = takeValue(long.value);
          break;
        case '--deploy-url':
        case '--deployUrl':
          overrides.deployUrl = takeValue(long.value);
          break;
        case '--source-map':
        case '--sourceMap':
          overrides.sourceMap = parseBooleanInline(long.value, true);
          break;
        case '--no-source-map':
          overrides.sourceMap = false;
          break;
        case '--optimization':
          overrides.optimization = parseBooleanInline(long.value, true);
          break;
        case '--no-optimization':
          overrides.optimization = false;
          break;
        case '--output-hashing':
        case '--outputHashing':
          overrides.outputHashing = takeValue(long.value);
          break;
        case '--aot':
          overrides.aot = parseBooleanInline(long.value, true);
          break;
        case '--no-aot':
          overrides.aot = false;
          break;
        case '--delete-output-path':
        case '--deleteOutputPath':
          overrides.deleteOutputPath = parseBooleanInline(long.value, true);
          break;
        case '--no-delete-output-path':
          overrides.deleteOutputPath = false;
          break;
        case '--named-chunks':
        case '--namedChunks':
          overrides.namedChunks = parseBooleanInline(long.value, true);
          break;
        case '--no-named-chunks':
          overrides.namedChunks = false;
          break;
        case '--extract-licenses':
        case '--extractLicenses':
          overrides.extractLicenses = parseBooleanInline(long.value, true);
          break;
        case '--no-extract-licenses':
          overrides.extractLicenses = false;
          break;
        case '--subresource-integrity':
        case '--subresourceIntegrity':
          overrides.subresourceIntegrity = parseBooleanInline(long.value, true);
          break;
        case '--no-subresource-integrity':
          overrides.subresourceIntegrity = false;
          break;
        case '--stats-json':
        case '--statsJson':
          overrides.statsJson = parseBooleanInline(long.value, true);
          break;
        case '--no-stats-json':
          overrides.statsJson = false;
          break;
        case '--analyze':
        case '--bundle-analyzer':
          if (
            long.value !== undefined &&
            long.value !== '' &&
            long.value !== 'true' &&
            long.value !== 'false'
          ) {
            overrides.analyze = long.value;
          } else {
            overrides.analyze = parseBooleanInline(long.value, true);
          }
          break;
        case '--watch':
          overrides.watch = parseBooleanInline(long.value, true);
          break;
        case '--no-watch':
          overrides.watch = false;
          break;
        case '--poll':
          overrides.poll = Number(takeValue(long.value));
          break;
        case '--verbose':
          overrides.verbose = parseBooleanInline(long.value, true);
          break;
        case '--no-verbose':
          overrides.verbose = false;
          break;
        case '--progress':
          overrides.progress = parseBooleanInline(long.value, true);
          break;
        case '--no-progress':
          overrides.progress = false;
          break;
        case '--color':
        case '--colors':
          overrides.colors = parseBooleanInline(long.value, true);
          break;
        case '--no-color':
        case '--no-colors':
          overrides.colors = false;
          break;
        case '--project':
          if (command === 'generate') {
            overrides.targetProject = takeValue(long.value);
          } else {
            project = takeValue(long.value);
          }
          break;
        case '--dry-run':
        case '--dryRun':
          overrides.dryRun = parseBooleanInline(long.value, true);
          break;
        case '--coverage':
        case '--code-coverage':
          overrides.coverage = parseBooleanInline(long.value, true);
          break;
        case '--no-coverage':
          overrides.coverage = false;
          break;
        case '--filter':
          overrides.filter = takeValue(long.value);
          break;
        case '--include': {
          const val = takeValue(long.value);
          overrides.include = [...(overrides.include || []), val];
          break;
        }
        case '--exclude': {
          const val = takeValue(long.value);
          overrides.exclude = [...(overrides.exclude || []), val];
          break;
        }
        case '--reporters': {
          const val = takeValue(long.value);
          overrides.reporters = val.split(',').map((s) => s.trim()).filter(Boolean);
          break;
        }
        case '--list-tests':
        case '--listTests':
          overrides.listTests = parseBooleanInline(long.value, true);
          break;
        case '--headless':
          overrides.headless = parseBooleanInline(long.value, true);
          break;
        case '--no-headless':
          overrides.headless = false;
          break;
        case '--environment':
          overrides.environment = takeValue(long.value);
          break;
        case '--port':
          overrides.port = Number(takeValue(long.value));
          break;
        case '--host':
          overrides.host = takeValue(long.value);
          break;
        case '--open':
          overrides.open = parseBooleanInline(long.value, true);
          break;
        case '--ssl':
          overrides.ssl = parseBooleanInline(long.value, true);
          break;
        case '--no-ssl':
          overrides.ssl = false;
          break;
        case '--ssl-key':
        case '--sslKey':
          overrides.sslKey = takeValue(long.value);
          break;
        case '--ssl-cert':
        case '--sslCert':
          overrides.sslCert = takeValue(long.value);
          break;
        case '--proxy-config':
        case '--proxyConfig':
          overrides.proxyConfig = takeValue(long.value);
          break;
        case '--hmr':
          overrides.hmr = parseBooleanInline(long.value, true);
          break;
        case '--no-hmr':
          overrides.hmr = false;
          break;
        case '--live-reload':
        case '--liveReload':
          overrides.liveReload = parseBooleanInline(long.value, true);
          break;
        case '--no-live-reload':
          overrides.liveReload = false;
          break;
        case '--serve-path':
        case '--servePath':
          overrides.servePath = takeValue(long.value);
          break;
        case '--build-target':
        case '--buildTarget':
          overrides.buildTarget = takeValue(long.value);
          break;
        case '--browser-target':
        case '--browserTarget':
          overrides.browserTarget = takeValue(long.value);
          break;
        case '--allowed-hosts':
        case '--allowedHosts': {
          const val = takeValue(long.value);
          overrides.allowedHosts =
            val === 'true'
              ? true
              : val
                  .split(',')
                  .map((s) => s.trim())
                  .filter(Boolean);
          break;
        }
        case '--format':
          overrides.format = takeValue(long.value);
          break;
        case '--out-file':
        case '--outFile':
          overrides.outFile = takeValue(long.value);
          break;
        case '--bun':
          overrides.bun = parseBooleanInline(long.value, true);
          break;
        case '--bundler':
          overrides.bundler = takeValue(long.value);
          break;
        case '--runner':
          overrides.runner = takeValue(long.value);
          break;
        case '--lint':
          overrides.lint = parseBooleanInline(long.value, true);
          break;
        case '--no-lint':
          overrides.lint = false;
          break;
        case '--prefix':
          overrides.prefix = takeValue(long.value);
          break;
        case '--style':
          overrides.style = takeValue(long.value);
          break;
        case '--flat':
          overrides.flat = parseBooleanInline(long.value, true);
          break;
        case '--no-flat':
          overrides.flat = false;
          break;
        case '--inline-template':
        case '--inlineTemplate':
          overrides.inlineTemplate = parseBooleanInline(long.value, true);
          break;
        case '--no-inline-template':
          overrides.inlineTemplate = false;
          break;
        case '--inline-style':
        case '--inlineStyle':
          overrides.inlineStyle = parseBooleanInline(long.value, true);
          break;
        case '--no-inline-style':
          overrides.inlineStyle = false;
          break;
        case '--skip-tests':
        case '--skipTests':
          overrides.skipTests = parseBooleanInline(long.value, true);
          break;
        case '--no-skip-tests':
          overrides.skipTests = false;
          break;
        case '--skip-install':
        case '--skipInstall':
          overrides.skipInstall = parseBooleanInline(long.value, true);
          break;
        case '--skip-git':
        case '--skipGit':
          overrides.skipGit = parseBooleanInline(long.value, true);
          break;
        case '--zoneless':
          overrides.zoneless = parseBooleanInline(long.value, true);
          break;
        case '--ssr':
          overrides.ssr = parseBooleanInline(long.value, true);
          break;
        case '--directory':
          overrides.directory = takeValue(long.value);
          break;
        default:
          throw new Error(`Unknown CLI option "${raw}". Run with --help for usage.`);
      }
      i += 1;
      continue;
    }

    if (!raw.startsWith('-')) {
      if (project === undefined) {
        project = raw;
        i += 1;
        continue;
      }
      if ((command === 'generate' || command === 'cache') && overrides._extraArg === undefined) {
        overrides._extraArg = raw;
        i += 1;
        continue;
      }
    }

    throw new Error(`Unexpected argument "${raw}". Run with --help for usage.`);
  }

  return {
    command: command || 'build',
    project,
    configuration,
    help,
    version,
    overrides,
  };
}

async function main() {
  const parsed = parseCliArgs(process.argv.slice(2));

  if (parsed.help) {
    process.stdout.write(HELP_TEXT);
    return 0;
  }
  if (parsed.version || parsed.command === 'version') {
    process.stdout.write(`${pkgJson.version}\n`);
    return 0;
  }

  const logger = createConsoleLogger(Boolean(parsed.overrides.verbose));

  if (parsed.command === 'cache') {
    const sub = parsed.project || 'info';
    const cacheDir = path.join(process.cwd(), '.angular', 'cache');
    if (sub === 'clean') {
      fs.rmSync(cacheDir, { recursive: true, force: true });
      logger.info('Deleted .angular/cache directory.');
      return 0;
    }
    if (sub === 'info') {
      const exists = fs.existsSync(cacheDir);
      logger.info(`Cache directory: ${cacheDir} (${exists ? 'present' : 'empty'})`);
      return 0;
    }
    if (sub === 'enable' || sub === 'on' || sub === 'disable' || sub === 'off') {
      const enabled = sub === 'enable' || sub === 'on';
      const angularJsonPath = path.join(process.cwd(), 'angular.json');
      if (fs.existsSync(angularJsonPath)) {
        const wsJson = JSON.parse(fs.readFileSync(angularJsonPath, 'utf8'));
        wsJson.cli = { ...(wsJson.cli || {}), cache: { ...(wsJson.cli?.cache || {}), enabled } };
        fs.writeFileSync(angularJsonPath, JSON.stringify(wsJson, null, 2) + '\n', 'utf8');
      }
      logger.info(`Disk cache ${enabled ? 'enabled' : 'disabled'}.`);
      return 0;
    }
    throw new Error(`Unknown cache subcommand "${sub}". Expected: clean | info | enable | disable.`);
  }

  if (parsed.command === 'generate') {
    const { generateAngularArtifact } = await import('../src/generate.mjs');
    const res = await generateAngularArtifact({
      schematic: parsed.project,
      name: parsed.overrides._extraArg,
      workspaceRoot: process.cwd(),
      project: parsed.overrides.targetProject,
      prefix: parsed.overrides.prefix,
      style: parsed.overrides.style,
      inlineTemplate: Boolean(parsed.overrides.inlineTemplate),
      inlineStyle: Boolean(parsed.overrides.inlineStyle),
      skipTests: Boolean(parsed.overrides.skipTests),
      flat: Boolean(parsed.overrides.flat),
      dryRun: Boolean(parsed.overrides.dryRun),
      logger,
    });
    for (const f of res?.files || []) {
      logger.info(`CREATE ${f}`);
    }
    return 0;
  }

  if (parsed.command === 'new') {
    const { createNewAngularWorkspace } = await import('../src/new-workspace.mjs');
    await createNewAngularWorkspace({
      name: parsed.project,
      cwd: process.cwd(),
      directory: parsed.overrides.directory,
      style: parsed.overrides.style || 'css',
      prefix: parsed.overrides.prefix || 'app',
      ssr: Boolean(parsed.overrides.ssr),
      zoneless: Boolean(parsed.overrides.zoneless),
      bun: Boolean(parsed.overrides.bun),
      skipInstall: Boolean(parsed.overrides.skipInstall ?? true),
      skipGit: Boolean(parsed.overrides.skipGit ?? true),
      dryRun: Boolean(parsed.overrides.dryRun),
    });
    return 0;
  }

  if (parsed.command === 'init') {
    const { initWorkspaceWithNgrsBuild } = await import('../src/ng-add.mjs');
    await initWorkspaceWithNgrsBuild({
      workspaceRoot: process.cwd(),
      project: parsed.project,
      dryRun: Boolean(parsed.overrides.dryRun),
      bun: Boolean(parsed.overrides.bun),
      lint: Boolean(parsed.overrides.lint),
      logger,
    });
    return 0;
  }

  const loaded = await loadWorkspace(process.cwd());
  const projectName = resolveProjectName(loaded.workspace, parsed.project);

  if (parsed.command === 'build') {
    const projectObj = loaded.workspace.projects[projectName] || {};
    const targets = projectObj.architect || projectObj.targets || {};
    const declaredBuilder = targets.build?.builder || '@ngrs/build:application';
    const targetSpec = {
      project: projectName,
      target: 'build',
      ...(parsed.configuration ? { configuration: parsed.configuration } : {}),
    };
    const resolvedBuildOpts = {
      ...(targets.build ? resolveTargetOptions(loaded.workspace, targetSpec, 'production') : {}),
      ...parsed.overrides,
    };

    // Seamlessly delegate `--bun` / `"bundler": "bun"` builds to native `bun` when invoked via `node`!
    if (
      (resolvedBuildOpts.bundler === 'bun' || resolvedBuildOpts.bun) &&
      typeof globalThis.Bun === 'undefined'
    ) {
      const osMod = await import('node:os');
      const cpMod = await import('node:child_process');
      const urlMod = await import('node:url');
      const homeBun = path.join(osMod.homedir(), '.bun', 'bin', 'bun');
      const bunCmd = process.env.BUN_BIN || (fs.existsSync(homeBun) ? homeBun : 'bun');
      const probe = cpMod.spawnSync(bunCmd, ['--version'], { encoding: 'utf8' });
      if (probe.status === 0) {
        const selfScript = urlMod.fileURLToPath(import.meta.url);
        return await new Promise((resolve) => {
          const child = cpMod.spawn(bunCmd, [selfScript, ...process.argv.slice(2)], {
            stdio: 'inherit',
          });
          child.on('exit', (code) => resolve(code ?? 0));
          child.on('error', () => resolve(1));
        });
      }
    }

    const context = createWorkspaceBuilderContext({
      workspaceRoot: loaded.workspaceRoot,
      workspace: loaded.workspace,
      target: targetSpec,
      builderName: declaredBuilder,
      logger,
    });

    if (declaredBuilder.endsWith(':ng-packagr') || declaredBuilder.endsWith(':library')) {
      const { executeNgPackagrBuilder } = await import('../src/builders/ng-packagr/index.mjs');
      let lastSuccess = true;
      for await (const output of executeNgPackagrBuilder(resolvedBuildOpts, context)) {
        lastSuccess = Boolean(output?.success);
        if (!resolvedBuildOpts.watch) break;
      }
      await context.runTeardowns();
      return lastSuccess ? 0 : 1;
    }

    if (declaredBuilder === '@ngrs/module-federation:build') {
      let buildFederation;
      try {
        ({ buildFederation } = await import('@ngrs/module-federation'));
      } catch {
        const fallbackUrl = new URL('../../module-federation/src/index.mjs', import.meta.url);
        ({ buildFederation } = await import(fallbackUrl.href));
      }
      const out = await buildFederation(resolvedBuildOpts, context);
      await context.runTeardowns();
      return out?.success ? 0 : 1;
    }

    const { buildApplication } = await import('../src/builders/application/index.mjs');
    let lastSuccess = true;
    for await (const output of buildApplication(resolvedBuildOpts, context)) {
      lastSuccess = Boolean(output?.success);
      if (!resolvedBuildOpts.watch) {
        break;
      }
    }
    await context.runTeardowns();
    return lastSuccess ? 0 : 1;
  }

  if (parsed.command === 'serve') {
    const projectObj = loaded.workspace.projects[projectName] || {};
    const targets = projectObj.architect || projectObj.targets || {};

    let rawServeOpts = {};
    if (targets.serve) {
      const serveTargetSpec = {
        project: projectName,
        target: 'serve',
        ...(parsed.configuration ? { configuration: parsed.configuration } : {}),
      };
      // If `-c <cfg>` was passed and exists on `serve.configurations`, use it; otherwise if it
      // only exists on `build.configurations`, forward it via `buildTarget`!
      const serveConfigs = targets.serve.configurations || {};
      if (parsed.configuration && !serveConfigs[parsed.configuration]) {
        rawServeOpts = {
          ...resolveTargetOptions(
            loaded.workspace,
            { project: projectName, target: 'serve' },
            'development',
          ),
          buildTarget: `${projectName}:build:${parsed.configuration}`,
        };
      } else {
        rawServeOpts = resolveTargetOptions(
          loaded.workspace,
          serveTargetSpec,
          'development',
        );
      }
    } else if (parsed.configuration) {
      rawServeOpts = {
        buildTarget: `${projectName}:build:${parsed.configuration}`,
      };
    }

    const mergedServeOpts = {
      ...rawServeOpts,
      ...parsed.overrides,
    };

    const normalizedServe = normalizeDevServerOptions(
      mergedServeOpts,
      loaded.workspace,
      projectName,
      loaded.workspaceRoot,
    );

    const devBuildRaw = {
      optimization: false,
      sourceMap: true,
      outputHashing: 'none',
      ...normalizedServe.buildTargetOptions,
    };
    const targetProjectMeta =
      loaded.workspace.projects[normalizedServe.buildTarget.project] || projectObj;
    const normalizedApp = normalizeApplicationOptions(
      devBuildRaw,
      targetProjectMeta,
      loaded.workspaceRoot,
      normalizedServe.buildTarget.project,
    );

    // If `--bun` / `"bundler": "bun"` was requested while running under Node, seamlessly delegate to native `bun`!
    if (
      (normalizedServe.bundler === 'bun' || normalizedApp.bundler === 'bun') &&
      typeof globalThis.Bun === 'undefined'
    ) {
      const osMod = await import('node:os');
      const cpMod = await import('node:child_process');
      const urlMod = await import('node:url');
      const homeBun = path.join(osMod.homedir(), '.bun', 'bin', 'bun');
      const bunCmd =
        process.env.BUN_BIN || (fs.existsSync(homeBun) ? homeBun : 'bun');
      const probe = cpMod.spawnSync(bunCmd, ['--version'], { encoding: 'utf8' });
      if (probe.status === 0) {
        const selfScript = urlMod.fileURLToPath(import.meta.url);
        return await new Promise((resolve) => {
          const child = cpMod.spawn(bunCmd, [selfScript, ...process.argv.slice(2)], {
            stdio: 'inherit',
          });
          child.on('exit', (code) => resolve(code ?? 0));
          child.on('error', () => resolve(1));
        });
      }
    }

    if (targets.serve?.builder === '@ngrs/module-federation:dev-server') {
      let serveFederation;
      try {
        ({ serveFederation } = await import('@ngrs/module-federation'));
      } catch {
        const fallbackUrl = new URL('../../module-federation/src/index.mjs', import.meta.url);
        ({ serveFederation } = await import(fallbackUrl.href));
      }
      const context = createWorkspaceBuilderContext({
        workspaceRoot: loaded.workspaceRoot,
        workspace: loaded.workspace,
        target: { project: projectName, target: 'serve' },
        builderName: '@ngrs/module-federation:dev-server',
        logger,
      });
      for await (const _out of serveFederation(mergedServeOpts, context)) {
        // Runs until SIGINT / teardown
      }
      return 0;
    }

    const { startDevServer } = await import('../src/builders/dev-server/index.mjs');
    const started = await startDevServer(normalizedServe, normalizedApp, logger);

    const shutdown = async () => {
      await started.server.close();
      process.exit(0);
    };
    process.once('SIGINT', shutdown);
    process.once('SIGTERM', shutdown);

    await new Promise((resolve) => {
      started.server.httpServer?.once('close', resolve);
    });
    return 0;
  }

  if (parsed.command === 'test') {
    const targetSpec = {
      project: projectName,
      target: 'test',
      ...(parsed.configuration ? { configuration: parsed.configuration } : {}),
    };
    let resolvedTestOpts = {};
    try {
      resolvedTestOpts = resolveTargetOptions(loaded.workspace, targetSpec);
    } catch {
      resolvedTestOpts = {};
    }
    const mergedTestOpts = {
      ...resolvedTestOpts,
      ...parsed.overrides,
    };

    const context = createWorkspaceBuilderContext({
      workspaceRoot: loaded.workspaceRoot,
      workspace: loaded.workspace,
      target: targetSpec,
      builderName: '@ngrs/build:unit-test',
      logger,
    });

    const { executeUnitTestBuilder } = await import('../src/builders/unit-test/index.mjs');
    let lastSuccess = true;
    for await (const output of executeUnitTestBuilder(mergedTestOpts, context)) {
      lastSuccess = Boolean(output?.success);
      if (!mergedTestOpts.watch) {
        break;
      }
    }
    await context.runTeardowns();
    return lastSuccess ? 0 : 1;
  }

  if (parsed.command === 'extract-i18n') {
    const { executeExtractI18nBuilder } = await import('../src/builders/extract-i18n/index.mjs');
    const context = createWorkspaceBuilderContext({
      workspaceRoot: loaded.workspaceRoot,
      workspace: loaded.workspace,
      target: {
        project: projectName,
        target: 'extract-i18n',
        ...(parsed.configuration ? { configuration: parsed.configuration } : {}),
      },
      builderName: '@ngrs/build:extract-i18n',
      logger,
    });
    const out = await executeExtractI18nBuilder(parsed.overrides, context);
    return out.success ? 0 : 1;
  }

  throw new Error(`Unsupported command "${parsed.command}".`);
}

function exitAfterFlush(code) {
  const flushStream = (stream) =>
    stream.writableLength > 0
      ? new Promise((resolve) => stream.once('drain', resolve))
      : Promise.resolve();
  Promise.all([flushStream(process.stdout), flushStream(process.stderr)]).finally(() => {
    process.exit(code);
  });
}

main().then(
  (code) => {
    exitAfterFlush(code);
  },
  (err) => {
    console.error(`Error: ${err instanceof Error ? err.message : String(err)}`);
    exitAfterFlush(1);
  },
);
