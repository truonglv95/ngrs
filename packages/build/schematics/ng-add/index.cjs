'use strict';

const path = require('node:path');
const { createRequire } = require('node:module');
const { applyEdits, modify, parse, printParseErrorCode } = require('jsonc-parser');
const ownPkg = require('../../package.json');

const WORKSPACE_CANDIDATES = ['/angular.json', '/workspace.json'];
const PACKAGE_JSON_CANDIDATES = ['/package.json', 'package.json'];
const HAPPY_DOM_VERSION = '^20.0.0';
const VITE_VERSION = '^8.3.8';
const IS_ZERO_MAJOR = String(ownPkg.version).startsWith('0.');
const NGRS_BUILD_VERSION = IS_ZERO_MAJOR
  ? ownPkg.version
  : `^${ownPkg.version}`;

const BUILDER_MIGRATIONS = Object.freeze({
  '@angular/build:application': '@ngrs/build:application',
  '@angular-devkit/build-angular:application': '@ngrs/build:application',
  '@angular-devkit/build-angular:browser-esbuild': '@ngrs/build:browser-esbuild',
  '@angular-devkit/build-angular:browser': '@ngrs/build:browser',
  '@angular/build:dev-server': '@ngrs/build:dev-server',
  '@angular-devkit/build-angular:dev-server': '@ngrs/build:dev-server',
  '@angular/build:extract-i18n': '@ngrs/build:extract-i18n',
  '@angular-devkit/build-angular:extract-i18n': '@ngrs/build:extract-i18n',
  '@angular/build:unit-test': '@ngrs/build:unit-test',
  '@angular/build:karma': '@ngrs/build:unit-test',
  '@angular-devkit/build-angular:karma': '@ngrs/build:unit-test',
  '@angular-devkit/build-angular:jest': '@ngrs/build:unit-test',
  '@angular-devkit/build-angular:web-test-runner': '@ngrs/build:unit-test',
  '@angular/build:library': '@ngrs/build:library',
  '@angular/build:ng-packagr': '@ngrs/build:ng-packagr',
  '@angular-devkit/build-angular:ng-packagr': '@ngrs/build:ng-packagr',
});

/**
 * Surgically updates builder strings in an `angular.json` / `workspace.json` JSONC document while
 * preserving comments, formatting, and untouched keys.
 *
 * @param {string} rawText
 * @param {{ project?: string }} [options]
 * @returns {{ updatedText: string, changed: boolean, updates: Array<{ project: string, target: string, from: string, to: string }>, alreadyConfiguredCount: number }}
 */
function migrateWorkspaceJsoncText(rawText, options = {}) {
  const parseErrors = [];
  const workspace = parse(rawText, parseErrors, { allowTrailingComma: true });
  if (parseErrors.length > 0) {
    const first = parseErrors[0];
    throw new Error(
      `Failed to parse Angular workspace configuration: ${printParseErrorCode(first.error)} at offset ${first.offset}.`,
    );
  }

  const projects = workspace && typeof workspace === 'object' ? workspace.projects || {} : {};
  const allProjectNames = Object.keys(projects);
  if (allProjectNames.length === 0) {
    throw new Error('No projects found in angular.json.');
  }

  let targetProjectNames = allProjectNames;
  if (options.project) {
    if (!projects[options.project]) {
      throw new Error(
        `Project "${options.project}" does not exist in angular.json. Available projects: ${allProjectNames.join(', ')}.`,
      );
    }
    targetProjectNames = [options.project];
  }

  let updatedText = rawText;
  const updates = [];
  let alreadyConfiguredCount = 0;

  for (const projName of targetProjectNames) {
    const proj = projects[projName];
    if (!proj || typeof proj !== 'object') {
      continue;
    }

    for (const sectionKey of ['architect', 'targets']) {
      const targetsObj = proj[sectionKey];
      if (!targetsObj || typeof targetsObj !== 'object') {
        continue;
      }

      for (const [targetName, targetDef] of Object.entries(targetsObj)) {
        const currentBuilder = targetDef && targetDef.builder;
        if (typeof currentBuilder !== 'string') {
          continue;
        }
        let effectiveBuilder = currentBuilder;
        if (currentBuilder.startsWith('@ngrs/build:') || currentBuilder === '@ngrs/lint:lint') {
          alreadyConfiguredCount += 1;
        } else {
          let nextBuilder = BUILDER_MIGRATIONS[currentBuilder];
          if (
            !nextBuilder &&
            options.lint &&
            (currentBuilder === '@angular-eslint/builder:lint' ||
              currentBuilder === '@nx/eslint:lint')
          ) {
            nextBuilder = '@ngrs/lint:lint';
          }
          if (!nextBuilder) {
            continue;
          }

          const edits = modify(
            updatedText,
            ['projects', projName, sectionKey, targetName, 'builder'],
            nextBuilder,
            { formattingOptions: { tabSize: 2, insertSpaces: true } },
          );
          updatedText = applyEdits(updatedText, edits);
          effectiveBuilder = nextBuilder;
          updates.push({
            project: projName,
            target: targetName,
            from: currentBuilder,
            to: nextBuilder,
          });
        }

        if (options.bun) {
          if (
            effectiveBuilder === '@ngrs/build:application' &&
            targetDef?.options?.bundler !== 'bun'
          ) {
            const bEdits = modify(
              updatedText,
              ['projects', projName, sectionKey, targetName, 'options', 'bundler'],
              'bun',
              { formattingOptions: { tabSize: 2, insertSpaces: true } },
            );
            updatedText = applyEdits(updatedText, bEdits);
          } else if (
            effectiveBuilder === '@ngrs/build:unit-test' &&
            targetDef?.options?.runner !== 'bun'
          ) {
            const rEdits = modify(
              updatedText,
              ['projects', projName, sectionKey, targetName, 'options', 'runner'],
              'bun',
              { formattingOptions: { tabSize: 2, insertSpaces: true } },
            );
            updatedText = applyEdits(updatedText, rEdits);
          }
        }
      }
    }
  }

  return {
    updatedText,
    changed: updatedText !== rawText,
    updates,
    alreadyConfiguredCount,
  };
}

function isViteEightCompatibleRange(spec) {
  if (typeof spec !== 'string') {
    return false;
  }
  const trimmed = spec.trim();
  return (
    /^(?:[~^]|>=?\s*)?8(?:\.|$|\s)/.test(trimmed) ||
    trimmed === 'latest' ||
    trimmed === '*' ||
    trimmed.startsWith('workspace:') ||
    trimmed.startsWith('catalog:')
  );
}

/**
 * Updates `package.json` to ensure `@ngrs/build` is declared in `devDependencies` (exact version
 * while `0.x`, rewriting any `^0.x.y` / `~0.x.y` range written by `ng add` pre-install), ensures
 * `vite` (`^8.3.8`) is declared so the workspace shares a single top-level Vite 8 copy, and adds
 * `happy-dom` ONLY when neither `happy-dom` nor `jsdom` is already present.
 *
 * @param {string} rawPkgText
 * @param {{ ensureNgrsBuild?: boolean, ensureVite?: boolean }} [options]
 * @returns {{ updatedText: string, changed: boolean, addedNgrsBuild: boolean, pinnedNgrsBuild: boolean, addedVite: boolean, addedHappyDom: boolean, removedJsdom: boolean, keptJsdom: boolean }}
 */
function migratePackageJsonForHappyDom(rawPkgText, options = {}) {
  const parseErrors = [];
  const pkg = parse(rawPkgText, parseErrors, { allowTrailingComma: true });
  if (parseErrors.length > 0 || !pkg || typeof pkg !== 'object') {
    return {
      updatedText: rawPkgText,
      changed: false,
      addedNgrsBuild: false,
      pinnedNgrsBuild: false,
      addedVite: false,
      addedHappyDom: false,
      removedJsdom: false,
      keptJsdom: false,
    };
  }

  let updatedText = rawPkgText;
  let addedNgrsBuild = false;
  let pinnedNgrsBuild = false;
  let addedVite = false;
  let addedHappyDom = false;

  const ensureNgrsBuild = options.ensureNgrsBuild !== false;
  const inDevDeps = Boolean(pkg.devDependencies && '@ngrs/build' in pkg.devDependencies);
  const inDeps = Boolean(pkg.dependencies && '@ngrs/build' in pkg.dependencies);
  const hasNgrsBuild = inDevDeps || inDeps;

  if (ensureNgrsBuild && !hasNgrsBuild) {
    const edits = modify(updatedText, ['devDependencies', '@ngrs/build'], NGRS_BUILD_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
    addedNgrsBuild = true;
  } else if (ensureNgrsBuild && IS_ZERO_MAJOR && hasNgrsBuild) {
    const section = inDevDeps ? 'devDependencies' : 'dependencies';
    const existingRange = String(pkg[section]['@ngrs/build'] || '').trim();
    if (/^[~^]0\.\d+\.\d+/.test(existingRange)) {
      const stripped = existingRange.slice(1);
      const exactVer = stripped === ownPkg.version ? NGRS_BUILD_VERSION : stripped;
      const edits = modify(updatedText, [section, '@ngrs/build'], exactVer, {
        formattingOptions: { tabSize: 2, insertSpaces: true },
      });
      updatedText = applyEdits(updatedText, edits);
      pinnedNgrsBuild = true;
    }
  }

  const ensureVite = options.ensureVite !== false;
  if (ensureVite) {
    const existingVite =
      (pkg.devDependencies && pkg.devDependencies.vite) ||
      (pkg.dependencies && pkg.dependencies.vite);
    if (!existingVite || !isViteEightCompatibleRange(existingVite)) {
      const targetViteSection =
        pkg.dependencies && 'vite' in pkg.dependencies ? 'dependencies' : 'devDependencies';
      const edits = modify(updatedText, [targetViteSection, 'vite'], VITE_VERSION, {
        formattingOptions: { tabSize: 2, insertSpaces: true },
      });
      updatedText = applyEdits(updatedText, edits);
      addedVite = true;
    }
  }

  const hasHappyDom =
    (pkg.devDependencies && 'happy-dom' in pkg.devDependencies) ||
    (pkg.dependencies && 'happy-dom' in pkg.dependencies);
  const hasJsdom =
    (pkg.devDependencies && 'jsdom' in pkg.devDependencies) ||
    (pkg.dependencies && 'jsdom' in pkg.dependencies);

  if (!hasHappyDom && !hasJsdom) {
    const edits = modify(updatedText, ['devDependencies', 'happy-dom'], HAPPY_DOM_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
    addedHappyDom = true;
  }

  if (options.bun && !(pkg.devDependencies && '@ngrs/bun' in pkg.devDependencies)) {
    const edits = modify(updatedText, ['devDependencies', '@ngrs/bun'], NGRS_BUILD_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
  }

  if (options.lint && !(pkg.devDependencies && '@ngrs/lint' in pkg.devDependencies)) {
    const edits = modify(updatedText, ['devDependencies', '@ngrs/lint'], NGRS_BUILD_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
  }

  return {
    updatedText,
    changed: updatedText !== rawPkgText,
    addedNgrsBuild,
    pinnedNgrsBuild,
    addedVite,
    addedHappyDom,
    removedJsdom: false,
    keptJsdom: Boolean(hasJsdom && !hasHappyDom),
  };
}

function trySchedulePackageInstallTask(context) {
  if (typeof context?.addTask !== 'function') {
    return;
  }
  const loaders = [
    () => createRequire(path.join(process.cwd(), 'package.json'))('@angular-devkit/schematics/tasks'),
    () => require('@angular-devkit/schematics/tasks'),
  ];
  for (const load of loaders) {
    try {
      const tasksMod = load();
      if (tasksMod && typeof tasksMod.NodePackageInstallTask === 'function') {
        context.addTask(new tasksMod.NodePackageInstallTask());
        return;
      }
    } catch {
      // Optional in standalone unit tests
    }
  }
}

/**
 * Official Angular CLI `ng add @ngrs/build` Schematic Rule factory.
 *
 * @param {{ project?: string }} [options]
 */
function ngAdd(options = {}) {
  return (tree, context) => {
    const workspacePath = WORKSPACE_CANDIDATES.find((candidate) => tree.exists(candidate));
    if (!workspacePath) {
      throw new Error(
        'Could not find an Angular workspace configuration file (angular.json or workspace.json).',
      );
    }

    const buffer = tree.read(workspacePath);
    if (!buffer) {
      throw new Error(`Unable to read "${workspacePath}".`);
    }

    const rawText = buffer.toString('utf8');
    const result = migrateWorkspaceJsoncText(rawText, options);

    if (result.changed) {
      tree.overwrite(workspacePath, result.updatedText);
      for (const item of result.updates) {
        context?.logger?.info?.(
          `Configured ${item.project}:${item.target} builder (${item.from} -> ${item.to})`,
        );
      }
    } else if (result.alreadyConfiguredCount > 0) {
      context?.logger?.info?.('Workspace targets are already configured to use @ngrs/build.');
    } else {
      context?.logger?.warn?.(
        'No compatible Angular application build/serve targets were found to update.',
      );
    }

    const pkgPath = PACKAGE_JSON_CANDIDATES.find((candidate) => tree.exists(candidate));
    if (pkgPath) {
      const pkgBuf = tree.read(pkgPath);
      if (pkgBuf) {
        const pkgRes = migratePackageJsonForHappyDom(pkgBuf.toString('utf8'), options);
        if (pkgRes.keptJsdom) {
          context?.logger?.info?.(
            'Detected existing jsdom in package.json; keeping jsdom (supported by @ngrs/build:unit-test).',
          );
        }
        if (pkgRes.changed) {
          tree.overwrite(pkgPath, pkgRes.updatedText);
          if (pkgRes.removedJsdom) {
            context?.logger?.info?.('Removed legacy jsdom dependency from package.json');
          }
          if (pkgRes.addedNgrsBuild) {
            context?.logger?.info?.(`Added @ngrs/build (${NGRS_BUILD_VERSION}) to devDependencies`);
          } else if (pkgRes.pinnedNgrsBuild) {
            context?.logger?.info?.(`Pinned @ngrs/build to exact 0.x version (${NGRS_BUILD_VERSION})`);
          }
          if (pkgRes.addedVite) {
            context?.logger?.info?.(`Added vite (${VITE_VERSION}) to devDependencies`);
          }
          if (pkgRes.addedHappyDom) {
            context?.logger?.info?.(`Added happy-dom (${HAPPY_DOM_VERSION}) to devDependencies`);
          }
          if (pkgRes.addedNgrsBuild || pkgRes.addedVite || pkgRes.addedHappyDom) {
            trySchedulePackageInstallTask(context);
          }
        }
      }
    }

    return tree;
  };
}

module.exports = ngAdd;
module.exports.default = ngAdd;
module.exports.ngAdd = ngAdd;
module.exports.BUILDER_MIGRATIONS = BUILDER_MIGRATIONS;
module.exports.HAPPY_DOM_VERSION = HAPPY_DOM_VERSION;
module.exports.VITE_VERSION = VITE_VERSION;
module.exports.NGRS_BUILD_VERSION = NGRS_BUILD_VERSION;
module.exports.migrateWorkspaceJsoncText = migrateWorkspaceJsoncText;
module.exports.migratePackageJsonForHappyDom = migratePackageJsonForHappyDom;
