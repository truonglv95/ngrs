'use strict';

async function batchPackageExecutorCjs(taskGraph, inputs, overrides, context) {
  const mod = await import('./batch.mjs');
  return mod.batchPackageExecutor(taskGraph, inputs, overrides, context);
}

module.exports = batchPackageExecutorCjs;
module.exports.default = batchPackageExecutorCjs;
module.exports.batchPackageExecutor = batchPackageExecutorCjs;
