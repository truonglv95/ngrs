import path from 'node:path';
import { createConsoleLogger } from '../../architect-compat.mjs';
import {
  interpolateNxTokens,
  loadWorkspace,
  normalizeApplicationOptions,
  normalizeDevServerOptions,
  resolveProjectName,
  resolveTargetOptions,
} from '../../workspace.mjs';

export function createExecuteDevServerBuilder(startDevServer) {
  return async function* executeDevServerBuilder(options = {}, context = {}, extensions) {
    const workspaceRoot = path.resolve(
      context?.workspaceRoot || context?.root || options?.workspaceRoot || process.cwd(),
    );
    const logger =
      context?.logger || createConsoleLogger(Boolean(options?.verbose ?? context?.isVerbose));

    const loaded = context?.projectsConfigurations?.projects
      ? {
          workspaceRoot,
          workspace: {
            version: context.projectsConfigurations.version ?? 2,
            defaultProject: context.nxJsonConfiguration?.defaultProject,
            projects: context.projectsConfigurations.projects,
            nxJson: context.nxJsonConfiguration,
            _workspaceRoot: workspaceRoot,
          },
        }
      : await loadWorkspace(workspaceRoot);
    const projectName = resolveProjectName(
      loaded.workspace,
      context?.target?.project || context?.projectName || options?.project,
    );
    const projectMetadata = loaded.workspace.projects[projectName] || {};
    const targets = projectMetadata.architect || projectMetadata.targets || {};

    const overrides = { ...(options || {}) };
    delete overrides.workspaceRoot;
    delete overrides.project;
    const requestedConfig =
      context?.target?.configuration || context?.configurationName || overrides.configuration;
    delete overrides.configuration;

    let baseServeOpts = {};
    const targetName = context?.target?.target || context?.targetName || 'serve';
    if (targets[targetName]) {
      const serveConfigs = targets[targetName].configurations || {};
      if (requestedConfig && !serveConfigs[requestedConfig]) {
        baseServeOpts = {
          ...resolveTargetOptions(
            loaded.workspace,
            { project: projectName, target: targetName },
            'development',
          ),
          buildTarget: `${projectName}:build:${requestedConfig}`,
        };
      } else {
        baseServeOpts = resolveTargetOptions(
          loaded.workspace,
          {
            project: projectName,
            target: targetName,
            ...(requestedConfig ? { configuration: requestedConfig } : {}),
          },
          'development',
        );
      }
    } else if (requestedConfig) {
      baseServeOpts = { buildTarget: `${projectName}:build:${requestedConfig}` };
    }

    const mergedServeOpts = interpolateNxTokens(
      { ...baseServeOpts, ...overrides },
      {
        projectRoot: projectMetadata.root ?? '',
        projectName,
        workspaceRoot: loaded.workspaceRoot,
      },
    );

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
      loaded.workspace.projects[normalizedServe.buildTarget.project] || projectMetadata;
    const normalizedApp = normalizeApplicationOptions(
      devBuildRaw,
      targetProjectMeta,
      loaded.workspaceRoot,
      normalizedServe.buildTarget.project,
    );
    if (
      Array.isArray(extensions?.externalDependencies) &&
      extensions.externalDependencies.length > 0
    ) {
      normalizedApp.externalDependencies = [
        ...new Set([
          ...(normalizedApp.externalDependencies || []),
          ...extensions.externalDependencies,
        ]),
      ];
    }

    const watchQueue = [];
    let watchWake = null;
    const pushWatchResult = (res) => {
      watchQueue.push(res);
      if (watchWake) {
        const wake = watchWake;
        watchWake = null;
        wake();
      }
    };

    const started = await startDevServer(normalizedServe, normalizedApp, logger, {
      ...(extensions || {}),
      _onWatchBuildResult: pushWatchResult,
    });

    let closed = false;
    const closeServer = async () => {
      if (closed) return;
      closed = true;
      await started.server.close();
      if (watchWake) {
        const wake = watchWake;
        watchWake = null;
        wake();
      }
    };

    context?.addTeardown?.(closeServer);
    started.server.httpServer?.once('close', () => {
      closed = true;
      if (watchWake) {
        const wake = watchWake;
        watchWake = null;
        wake();
      }
    });

    const decorateYieldOutput = (raw) => {
      const output = {
        success: Boolean(raw.success),
        port: raw.port,
        baseUrl: raw.baseUrl ?? '',
      };
      Object.defineProperties(output, {
        server: { value: started.server, enumerable: false, configurable: true },
        close: { value: closeServer, enumerable: false, configurable: true },
      });
      return output;
    };

    try {
      yield decorateYieldOutput(started);
      if (normalizedServe.watch === false) return;

      while (!closed) {
        if (watchQueue.length === 0) {
          await new Promise((resolve) => {
            watchWake = resolve;
          });
        }
        while (watchQueue.length > 0 && !closed) {
          yield decorateYieldOutput(watchQueue.shift());
        }
      }
    } finally {
      await closeServer();
    }
  };
}
