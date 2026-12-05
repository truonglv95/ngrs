'use strict';

async function initGenerator(tree, options = {}) {
  const { initNativeFederationWorkspace } = await import('../../init.mjs');
  const workspaceRoot = tree?.root || process.cwd();
  initNativeFederationWorkspace({
    workspaceRoot,
    type: options.type || 'host',
    port: options.port,
    project: options.project,
    remotes: options.remotes,
  });
}

module.exports = initGenerator;
module.exports.default = initGenerator;
