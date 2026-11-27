import type { NapiDiagnostic, NapiFileReplacement } from '@ngrs/compiler';
import type { Plugin } from 'vite';

export interface AngularStylePreprocessorOptions {
  includePaths?: string[];
  sass?: Record<string, unknown>;
}

export interface CollectedComponentStyle {
  file: string;
  css: string;
  size: number;
}

export interface AngularLinkerOptions {
  sourceMapping?: boolean;
  linkerJitMode?: boolean;
  unknownDeclarationVersionHandling?: 'ignore' | 'warn' | 'error';
  optimizeForBundling?: boolean;
}

export interface AngularVitePluginOptions {
  /**
   * Path to `tsconfig.app.json` or `tsconfig.json` (defaults to `tsconfig.app.json` if present,
   * otherwise `tsconfig.json`).
   */
  tsconfig?: string;
  /**
   * Workspace root directory used to resolve relative paths.
   */
  workspaceRoot?: string;
  /**
   * File replacements (`angular.json` `fileReplacements` array).
   */
  fileReplacements?: NapiFileReplacement[];
  /**
   * Enable Angular Hot Module Replacement (defaults to `true` in `serve`, `false` in `build`).
   */
  hmr?: boolean;
  /**
   * Emit source maps from Angular & Ivy linker compilation.
   */
  sourceMap?: boolean;
  /**
   * Angular compilation mode (`'full' | 'partial' | 'experimental-local'`). Defaults to `'full'`.
   */
  compilationMode?: 'full' | 'partial' | 'experimental-local';
  /**
   * Stylesheet language for inline styles (`'css' | 'scss' | 'sass' | 'less'`).
   */
  inlineStyleLanguage?: 'css' | 'scss' | 'sass' | 'less';
  /**
   * Options forwarded to Sass/SCSS preprocessors (`includePaths`, `sass`).
   */
  stylePreprocessorOptions?: AngularStylePreprocessorOptions;
  /**
   * Enable JIT mode for the Angular Ivy linker.
   */
  jit?: boolean;
  /**
   * Handling strategy for unknown partial declaration versions in `node_modules`.
   */
  unknownDeclarationVersionHandling?: 'ignore' | 'warn' | 'error';
  /**
   * Override automatic Vite 8 Rolldown detection (`'rolldownVersion' in vite`) for `optimizeDeps`.
   */
  useRolldown?: boolean;
  /**
   * Do not fail `vite build` on Angular/TypeScript diagnostic errors.
   */
  ignoreDiagnostics?: boolean;
  /**
   * Optional observer callback receiving compiler diagnostics after each build/rebuild.
   */
  onDiagnostics?: (diagnostics: NapiDiagnostic[]) => void;
  /**
   * Optional observer callback receiving component stylesheet byte sizes (used for budget checks).
   */
  onComponentStylesCollected?: (styles: CollectedComponentStyle[]) => void;
  /**
   * Emit `.d.ts` declaration files in `NapiProjectCompiler` (defaults to `false` for bundler builds).
   */
  emitDts?: boolean;
  /**
   * Overlap Angular template type-checking on a background Rust OS thread concurrently with
   * Rolldown bundling during one-shot `vite build` (defaults to `true`).
   */
  deferTypecheck?: boolean;
  /**
   * Enable pure-class IIFE wrapping + metadata elision on linked `node_modules` packages during
   * production builds so Rolldown tree-shakes unused framework classes.
   */
  optimizeForBundling?: boolean;
  /**
   * Override `supportTestBed` (`ɵsetClassMetadata` emission) during production builds.
   */
  supportTestBed?: boolean;
  /**
   * Override `supportJitMode` during production builds.
   */
  supportJitMode?: boolean;
  /**
   * Enable Vitest / Angular TestBed compilation mode (`tsconfig.spec.json` + `supportTestBed: true`).
   */
  test?: boolean;
}

export declare const isRolldownVite: boolean;

export declare function formatDiagnostics(
  diagnostics: NapiDiagnostic[],
  rootDir?: string,
): {
  warnings: string[];
  errors: string[];
  firstError?: NapiDiagnostic;
};

export declare function createRolldownLinkerPlugin(options?: AngularLinkerOptions): {
  name: string;
  transform(code: string, id: string): { code: string; map: unknown } | null;
};

export declare function createEsbuildLinkerPlugin(options?: AngularLinkerOptions): {
  name: string;
  setup(build: unknown): void;
};

export declare function angularCompilerPlugin(options?: AngularVitePluginOptions): Plugin;
export declare function angularLinkerPlugin(options?: AngularVitePluginOptions): Plugin;
export declare function angular(options?: AngularVitePluginOptions): Plugin[];
export default angular;
