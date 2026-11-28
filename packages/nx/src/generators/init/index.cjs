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
  '@angular/build:dev-server': '@ngrs/nx:dev-server',
  '@angular-devkit/build-angular:dev-server': '@ngrs/nx:dev-server',
  // Extract-i18n
  '@nx/angular:extract-i18n': '@ngrs/nx:extract-i18n',
  '@angular/build:extract-i18n': '@ngrs/nx:extract-i18n',
  '@angular-devkit/build-angular:extract-i18n': '@ngrs/nx:extract-i18n',
  // Unit-test (Vitest)
  '@nx/angular:unit-test': '@ngrs/nx:unit-test',
  '@angular/build:unit-test': '@ngrs/nx:unit-test',
  // Buildable/Publishable Angular libraries
  '@nx/angular:package': '@ngrs/nx:package',
  '@nx/angular:ng-packagr-lite': '@ngrs/nx:package',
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

function migrateProjectJsonText(rawText, defaultProjectName, requestedProject) {
  const parsed = parse(rawText, [], { allowTrailingComma: true });
  if (!parsed || typeof parsed !== 'object') {
    return { updatedText: rawText, changed: false, updates: [] };
  }

  const projectName = parsed.name || defaultProjectName;
  if (requestedProject && projectName !== requestedProject) {
    return { updatedText: rawText, changed: false, updates: [] };
  }

  // Detect whether this Nx project is an Angular project (either via angular tags/executors or tsconfig)
  let updatedText = rawText;
  const updates = [];

  for (const sectionKey of ['targets', 'architect']) {
    const targetsObj = parsed[sectionKey];
    if (!targetsObj || typeof targetsObj !== 'object') continue;

    const hasAngularSibling = Object.values(targetsObj).some((t) => {
      const ex = t && (t.executor || t.builder);
      return (
        typeof ex === 'string' &&
        (ex.startsWith('@nx/angular:') ||
          ex.startsWith('@angular/') ||
          ex.startsWith('@angular-devkit/') ||
          ex.startsWith('@ngrs/'))
      );
    });

    for (const [targetName, targetDef] of Object.entries(targetsObj)) {
      if (!targetDef || typeof targetDef !== 'object') continue;
      const propKey = 'executor' in targetDef ? 'executor' : 'builder' in targetDef ? 'builder' : null;
      if (!propKey) continue;
      const current = targetDef[propKey];
      if (typeof current !== 'string' || current.startsWith('@ngrs/')) continue;

      let nextExecutor = NX_EXECUTOR_MIGRATIONS[current];
      if (!nextExecutor && current === '@nx/vite:test' && hasAngularSibling) {
        nextExecutor = '@ngrs/nx:unit-test';
      }
      if (!nextExecutor) continue;

      const edits = modify(updatedText, [sectionKey, targetName, propKey], nextExecutor, {
        formattingOptions: { tabSize: 2, insertSpaces: true },
      });
      updatedText = applyEdits(updatedText, edits);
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

const HAPPY_DOM_VERSION = '^20.0.0';
const ownPkg = require('../../../package.json');
const NGRS_NX_VERSION = `^${ownPkg.version}`;

function migratePackageJsonForHappyDom(rawPkgText) {
  const pkg = parse(rawPkgText, [], { allowTrailingComma: true });
  if (!pkg || typeof pkg !== 'object') {
    return { updatedText: rawPkgText, changed: false, updates: [] };
  }

  let updatedText = rawPkgText;
  const updates = [];

  for (const section of ['devDependencies', 'dependencies']) {
    if (pkg[section] && typeof pkg[section] === 'object') {
      for (const legacyPkg of ['jsdom', '@types/jsdom']) {
        if (legacyPkg in pkg[section]) {
          const edits = modify(updatedText, [section, legacyPkg], undefined, {
            formattingOptions: { tabSize: 2, insertSpaces: true },
          });
          updatedText = applyEdits(updatedText, edits);
          updates.push({ packageJson: 'remove', dependency: legacyPkg });
        }
      }
    }
  }

  const hasNgrsNx =
    (pkg.devDependencies && '@ngrs/nx' in pkg.devDependencies) ||
    (pkg.dependencies && '@ngrs/nx' in pkg.dependencies);

  if (!hasNgrsNx) {
    const edits = modify(updatedText, ['devDependencies', '@ngrs/nx'], NGRS_NX_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
    updates.push({ packageJson: 'add', dependency: '@ngrs/nx', version: NGRS_NX_VERSION });
  }

  const hasHappyDom =
    (pkg.devDependencies && 'happy-dom' in pkg.devDependencies) ||
    (pkg.dependencies && 'happy-dom' in pkg.dependencies);

  if (!hasHappyDom) {
    const edits = modify(updatedText, ['devDependencies', 'happy-dom'], HAPPY_DOM_VERSION, {
      formattingOptions: { tabSize: 2, insertSpaces: true },
    });
    updatedText = applyEdits(updatedText, edits);
    updates.push({ packageJson: 'add', dependency: 'happy-dom', version: HAPPY_DOM_VERSION });
  }

  return {
    updatedText,
    changed: updatedText !== rawPkgText,
    updates,
  };
}

function executeInitOnTree(tree, options = {}, logger) {
  const allUpdates = [];

  // 0. Update root `package.json` (`happy-dom` in devDependencies, prune legacy `jsdom`)
  const pkgFile = readTreeFile(tree, 'package.json');
  if (pkgFile) {
    const pkgRes = migratePackageJsonForHappyDom(pkgFile.text);
    if (pkgRes.changed) {
      writeTreeFile(tree, pkgFile.key, pkgRes.updatedText);
      allUpdates.push(...pkgRes.updates);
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
    const defaultName = path.posix.basename(path.posix.dirname(projPath.replace(/^\/+/, '')));
    const res = migrateProjectJsonText(fileEntry.text, defaultName, options.project);
    if (res.changed) {
      writeTreeFile(tree, fileEntry.key, res.updatedText);
      allUpdates.push(...res.updates);
      for (const u of res.updates) {
        logger?.info?.(`Configured ${u.project}:${u.target} (${u.from} -> ${u.to})`);
      }
    }
  }

  return allUpdates;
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
    executeInitOnTree(tree, options, console);
    return async () => {};
  }

  // Mode 2: Angular Schematics `(options) => (tree, context)`
  const options = firstArg || {};
  return (tree, context) => {
    executeInitOnTree(tree, options, context?.logger);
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

  const updates = executeInitOnTree(diskTree, options, options.logger);
  return { updates };
}

module.exports = initGenerator;
module.exports.default = initGenerator;
module.exports.initGenerator = initGenerator;
module.exports.NX_EXECUTOR_MIGRATIONS = NX_EXECUTOR_MIGRATIONS;
module.exports.migrateProjectJsonText = migrateProjectJsonText;
module.exports.migrateNxJsonText = migrateNxJsonText;
module.exports.migrateNxWorkspaceOnDisk = migrateNxWorkspaceOnDisk;
