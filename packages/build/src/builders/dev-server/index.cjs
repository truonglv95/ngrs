'use strict';

const { createCjsBuilder } = require('../../architect-compat.cjs');

async function* devServerProxy(options, context, extensions) {
  const mod = await import('./index.mjs');
  yield* mod.executeDevServerBuilder(options, context, extensions);
}

const builder = createCjsBuilder(devServerProxy);
builder.executeDevServerBuilder = devServerProxy;
builder.executeDevServer = devServerProxy;
builder.serveApplication = devServerProxy;

module.exports = builder;
