'use strict';

async function batchLintExecutorCjs(taskGraph, inputs, overrides, context) {
  const mod = await import('./batch.mjs');
  return mod.batchLintExecutor(taskGraph, inputs, overrides, context);
}

module.exports = batchLintExecutorCjs;
module.exports.default = batchLintExecutorCjs;
module.exports.batchLintExecutor = batchLintExecutorCjs;
