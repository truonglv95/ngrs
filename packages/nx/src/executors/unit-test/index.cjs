'use strict';

async function* unitTestExecutorCjs(options, context) {
  const mod = await import('./index.mjs');
  yield* mod.unitTestExecutor(options, context);
}

module.exports = unitTestExecutorCjs;
module.exports.default = unitTestExecutorCjs;
module.exports.unitTestExecutor = unitTestExecutorCjs;
