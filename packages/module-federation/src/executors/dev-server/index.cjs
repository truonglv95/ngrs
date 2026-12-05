'use strict';

function toBuilderContext(nxContext = {}) {
  const workspaceRoot = nxContext.root || process.cwd();
  return {
    workspaceRoot,
    target: {
      project: nxContext.projectName,
      target: nxContext.targetName || 'serve',
      ...(nxContext.configurationName ? { configuration: nxContext.configurationName } : {}),
    },
  };
}

async function* federationDevServerExecutor(options = {}, nxContext = {}) {
  const mod = await import('../../builders/dev-server/index.mjs');
  const context = toBuilderContext(nxContext);
  yield* mod.executeFederationDevServerBuilder(
    {
      ...options,
      workspaceRoot: options.workspaceRoot || context.workspaceRoot,
      project: options.project || context.target.project,
    },
    context,
  );
}

module.exports = federationDevServerExecutor;
module.exports.default = federationDevServerExecutor;
