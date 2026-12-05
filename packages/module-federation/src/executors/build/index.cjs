'use strict';

function toBuilderContext(nxContext = {}) {
  const workspaceRoot = nxContext.root || process.cwd();
  return {
    workspaceRoot,
    target: {
      project: nxContext.projectName,
      target: nxContext.targetName || 'build',
      ...(nxContext.configurationName ? { configuration: nxContext.configurationName } : {}),
    },
  };
}

async function* federationBuildExecutor(options = {}, nxContext = {}) {
  const mod = await import('../../builders/build/index.mjs');
  const context = toBuilderContext(nxContext);
  yield* mod.executeFederationBuildBuilder(
    {
      ...options,
      workspaceRoot: options.workspaceRoot || context.workspaceRoot,
      project: options.project || context.target.project,
      configuration: options.configuration || context.target.configuration,
    },
    context,
  );
}

module.exports = federationBuildExecutor;
module.exports.default = federationBuildExecutor;
