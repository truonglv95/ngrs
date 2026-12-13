#!/usr/bin/env node

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { PLATFORM_TARGETS } from './platform-targets.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');

const newVersion = process.argv[2];
if (!newVersion || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(newVersion)) {
  console.error('Usage: node scripts/sync-version.mjs <semver> (e.g. 0.1.0 or 0.2.0-beta.1)');
  process.exit(1);
}

function updateJsonVersion(absFile) {
  const pkg = JSON.parse(fs.readFileSync(absFile, 'utf8'));
  pkg.version = newVersion;

  for (const depSection of ['dependencies', 'optionalDependencies', 'peerDependencies']) {
    if (!pkg[depSection] || typeof pkg[depSection] !== 'object') continue;
    for (const depName of Object.keys(pkg[depSection])) {
      if (depName.startsWith('@ngrs/')) {
        pkg[depSection][depName] = newVersion;
      }
    }
  }

  fs.writeFileSync(absFile, JSON.stringify(pkg, null, 2) + '\n', 'utf8');
  console.log(`Updated ${path.relative(REPO_ROOT, absFile)} -> ${newVersion}`);
}

function updateCargoTomlVersion(absFile) {
  if (!fs.existsSync(absFile)) return;
  const raw = fs.readFileSync(absFile, 'utf8');
  const updated = raw.replace(
    /^(\[package\][\s\S]*?^version\s*=\s*)"[^"]+"/m,
    `$1"${newVersion}"`,
  );
  if (updated !== raw) {
    fs.writeFileSync(absFile, updated, 'utf8');
    console.log(`Updated ${path.relative(REPO_ROOT, absFile)} -> ${newVersion}`);
  }
}

// 1. Root + JS packages + NAPI wrapper
const packageJsonFiles = [
  path.join(REPO_ROOT, 'package.json'),
  path.join(REPO_ROOT, 'napi', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'vite', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'bun', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'build', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'nx', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'module-federation', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'language-server', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'lint', 'package.json'),
  path.join(REPO_ROOT, 'packages', 'create-ngrs', 'package.json'),
  path.join(REPO_ROOT, 'editors', 'vscode', 'package.json'),
  ...PLATFORM_TARGETS.map((t) => path.join(REPO_ROOT, 'npm', t.npmDir, 'package.json')),
];

for (const file of packageJsonFiles) {
  if (fs.existsSync(file)) {
    updateJsonVersion(file);
  }
}

// 2. Update `@ngrs/nx` & `@ngrs/module-federation` generators.json version
for (const genJsonPath of [
  path.join(REPO_ROOT, 'packages', 'nx', 'generators.json'),
  path.join(REPO_ROOT, 'packages', 'module-federation', 'generators.json'),
]) {
  if (fs.existsSync(genJsonPath)) {
    const gen = JSON.parse(fs.readFileSync(genJsonPath, 'utf8'));
    gen.version = newVersion;
    fs.writeFileSync(genJsonPath, JSON.stringify(gen, null, 2) + '\n', 'utf8');
  }
}

// 3. Cargo crates
for (const relCargo of [
  'crates/ngrs_compiler/Cargo.toml',
  'crates/ngrs_ngtsc/Cargo.toml',
  'crates/ngrs_wasm/Cargo.toml',
  'bins/ngrs/Cargo.toml',
  'napi/Cargo.toml',
]) {
  updateCargoTomlVersion(path.join(REPO_ROOT, relCargo));
}

// 3b. Docs generated version constant (if present)
const docsVerPath = path.join(REPO_ROOT, 'docs', 'src', 'app', 'data', 'version.generated.ts');
if (fs.existsSync(docsVerPath)) {
  const rawDocsVer = fs.readFileSync(docsVerPath, 'utf8');
  const nextDocsVer = rawDocsVer.replace(
    /NGRS_VERSION\s*=\s*"[^"]+"/,
    `NGRS_VERSION = "${newVersion}"`,
  );
  if (nextDocsVer !== rawDocsVer) {
    fs.writeFileSync(docsVerPath, nextDocsVer, 'utf8');
    console.log(`Updated docs/src/app/data/version.generated.ts -> ${newVersion}`);
  }
}

// 4. Patch expected version strings inside `napi/index.js` if present
const napiIndexJsPath = path.join(REPO_ROOT, 'napi', 'index.js');
if (fs.existsSync(napiIndexJsPath)) {
  const rawJs = fs.readFileSync(napiIndexJsPath, 'utf8');
  const patchedJs = rawJs
    .replace(/bindingPackageVersion !== '[^']+'/g, `bindingPackageVersion !== '${newVersion}'`)
    .replace(/expected [0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)? but got/g, `expected ${newVersion} but got`);
  if (patchedJs !== rawJs) {
    fs.writeFileSync(napiIndexJsPath, patchedJs, 'utf8');
    console.log(`Updated napi/index.js -> ${newVersion}`);
  }
}

// 5. Keep root `package-lock.json` workspace entries in sync (and platform optionalDependencies
//    unpinned as `{ optional: true }` so `npm ci` works before the new version hits npmjs.org)
const rootLockPath = path.join(REPO_ROOT, 'package-lock.json');
if (fs.existsSync(rootLockPath)) {
  const lock = JSON.parse(fs.readFileSync(rootLockPath, 'utf8'));
  lock.version = newVersion;
  if (lock.packages && typeof lock.packages === 'object') {
    for (const wsKey of [
      '',
      'napi',
      'packages/build',
      'packages/bun',
      'packages/create-ngrs',
      'packages/language-server',
      'packages/lint',
      'packages/module-federation',
      'packages/nx',
      'packages/vite',
    ]) {
      const wsPkgPath = wsKey
        ? path.join(REPO_ROOT, wsKey, 'package.json')
        : path.join(REPO_ROOT, 'package.json');
      if (!fs.existsSync(wsPkgPath)) continue;
      const wsPkg = JSON.parse(fs.readFileSync(wsPkgPath, 'utf8'));
      if (!lock.packages[wsKey]) {
        lock.packages[wsKey] = {
          name: wsPkg.name,
          version: newVersion,
          license: wsPkg.license || 'MIT',
          ...(wsPkg.bin ? { bin: structuredClone(wsPkg.bin) } : {}),
          ...(wsPkg.engines ? { engines: structuredClone(wsPkg.engines) } : {}),
        };
      }
      if (wsKey && !lock.packages[`node_modules/${wsPkg.name}`]) {
        lock.packages[`node_modules/${wsPkg.name}`] = {
          resolved: wsKey,
          link: true,
        };
      }
      const entry = lock.packages[wsKey];
      entry.version = newVersion;
      for (const field of [
        'dependencies',
        'devDependencies',
        'optionalDependencies',
        'peerDependencies',
        'peerDependenciesMeta',
      ]) {
        if (wsPkg[field] !== undefined) {
          entry[field] = structuredClone(wsPkg[field]);
        } else {
          delete entry[field];
        }
      }
    }
    for (const t of PLATFORM_TARGETS) {
      delete lock.packages[`node_modules/${t.pkgName}`];
      lock.packages[`napi/node_modules/${t.pkgName}`] = {
        version: newVersion,
        optional: true,
      };
    }
  }
  fs.writeFileSync(rootLockPath, JSON.stringify(lock, null, 2) + '\n', 'utf8');
  console.log(`Updated package-lock.json -> ${newVersion}`);
}
