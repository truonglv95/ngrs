'use strict';

async function batchApplicationExecutorCjs(taskGraph, inputs, overrides, context) {
  const mod = await import('./batch.mjs');
  return mod.batchApplicationExecutor(taskGraph, inputs, overrides, context);
}

module.exports = batchApplicationExecutorCjs;
module.exports.default = batchApplicationExecutorCjs;
module.exports.batchApplicationExecutor = batchApplicationExecutorCjs;
