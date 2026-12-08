import type { FileReplacement, NgrsDiagnostic } from '@ngrs/compiler';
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
  enableCssVarNamespacing?: boolean;
  cacheDir?: string;
}

export interface DevServerRebuildInfo {
  file: string;
  kind: 'resource' | 'style' | 'ts' | 'tsconfig';
}

export interface DevServerUpdateEvent {
  kind: 'component-update' | 'style-update' | 'reload' | 'error';
  file: string;
  durationMs?: number;
  hasErrors?: boolean;
  diagnostics?: NgrsDiagnostic[];
  message?: string;
  isStylesheetResource?: boolean;
  alsoUpdatedGlobalStyles?: boolean;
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
  fileReplacements?: FileReplacement[];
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
   * Skip loading and compiling component styles in unit-test mode for maximum test speed.
   */
  stripStyles?: boolean;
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
  onDiagnostics?: (diagnostics: NgrsDiagnostic[]) => void;
  /**
   * Optional observer callback receiving component stylesheet byte sizes (used for budget checks).
   */
  onComponentStylesCollected?: (styles: CollectedComponentStyle[]) => void;
  /**
   * Optional wrapper invoked around genuine watch-mode rebuilds (e.g. to render an interactive
   * `Changes detected. Rebuilding...` terminal spinner before logging the rebuild result).
   */
  wrapDevServerRebuild?: <T>(info: DevServerRebuildInfo, action: () => Promise<T>) => Promise<T>;
  /**
   * Optional async preparation hook invoked inside `wrapDevServerRebuild` right before the
   * spinner clears (e.g. to compute incremental chunk diffs or recompile global stylesheets).
   */
  prepareDevServerUpdate?: (event: DevServerUpdateEvent) => unknown | Promise<unknown>;
  /**
   * Optional observer callback invoked after `wrapDevServerRebuild` completes to log rebuild
   * output and coordinate client notifications.
   */
  onDevServerUpdate?: (event: DevServerUpdateEvent, prepared?: unknown) => void | Promise<void>;
  /**
   * When `true`, `@ngrs/build:dev-server` coordinates browser `full-reload` WebSocket events
   * directly so `handleHotUpdate` suppresses duplicate or no-op reloads.
   */
  devServerControlsReload?: boolean;
  /**
   * Emit `.d.ts` declaration files in `NgrsProgram` (defaults to `false` for bundler builds).
   */
  emitDts?: boolean;
  /**
   * Overlap Angular template type-checking on a background Rust OS thread concurrently with
   * Rolldown bundling (defaults to `true` for builds; opt-in for dev-server).
   */
  deferTypecheck?: boolean;
  /**
   * Run TypeScript semantic & Angular template type-checking (defaults to `true`).
   * Set to `false` (or `NG_BUILD_TYPE_CHECK=0` / `NGRS_TYPECHECK=0`) in dev-server to skip
   * `.ngtypecheck.ts` generation and full semantic checking for maximum speed and lowest RAM.
   */
  typeCheck?: boolean;
  /**
   * Emit source maps for third-party `node_modules` packages linked by `ngrs:ivy-linker`
   * (defaults to `false` in dev-server to match `@angular/build` `sourceMap.vendor: false`).
   */
  vendorSourceMap?: boolean;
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
   * Enable or disable Angular 22+ `%NS%` CSS custom property namespacing (auto-detected from the
   * installed `@angular/platform-browser` version; `false` on Angular `<= 21`).
   */
  enableCssVarNamespacing?: boolean;
  /**
   * Enable Vitest / Angular TestBed compilation mode (`tsconfig.spec.json` + `supportTestBed: true`).
   */
  test?: boolean;
}

export declare const isRolldownVite: boolean;

export declare function formatDiagnostics(
  diagnostics: NgrsDiagnostic[],
  rootDir?: string,
): {
  warnings: string[];
  errors: string[];
  firstError?: NgrsDiagnostic;
};

export declare function formatEsbuildDiagnostics(
  diagnostics: NgrsDiagnostic[],
  options?: { rootDir?: string; colors?: boolean },
): {
  warnings: string[];
  errors: string[];
  firstError?: NgrsDiagnostic;
};

export declare function createRolldownLinkerPlugin(options?: AngularLinkerOptions): {
  name: string;
  transform(code: string, id: string): { code: string; map: unknown } | null;
};

export declare function createEsbuildLinkerPlugin(options?: AngularLinkerOptions): {
  name: string;
  setup(build: unknown): void;
};

export declare function discoverLocalLinkedPackages(searchDirs?: string[]): {
  allowDirs: string[];
  jsPackageNames: string[];
  jsRealDirs: string[];
  missingNodeModulesAliases: Array<{ pkgName: string; targetDir: string }>;
};

export declare function angularCompilerPlugin(options?: AngularVitePluginOptions): Plugin;
export declare function angularLinkerPlugin(options?: AngularVitePluginOptions): Plugin;
export declare function prepareBundlerTsconfig(
  tsconfigFile: string | undefined | null,
): string | undefined;
export declare function getComponentStructuralSignature(jsCode: string): string | null;
export declare function isInlineComponentHmrCompatible(
  prevJs: string,
  nextJs: string,
  prevIds: string[],
  nextIds: string[],
): boolean;
export declare function angular(options?: AngularVitePluginOptions): Plugin[];
export default angular;
