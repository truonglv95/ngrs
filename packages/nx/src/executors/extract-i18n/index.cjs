'use strict';

async function extractI18nExecutorCjs(options, context) {
  const mod = await import('./index.mjs');
  return mod.extractI18nExecutor(options, context);
}

module.exports = extractI18nExecutorCjs;
module.exports.default = extractI18nExecutorCjs;
module.exports.extractI18nExecutor = extractI18nExecutorCjs;
