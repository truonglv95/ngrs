'use strict';

const { createBuilder } = (() => {
  try {
    return require('@angular-devkit/architect');
  } catch {
    return {
      createBuilder(fn) {
        return fn;
      },
    };
  }
})();

module.exports = createBuilder(async function* (options, context) {
  const mod = await import('./index.mjs');
  yield* mod.executeNgPackagrBuilder(options, context);
});
