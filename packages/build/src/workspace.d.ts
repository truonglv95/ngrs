export interface TargetSpec {
  project: string;
  target: string;
  configuration?: string;
}

export interface AssetPatternObject {
  glob: string;
  input: string;
  output?: string;
  ignore?: string[];
  flatten?: boolean;
  followSymlinks?: boolean;
}

export type AssetPattern = string | AssetPatternObject;

export interface NormalizedAssetPattern extends AssetPatternObject {
  output: string;
}

export interface GlobalEntryObject {
  input: string;
  bundleName?: string;
  inject?: boolean;
}

export type GlobalEntry = string | GlobalEntryObject;

export interface NormalizedGlobalBundle {
  name: string;
  files: string[];
  initial: boolean;
}

export interface FileReplacementEntry {
  replace: string;
  with: string;
  replaceWith?: string;
}

export interface BudgetEntry {
  type: 'all' | 'allScript' | 'any' | 'anyScript' | 'anyComponentStyle' | 'bundle' | 'initial';
  name?: string;
  baseline?: string;
  maximumWarning?: string;
  maximumError?: string;
  minimumWarning?: string;
  minimumError?: string;
  warning?: string;
  error?: string;
}

export interface NormalizedOptimizationOptions {
  scripts: boolean;
  styles: {
    minify: boolean;
    inlineCritical: boolean;
    removeSpecialComments: boolean;
  };
  fonts: {
    inline: boolean;
  };
}

export interface NormalizedSourceMapOptions {
  scripts: boolean;
  styles: boolean;
  hidden: boolean;
  vendor: boolean;
  sourcesContent: boolean;
}

export interface NormalizedOutputOptions {
  base: string;
  browser: string;
  server: string;
  media: string;
  browserDir: string;
  serverDir: string;
  clean: boolean;
}

export interface NormalizedIndexHtmlOptions {
  input: string;
  output: string;
  preloadInitial: boolean;
}

export interface NormalizedApplicationOptions {
  projectName: string;
  workspaceRoot: string;
  projectRoot: string;
  projectSourceRoot: string;
  tsconfigPath: string;
  browserEntry: string;
  serverEntry?: string;
  polyfills: string[];
  outputOptions: NormalizedOutputOptions;
  outputHashing: 'none' | 'all' | 'media' | 'bundles';
  indexHtmlOptions: NormalizedIndexHtmlOptions | null;
  assets: NormalizedAssetPattern[];
  globalStyles: NormalizedGlobalBundle[];
  globalScripts: NormalizedGlobalBundle[];
  inlineStyleLanguage: 'css' | 'less' | 'sass' | 'scss';
  stylePreprocessorOptions: {
    includePaths: string[];
    sass?: Record<string, unknown>;
  };
  fileReplacements: Array<{ replace: string; with: string }>;
  optimization: NormalizedOptimizationOptions;
  sourceMap: NormalizedSourceMapOptions;
  aot: boolean;
  baseHref?: string;
  deployUrl?: string;
  define?: Record<string, string>;
  externalDependencies: string[];
  conditions?: string[];
  budgets: BudgetEntry[];
  namedChunks: boolean;
  subresourceIntegrity: boolean;
  crossOrigin: 'none' | 'anonymous' | 'use-credentials';
  preserveSymlinks: boolean;
  extractLicenses: boolean;
  statsJson: boolean;
  analyze?: boolean | string;
  watch: boolean;
  poll?: number;
  verbose: boolean;
  progress: boolean;
  clearScreen: boolean;
  ssr: boolean | Record<string, unknown>;
}

export interface NormalizedDevServerOptions {
  projectName: string;
  workspaceRoot: string;
  projectRoot: string;
  buildTarget: TargetSpec;
  buildTargetOptions: Record<string, unknown>;
  port: number;
  strictPort: boolean;
  host: string;
  open: boolean;
  ssl: boolean;
  sslKey?: string;
  sslCert?: string;
  proxyConfig?: string;
  hmr: boolean;
  liveReload: boolean;
  headers?: Record<string, string>;
  allowedHosts: string[] | boolean;
  servePath?: string;
  define?: Record<string, string>;
  prebundle: boolean | { include?: string[]; exclude?: string[] };
  bundle?: boolean;
  typeCheck?: boolean | 'async';
  checkers?: number;
  maxMemory?: string;
  fast?: boolean;
  watch: boolean;
  poll?: number;
  verbose: boolean;
}

export declare function isSubDirectory(parentDir: string, candidatePath: string): boolean;
export declare function toPosixPath(p: string): string;
export declare function findWorkspaceFile(startDir?: string): string | null;
export declare function loadWorkspace(startDirOrFile?: string): Promise<{
  workspaceFile: string;
  workspaceRoot: string;
  workspace: Record<string, any>;
}>;
export declare function resolveProjectName(
  workspace: Record<string, any>,
  requestedProject?: string,
): string;
export declare function parseTargetString(
  specifier: string,
  defaultProject?: string,
  defaultTarget?: string,
): TargetSpec;
export declare function resolveTargetOptions(
  workspace: Record<string, any>,
  targetSpec: TargetSpec,
  fallbackConfiguration?: string,
): Record<string, any>;
export declare function normalizeOptimization(
  optimization?: boolean | Record<string, any>,
): NormalizedOptimizationOptions;
export declare function normalizeSourceMaps(
  sourceMap?: boolean | Record<string, any>,
): NormalizedSourceMapOptions;
export declare function normalizeGlobalEntries(
  rawEntries: GlobalEntry[] | undefined,
  defaultName: string,
): NormalizedGlobalBundle[];
export declare function normalizeAssetPatterns(
  assetPatterns: AssetPattern[],
  workspaceRoot: string,
  projectRoot: string,
  projectSourceRoot?: string,
): NormalizedAssetPattern[];
export declare function resolveAssets(
  entries: NormalizedAssetPattern[],
  workspaceRoot: string,
): Promise<Array<{ source: string; destination: string }>>;
export declare function normalizeApplicationOptions(
  rawOptions: Record<string, any>,
  projectMetadata: Record<string, any>,
  workspaceRoot: string,
  projectName: string,
): NormalizedApplicationOptions;
export declare function normalizeDevServerOptions(
  rawServeOptions: Record<string, any>,
  workspace: Record<string, any>,
  projectName: string,
  workspaceRoot: string,
): NormalizedDevServerOptions;
