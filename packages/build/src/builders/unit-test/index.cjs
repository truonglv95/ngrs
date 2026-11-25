'use strict';

const { createCjsBuilder } = require('../../architect-compat.cjs');

async function* executeUnitTestProxy(options, context) {
  const mod = await import('./index.mjs');
  yield* mod.executeUnitTestBuilder(options, context);
}

const builder = createCjsBuilder(executeUnitTestProxy);
builder.executeUnitTestBuilder = executeUnitTestProxy;

module.exports = builder;
