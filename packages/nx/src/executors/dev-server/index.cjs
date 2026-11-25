'use strict';

async function* devServerExecutorCjs(options, context, extensions) {
  const mod = await import('./index.mjs');
  yield* mod.devServerExecutor(options, context, extensions);
}

module.exports = devServerExecutorCjs;
module.exports.default = devServerExecutorCjs;
module.exports.devServerExecutor = devServerExecutorCjs;
