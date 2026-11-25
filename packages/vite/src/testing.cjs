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

module.exports = angularTesting;
module.exports.angularTesting = angularTesting;
module.exports.default = angularTesting;
