#!/usr/bin/env node

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { detectHostPlatformTarget, PLATFORM_TARGETS } from './platform-targets.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const NAPI_DIR = path.join(REPO_ROOT, 'napi');
const NPM_PLATFORMS_DIR = path.join(REPO_ROOT, 'npm');

function parseArgs(argv) {
  let release = false;
  let patchOnly = false;
  let crossCompile = false;
  let targetTriple = null;
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--release' || a === '-r') {
      release = true;
    } else if (a === '--patch-only') {
      patchOnly = true;
    } else if (a === '--cross-compile' || a === '-x') {
      crossCompile = true;
    } else if (a === '--target' && argv[i + 1]) {
      targetTriple = argv[++i];
    } else if (a.startsWith('--target=')) {
      targetTriple = a.slice('--target='.length);
    }
  }
  return { release, patchOnly, crossCompile, targetTriple };
}

function resolveNapiCliBin() {
  const req = createRequire(path.join(REPO_ROOT, 'package.json'));
  const pkgPath = req.resolve('@napi-rs/cli/package.json');
  const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
  const binRel = typeof pkg.bin === 'string' ? pkg.bin : pkg.bin?.napi;
  return path.resolve(path.dirname(pkgPath), binRel);
}

function patchGeneratedIndexJs(indexJsPath) {
  let code = fs.readFileSync(indexJsPath, 'utf8');

  for (const t of PLATFORM_TARGETS) {
    const defaultNapiPkg = `@ngrs/compiler-${t.napiAbi}`;
    // 1. Rewrite both `@ngrs/compiler-<abi>` and `@ngrs/compiler-<abi>/package.json` -> `@ngrs/<npmDir>`
    code = code.replaceAll(`${defaultNapiPkg}/package.json`, `${t.pkgName}/package.json`);
    code = code.replaceAll(`'${defaultNapiPkg}'`, `'${t.pkgName}'`);
    code = code.replaceAll(`"${defaultNapiPkg}"`, `"${t.pkgName}"`);

    // 2. Allow monorepo `../npm/<npmDir>/<nodeFile>` resolution during local development
    //    while keeping `napi/` completely free of `.node` binaries.
    const singleReturn = `return require('./${t.nodeFile}')`;
    const dualReturn = `try { return require('./${t.nodeFile}') } catch { return require('../npm/${t.npmDir}/${t.nodeFile}') }`;
    if (code.includes(singleReturn) && !code.includes(`../npm/${t.npmDir}/${t.nodeFile}`)) {
      code = code.replace(singleReturn, dualReturn);
    }
  }

  fs.writeFileSync(indexJsPath, code, 'utf8');
}

function main() {
  const { release, patchOnly, crossCompile, targetTriple } = parseArgs(process.argv.slice(2));
  const indexJsPath = path.join(NAPI_DIR, 'index.js');

  if (patchOnly) {
    patchGeneratedIndexJs(indexJsPath);
    console.log('[build-napi] Patched napi/index.js package mappings.');
    return;
  }

  const napiBin = resolveNapiCliBin();

  const cliArgs = [
    napiBin,
    'build',
    '--platform',
    '--manifest-path',
    path.join(NAPI_DIR, 'Cargo.toml'),
    '--package-json-path',
    path.join(NAPI_DIR, 'package.json'),
    '--js',
    'index.js',
    '--dts',
    'index.d.ts',
    '-o',
    NAPI_DIR,
    ...(release ? ['--release'] : []),
    ...(crossCompile ? ['--cross-compile'] : []),
    ...(targetTriple ? ['--target', targetTriple] : []),
  ];

  const childEnv = { ...process.env };
  if (
    process.platform === 'darwin' &&
    !childEnv.SDKROOT &&
    !childEnv.CMAKE_OSX_SYSROOT &&
    (!targetTriple || targetTriple.includes('apple-darwin'))
  ) {
    try {
      const sdkPath = execFileSync('xcrun', ['--sdk', 'macosx', '--show-sdk-path'], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      }).trim();
      if (sdkPath && fs.existsSync(sdkPath)) {
        childEnv.SDKROOT = sdkPath;
        childEnv.CMAKE_OSX_SYSROOT = sdkPath;
      }
    } catch {
      // Ignore if xcrun is unavailable
    }
  }

  console.log(
    `[build-napi] Running @napi-rs/cli (${release ? 'release' : 'debug'}${targetTriple ? `, target=${targetTriple}` : ''})...`,
  );
  execFileSync(process.execPath, cliArgs, {
    cwd: REPO_ROOT,
    env: childEnv,
    stdio: 'inherit',
  });

  // Remove legacy handwritten `napi/ngrs.node` if present
  const legacyNode = path.join(NAPI_DIR, 'ngrs.node');
  if (fs.existsSync(legacyNode)) {
    fs.unlinkSync(legacyNode);
  }

  // Patch generated `napi/index.js` to use `@ngrs/<esbuild-target>` package names
  patchGeneratedIndexJs(indexJsPath);

  // Move emitted `napi/ngrs.<abi>.node` into `npm/<npmDir>/ngrs.<abi>.node` so `napi/` remains clean!
  const matchedTarget = targetTriple
    ? PLATFORM_TARGETS.find((t) => t.rustTriple === targetTriple)
    : detectHostPlatformTarget();

  if (matchedTarget) {
    const emittedInNapi = path.join(NAPI_DIR, matchedTarget.nodeFile);
    if (fs.existsSync(emittedInNapi)) {
      const destDir = path.join(NPM_PLATFORMS_DIR, matchedTarget.npmDir);
      fs.mkdirSync(destDir, { recursive: true });
      const destNode = path.join(destDir, matchedTarget.nodeFile);
      if (fs.existsSync(destNode)) {
        fs.unlinkSync(destNode);
      }
      fs.copyFileSync(emittedInNapi, destNode);
      fs.unlinkSync(emittedInNapi);
      console.log(
        `[build-napi] Staged ${matchedTarget.pkgName} -> npm/${matchedTarget.npmDir}/${matchedTarget.nodeFile}`,
      );
    }
  }
}

main();
