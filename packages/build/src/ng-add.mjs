import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { findWorkspaceFile } from './workspace.mjs';

const localRequire = createRequire(import.meta.url);
const {
  BUILDER_MIGRATIONS,
  HAPPY_DOM_VERSION,
  NGRS_BUILD_VERSION,
  migratePackageJsonForHappyDom,
  migrateWorkspaceJsoncText,
  ngAdd,
} = localRequire('../schematics/ng-add/index.cjs');

export {
  BUILDER_MIGRATIONS,
  HAPPY_DOM_VERSION,
  NGRS_BUILD_VERSION,
  migratePackageJsonForHappyDom,
  migrateWorkspaceJsoncText,
  ngAdd,
};

/**
 * Configures an Angular workspace (`angular.json` / `workspace.json` + `package.json`) on disk to
 * use `@ngrs/build` and `happy-dom`.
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
  const result = migrateWorkspaceJsoncText(rawText, {
    project: options.project,
    bun: Boolean(options.bun),
    lint: Boolean(options.lint),
  });

  if (result.changed && !options.dryRun) {
    await fs.writeFile(workspaceFile, result.updatedText, 'utf8');
  }

  const pkgFile = path.join(path.dirname(workspaceFile), 'package.json');
  let packageJsonUpdated = false;
  try {
    const rawPkg = await fs.readFile(pkgFile, 'utf8');
    const pkgRes = migratePackageJsonForHappyDom(rawPkg, {
      bun: Boolean(options.bun),
      lint: Boolean(options.lint),
    });
    if (pkgRes.changed) {
      packageJsonUpdated = true;
      if (!options.dryRun) {
        await fs.writeFile(pkgFile, pkgRes.updatedText, 'utf8');
      }
      if (pkgRes.removedJsdom) {
        options.logger?.info?.('Removed legacy jsdom dependency from package.json');
      }
      if (pkgRes.addedNgrsBuild) {
        options.logger?.info?.(`Added @ngrs/build (${NGRS_BUILD_VERSION}) to devDependencies`);
      }
      if (pkgRes.addedHappyDom) {
        options.logger?.info?.(`Added happy-dom (${HAPPY_DOM_VERSION}) to devDependencies`);
      }
    }
  } catch {
    // Optional package.json in synthetic fixtures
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
    packageJsonUpdated,
    ...result,
  };
}
