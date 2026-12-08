#!/usr/bin/env node

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const VSCODE_EXT_DIR = path.join(REPO_ROOT, 'editors', 'vscode');
const NPM_PLATFORMS_DIR = path.join(REPO_ROOT, 'npm');

export const VSIX_PLATFORM_MAP = [
  { npmDir: 'darwin-arm64', vsceTarget: 'darwin-arm64', nodeFile: 'ngrs.darwin-arm64.node' },
  { npmDir: 'darwin-x64', vsceTarget: 'darwin-x64', nodeFile: 'ngrs.darwin-x64.node' },
  { npmDir: 'linux-x64-gnu', vsceTarget: 'linux-x64', nodeFile: 'ngrs.linux-x64-gnu.node' },
  { npmDir: 'linux-arm64-gnu', vsceTarget: 'linux-arm64', nodeFile: 'ngrs.linux-arm64-gnu.node' },
  { npmDir: 'linux-x64-musl', vsceTarget: 'alpine-x64', nodeFile: 'ngrs.linux-x64-musl.node' },
  { npmDir: 'linux-arm64-musl', vsceTarget: 'alpine-arm64', nodeFile: 'ngrs.linux-arm64-musl.node' },
  { npmDir: 'win32-x64', vsceTarget: 'win32-x64', nodeFile: 'ngrs.win32-x64.node' },
  { npmDir: 'win32-arm64', vsceTarget: 'win32-arm64', nodeFile: 'ngrs.win32-arm64.node' },
];

export function generateBundledVsixServerEntry(nodeFileName) {
  return `'use strict';
const path = require('node:path');
const binding = require(path.join(__dirname, ${JSON.stringify(nodeFileName)}));
const args = process.argv.slice(2);
if (args.includes('--version') || args.includes('-v')) {
  process.stdout.write(String(typeof binding.version === 'function' ? binding.version() : '0.3.25') + '\\n');
  process.exit(0);
}
if (typeof binding.runLspStdio !== 'function') {
  process.stderr.write('ngrs-lsp error: bundled native addon does not expose runLspStdio()\\n');
  process.exit(1);
}
process.exit(binding.runLspStdio());
`;
}

function parseCliArgs(argv) {
  let outDir = path.join(VSCODE_EXT_DIR, 'out');
  let stageOnly = false;
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--out-dir' && argv[i + 1]) {
      outDir = path.resolve(argv[++i]);
    } else if (a.startsWith('--out-dir=')) {
      outDir = path.resolve(a.slice('--out-dir='.length));
    } else if (a === '--stage-only') {
      stageOnly = true;
    }
  }
  return { outDir, stageOnly };
}

function runVscePackage(stageDir, extraArgs) {
  const npxCmd = process.platform === 'win32' ? 'npx.cmd' : 'npx';
  execFileSync(
    npxCmd,
    ['--yes', '@vscode/vsce', 'package', '--no-dependencies', '--allow-missing-repository', ...extraArgs],
    { cwd: stageDir, stdio: 'inherit' },
  );
}

function main() {
  const { outDir, stageOnly } = parseCliArgs(process.argv.slice(2));
  fs.mkdirSync(outDir, { recursive: true });

  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ngrs-vsix-stage-'));
  try {
    const baseStage = path.join(tmpRoot, 'base');
    fs.cpSync(VSCODE_EXT_DIR, baseStage, {
      recursive: true,
      filter: (src) => !src.includes(`${path.sep}out`) && !src.endsWith('.vsix'),
    });

    if (!fs.existsSync(path.join(baseStage, 'node_modules', 'vscode-languageclient'))) {
      const npmCmd = process.platform === 'win32' ? 'npm.cmd' : 'npm';
      execFileSync(npmCmd, ['install', '--no-package-lock', '--no-audit', '--no-fund'], {
        cwd: baseStage,
        stdio: 'inherit',
      });
    }

    execFileSync(process.execPath, ['build.mjs'], {
      cwd: baseStage,
      stdio: 'inherit',
      env: { ...process.env, GITHUB_WORKSPACE: REPO_ROOT },
    });

    // Copy built dist/extension.cjs back to workspace so local inspection / cleanroom checks find it
    fs.mkdirSync(path.join(VSCODE_EXT_DIR, 'dist'), { recursive: true });
    fs.copyFileSync(
      path.join(baseStage, 'dist', 'extension.cjs'),
      path.join(VSCODE_EXT_DIR, 'dist', 'extension.cjs'),
    );

    if (stageOnly) {
      return;
    }

    // 1. Universal fallback `.vsix`
    const universalOut = path.join(outDir, 'ngrs-angular-vscode.vsix');
    runVscePackage(baseStage, ['-o', universalOut]);
    console.log(`[package-vsix] Packaged universal VSIX -> ${universalOut}`);

    // 2. Zero-install platform-specific `.vsix` packages for every staged `.node` binary!
    for (const target of VSIX_PLATFORM_MAP) {
      const srcAddon = path.join(NPM_PLATFORMS_DIR, target.npmDir, target.nodeFile);
      if (!fs.existsSync(srcAddon)) {
        continue;
      }
      const targetStage = path.join(tmpRoot, `target-${target.vsceTarget}`);
      fs.cpSync(baseStage, targetStage, {
        recursive: true,
        filter: (src) => !src.includes(`${path.sep}node_modules`),
      });
      const serverDir = path.join(targetStage, 'server');
      fs.mkdirSync(serverDir, { recursive: true });
      fs.copyFileSync(srcAddon, path.join(serverDir, target.nodeFile));
      fs.writeFileSync(
        path.join(serverDir, 'ngrs-lsp.cjs'),
        generateBundledVsixServerEntry(target.nodeFile),
        'utf8',
      );

      const targetVsixOut = path.join(outDir, `ngrs-angular-vscode-${target.vsceTarget}.vsix`);
      runVscePackage(targetStage, ['--target', target.vsceTarget, '-o', targetVsixOut]);
      console.log(`[package-vsix] Packaged zero-install ${target.vsceTarget} VSIX -> ${targetVsixOut}`);
    }
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
