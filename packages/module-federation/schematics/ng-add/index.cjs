'use strict';

function ngAdd(options = {}) {
  return async (tree, context) => {
    const { initNativeFederationWorkspace } = await import('../../src/init.mjs');
    initNativeFederationWorkspace({
      workspaceRoot: process.cwd(),
      type: options.type || 'host',
      port: options.port,
      project: options.project,
      remotes: options.remotes,
      logger: {
        log: (msg) => context?.logger?.info?.(msg) ?? console.log(msg),
      },
    });
    return tree;
  };
}

module.exports = ngAdd;
module.exports.default = ngAdd;
