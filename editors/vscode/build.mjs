import { rolldown } from 'rolldown';

const bundle = await rolldown({
  input: './src/extension.mjs',
  platform: 'node',
  // Bundle `vscode-languageclient/node` directly into `dist/extension.cjs` so the `.vsix`
  // built with `vsce package --no-dependencies` runs standalone with zero missing runtime deps!
  external: ['vscode'],
});

await bundle.write({
  file: './dist/extension.cjs',
  format: 'cjs',
  minify: true,
});

await bundle.close();
console.log('Built editors/vscode/dist/extension.cjs');
