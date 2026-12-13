#!/usr/bin/env node

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { detectHostPlatformTarget } from './platform-targets.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const IS_WIN = process.platform === 'win32';

function npmPackJson(pkgDir, packDest) {
  const res = spawnSync(
    IS_WIN ? 'npm.cmd' : 'npm',
    ['pack', '--json', '--pack-destination', packDest],
    {
      cwd: pkgDir,
      encoding: 'utf8',
      shell: IS_WIN,
    },
  );
  if (res.status !== 0) {
    throw new Error(`npm pack failed in ${pkgDir}:\n${res.stderr || res.stdout || res.error}`);
  }
  const parsed = JSON.parse(res.stdout);
  const info = Array.isArray(parsed) ? parsed[0] : parsed;
  return {
    ...info,
    tarballPath: path.join(packDest, info.filename),
  };
}

function extractTarball(tarballPath, destDir) {
  fs.mkdirSync(destDir, { recursive: true });
  execFileSync('tar', ['-xzf', path.basename(tarballPath), '--strip-components=1', '-C', destDir], {
    cwd: path.dirname(tarballPath),
  });
}

async function main() {
  const hostTarget = detectHostPlatformTarget();
  assert.ok(hostTarget, `Unsupported host platform: ${process.platform}-${process.arch}`);

  const hostNodePath = path.join(REPO_ROOT, 'npm', hostTarget.npmDir, hostTarget.nodeFile);
  if (!fs.existsSync(hostNodePath)) {
    throw new Error(
      `Missing staged binary "${hostNodePath}". Run "npm run build:napi" before running cleanroom pack verification.`,
    );
  }

  const tmpBase = await mkdtemp(path.join(os.tmpdir(), 'ngrs-cleanroom-'));
  const tarballsDir = path.join(tmpBase, 'tarballs');
  const appDir = path.join(tmpBase, 'app');
  await mkdir(tarballsDir, { recursive: true });
  await mkdir(appDir, { recursive: true });

  try {
    console.log(`[cleanroom] 1. Packing real npm tarballs into ${tarballsDir}...`);
    const packedPlatform = npmPackJson(path.join(REPO_ROOT, 'npm', hostTarget.npmDir), tarballsDir);
    const packedNapi = npmPackJson(path.join(REPO_ROOT, 'napi'), tarballsDir);
    const packedVite = npmPackJson(path.join(REPO_ROOT, 'packages', 'vite'), tarballsDir);
    const packedBuild = npmPackJson(path.join(REPO_ROOT, 'packages', 'build'), tarballsDir);
    const packedNx = npmPackJson(path.join(REPO_ROOT, 'packages', 'nx'), tarballsDir);
    const packedMf = npmPackJson(
      path.join(REPO_ROOT, 'packages', 'module-federation'),
      tarballsDir,
    );
    const packedLsp = npmPackJson(
      path.join(REPO_ROOT, 'packages', 'language-server'),
      tarballsDir,
    );
    const packedLint = npmPackJson(path.join(REPO_ROOT, 'packages', 'lint'), tarballsDir);
    const packedBun = npmPackJson(path.join(REPO_ROOT, 'packages', 'bun'), tarballsDir);
    const packedCreateNgrs = npmPackJson(
      path.join(REPO_ROOT, 'packages', 'create-ngrs'),
      tarballsDir,
    );

    // Verify `@ngrs/compiler` tarball hygiene: tiny JS/DTS wrapper ONLY (zero `.node` binaries!)
    const napiFiles = packedNapi.files.map((f) => f.path);
    console.log(
      `[cleanroom]    @ngrs/compiler tarball: ${packedNapi.size} bytes, files=[${napiFiles.join(', ')}]`,
    );
    assert.equal(
      napiFiles.some((f) => f.endsWith('.node')),
      false,
      '@ngrs/compiler tarball MUST NOT bundle local .node binaries!',
    );
    assert.ok(
      packedNapi.size < 30_000,
      `Expected @ngrs/compiler tarball < 30 kB, got ${packedNapi.size} bytes`,
    );

    // Verify `@ngrs/<host>` platform tarball contains `.node` binary
    const platFiles = packedPlatform.files.map((f) => f.path);
    console.log(
      `[cleanroom]    ${hostTarget.pkgName} tarball: ${(packedPlatform.size / (1024 * 1024)).toFixed(2)} MB, files=[${platFiles.join(', ')}]`,
    );
    assert.equal(
      platFiles.includes(hostTarget.nodeFile),
      true,
      `Expected ${hostTarget.nodeFile} inside ${hostTarget.pkgName}`,
    );

    // Verify zero `test/` files leaked into JS packages
    for (const packed of [
      packedVite,
      packedBun,
      packedBuild,
      packedCreateNgrs,
      packedNx,
      packedMf,
      packedLsp,
      packedLint,
    ]) {
      assert.equal(
        packed.files.some((f) => f.path.startsWith('test/')),
        false,
        `${packed.name} tarball must not include test/ directory`,
      );
    }

    console.log(`[cleanroom] 2. Extracting tarballs into isolated cleanroom ${appDir}...`);
    const nmRoot = path.join(appDir, 'node_modules');
    await mkdir(path.join(nmRoot, '@ngrs'), { recursive: true });

    extractTarball(packedPlatform.tarballPath, path.join(nmRoot, '@ngrs', hostTarget.npmDir));
    extractTarball(packedNapi.tarballPath, path.join(nmRoot, '@ngrs', 'compiler'));
    extractTarball(packedVite.tarballPath, path.join(nmRoot, '@ngrs', 'vite'));
    extractTarball(packedBuild.tarballPath, path.join(nmRoot, '@ngrs', 'build'));
    extractTarball(packedNx.tarballPath, path.join(nmRoot, '@ngrs', 'nx'));
    extractTarball(packedMf.tarballPath, path.join(nmRoot, '@ngrs', 'module-federation'));
    extractTarball(packedLsp.tarballPath, path.join(nmRoot, '@ngrs', 'language-server'));
    extractTarball(packedLint.tarballPath, path.join(nmRoot, '@ngrs', 'lint'));
    extractTarball(packedBun.tarballPath, path.join(nmRoot, '@ngrs', 'bun'));

    const extractedBuildPkg = JSON.parse(
      await readFile(path.join(nmRoot, '@ngrs', 'build', 'package.json'), 'utf8'),
    );
    assert.deepEqual(extractedBuildPkg.bin, {
      ngrs: 'bin/ngrs.mjs',
      'ngrs-build': 'bin/ngrs-build.mjs',
    });

    // Link third-party runtime dependencies (`vite`, `rolldown`, `beasties`, `lightningcss*`, `jsonc-parser`, `picomatch`, `mrmime`, `happy-dom`, etc.)
    // from root node_modules so the cleanroom verification runs 100% offline & fast!
    const rootNmEntries = fs.readdirSync(path.join(REPO_ROOT, 'node_modules'));
    for (const entryName of rootNmEntries) {
      if (entryName.startsWith('.') || entryName === '@ngrs' || entryName === '@angular') {
        continue;
      }
      const srcDep = path.join(REPO_ROOT, 'node_modules', entryName);
      const destDep = path.join(nmRoot, entryName);
      if (fs.existsSync(srcDep) && !fs.existsSync(destDep)) {
        await mkdir(path.dirname(destDep), { recursive: true });
        await symlink(srcDep, destDep, IS_WIN ? 'junction' : 'dir');
      }
    }

    // Minimal `@angular/core` in cleanroom app
    await mkdir(path.join(nmRoot, '@angular', 'core'), { recursive: true });
    await writeFile(
      path.join(nmRoot, '@angular', 'core', 'package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        main: './index.mjs',
        module: './index.mjs',
        types: './index.d.ts',
      }),
    );
    await writeFile(
      path.join(nmRoot, '@angular', 'core', 'index.d.ts'),
      `export interface Component { selector?: string; standalone?: boolean; template?: string; }
export declare function Component(m: Component): ClassDecorator;
export declare function ɵɵdefineComponent(d: any): any;
export declare function ɵɵdefineFactory(d: any): any;
`,
    );
    await writeFile(
      path.join(nmRoot, '@angular', 'core', 'index.mjs'),
      `export function Component() { return (c) => c; }
export function ɵɵdefineComponent(d) { globalThis.__ng = d; return d; }
export function ɵɵdefineFactory(d) { return d.factory; }
export function ɵɵdomElementStart(...a) { globalThis.__ng = a; return ɵɵdomElementStart; }
export function ɵɵdomElementEnd(...a) { globalThis.__ng = a; return ɵɵdomElementEnd; }
export function ɵɵtext(...a) { globalThis.__ng = a; }
export function ɵsetClassMetadata(...a) { globalThis.__ng = a; }
export function ɵsetClassDebugInfo(...a) { globalThis.__ng = a; }
`,
    );

    await mkdir(path.join(appDir, 'src'), { recursive: true });
    await writeFile(
      path.join(appDir, 'package.json'),
      JSON.stringify({ name: 'cleanroom-app', devDependencies: { jsdom: '^28.0.0' } }, null, 2),
    );
    await writeFile(
      path.join(appDir, 'angular.json'),
      JSON.stringify(
        {
          version: 1,
          projects: {
            'cleanroom-app': {
              projectType: 'application',
              root: '',
              sourceRoot: 'src',
              architect: {
                build: {
                  builder: '@angular/build:application',
                  options: {
                    outputPath: 'dist/cleanroom-app',
                    index: 'src/index.html',
                    browser: 'src/main.ts',
                    tsConfig: 'tsconfig.app.json',
                  },
                },
              },
            },
          },
        },
        null,
        2,
      ),
    );
    await writeFile(
      path.join(appDir, 'tsconfig.app.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
        files: ['src/main.ts'],
      }),
    );
    await writeFile(
      path.join(appDir, 'src', 'index.html'),
      `<!doctype html><html><head><base href="/"></head><body><app-root></app-root></body></html>\n`,
    );
    await writeFile(
      path.join(appDir, 'src', 'main.ts'),
      `import { Component } from '@angular/core';
@Component({ selector: 'app-root', standalone: true, template: '<h1>Cleanroom Tarball OK</h1>' })
export class AppComponent {}
console.log(AppComponent);
`,
    );

    const ngrsBin = path.join(nmRoot, '@ngrs', 'build', 'bin', 'ngrs.mjs');

    console.log(`[cleanroom] 3. Running 'ngrs init' from unpacked @ngrs/build tarball...`);
    const initOut = execFileSync(process.execPath, [ngrsBin, 'init'], {
      cwd: appDir,
      encoding: 'utf8',
    });
    assert.match(initOut, /@ngrs\/build:application/);

    console.log(`[cleanroom] 4. Running 'ngrs build' from unpacked @ngrs/* tarballs...`);
    const buildOut = execFileSync(process.execPath, [ngrsBin, 'build', '--no-progress'], {
      cwd: appDir,
      encoding: 'utf8',
    });
    assert.match(buildOut, /Application bundle generation complete/);

    const emittedMain = await readFile(
      path.join(appDir, 'dist', 'cleanroom-app', 'browser', 'main.js'),
      'utf8',
    );
    assert.match(emittedMain, /Cleanroom Tarball OK/);

    console.log(`[cleanroom] 5. Running 'ngrs link' from unpacked @ngrs/build + @ngrs/compiler...`);
    const partialJsPath = path.join(appDir, 'partial-lib.mjs');
    await writeFile(
      partialJsPath,
      `import * as i0 from '@angular/core';
export class DemoDir {}
DemoDir.ɵdir = i0.ɵɵngDeclareDirective({ minVersion: '14.0.0', version: '21.0.0', type: DemoDir, isStandalone: true, selector: '[demoDir]', ngImport: i0 });
`,
    );
    execFileSync(process.execPath, [ngrsBin, 'link', partialJsPath], { cwd: appDir });
    const linkedCode = await readFile(partialJsPath, 'utf8');
    assert.match(linkedCode, /ɵɵdefineDirective/);
    assert.doesNotMatch(linkedCode, /ɵɵngDeclareDirective/);

    console.log(`[cleanroom] 6. Verifying unpacked @ngrs/lint, @ngrs/language-server, @ngrs/bun, @ngrs/vite/testing & VS Code bundle...`);
    const ngrsLintBin = path.join(nmRoot, '@ngrs', 'lint', 'bin', 'ngrs-lint.mjs');
    const lintSarifOut = execFileSync(
      process.execPath,
      [ngrsLintBin, '-p', 'tsconfig.app.json', '--format', 'sarif', '--max-warnings', '999'],
      { cwd: appDir, encoding: 'utf8' },
    );
    const sarifJson = JSON.parse(lintSarifOut);
    assert.equal(sarifJson.version, '2.1.0');
    assert.equal(sarifJson.runs[0].tool.driver.name, '@ngrs/lint');

    const ngrsLspBin = path.join(nmRoot, '@ngrs', 'language-server', 'bin', 'ngrs-lsp.mjs');
    const lspVersionOut = execFileSync(process.execPath, [ngrsLspBin, '--version'], {
      cwd: appDir,
      encoding: 'utf8',
    });
    assert.match(lspVersionOut.trim(), /^\d+\.\d+\.\d+/);

    execFileSync(
      process.execPath,
      [
        '-e',
        `import('@ngrs/bun').then(async (bunMod) => {
          if (typeof bunMod.buildAngularWithBun !== 'function') throw new Error('missing buildAngularWithBun');
          const bunDev = await import('@ngrs/bun/dev-server');
          if (typeof bunDev.serveAngularWithBun !== 'function') throw new Error('missing serveAngularWithBun');
          const mfMod = await import('@ngrs/module-federation/builders/dev-server');
          if (typeof mfMod.serveFederation !== 'function') throw new Error('missing serveFederation');
          const viteTesting = await import('@ngrs/vite/testing');
          if (typeof viteTesting.shallowComponent !== 'function') throw new Error('missing shallowComponent');
        });`,
      ],
      { cwd: appDir, encoding: 'utf8' },
    );

    const vscodeBuildMjs = await readFile(
      path.join(REPO_ROOT, 'editors', 'vscode', 'build.mjs'),
      'utf8',
    );
    assert.match(vscodeBuildMjs, /external:\s*\[\s*['"]vscode['"]\s*\]/);

    const vscodeDistPath = path.join(REPO_ROOT, 'editors', 'vscode', 'dist', 'extension.cjs');
    if (fs.existsSync(vscodeDistPath)) {
      const vscodeBundle = await readFile(vscodeDistPath, 'utf8');
      assert.equal(
        vscodeBundle.includes('vscode-languageclient/node'),
        false,
        'editors/vscode/dist/extension.cjs must bundle vscode-languageclient/node inline (only vscode may remain external)!',
      );
    }

    console.log(`[cleanroom] SUCCESS! All packed @ngrs/* tarballs work 100% standalone!`);
  } finally {
    await rm(tmpBase, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
