'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { parse: parseJsonc } = require('jsonc-parser');

const NGRS_BUILD_EXECUTORS = new Set([
  '@ngrs/nx:application',
  '@ngrs/nx:browser-esbuild',
  '@ngrs/nx:browser',
  '@ngrs/nx:package',
  '@ngrs/build:application',
  '@ngrs/build:browser-esbuild',
  '@ngrs/build:browser',
]);

const NGRS_TEST_EXECUTORS = new Set(['@ngrs/nx:unit-test', '@ngrs/build:unit-test']);

function processSync(configFilePath, context) {
  const workspaceRoot = (context && context.workspaceRoot) || process.cwd();
  const absPath = path.resolve(workspaceRoot, configFilePath);
  let raw;
  try {
    raw = fs.readFileSync(absPath, 'utf8');
  } catch {
    return {};
  }
  const parsed = parseJsonc(raw, [], { allowTrailingComma: true });
  if (!parsed || typeof parsed !== 'object') return {};

  const projectRoot =
    path.relative(workspaceRoot, path.dirname(absPath)).replace(/\\/g, '/') || '.';
  const targets = parsed.targets || parsed.architect || {};
  const augmentedTargets = {};

  for (const [targetName, targetDef] of Object.entries(targets)) {
    const executor = targetDef && (targetDef.executor || targetDef.builder);
    if (NGRS_BUILD_EXECUTORS.has(executor)) {
      const rawOut = targetDef.options && targetDef.options.outputPath;
      const outputs =
        typeof rawOut === 'string'
          ? ['{options.outputPath}']
          : rawOut && typeof rawOut === 'object' && rawOut.base
            ? ['{options.outputPath.base}']
            : [`{workspaceRoot}/dist/${projectRoot}`];
      augmentedTargets[targetName] = {
        ...targetDef,
        cache: targetDef.cache ?? true,
        outputs: targetDef.outputs ?? outputs,
      };
    } else if (NGRS_TEST_EXECUTORS.has(executor)) {
      augmentedTargets[targetName] = {
        ...targetDef,
        cache: targetDef.cache ?? true,
        outputs: targetDef.outputs ?? [`{workspaceRoot}/coverage/${projectRoot}`],
      };
    }
  }

  if (Object.keys(augmentedTargets).length === 0) return {};
  return {
    projects: {
      [projectRoot]: {
        targets: augmentedTargets,
      },
    },
  };
}

const createNodesV2 = [
  '**/project.json',
  async (configFiles, _options, context) =>
    configFiles.map((file) => [file, processSync(file, context)]),
];

const createNodes = ['**/project.json', (file, _options, context) => processSync(file, context)];

module.exports = { createNodes, createNodesV2 };
