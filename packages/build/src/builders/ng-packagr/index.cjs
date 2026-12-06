'use strict';

const { createCjsBuilder } = require('../../architect-compat.cjs');

async function* executeNgPackagrProxy(options, context) {
  const mod = await import('./index.mjs');
  yield* mod.executeNgPackagrBuilder(options, context);
}

const builder = createCjsBuilder(executeNgPackagrProxy);
builder.executeNgPackagrBuilder = executeNgPackagrProxy;

module.exports = builder;
