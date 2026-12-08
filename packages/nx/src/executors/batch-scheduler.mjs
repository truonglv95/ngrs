/**
 * Topological DAG wave scheduler for Nx `BatchExecutor` implementations (`@ngrs/nx`).
 *
 * Executes an entire Nx `TaskGraph` batch inside a single warm Node.js / Bun + Rust N-API process
 * so `GLOBAL_DTS_SKELETON_MEM` (compacted `node_modules` declaration skeletons) and `NativeDiskCache`
 * (`.angular/cache/ngrs-cache.bin`) remain 100% hot in RAM across all batched targets without
 * cold process spawn overhead.
 */

/**
 * Computes topological execution waves from an Nx `TaskGraph` (or `(tasks, dependencies)` pair).
 *
 * @param {Record<string, any>} tasksOrGraph
 * @param {Record<string, string[]>} [dependencies]
 * @returns {string[][]}
 */
export function computeTaskGraphWaves(tasksOrGraph = {}, dependencies) {
  const isTaskGraph =
    dependencies === undefined &&
    tasksOrGraph &&
    typeof tasksOrGraph === 'object' &&
    tasksOrGraph.tasks &&
    typeof tasksOrGraph.tasks === 'object';
  const tasks = isTaskGraph ? tasksOrGraph.tasks : tasksOrGraph || {};
  const depsMap = isTaskGraph ? tasksOrGraph.dependencies || {} : dependencies || {};

  const taskIds = Object.keys(tasks);
  const taskSet = new Set(taskIds);
  /** @type {Map<string, Set<string>>} */
  const remainingDeps = new Map();
  /** @type {Map<string, string[]>} */
  const dependents = new Map();

  for (const id of taskIds) {
    const rawDeps = Array.isArray(depsMap?.[id]) ? depsMap[id] : [];
    const internalDeps = new Set(rawDeps.filter((d) => d !== id && taskSet.has(d)));
    remainingDeps.set(id, internalDeps);
    for (const dep of internalDeps) {
      let list = dependents.get(dep);
      if (!list) {
        list = [];
        dependents.set(dep, list);
      }
      list.push(id);
    }
  }

  /** @type {string[][]} */
  const waves = [];
  const scheduled = new Set();

  while (scheduled.size < taskIds.length) {
    const wave = [];
    for (const id of taskIds) {
      if (scheduled.has(id)) continue;
      if ((remainingDeps.get(id)?.size ?? 0) === 0) {
        wave.push(id);
      }
    }

    if (wave.length === 0) {
      // Fallback for malformed cyclic graphs: schedule remaining unscheduled tasks deterministically
      const rest = taskIds.filter((id) => !scheduled.has(id)).sort();
      waves.push(rest);
      break;
    }

    wave.sort();
    waves.push(wave);
    for (const id of wave) {
      scheduled.add(id);
      for (const child of dependents.get(id) || []) {
        remainingDeps.get(child)?.delete(id);
      }
    }
  }

  return waves;
}

/**
 * Executes a batch of Nx tasks wave-by-wave with per-task output capture and upstream failure propagation.
 *
 * @param {{
 *   taskGraph: { tasks?: Record<string, any>, dependencies?: Record<string, string[]> },
 *   inputs: Record<string, Record<string, any>>,
 *   overrides: Record<string, any>,
 *   context: Record<string, any>,
 *   concurrency?: number,
 *   runSingleTask: (taskOptions: Record<string, any>, taskContext: Record<string, any>, task: any) => Promise<{ success: boolean, terminalOutput?: string }>
 * }} params
 */
export async function executeNxTaskBatch({
  taskGraph,
  inputs = {},
  overrides = {},
  context = {},
  concurrency = 4,
  runSingleTask,
}) {
  const tasks = taskGraph?.tasks || {};
  const dependencies = taskGraph?.dependencies || {};
  const waves = computeTaskGraphWaves(tasks, dependencies);
  /** @type {Record<string, { success: boolean, terminalOutput: string, startTime: number, endTime: number }>} */
  const results = {};

  for (const wave of waves) {
    let cursor = 0;
    const workerCount = Math.min(Math.max(1, concurrency), wave.length);

    await Promise.all(
      Array.from({ length: workerCount }, async () => {
        while (cursor < wave.length) {
          const taskId = wave[cursor++];
          const task = tasks[taskId] || { id: taskId, target: {} };
          const upstreamIds = Array.isArray(dependencies[taskId]) ? dependencies[taskId] : [];
          const failedUpstream = upstreamIds.find(
            (depId) => results[depId] && results[depId].success === false,
          );

          if (failedUpstream) {
            const now = Date.now();
            results[taskId] = {
              success: false,
              terminalOutput: `[ngrs] Skipped "${taskId}" because upstream task "${failedUpstream}" failed.\n`,
              startTime: now,
              endTime: now,
            };
            continue;
          }

          const logChunks = [];
          const recordLine = (prefix, args) => {
            const text = args.map((a) => (typeof a === 'string' ? a : String(a))).join(' ');
            logChunks.push(prefix ? `${prefix}${text}` : text);
          };

          const taskLogger = {
            info: (...args) => recordLine('', args),
            log: (...args) => recordLine('', args),
            warn: (...args) => recordLine('WARN: ', args),
            error: (...args) => recordLine('ERROR: ', args),
            debug: (...args) => {
              if (context.isVerbose) recordLine('DEBUG: ', args);
            },
          };

          const projectName = task.target?.project ?? context.projectName;
          const targetName = task.target?.target ?? context.targetName;
          const configurationName = task.target?.configuration ?? context.configurationName;

          const taskContext = {
            ...context,
            projectName,
            targetName,
            configurationName,
            logger: taskLogger,
          };
          const mergedOptions = {
            ...(inputs[taskId] || {}),
            ...(overrides || {}),
          };

          const startTime = Date.now();
          let success = false;
          let explicitOut = '';
          try {
            const res = await runSingleTask(mergedOptions, taskContext, task);
            success = Boolean(res?.success);
            if (typeof res?.terminalOutput === 'string' && res.terminalOutput) {
              explicitOut = res.terminalOutput;
            }
          } catch (err) {
            success = false;
            const msg = err instanceof Error ? err.stack || err.message : String(err);
            logChunks.push(`ERROR: ${msg}`);
          }
          const endTime = Date.now();

          const combinedOut = explicitOut
            ? logChunks.length > 0
              ? `${logChunks.join('\n')}\n${explicitOut}`
              : explicitOut
            : logChunks.join('\n');

          results[taskId] = {
            success,
            terminalOutput: combinedOut ? `${combinedOut.trimEnd()}\n` : '',
            startTime,
            endTime,
          };
        }
      }),
    );
  }

  return results;
}
