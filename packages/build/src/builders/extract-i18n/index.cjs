'use strict';

const { createCjsBuilder } = require('../../architect-compat.cjs');

async function extractI18nProxy(options, context) {
  const mod = await import('./index.mjs');
  return mod.executeExtractI18nBuilder(options, context);
}

const builder = createCjsBuilder(extractI18nProxy);
builder.executeExtractI18nBuilder = extractI18nProxy;

module.exports = builder;
