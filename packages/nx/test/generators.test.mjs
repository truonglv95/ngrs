import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  applicationGenerator,
  createNodesV2,
  hostGenerator,
  libraryGenerator,
  remoteGenerator,
} from '../src/index.mjs';

function createMemoryTree(initialFiles = {}) {
  const files = new Map(
    Object.entries(initialFiles).map(([k, v]) => [k.replace(/^\/+/, ''), Buffer.from(v, 'utf8')]),
  );
  return {
    root: '/virtual-ws',
    exists(rel) {
      return files.has(rel.replace(/^\/+/, ''));
    },
    read(rel) {
      return files.get(rel.replace(/^\/+/, '')) || null;
    },
    write(rel, content) {
      files.set(
        rel.replace(/^\/+/, ''),
        Buffer.isBuffer(content) ? content : Buffer.from(String(content), 'utf8'),
      );
    },
    readString(rel) {
      const b = this.read(rel);
      return b ? b.toString('utf8') : null;
    },
  };
}

test('@ngrs/nx generators scaffold application, library, MFE host, and auto-wired remotes', async () => {
  const tree = createMemoryTree({
    'package.json': JSON.stringify({ name: '@acme/source', version: '0.0.0' }, null, 2),
    'tsconfig.base.json': JSON.stringify({ compilerOptions: { paths: {} } }, null, 2),
  });

  await applicationGenerator(tree, { name: 'portal', ssr: true });
  assert.equal(tree.exists('apps/portal/project.json'), true);
  assert.equal(tree.exists('apps/portal/src/server.ts'), true);
  const portalProj = JSON.parse(tree.readString('apps/portal/project.json'));
  assert.equal(portalProj.targets.build.executor, '@ngrs/nx:application');
  assert.equal(portalProj.targets.lint.executor, '@ngrs/lint:lint');

  await libraryGenerator(tree, { name: 'design-system', buildable: true });
  assert.equal(tree.exists('libs/design-system/ng-package.json'), true);
  const tsBase = JSON.parse(tree.readString('tsconfig.base.json'));
  assert.deepEqual(tsBase.compilerOptions.paths['@acme/design-system'], [
    'libs/design-system/src/index.ts',
  ]);

  await hostGenerator(tree, { name: 'shell', port: 4200, remotes: ['shop'] });
  await remoteGenerator(tree, { name: 'checkout', host: 'shell', port: 4205 });

  const manifest = JSON.parse(tree.readString('apps/shell/public/federation.manifest.json'));
  assert.equal(manifest.shop, 'http://localhost:4201/remoteEntry.json');
  assert.equal(manifest.checkout, 'http://localhost:4205/remoteEntry.json');

  const hostRoutes = tree.readString('apps/shell/src/app/app.routes.ts');
  assert.equal(hostRoutes.includes("loadRemoteModule('shop', './Routes')"), true);
  assert.equal(hostRoutes.includes("loadRemoteModule('checkout', './Routes')"), true);
});

test('createNodesV2 infers cache: true for @ngrs/lint:lint targets', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-nx-lint-nodes-'));
  try {
    await fs.mkdir(path.join(tmpDir, 'apps/web'), { recursive: true });
    await fs.writeFile(
      path.join(tmpDir, 'apps/web/project.json'),
      JSON.stringify({
        name: 'web',
        targets: {
          lint: { executor: '@ngrs/lint:lint' },
        },
      }),
      'utf8',
    );
    const [, handler] = createNodesV2;
    const res = await handler(['apps/web/project.json'], {}, { workspaceRoot: tmpDir });
    assert.equal(res[0][1].projects['apps/web'].targets.lint.cache, true);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
