'use strict';

const plugin = require('./plugin.cjs');
const initMod = require('./generators/init/index.cjs');
const { applicationExecutor } = require('./executors/application/index.cjs');
const { devServerExecutor } = require('./executors/dev-server/index.cjs');
const { unitTestExecutor } = require('./executors/unit-test/index.cjs');
const { extractI18nExecutor } = require('./executors/extract-i18n/index.cjs');
const { packageExecutor } = require('./executors/package/index.cjs');

module.exports = {
  ...plugin,
  ...initMod,
  applicationExecutor,
  devServerExecutor,
  unitTestExecutor,
  extractI18nExecutor,
  packageExecutor,
};
