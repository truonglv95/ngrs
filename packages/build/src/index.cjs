'use strict';

const applicationBuilder = require('./builders/application/index.cjs');
const devServerBuilder = require('./builders/dev-server/index.cjs');
const extractI18nBuilder = require('./builders/extract-i18n/index.cjs');
const { BuilderSymbol, BuilderVersionSymbol, createCjsBuilder } = require('./architect-compat.cjs');

let esmPromise;
function loadEsm() {
  if (!esmPromise) {
    esmPromise = import('./index.mjs');
  }
  return esmPromise;
}

module.exports = {
  BuilderSymbol,
  BuilderVersionSymbol,
  createBuilder: createCjsBuilder,
  applicationBuilder,
  buildApplication: applicationBuilder.buildApplication,
  devServerBuilder,
  executeDevServerBuilder: devServerBuilder.executeDevServerBuilder,
  executeDevServer: devServerBuilder.executeDevServer,
  serveApplication: devServerBuilder.serveApplication,
  extractI18nBuilder,
  executeExtractI18nBuilder: extractI18nBuilder.executeExtractI18nBuilder,
  loadEsm,
};
