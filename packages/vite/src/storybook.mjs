import fs from 'node:fs';
import path from 'node:path';
import { angular } from './index.mjs';

/**
 * Returns a Vite 8 plugin array configured for Storybook Angular stories powered by `@ngrs/compiler`
 * (Rust AOT + Rust Ivy Linker + native Sass).
 */
export function storybookAngular(options = {}) {
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const tsconfigCandidates = [
    options.tsconfig && path.resolve(workspaceRoot, options.tsconfig),
    path.join(workspaceRoot, '.storybook', 'tsconfig.json'),
    path.join(workspaceRoot, 'tsconfig.app.json'),
    path.join(workspaceRoot, 'tsconfig.json'),
  ].filter(Boolean);
  const tsconfig = tsconfigCandidates.find((p) => fs.existsSync(p)) || tsconfigCandidates[0];

  return angular({
    tsconfig,
    workspaceRoot,
    hmr: options.hmr ?? true,
    jit: options.jit ?? false,
    inlineStyleLanguage: options.inlineStyleLanguage ?? 'scss',
    stylePreprocessorOptions: options.stylePreprocessorOptions,
    enableCssVarNamespacing: options.enableCssVarNamespacing,
  });
}

/**
 * Storybook `viteFinal` helper that wires `@ngrs/vite` (Rust Angular compiler + Ivy Linker + Sass)
 * into a Storybook Vite configuration for 10-15x faster story builds and sub-100ms HMR.
 *
 * @example
 * // .storybook/main.ts
 * import { withNgrsStorybook } from '@ngrs/vite/storybook';
 * export default {
 *   viteFinal: (config) => withNgrsStorybook(config, { tsconfig: '.storybook/tsconfig.json' }),
 * };
 */
export function withNgrsStorybook(viteConfig = {}, options = {}) {
  const existingPlugins = Array.isArray(viteConfig.plugins) ? viteConfig.plugins : [];
  const existingExclude = Array.isArray(viteConfig.optimizeDeps?.exclude)
    ? viteConfig.optimizeDeps.exclude
    : [];

  return {
    ...viteConfig,
    plugins: [...storybookAngular(options), ...existingPlugins],
    resolve: {
      ...(viteConfig.resolve || {}),
      mainFields: viteConfig.resolve?.mainFields || [
        'fesm2022',
        'es2022',
        'es2020',
        'module',
        'browser',
        'main',
      ],
    },
    optimizeDeps: {
      ...(viteConfig.optimizeDeps || {}),
      exclude: [
        ...new Set([
          ...existingExclude,
          '@ngrs/compiler',
          '@ngrs/vite',
          '@ngrs/build',
          '@ngrs/nx',
          '@ngrs/module-federation',
        ]),
      ],
    },
  };
}

export default withNgrsStorybook;
