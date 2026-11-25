'use strict';

async function* applicationExecutorCjs(options, context, extensions) {
  const mod = await import('./index.mjs');
  yield* mod.applicationExecutor(options, context, extensions);
}

module.exports = applicationExecutorCjs;
module.exports.default = applicationExecutorCjs;
module.exports.applicationExecutor = applicationExecutorCjs;
