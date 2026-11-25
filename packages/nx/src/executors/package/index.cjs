'use strict';

async function packageExecutorCjs(options, context) {
  const mod = await import('./index.mjs');
  return mod.packageExecutor(options, context);
}

module.exports = packageExecutorCjs;
module.exports.default = packageExecutorCjs;
module.exports.packageExecutor = packageExecutorCjs;
