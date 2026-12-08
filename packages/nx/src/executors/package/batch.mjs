import os from 'node:os';
import { executeNxTaskBatch } from '../batch-scheduler.mjs';
import { packageExecutor } from './index.mjs';

/**
 * Nx `batchImplementation` for `@ngrs/nx:package`.
 *
 * Compiles and packages an entire topological DAG of Angular libraries inside a single warm
 * Node.js / Bun + Rust process, sharing `GLOBAL_DTS_SKELETON_MEM` and `.angular/cache/ngrs-cache.bin`
 * across all libraries in memory.
 */
export async function batchPackageExecutor(taskGraph, inputs = {}, overrides = {}, context = {}) {
  const cpuCount =
    typeof os.availableParallelism === 'function' ? os.availableParallelism() : os.cpus().length;
  const concurrency = Math.max(1, Math.min(4, Math.floor(cpuCount / 2) || 2));

  return executeNxTaskBatch({
    taskGraph,
    inputs,
    overrides,
    context,
    concurrency,
    async runSingleTask(taskOptions, taskContext) {
      return packageExecutor(taskOptions, taskContext);
    },
  });
}

export default batchPackageExecutor;
