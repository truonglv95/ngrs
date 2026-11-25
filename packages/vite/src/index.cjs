'use strict';

let esmPromise;
function loadEsm() {
  if (!esmPromise) {
    esmPromise = import('./index.mjs');
  }
  return esmPromise;
}

/**
 * CommonJS wrapper returning Vite async plugin promises compatible with Vite's plugin resolution.
 */
function angular(options = {}) {
  return [
    loadEsm().then((m) => m.angularCompilerPlugin(options)),
    loadEsm().then((m) => m.angularLinkerPlugin(options)),
  ];
}

module.exports = angular;
module.exports.angular = angular;
module.exports.default = angular;
module.exports.loadEsm = loadEsm;
