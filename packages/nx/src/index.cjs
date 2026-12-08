'use strict';

const plugin = require('./plugin.cjs');
const initMod = require('./generators/init/index.cjs');
const { applicationExecutor } = require('./executors/application/index.cjs');
const { batchApplicationExecutor } = require('./executors/application/batch.cjs');
const { devServerExecutor } = require('./executors/dev-server/index.cjs');
const { unitTestExecutor } = require('./executors/unit-test/index.cjs');
const { extractI18nExecutor } = require('./executors/extract-i18n/index.cjs');
const { packageExecutor } = require('./executors/package/index.cjs');
const { batchPackageExecutor } = require('./executors/package/batch.cjs');

module.exports = {
  ...plugin,
  ...initMod,
  applicationExecutor,
  batchApplicationExecutor,
  devServerExecutor,
  unitTestExecutor,
  extractI18nExecutor,
  packageExecutor,
  batchPackageExecutor,
};
