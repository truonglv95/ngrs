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
 * Non-destructively ensures `"@ngrs/bun/preload"` is the first entry in `[test].preload` inside
 * `bunfig.toml`, preserving all existing TOML sections, comments, and custom project preload files.
 *
 * @param {string | null} existingTomlText
 * @returns {{ updatedText: string, changed: boolean }}
 */
export function mergeBunfigTestPreload(existingTomlText) {
  const NGRS_PRELOAD = '@ngrs/bun/preload';
  if (existingTomlText === null || existingTomlText.trim().length === 0) {
    return {
      updatedText: `[test]\npreload = ["${NGRS_PRELOAD}"]\n`,
      changed: true,
    };
  }

  const testHeaderRe = /^[ \t]*\[test\][ \t]*(?:#.*)?$/m;
  const headerMatch = testHeaderRe.exec(existingTomlText);
  if (!headerMatch) {
    return {
      updatedText: `${existingTomlText.trimEnd()}\n\n[test]\npreload = ["${NGRS_PRELOAD}"]\n`,
      changed: true,
    };
  }

  const sectionBodyStart = headerMatch.index + headerMatch[0].length;
  const restAfterHeader = existingTomlText.slice(sectionBodyStart);
  const nextSectionMatch = /^[ \t]*\[[^\]]+\][ \t]*(?:#.*)?$/m.exec(restAfterHeader);
  const sectionBodyEnd = nextSectionMatch
    ? sectionBodyStart + nextSectionMatch.index
    : existingTomlText.length;
  const sectionBody = existingTomlText.slice(sectionBodyStart, sectionBodyEnd);

  if (sectionBody.includes(NGRS_PRELOAD)) {
    return { updatedText: existingTomlText, changed: false };
  }

  // Case 1: `[test]` already has `preload = [...]` (single-line or multi-line array) -> prepend `"@ngrs/bun/preload"`
  const arrayPreloadRe = /^([ \t]*preload[ \t]*=[ \t]*\[)([ \t]*\])?/m;
  const arrMatch = arrayPreloadRe.exec(sectionBody);
  if (arrMatch) {
    const replacedSection = arrMatch[2]
      ? sectionBody.replace(arrayPreloadRe, `$1"${NGRS_PRELOAD}"$2`)
      : sectionBody.replace(/^([ \t]*preload[ \t]*=[ \t]*\[)/m, `$1"${NGRS_PRELOAD}", `);
    return {
      updatedText:
        existingTomlText.slice(0, sectionBodyStart) +
        replacedSection +
        existingTomlText.slice(sectionBodyEnd),
      changed: true,
    };
  }

  // Case 2: `[test]` has `preload = "./custom.ts"` (single string) -> upgrade to array preserving custom preload
  const stringPreloadRe = /^([ \t]*preload[ \t]*=[ \t]*)(['"])([^'"\r\n]+)\2/m;
  if (stringPreloadRe.test(sectionBody)) {
    const replacedSection = sectionBody.replace(
      stringPreloadRe,
      `$1["${NGRS_PRELOAD}", "$3"]`,
    );
    return {
      updatedText:
        existingTomlText.slice(0, sectionBodyStart) +
        replacedSection +
        existingTomlText.slice(sectionBodyEnd),
      changed: true,
    };
  }

  // Case 3: `[test]` exists without a `preload` key -> insert `preload = ["@ngrs/bun/preload"]` right under `[test]`
  const eol = existingTomlText.includes('\r\n') ? '\r\n' : '\n';
  const nextText =
    existingTomlText.slice(0, sectionBodyStart) +
    `${eol}preload = ["${NGRS_PRELOAD}"]` +
    existingTomlText.slice(sectionBodyStart);
  return { updatedText: nextText, changed: true };
}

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

  const wsDir = path.dirname(workspaceFile);
  const pkgFile = path.join(wsDir, 'package.json');
  let packageJsonUpdated = false;
  let bunfigUpdated = false;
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

  if (options.bun) {
    const bunfigPath = path.join(wsDir, 'bunfig.toml');
    let existingBunfig = null;
    try {
      existingBunfig = await fs.readFile(bunfigPath, 'utf8');
    } catch {}
    const mergedBunfig = mergeBunfigTestPreload(existingBunfig);
    if (mergedBunfig.changed) {
      bunfigUpdated = true;
      if (!options.dryRun) {
        await fs.writeFile(bunfigPath, mergedBunfig.updatedText, 'utf8');
      }
      options.logger?.info?.(
        options.dryRun
          ? `[dry-run] Would ${existingBunfig === null ? 'create' : 'update'} bunfig.toml with @ngrs/bun/preload`
          : `${existingBunfig === null ? 'CREATE' : 'UPDATE'} bunfig.toml (ensured "@ngrs/bun/preload" in [test].preload while preserving custom preloads)`,
      );
    }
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
    bunfigUpdated,
    ...result,
  };
}
