import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

async function loadRolldown() {
  try {
    return await import('rolldown');
  } catch {}
  for (const base of [process.env.GITHUB_WORKSPACE, path.resolve(process.cwd(), '..', '..')].filter(Boolean)) {
    try {
      const req = createRequire(path.join(base, 'package.json'));
      return await import(pathToFileURL(req.resolve('rolldown')).href);
    } catch {}
  }
  throw new Error('Could not resolve rolldown');
}

const { rolldown } = await loadRolldown();

const bundle = await rolldown({
  input: './src/extension.mjs',
  platform: 'node',
  // Only `vscode` may remain external so `vsce package --no-dependencies` runs 100% standalone!
  external: ['vscode'],
});

await bundle.write({
  file: './dist/extension.cjs',
  format: 'cjs',
  minify: true,
});

await bundle.close();
console.log('Built editors/vscode/dist/extension.cjs');
