import { createRequire } from 'node:module';
import path from 'node:path';
import {
  parseTargetString,
  resolveProjectName,
  resolveTargetOptions,
} from './workspace.mjs';

export const BuilderSymbol = Symbol.for('@angular-devkit/architect:builder');
export const BuilderVersionSymbol = Symbol.for('@angular-devkit/architect:version');

function tryLoadRealArchitect() {
  const candidates = [
    () => createRequire(path.join(process.cwd(), 'package.json'))('@angular-devkit/architect'),
    () => createRequire(import.meta.url)('@angular-devkit/architect'),
  ];
  for (const load of candidates) {
    try {
      const mod = load();
      if (mod && typeof mod.createBuilder === 'function') {
        return mod;
      }
    } catch {
      // Fall back to lightweight compat wrapper
    }
  }
  return null;
}

/**
 * Wraps an async-generator / promise / sync builder handler using `@angular-devkit/architect`'s
 * `createBuilder` when installed in the workspace (so `ng build` / `ng serve` work natively!), and
 * falls back to a zero-bloat compatible `Builder` descriptor otherwise.
 */
export function createBuilder(handlerFn) {
  const realArchitect = tryLoadRealArchitect();
  if (realArchitect) {
    const wrapped = realArchitect.createBuilder(handlerFn);
    wrapped.execute = handlerFn;
    return wrapped;
  }

  return {
    handler: handlerFn,
    execute: handlerFn,
    [BuilderSymbol]: true,
    [BuilderVersionSymbol]: '0.1900.0',
  };
}

/**
 * Creates a clean console `LoggerApi` compatible with `@angular-devkit/core`'s `logging.LoggerApi`.
 */
export function createConsoleLogger(verbose = false) {
  return {
    createChild() {
      return createConsoleLogger(verbose);
    },
    log(level, message) {
      if (level === 'debug' && !verbose) return;
      if (level === 'error' || level === 'fatal') {
        console.error(message);
      } else if (level === 'warn') {
        console.warn(message);
      } else {
        console.log(message);
      }
    },
    debug(message) {
      if (verbose) {
        console.debug(message);
      }
    },
    info(message) {
      console.log(message);
    },
    warn(message) {
      console.warn(message);
    },
    error(message) {
      console.error(message);
    },
    fatal(message) {
      console.error(message);
    },
  };
}

/**
 * Creates an `@angular-devkit/architect`-compatible `BuilderContext` backed by a loaded
 * `angular.json` workspace for standalone CLI (`ngrs build` / `ngrs serve`) and programmatic runs.
 */
export function createWorkspaceBuilderContext({
  workspaceRoot,
  workspace,
  target,
  builderName = '@ngrs/build:application',
  logger = createConsoleLogger(false),
}) {
  const teardowns = [];

  return {
    id: 1,
    builder: {
      builderName,
      description: 'ngrs builder',
      optionSchema: {},
    },
    logger,
    workspaceRoot,
    _workspace: workspace,
    currentDirectory: process.cwd(),
    target,
    teardowns,
    addTeardown(fn) {
      teardowns.push(fn);
    },
    reportRunning() {},
    reportStatus() {},
    reportProgress() {},
    async getProjectMetadata(projectOrTarget) {
      const projName =
        typeof projectOrTarget === 'string'
          ? projectOrTarget
          : projectOrTarget?.project || resolveProjectName(workspace);
      const proj = workspace?.projects?.[projName];
      if (!proj) {
        throw new Error(`Project "${projName}" does not exist in workspace.`);
      }
      return proj;
    },
    async getBuilderNameForTarget(t) {
      const proj = workspace?.projects?.[t.project];
      const targets = proj?.architect || proj?.targets || {};
      return targets[t.target]?.builder || '@ngrs/build:application';
    },
    async getTargetOptions(t) {
      return resolveTargetOptions(workspace, t);
    },
    async validateOptions(opts) {
      return opts;
    },
    async runTeardowns() {
      for (const fn of teardowns.splice(0)) {
        await fn();
      }
    },
    parseTarget(spec, defaultProj, defaultTarget) {
      return parseTargetString(spec, defaultProj, defaultTarget);
    },
  };
}
