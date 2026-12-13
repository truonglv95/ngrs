import {
  discoverLocalLinkedPackages,
  prepareBundlerTsconfig,
  stripJsoncForTsconfig,
} from './bundler-tsconfig.mjs';
import { angularCompilerPlugin } from './compiler-plugin.mjs';
import { formatDiagnostics, formatEsbuildDiagnostics } from './diagnostics.mjs';
import {
  getComponentStructuralSignature,
  isInlineComponentHmrCompatible,
} from './hmr-utils.mjs';
import {
  angularLinkerPlugin,
  createEsbuildLinkerPlugin,
  createRolldownLinkerPlugin,
  isRolldownVite,
} from './linker-plugin.mjs';

export {
  angularCompilerPlugin,
  angularLinkerPlugin,
  createEsbuildLinkerPlugin,
  createRolldownLinkerPlugin,
  discoverLocalLinkedPackages,
  formatDiagnostics,
  formatEsbuildDiagnostics,
  getComponentStructuralSignature,
  isInlineComponentHmrCompatible,
  isRolldownVite,
  prepareBundlerTsconfig,
  stripJsoncForTsconfig,
};

/**
 * Returns the `@ngrs/vite` Vite plugin array (`[ngrs:angular-compiler, ngrs:ivy-linker]`).
 *
 * @param {import('./index.js').AngularVitePluginOptions} [options]
 * @returns {import('vite').Plugin[]}
 */
export function angular(options = {}) {
  const linkerOpts =
    options.linkerSourceMap !== undefined
      ? { ...options, sourceMap: options.linkerSourceMap }
      : options;
  return [angularCompilerPlugin(options), angularLinkerPlugin(linkerOpts)];
}

export default angular;
