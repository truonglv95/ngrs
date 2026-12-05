import fs from 'node:fs/promises';
import path from 'node:path';
import { parse as parseJsonc } from 'jsonc-parser';

const NGRS_BUILD_EXECUTORS = new Set([
  '@ngrs/nx:application',
  '@ngrs/nx:browser-esbuild',
  '@ngrs/nx:browser',
  '@ngrs/nx:package',
  '@ngrs/build:application',
  '@ngrs/build:browser-esbuild',
  '@ngrs/build:browser',
  '@ngrs/module-federation:build',
]);

const NGRS_TEST_EXECUTORS = new Set(['@ngrs/nx:unit-test', '@ngrs/build:unit-test']);
const NGRS_LINT_EXECUTORS = new Set(['@ngrs/lint:lint']);

function inferTargetCacheMetadata(targetDef, projectRoot) {
  const executor = targetDef?.executor || targetDef?.builder;
  if (typeof executor !== 'string') {
    return null;
  }

  if (NGRS_BUILD_EXECUTORS.has(executor)) {
    const rawOut = targetDef?.options?.outputPath;
    let outputs;
    if (typeof rawOut === 'string') {
      outputs = ['{options.outputPath}'];
    } else if (rawOut && typeof rawOut === 'object' && rawOut.base) {
      outputs = ['{options.outputPath.base}'];
    } else {
      outputs = [`{workspaceRoot}/dist/${projectRoot}`];
    }
    return {
      cache: targetDef.cache ?? true,
      outputs: targetDef.outputs ?? outputs,
    };
  }

  if (NGRS_TEST_EXECUTORS.has(executor)) {
    return {
      cache: targetDef.cache ?? true,
      outputs: targetDef.outputs ?? [`{workspaceRoot}/coverage/${projectRoot}`],
    };
  }

  if (NGRS_LINT_EXECUTORS.has(executor)) {
    return {
      cache: targetDef.cache ?? true,
    };
  }

  return null;
}

async function processProjectConfigFile(configFilePath, context) {
  const workspaceRoot = context?.workspaceRoot || process.cwd();
  const absPath = path.resolve(workspaceRoot, configFilePath);
  let raw;
  try {
    raw = await fs.readFile(absPath, 'utf8');
  } catch {
    return {};
  }

  const parsed = parseJsonc(raw, [], { allowTrailingComma: true });
  if (!parsed || typeof parsed !== 'object') {
    return {};
  }

  const projectRoot =
    path.relative(workspaceRoot, path.dirname(absPath)).replace(/\\/g, '/') || '.';
  const targets = parsed.targets || parsed.architect || {};
  const augmentedTargets = {};

  for (const [targetName, targetDef] of Object.entries(targets)) {
    const inferred = inferTargetCacheMetadata(targetDef, projectRoot);
    if (inferred) {
      augmentedTargets[targetName] = {
        ...targetDef,
        ...inferred,
      };
    }
  }

  if (Object.keys(augmentedTargets).length === 0) {
    return {};
  }

  return {
    projects: {
      [projectRoot]: {
        targets: augmentedTargets,
      },
    },
  };
}

/**
 * Nx Crystal (`createNodesV2`) plugin automatically inferring `cache: true` and `outputs`
 * for `@ngrs/nx:*` and `@ngrs/build:*` build & test targets so Nx Computation Caching and
 * `nx affected` work out-of-the-box.
 */
export const createNodesV2 = [
  '**/project.json',
  async (configFiles, _options, context) => {
    const results = [];
    for (const configFile of configFiles) {
      const nodeResult = await processProjectConfigFile(configFile, context);
      results.push([configFile, nodeResult]);
    }
    return results;
  },
];

export const createNodes = [
  '**/project.json',
  (configFile, _options, context) => processProjectConfigFile(configFile, context),
];

export default { createNodes, createNodesV2 };
