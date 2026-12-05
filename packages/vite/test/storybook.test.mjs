import assert from 'node:assert/strict';
import test from 'node:test';
import { withNgrsStorybook } from '@ngrs/vite/storybook';

test('@ngrs/vite/storybook: withNgrsStorybook configures angular() plugins, fesm2022 mainFields & optimizeDeps exclusions', () => {
  const existingPlugin = { name: 'storybook-custom' };
  const merged = withNgrsStorybook(
    {
      plugins: [existingPlugin],
      optimizeDeps: { exclude: ['my-custom-dep'] },
    },
    { inlineStyleLanguage: 'scss' },
  );

  assert.ok(Array.isArray(merged.plugins));
  assert.ok(merged.plugins.length >= 2, 'should prepend @ngrs/vite angular() plugins');
  assert.equal(merged.plugins[merged.plugins.length - 1], existingPlugin);
  assert.ok(merged.resolve.mainFields.includes('fesm2022'));
  assert.ok(merged.optimizeDeps.exclude.includes('@ngrs/compiler'));
  assert.ok(merged.optimizeDeps.exclude.includes('@ngrs/module-federation'));
  assert.ok(merged.optimizeDeps.exclude.includes('my-custom-dep'));
});
