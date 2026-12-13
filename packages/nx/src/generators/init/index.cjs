'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { applyEdits, modify, parse } = require('jsonc-parser');

const NX_EXECUTOR_MIGRATIONS = Object.freeze({
  // Application & Browser builders/executors
  '@nx/angular:application': '@ngrs/nx:application',
  '@angular/build:application': '@ngrs/nx:application',
  '@angular-devkit/build-angular:application': '@ngrs/nx:application',
  '@nx/angular:browser-esbuild': '@ngrs/nx:browser-esbuild',
  '@angular-devkit/build-angular:browser-esbuild': '@ngrs/nx:browser-esbuild',
  '@nx/angular:webpack-browser': '@ngrs/nx:browser',
  '@nx/angular:browser': '@ngrs/nx:browser',
  '@angular-devkit/build-angular:browser': '@ngrs/nx:browser',
  // Dev-server
  '@nx/angular:dev-server': '@ngrs/nx:dev-server',
  '@nx/angular:webpack-dev-server': '@ngrs/nx:dev-server',
  '@nx/angular:module-federation-dev-server': '@ngrs/module-federation:dev-server',
  '@nx/angular:module-federation-ssr-dev-server': '@ngrs/module-federation:dev-server',
  '@angular/build:dev-server': '@ngrs/nx:dev-server',
  '@angular-devkit/build-angular:dev-server': '@ngrs/nx:dev-server',
  // Extract-i18n
  '@nx/angular:extract-i18n': '@ngrs/nx:extract-i18n',
  '@angular/build:extract-i18n': '@ngrs/nx:extract-i18n',
  '@angular-devkit/build-angular:extract-i18n': '@ngrs/nx:extract-i18n',
  // Unit-test (Vitest)
  '@nx/angular:unit-test': '@ngrs/nx:unit-test',
  '@angular/build:unit-test': '@ngrs/nx:unit-test',
  '@analogjs/vitest-angular:test': '@ngrs/nx:unit-test',
  // Buildable/Publishable Angular libraries
  '@nx/angular:package': '@ngrs/nx:package',
  '@nx/angular:ng-packagr-lite': '@ngrs/nx:package',
  '@angular/build:library': '@ngrs/nx:package',
  '@angular/build:ng-packagr': '@ngrs/nx:package',
  '@angular-devkit/build-angular:ng-packagr': '@ngrs/nx:package',
});

const IGNORE_DIRS = new Set([
  'node_modules',
  'dist',
  '.nx',
  '.angular',
  '.git',
  'coverage',
  'target',
  'out-tsc',
  '_submodules',
]);

function migrateProjectJsonText(rawText, defaultProjectName, requestedProject, options = {}) {
  const parsed = parse(rawText, [], { allowTrailingComma: true });
  if (!parsed || typeof parsed !== 'object') {
    return { updatedText: rawText, changed: false, updates: [] };
  }

  const projectName = parsed.name || defaultProjectName;
  if (requestedProject && projectName !== requestedProject) {
    return { updatedText: rawText, changed: false, updates: [] };
  }

  const hasAngularTag =
    Array.isArray(parsed.tags) && parsed.tags.some((t) => String(t).includes('angular'));

  // Detect whether this Nx project is an Angular project (either via angular tags/executors or tsconfig)
  let updatedText = rawText;
  const updates = [];

  for (const sectionKey of ['targets', 'architect']) {
    const targetsObj = parsed[sectionKey];
    if (!targetsObj || typeof targetsObj !== 'object') continue;

    const hasAngularSibling =
      hasAngularTag ||
      Object.values(targetsObj).some((t) => {
        const ex = t && (t.executor || t.builder);
        return (
          typeof ex === 'string' &&
          (ex.startsWith('@nx/angular:') ||
            ex.startsWith('@angular/') ||
            ex.startsWith('@angular-devkit/') ||
            ex.startsWith('@analogjs/') ||
            ex.startsWith('@ngrs/'))
        );
      });

    const hasMfeSiblingOrConfig =
      Boolean(options.hasFederationConfig) ||
      Object.values(targetsObj).some((t) => {
        const ex = t && (t.executor || t.builder);
        return (
          typeof ex === 'string' &&
          (ex.includes('module-federation') || ex.includes('native-federation'))
        );
      });

    for (const [targetName, targetDef] of Object.entries(targetsObj)) {
      if (!targetDef || typeof targetDef !== 'object') continue;
      const propKey = 'executor' in targetDef ? 'executor' : 'builder' in targetDef ? 'builder' : null;
      if (!propKey) continue;
      const current = targetDef[propKey];
      if (typeof current !== 'string' || current.startsWith('@ngrs/')) continue;

      let nextExecutor = NX_EXECUTOR_MIGRATIONS[current];
      if (hasMfeSiblingOrConfig) {
        if (
          nextExecutor === '@ngrs/nx:browser' ||
          nextExecutor === '@ngrs/nx:application' ||
          nextExecutor === '@ngrs/nx:browser-esbuild'
        ) {
          nextExecutor = '@ngrs/module-federation:build';
        } else if (nextExecutor === '@ngrs/nx:dev-server') {
          nextExecutor = '@ngrs/module-federation:dev-server';
        }
      }
      if (!nextExecutor && current === '@nx/vite:test' && hasAngularSibling) {
        nextExecutor = '@ngrs/nx:unit-test';
      }
      if (
        !nextExecutor &&
        options.migrateKarma &&
        (current === '@angular-devkit/build-angular:karma' || current === '@angular/build:karma')
      ) {
        nextExecutor = '@ngrs/nx:unit-test';
      }
      if (!nextExecutor && options.migrateJest && current === '@nx/jest:jest' && hasAngularSibling) {
        nextExecutor = '@ngrs/nx:unit-test';
      }
      if (
        !nextExecutor &&
        options.migrateLint &&
        (current === '@nx/eslint:lint' || current === '@angular-eslint/builder:lint') &&
        hasAngularSibling
      ) {
        nextExecutor = '@ngrs/lint:lint';
      }
      if (!nextExecutor) continue;

      const edits = modify(updatedText, [sectionKey, targetName, propKey], nextExecutor, {
        formattingOptions: { tabSize: 2, insertSpaces: true },
      });
      updatedText = applyEdits(updatedText, edits);
      if (options.bun) {
        if (nextExecutor === '@ngrs/nx:application') {
          updatedText = applyEdits(
            updatedText,
            modify(updatedText, [sectionKey, targetName, 'options', 'bundler'], 'bun', {
              formattingOptions: { tabSize: 2, insertSpaces: true },
            }),
          );
        } else if (nextExecutor === '@ngrs/nx:unit-test') {
          updatedText = applyEdits(
            updatedText,
            modify(updatedText, [sectionKey, targetName, 'options', 'runner'], 'bun', {
              formattingOptions: { tabSize: 2, insertSpaces: true },
            }),
          );
        }
      }
      updates.push({
        project: projectName,
        target: targetName,
        from: current,
        to: nextExecutor,
      });
    }
  }

  return {
    updatedText,
    changed: updates.length > 0 && updatedText !== rawText,
    updates,
  };
}

function migrateNxJsonText(rawText, options = {}) {
  const parsed = parse(rawText, [], { allowTrailingComma: true });
  if (!parsed || typeof parsed !== 'object') {
    return { updatedText: rawText, changed: false, updates: [] };
  }

  let updatedText = rawText;
  const updates = [];

  // 1. Migrate `targetDefaults` keys & `.executor` fields if they reference `@nx/angular:*` or `@angular/build:*`
  const targetDefaults = parsed.targetDefaults;
  if (targetDefaults && typeof targetDefaults === 'object') {
    for (const [defKey, defVal] of Object.entries(targetDefaults)) {
      if (defVal && typeof defVal === 'object' && typeof defVal.executor === 'string') {
        const mapped = NX_EXECUTOR_MIGRATIONS[defVal.executor];
        if (mapped) {
          const edits = modify(updatedText, ['targetDefaults', defKey, 'executor'], mapped, {
            formattingOptions: { tabSize: 2, insertSpaces: true },
          });
          updatedText = applyEdits(updatedText, edits);
          updates.push({ targetDefault: defKey, from: defVal.executor, to: mapped });
        }
      }
      if (NX_EXECUTOR_MIGRATIONS[defKey]) {
        const mappedKey = NX_EXECUTOR_MIGRATIONS[defKey];
        if (!targetDefaults[mappedKey]) {
          const cloned = structuredClone(defVal);
          if (cloned && typeof cloned === 'object' && NX_EXECUTOR_MIGRATIONS[cloned.executor]) {
            cloned.executor = NX_EXECUTOR_MIGRATIONS[cloned.executor];
          }
          const addEdits = modify(updatedText, ['targetDefaults', mappedKey], cloned, {
            formattingOptions: { tabSize: 2, insertSpaces: true },
          });
          updatedText = applyEdits(updatedText, addEdits);
          const delEdits = modify(updatedText, ['targetDefaults', defKey], undefined, {
            formattingOptions: { tabSize: 2, insertSpaces: true },
          });
          updatedText = applyEdits(updatedText, delEdits);
          updates.push({ targetDefault: defKey, from: defKey, to: mappedKey });
        }
      }
    }
  }

  // 2. Register `@ngrs/nx/plugin` in `nx.json` `plugins` if `addPlugin !== false`
  if (options.addPlugin !== false) {
    const currentPlugins = Array.isArray(parsed.plugins) ? parsed.plugins : [];
    const alreadyHasPlugin = currentPlugins.some((p) =>
      typeof p === 'string' ? p === '@ngrs/nx/plugin' || p === '@ngrs/nx' : p?.plugin === '@ngrs/nx/plugin',
    );
    if (!alreadyHasPlugin) {
      const nextPlugins = [...currentPlugins, '@ngrs/nx/plugin'];
      const edits = modify(updatedText, ['plugins'], nextPlugins, {
        formattingOptions: { tabSize: 2, insertSpaces: true },
      });
      updatedText = applyEdits(updatedText, edits);
      updates.push({ plugin: '@ngrs/nx/plugin' });
    }
  }

  return {
    updatedText,
    changed: updatedText !== rawText,
    updates,
  };
}

function migrateAngularJsonForNx(rawText, requestedProject) {
  const parsed = parse(rawText, [], { allowTrailingComma: true });
  if (!parsed || typeof parsed !== 'object' || !parsed.projects) {
    return { updatedText: rawText, changed: false, updates: [] };
  }

  let updatedText = rawText;
  const updates = [];
  for (const [projName, projDef] of Object.entries(parsed.projects)) {
    if (requestedProject && projName !== requestedProject) continue;
    if (!projDef || typeof projDef !== 'object') continue;
    for (const sectionKey of ['targets', 'architect']) {
      const targetsObj = projDef[sectionKey];
      if (!targetsObj || typeof targetsObj !== 'object') continue;
      for (const [targetName, targetDef] of Object.entries(targetsObj)) {
        const propKey =
          targetDef && ('executor' in targetDef ? 'executor' : 'builder' in targetDef ? 'builder' : null);
        if (!propKey) continue;
        const current = targetDef[propKey];
        const nextExecutor = NX_EXECUTOR_MIGRATIONS[current];
        if (!nextExecutor) continue;
        const edits = modify(
          updatedText,
          ['projects', projName, sectionKey, targetName, propKey],
          nextExecutor,
          { formattingOptions: { tabSize: 2, insertSpaces: true } },
        );
        updatedText = applyEdits(updatedText, edits);
        updates.push({ project: projName, target: targetName, from: current, to: nextExecutor });
      }
    }
  }

  return {
    updatedText,
    changed: updates.length > 0 && updatedText !== rawText,
    updates,
  };
}

function readTreeFile(tree, relPath) {
  const candidates = [relPath.replace(/^\/+/, ''), '/' + relPath.replace(/^\/+/, '')];
  for (const c of candidates) {
    if (tree.exists(c)) {
      const buf = tree.read(c);
      if (buf !== null && buf !== undefined) {
        return { key: c, text: typeof buf === 'string' ? buf : buf.toString('utf8') };
      }
    }
  }
  return null;
}

function writeTreeFile(tree, key, content) {
  if (typeof tree.write === 'function') {
    tree.write(key, content);
  } else if (typeof tree.overwrite === 'function') {
    tree.overwrite(key, content);
  }
}

function collectProjectJsonPathsInTree(tree) {
  const found = [];

  if (typeof tree.children === 'function') {
    function walkNxTree(relDir) {
      const children = tree.children(relDir) || [];
      for (const child of children) {
        if (IGNORE_DIRS.has(child) || child.startsWith('.')) continue;
        const childRel = relDir ? `${relDir}/${child}` : child;
        if (child === 'project.json') {
          found.push(childRel);
        } else if (typeof tree.isFile === 'function' ? !tree.isFile(childRel) : true) {
          if (!child.includes('.')) {
            walkNxTree(childRel);
          }
        }
      }
    }
    walkNxTree('');
    return found.sort();
  }

  if (tree.root && typeof tree.visit === 'function') {
    tree.visit((filePath) => {
      const norm = filePath.replace(/\\/g, '/');
      if (
        norm.endsWith('/project.json') &&
        !norm.includes('/node_modules/') &&
        !norm.includes('/dist/')
      ) {
        found.push(norm);
      }
    });
  }

  return found.sort();
}

const { createRequire } = require('node:module');

const HAPPY_DOM_VERSION = '^20.0.0';
const VITE_VERSION = '^8.3.8';
const ownPkg = require('../../../package.json');
const IS_ZERO_MAJOR = String(ownPkg.version).startsWith('0.');
const NGRS_NX_VERSION = IS_ZERO_MAJOR ? ownPkg.version : `^${ownPkg.version}`;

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

function migratePackageJsonForHappyDom(rawPkgText, options = {}) {
  const pkg = parse(rawPkgText, [], { allowTrailingComma: true });
  if (!pkg || typeof pkg !== 'object') {
    return {
      updatedText: rawPkgText,
      changed: false,
      updates: [],
      addedNgrsNx: false,
      pinnedNgrsNx: false,
      addedVite: false,
      addedHappyDom: false,
      keptJsdom: false,
    };
  }

  let updatedText = rawPkgText;
  const updates = [];
  let addedNgrsNx = false;
  let pinnedNgrsNx = false;
  let addedVite = false;
  let addedHappyDom = false;

  const ensureNgrsNx = options.ensureNgrsNx !== false;
  const inDevDeps = Boolean(pkg.devDependencies && '@ngrs/nx' in pkg.devDependencies);
  const inDeps = Boolean(pkg.dependencies && '@ngrs/nx' in pkg.dependencies);
  const hasNgrsNx = inDevDeps || inDeps;

  if (ensureNgrsNx && !hasNgrsNx) {
    const edits = modify(updatedText, ['devDependencies', '@ngrs/nx'], NGRS_NX_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
    addedNgrsNx = true;
    updates.push({ packageJson: 'add', dependency: '@ngrs/nx', version: NGRS_NX_VERSION });
  } else if (ensureNgrsNx && IS_ZERO_MAJOR && hasNgrsNx) {
    const section = inDevDeps ? 'devDependencies' : 'dependencies';
    const existingRange = String(pkg[section]['@ngrs/nx'] || '').trim();
    if (/^[~^]0\.\d+\.\d+/.test(existingRange)) {
      const stripped = existingRange.slice(1);
      const exactVer = stripped === ownPkg.version ? NGRS_NX_VERSION : stripped;
      const edits = modify(updatedText, [section, '@ngrs/nx'], exactVer, {
        formattingOptions: { tabSize: 2, insertSpaces: true },
      });
      updatedText = applyEdits(updatedText, edits);
      pinnedNgrsNx = true;
      updates.push({ packageJson: 'pin', dependency: '@ngrs/nx', version: exactVer });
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
      updates.push({ packageJson: 'add', dependency: 'vite', version: VITE_VERSION });
    }
  }

  const hasHappyDom =
    (pkg.devDependencies && 'happy-dom' in pkg.devDependencies) ||
    (pkg.dependencies && 'happy-dom' in pkg.dependencies);
  const hasJsdom =
    (pkg.devDependencies && 'jsdom' in pkg.devDependencies) ||
    (pkg.dependencies && 'jsdom' in pkg.dependencies);

  // Preserve `jsdom` / `@types/jsdom` when already declared; only add `happy-dom` when neither DOM package exists
  if (!hasHappyDom && !hasJsdom) {
    const edits = modify(updatedText, ['devDependencies', 'happy-dom'], HAPPY_DOM_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
    addedHappyDom = true;
    updates.push({ packageJson: 'add', dependency: 'happy-dom', version: HAPPY_DOM_VERSION });
  }

  return {
    updatedText,
    changed: updatedText !== rawPkgText,
    updates,
    addedNgrsNx,
    pinnedNgrsNx,
    addedVite,
    addedHappyDom,
    keptJsdom: Boolean(hasJsdom && !hasHappyDom),
  };
}

function executeInitOnTree(tree, options = {}, logger) {
  const allUpdates = [];
  let packageJsonChanged = false;

  // 0. Update root `package.json` (`@ngrs/nx` exact pin, `vite: "^8.3.8"`, preserve `jsdom` or add `happy-dom`)
  const pkgFile = readTreeFile(tree, 'package.json');
  if (pkgFile) {
    const pkgRes = migratePackageJsonForHappyDom(pkgFile.text, options);
    if (pkgRes.changed) {
      writeTreeFile(tree, pkgFile.key, pkgRes.updatedText);
      allUpdates.push(...pkgRes.updates);
      packageJsonChanged = true;
    }
  }

  // 1. Update `nx.json`
  const nxFile = readTreeFile(tree, 'nx.json');
  if (nxFile) {
    const nxRes = migrateNxJsonText(nxFile.text, options);
    if (nxRes.changed) {
      writeTreeFile(tree, nxFile.key, nxRes.updatedText);
      allUpdates.push(...nxRes.updates);
    }
  }

  // 2. Update `angular.json` if present
  const ngFile = readTreeFile(tree, 'angular.json');
  if (ngFile) {
    const ngRes = migrateAngularJsonForNx(ngFile.text, options.project);
    if (ngRes.changed) {
      writeTreeFile(tree, ngFile.key, ngRes.updatedText);
      allUpdates.push(...ngRes.updates);
    }
  }

  // 3. Update all `**/project.json` files across `apps/` & `libs/`
  const projectJsonFiles = collectProjectJsonPathsInTree(tree);
  for (const projPath of projectJsonFiles) {
    const fileEntry = readTreeFile(tree, projPath);
    if (!fileEntry) continue;
    const projDir = path.posix.dirname(projPath.replace(/^\/+/, ''));
    const defaultName = path.posix.basename(projDir);
    const hasFederationConfig = [
      'module-federation.config.ts',
      'module-federation.config.mts',
      'module-federation.config.mjs',
      'module-federation.config.js',
      'federation.config.mjs',
      'federation.config.js',
      'federation.config.cjs',
    ].some((cfgName) => Boolean(readTreeFile(tree, projDir ? `${projDir}/${cfgName}` : cfgName)));
    const res = migrateProjectJsonText(fileEntry.text, defaultName, options.project, {
      ...options,
      hasFederationConfig,
    });
    if (res.changed) {
      writeTreeFile(tree, fileEntry.key, res.updatedText);
      allUpdates.push(...res.updates);
      for (const u of res.updates) {
        logger?.info?.(`Configured ${u.project}:${u.target} (${u.from} -> ${u.to})`);
      }
    }
  }

  return { updates: allUpdates, packageJsonChanged };
}

function tryResolveNxInstallPackagesTask(tree) {
  const roots = [tree?.root, process.cwd()].filter(Boolean);
  for (const root of roots) {
    try {
      const req = createRequire(path.join(path.resolve(root), 'package.json'));
      const devkit = req('@nx/devkit');
      if (typeof devkit?.installPackagesTask === 'function') {
        return devkit.installPackagesTask;
      }
    } catch {
      // Try next root
    }
  }
  try {
    const devkit = require('@nx/devkit');
    if (typeof devkit?.installPackagesTask === 'function') {
      return devkit.installPackagesTask;
    }
  } catch {
    // Optional in standalone tests
  }
  return null;
}

function tryScheduleAngularInstallTask(context) {
  if (typeof context?.addTask !== 'function') return;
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
      // Optional in standalone tests
    }
  }
}

/**
 * Dual-mode `@ngrs/nx` generator supporting BOTH:
 * - **Nx Devkit** (`await initGenerator(tree, options)` via `nx add @ngrs/nx` / `nx g @ngrs/nx:init`)
 * - **Angular Schematics** (`initGenerator(options)(tree, context)` via `ng add @ngrs/nx`)
 */
function initGenerator(firstArg, secondArg) {
  // Mode 1: Nx Devkit `(tree, options)` — `firstArg` is an Nx `Tree` with `.exists` & `.read`
  if (firstArg && typeof firstArg === 'object' && typeof firstArg.exists === 'function') {
    const tree = firstArg;
    const options = secondArg || {};
    const { packageJsonChanged } = executeInitOnTree(tree, options, console);
    return async () => {
      if (packageJsonChanged && !options.skipInstall) {
        const installFn = tryResolveNxInstallPackagesTask(tree);
        if (installFn) {
          installFn(tree);
        }
      }
    };
  }

  // Mode 2: Angular Schematics `(options) => (tree, context)`
  const options = firstArg || {};
  return (tree, context) => {
    const { packageJsonChanged } = executeInitOnTree(tree, options, context?.logger);
    if (packageJsonChanged && !options.skipInstall) {
      tryScheduleAngularInstallTask(context);
    }
    return tree;
  };
}

/**
 * Direct filesystem helper to migrate an Nx monorepo on disk (`nx.json`, `angular.json`, and
 * all discovered `project.json` files).
 */
async function migrateNxWorkspaceOnDisk(workspaceRoot, options = {}) {
  const absRoot = path.resolve(workspaceRoot);
  const diskTree = {
    root: absRoot,
    exists(rel) {
      return fs.existsSync(path.join(absRoot, rel.replace(/^\/+/, '')));
    },
    read(rel) {
      return fs.readFileSync(path.join(absRoot, rel.replace(/^\/+/, '')));
    },
    write(rel, content) {
      if (!options.dryRun) {
        fs.writeFileSync(path.join(absRoot, rel.replace(/^\/+/, '')), content, 'utf8');
      }
    },
    children(relDir) {
      const target = path.join(absRoot, relDir);
      if (!fs.existsSync(target) || !fs.statSync(target).isDirectory()) return [];
      return fs.readdirSync(target);
    },
    isFile(rel) {
      const target = path.join(absRoot, rel);
      return fs.existsSync(target) && fs.statSync(target).isFile();
    },
  };

  const { updates } = executeInitOnTree(diskTree, options, options.logger);
  return { updates };
}

module.exports = initGenerator;
module.exports.default = initGenerator;
module.exports.initGenerator = initGenerator;
module.exports.NX_EXECUTOR_MIGRATIONS = NX_EXECUTOR_MIGRATIONS;
module.exports.migrateProjectJsonText = migrateProjectJsonText;
module.exports.migrateNxJsonText = migrateNxJsonText;
module.exports.migratePackageJsonForHappyDom = migratePackageJsonForHappyDom;
module.exports.migratePackageJsonForNx = migratePackageJsonForHappyDom;
module.exports.migrateNxWorkspaceOnDisk = migrateNxWorkspaceOnDisk;
