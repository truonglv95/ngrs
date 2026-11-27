import { createRequire } from 'node:module';
import path from 'node:path';
import { formatDiagnostics } from '@ngrs/vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import {
  loadWorkspace,
  parseTargetString,
  resolveProjectName,
  resolveTargetOptions,
} from '../../workspace.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

/**
 * Architect-compatible `executeExtractI18nBuilder` (`@ngrs/build:extract-i18n`).
 */
export async function executeExtractI18nBuilder(options, context) {
  const workspaceRoot = context?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(false);

  const loaded = await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(loaded.workspace, context?.target?.project);
  const targetSpecStr =
    options?.buildTarget || options?.browserTarget || `${projectName}:build`;
  const targetSpec = parseTargetString(targetSpecStr, projectName, 'build');
  const buildOpts = resolveTargetOptions(loaded.workspace, targetSpec);

  if (!buildOpts.tsConfig) {
    logger.error(`Missing "tsConfig" on target "${targetSpec.project}:${targetSpec.target}".`);
    return { success: false, outputFiles: [] };
  }

  const tsconfigPath = path.resolve(loaded.workspaceRoot, buildOpts.tsConfig);
  const outputPath = options?.outputPath
    ? path.resolve(loaded.workspaceRoot, options.outputPath)
    : loaded.workspaceRoot;

  const result = napi.extractI18nForProject(tsconfigPath, {
    format: options?.format || 'xlf',
    outputPath,
    outFile: options?.outFile,
  });

  const { warnings, errors } = formatDiagnostics(result.diagnostics, loaded.workspaceRoot);
  for (const w of warnings) logger.warn(w);
  for (const e of errors) logger.error(e);

  if (result.exitCode === 0 && result.outputFiles.length > 0) {
    logger.info(`Extracted i18n messages to: ${result.outputFiles.join(', ')}`);
  }

  return {
    success: result.exitCode === 0,
    outputFiles: result.outputFiles,
  };
}

export const extractI18nBuilder = createBuilder(executeExtractI18nBuilder);
export default extractI18nBuilder;
