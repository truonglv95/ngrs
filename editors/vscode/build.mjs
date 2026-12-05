import { rolldown } from 'rolldown';

const bundle = await rolldown({
  input: './src/extension.mjs',
  platform: 'node',
  external: ['vscode', 'vscode-languageclient/node'],
});

await bundle.write({
  file: './dist/extension.cjs',
  format: 'cjs',
  minify: true,
});

await bundle.close();
console.log('Built editors/vscode/dist/extension.cjs');
