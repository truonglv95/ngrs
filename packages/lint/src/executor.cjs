'use strict';

async function lintExecutor(options, context) {
  const { runLintTarget } = await import('./index.mjs');
  const res = await runLintTarget(options, context);
  return { success: res.success };
}

module.exports = lintExecutor;
module.exports.default = lintExecutor;
