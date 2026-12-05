'use strict';

let esmPromise;
function loadTestingEsm() {
  if (!esmPromise) {
    esmPromise = import('./testing.mjs');
  }
  return esmPromise;
}

function angularTesting(options = {}) {
  return [loadTestingEsm().then((m) => m.angularTesting(options))];
}

let syncTurboMod = null;
function getTurboModSync() {
  if (!syncTurboMod && typeof process.features?.require_module !== 'undefined' && process.features.require_module) {
    syncTurboMod = require('./turbo-testbed.mjs');
  }
  return syncTurboMod;
}

function shallowComponent(componentType, options) {
  const mod = getTurboModSync();
  if (mod) return mod.shallowComponent(componentType, options);
  throw new Error('[@ngrs/vite/testing] shallowComponent() in CJS requires Node >= 22.12 or ESM import.');
}

function installTurboTestBed(options) {
  const mod = getTurboModSync();
  if (mod) return mod.installTurboTestBed(options);
}

function installTurboCompilerFacade(options) {
  const mod = getTurboModSync();
  if (mod) return mod.installTurboCompilerFacade(options);
}

module.exports = angularTesting;
module.exports.angularTesting = angularTesting;
module.exports.shallowComponent = shallowComponent;
module.exports.installTurboTestBed = installTurboTestBed;
module.exports.installTurboCompilerFacade = installTurboCompilerFacade;
module.exports.default = angularTesting;
