import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { findWorkspaceFile } from './workspace.mjs';

const localRequire = createRequire(import.meta.url);
const { BUILDER_MIGRATIONS, migrateWorkspaceJsoncText, ngAdd } = localRequire(
  '../schematics/ng-add/index.cjs',
);

export { BUILDER_MIGRATIONS, migrateWorkspaceJsoncText, ngAdd };

/**
 * Configures an Angular workspace (`angular.json` / `workspace.json`) on disk to use `@ngrs/build`.
 * Shared by `ngrs init` / `ngrs-build init` and programmatic callers.
 *
 * @param {{ workspaceRoot?: string, project?: string, dryRun?: boolean, logger?: object }} [options]
 */
export async function initWorkspaceWithNgrsBuild(options = {}) {
  const startDir = options.workspaceRoot || process.cwd();
  const workspaceFile = findWorkspaceFile(startDir);
  if (!workspaceFile) {
    throw new Error(
      `Could not find an Angular workspace file ('angular.json' or 'workspace.json') starting from "${path.resolve(startDir)}".`,
    );
  }

  const rawText = await fs.readFile(workspaceFile, 'utf8');
  const result = migrateWorkspaceJsoncText(rawText, { project: options.project });

  if (result.changed && !options.dryRun) {
    await fs.writeFile(workspaceFile, result.updatedText, 'utf8');
  }

  const relFile = path.relative(process.cwd(), workspaceFile) || path.basename(workspaceFile);
  if (result.changed) {
    for (const item of result.updates) {
      options.logger?.info?.(
        `Configured ${item.project}:${item.target} builder (${item.from} -> ${item.to})`,
      );
    }
    options.logger?.info?.(
      options.dryRun
        ? `[dry-run] Would update ${relFile}`
        : `UPDATE ${relFile} (${Buffer.byteLength(result.updatedText, 'utf8')} bytes)`,
    );
  } else if (result.alreadyConfiguredCount > 0) {
    options.logger?.info?.('Workspace targets are already configured to use @ngrs/build.');
  } else {
    options.logger?.warn?.(
      'No compatible Angular application build/serve targets were found to update.',
    );
  }

  return {
    workspaceFile,
    ...result,
  };
}
