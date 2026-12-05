'use strict';

let createBuilderFn = null;
try {
  createBuilderFn = require('@angular-devkit/architect').createBuilder;
} catch {
  // Fallback compat builder wrapper
}

async function handler(options, context) {
  const { runLintTarget } = await import('./index.mjs');
  const res = await runLintTarget(options, context);
  return { success: res.success };
}

if (typeof createBuilderFn === 'function') {
  const wrapped = createBuilderFn(handler);
  wrapped.execute = handler;
  module.exports = wrapped;
  module.exports.default = wrapped;
} else {
  const compat = {
    handler,
    execute: handler,
    [Symbol.for('@angular-devkit/architect:builder')]: true,
    [Symbol.for('@angular-devkit/architect:version')]: '0.1900.0',
  };
  module.exports = compat;
  module.exports.default = compat;
}
