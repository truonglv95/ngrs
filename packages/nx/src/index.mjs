import { createRequire } from 'node:module';

const localRequire = createRequire(import.meta.url);
const initMod = localRequire('./generators/init/index.cjs');
const scaffoldMod = localRequire('./generators/scaffold/index.cjs');

export { applicationExecutor } from './executors/application/index.mjs';
export { batchApplicationExecutor } from './executors/application/batch.mjs';
export { computeTaskGraphWaves, executeNxTaskBatch } from './executors/batch-scheduler.mjs';
export { toArchitectContext } from './executors/context-adapter.mjs';
export { devServerExecutor } from './executors/dev-server/index.mjs';
export { extractI18nExecutor } from './executors/extract-i18n/index.mjs';
export { packageExecutor } from './executors/package/index.mjs';
export { batchPackageExecutor } from './executors/package/batch.mjs';
export { unitTestExecutor } from './executors/unit-test/index.mjs';
export { createNodes, createNodesV2 } from './plugin.mjs';

export const {
  initGenerator,
  NX_EXECUTOR_MIGRATIONS,
  migrateProjectJsonText,
  migrateNxJsonText,
  migrateNxWorkspaceOnDisk,
} = initMod;

export const {
  applicationGenerator,
  libraryGenerator,
  hostGenerator,
  remoteGenerator,
  executeApplicationOnTree,
  executeLibraryOnTree,
  executeHostOnTree,
  executeRemoteOnTree,
} = scaffoldMod;
