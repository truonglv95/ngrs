'use strict';

const configCjs = require('./config.cjs');

let esmIndex = null;
try {
  esmIndex = require('./index.mjs');
} catch {
  // Node 18 async-import fallback
}

async function load() {
  if (esmIndex) return esmIndex;
  esmIndex = await import('./index.mjs');
  return esmIndex;
}

module.exports = {
  ...configCjs,
  ...(esmIndex || {}),
  load,
  initFederation: esmIndex?.initFederation || (async (...args) => (await load()).initFederation(...args)),
  loadRemoteModule:
    esmIndex?.loadRemoteModule || (async (...args) => (await load()).loadRemoteModule(...args)),
  buildFederation:
    esmIndex?.buildFederation || (async (...args) => (await load()).buildFederation(...args)),
  serveFederation:
    esmIndex?.serveFederation || (async (...args) => (await load()).serveFederation(...args)),
};
