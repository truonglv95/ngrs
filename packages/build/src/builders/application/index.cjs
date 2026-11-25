'use strict';

const { createCjsBuilder } = require('../../architect-compat.cjs');

async function* buildApplicationProxy(options, context, extensions) {
  const mod = await import('./index.mjs');
  yield* mod.buildApplication(options, context, extensions);
}

const builder = createCjsBuilder(buildApplicationProxy);
builder.buildApplication = buildApplicationProxy;

module.exports = builder;
