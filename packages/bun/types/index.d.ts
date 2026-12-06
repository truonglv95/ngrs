export interface AngularBunPluginOptions {
  tsconfig?: string;
  workspaceRoot?: string;
  program?: unknown;
  fileReplacements?: Array<{ replace: string; with: string }>;
  styleIncludePaths?: string[];
  optimizeForBundling?: boolean;
  jit?: boolean;
  sourceMap?: boolean;
}

export interface BuildAngularWithBunOptions {
  workspaceRoot?: string;
  tsconfig?: string;
  entrypoints?: string[];
  outdir?: string;
  minify?: boolean;
  splitting?: boolean;
  sourcemap?: boolean;
  outputHashing?: boolean;
  typeCheck?: boolean;
  target?: 'browser' | 'bun' | 'node';
  external?: string[];
  define?: Record<string, string>;
  fileReplacements?: Array<{ replace: string; with: string }>;
  styleIncludePaths?: string[];
  plugins?: unknown[];
}

export interface TsconfigPathMappingEntry {
  prefix: string;
  suffix: string;
  wildcard: boolean;
  targets: Array<{
    prefix: string;
    suffix: string;
    wildcard: boolean;
  }>;
}

export declare function loadTsconfigPathMappings(tsconfigPath: string): TsconfigPathMappingEntry[];
export declare function resolveTsconfigPathAlias(
  specifier: string,
  mappings: TsconfigPathMappingEntry[],
): string | null;
export declare function resolveTsconfigUseDefineForClassFields(
  tsconfigPath?: string | null,
  workspaceRoot?: string,
): boolean | undefined;

export declare function linkAngularPackageFile(
  filePath: string,
  rawCode: string,
  options?: { cacheDir?: string; optimizeForBundling?: boolean },
): Promise<string>;
export declare function angularBunPlugin(options?: AngularBunPluginOptions): unknown;
export declare function angularLinkerBunPlugin(options?: {
  workspaceRoot?: string;
  cacheDir?: string;
  optimizeForBundling?: boolean;
}): unknown;
export { ServeAngularWithBunOptions, serveAngularWithBun } from './dev-server.js';
export declare function buildAngularWithBun(options?: BuildAngularWithBunOptions): Promise<{
  success: boolean;
  outputs: unknown[];
  logs: unknown[];
  diagnostics: unknown[];
  outdir: string;
  durationMs: number;
}>;
