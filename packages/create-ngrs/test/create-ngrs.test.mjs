import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { detectPackageManager, scaffoldNgrsApp } from '../src/index.mjs';

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const CLI_BIN = path.resolve(__dirname, '..', 'bin', 'create-ngrs.mjs');

test('create-ngrs scaffolds zoneless Angular 21 + @ngrs/build workspace and supports --ssr --bun', async (t) => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'create-ngrs-test-'));
  t.after(() => fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));

  assert.equal(detectPackageManager('bun/1.2.5 npm/?'), 'bun');
  assert.equal(detectPackageManager('pnpm/10.0.0'), 'pnpm');
  assert.equal(detectPackageManager(''), 'npm');

  const res = await scaffoldNgrsApp({
    name: 'Acme Portal',
    cwd: tmpDir,
    ssr: true,
    bun: true,
    skipInstall: true,
    skipGit: true,
  });

  assert.equal(res.projectName, 'acme-portal');
  const pkg = JSON.parse(await fs.readFile(path.join(res.targetDir, 'package.json'), 'utf8'));
  assert.equal(pkg.name, 'acme-portal');
  assert.ok(pkg.devDependencies['@ngrs/build']);
  assert.ok(pkg.devDependencies['@ngrs/bun']);
  assert.ok(pkg.dependencies['@angular/ssr']);
  assert.equal('zone.js' in pkg.dependencies, false);

  const ngJson = JSON.parse(await fs.readFile(path.join(res.targetDir, 'angular.json'), 'utf8'));
  assert.equal(ngJson.projects['acme-portal'].architect.build.builder, '@ngrs/build:application');
  assert.equal(ngJson.projects['acme-portal'].architect.build.options.bundler, 'bun');

  const { stdout } = await execFileAsync(
    process.execPath,
    [CLI_BIN, 'dry-app', '--dry-run', '--skip-install', '--skip-git'],
    { cwd: tmpDir },
  );
  assert.match(stdout, /WOULD CREATE dry-app[\\/]angular\.json/);
});
