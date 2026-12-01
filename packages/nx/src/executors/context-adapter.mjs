import fs from 'node:fs';
import path from 'node:path';
import {
  createConsoleLogger,
  createWorkspaceBuilderContext,
  interpolateNxTokens,
  loadWorkspace,
  resolveProjectName,
  resolveTargetOptions,
} from '@ngrs/build';
import { parse as parseJsonc } from 'jsonc-parser';

function normalizeExecutorLogger(rawLogger, verbose) {
  const fallback = createConsoleLogger(verbose);
  if (!rawLogger || typeof rawLogger !== 'object') {
    return fallback;
  }
  return {
    info: typeof rawLogger.info === 'function' ? rawLogger.info.bind(rawLogger) : fallback.info,
    warn: typeof rawLogger.warn === 'function' ? rawLogger.warn.bind(rawLogger) : fallback.warn,
    error: typeof rawLogger.error === 'function' ? rawLogger.error.bind(rawLogger) : fallback.error,
    debug: typeof rawLogger.debug === 'function' ? rawLogger.debug.bind(rawLogger) : fallback.debug,
  };
}

/**
 * Adapts an Nx `ExecutorContext` (or Angular Architect `BuilderContext`) into an `@ngrs/build`
 * workspace + `BuilderContext`, working seamlessly whether the workspace uses `project.json` +
 * `nx.json` or `angular.json`, while merging `nx.json` `targetDefaults` and interpolating
 * `{projectRoot}`, `{projectName}`, and `{workspaceRoot}` tokens.
 */
export async function toArchitectContext(
  options = {},
  context = {},
  builderName = '@ngrs/nx:application',
) {
  const workspaceRoot = path.resolve(
    context?.root || context?.workspaceRoot || options?.workspaceRoot || process.cwd(),
  );
  const verbose = Boolean(options?.verbose ?? context?.isVerbose ?? false);
  const logger = normalizeExecutorLogger(context?.logger, verbose);

  let workspace = null;
  if (context?.projectsConfigurations?.projects) {
    let nxJson = context.nxJsonConfiguration;
    if (!nxJson) {
      const candNx = path.join(workspaceRoot, 'nx.json');
      if (fs.existsSync(candNx)) {
        try {
          nxJson = parseJsonc(fs.readFileSync(candNx, 'utf8'), [], { allowTrailingComma: true }) || {};
        } catch {
          nxJson = {};
        }
      }
    }
    workspace = {
      version: context.projectsConfigurations.version ?? 2,
      defaultProject: context.nxJsonConfiguration?.defaultProject ?? nxJson?.defaultProject,
      projects: structuredClone(context.projectsConfigurations.projects),
      nxJson,
      _workspaceRoot: workspaceRoot,
    };
  } else {
    const loaded = await loadWorkspace(workspaceRoot);
    workspace = loaded.workspace;
  }

  const requestedProject =
    context?.projectName || context?.target?.project || options?.project;
  const projectName = resolveProjectName(workspace, requestedProject);
  const projectMeta = workspace.projects?.[projectName] || {};
  const targetName = context?.targetName || context?.target?.target || 'build';
  const configurationName =
    context?.configurationName || context?.target?.configuration || options?.configuration;

  const target = {
    project: projectName,
    target: targetName,
    ...(configurationName ? { configuration: configurationName } : {}),
  };

  let targetBaseOpts = {};
  const targetsObj = projectMeta.targets || projectMeta.architect || {};
  if (targetsObj[targetName]) {
    const fallbackCfg =
      builderName.endsWith(':dev-server')
        ? 'development'
        : builderName.endsWith(':application') ||
            builderName.endsWith(':browser') ||
            builderName.endsWith(':browser-esbuild')
          ? 'production'
          : undefined;
    try {
      targetBaseOpts = resolveTargetOptions(workspace, target, fallbackCfg) || {};
    } catch {
      targetBaseOpts = {};
    }
  }

  const normalizedOptions = interpolateNxTokens(
    {
      ...targetBaseOpts,
      ...options,
    },
    {
      projectRoot: projectMeta.root ?? '',
      projectName,
      workspaceRoot,
    },
  );

  const builderContext = createWorkspaceBuilderContext({
    workspaceRoot,
    workspace,
    target,
    builderName,
    logger,
  });

  return {
    workspaceRoot,
    workspace,
    projectName,
    projectMeta,
    target,
    logger,
    options: normalizedOptions,
    builderContext,
  };
}
