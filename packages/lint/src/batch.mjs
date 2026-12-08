import { formatLintReport, runLintTarget } from './index.mjs';

/**
 * Nx `batchImplementation` for `@ngrs/lint:lint`.
 *
 * Lints multiple Nx Angular projects inside a single warm Node.js / Bun + Rust process so
 * compacted `node_modules` declaration skeletons (`GLOBAL_DTS_SKELETON_MEM`) and `.angular/cache/ngrs-cache.bin`
 * remain hot in RAM across all targets, while Rayon saturates all CPU cores per project.
 */
export async function batchLintExecutor(taskGraph, inputs = {}, overrides = {}, context = {}) {
  const tasks = taskGraph?.tasks || {};
  /** @type {Record<string, { success: boolean, terminalOutput: string, startTime: number, endTime: number }>} */
  const results = {};

  for (const [taskId, task] of Object.entries(tasks)) {
    const startTime = Date.now();
    const projectName = task?.target?.project ?? context.projectName;
    const targetName = task?.target?.target ?? context.targetName;
    const configurationName = task?.target?.configuration ?? context.configurationName;

    const mergedOptions = {
      ...(inputs[taskId] || {}),
      ...(overrides || {}),
      silent: true,
    };

    const taskContext = {
      ...context,
      projectName,
      targetName,
      configurationName,
    };

    try {
      const res = await runLintTarget(mergedOptions, taskContext);
      const formatted = inputs[taskId]?.silent || overrides?.silent
        ? ''
        : `${formatLintReport(res.report, mergedOptions.format || 'stylish')}\n`;
      results[taskId] = {
        success: Boolean(res.success),
        terminalOutput: formatted,
        startTime,
        endTime: Date.now(),
      };
    } catch (err) {
      const msg = err instanceof Error ? err.stack || err.message : String(err);
      results[taskId] = {
        success: false,
        terminalOutput: `ERROR: ${msg}\n`,
        startTime,
        endTime: Date.now(),
      };
    }
  }

  return results;
}

export default batchLintExecutor;
