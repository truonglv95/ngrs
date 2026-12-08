import { executeNxTaskBatch } from '../batch-scheduler.mjs';
import { applicationExecutor } from './index.mjs';

/**
 * Nx `batchImplementation` for `@ngrs/nx:application` (`application`, `browser-esbuild`, `browser`).
 */
export async function batchApplicationExecutor(
  taskGraph,
  inputs = {},
  overrides = {},
  context = {},
) {
  return executeNxTaskBatch({
    taskGraph,
    inputs,
    overrides,
    context,
    concurrency: 2,
    async runSingleTask(taskOptions, taskContext) {
      let lastResult = { success: false };
      for await (const out of applicationExecutor(
        { ...taskOptions, watch: false },
        taskContext,
      )) {
        lastResult = out || { success: false };
      }
      return { success: Boolean(lastResult?.success) };
    },
  });
}

export default batchApplicationExecutor;
