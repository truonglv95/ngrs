export interface SharedConfig {
  singleton?: boolean;
  strictVersion?: boolean;
  requiredVersion?: string;
  transient?: boolean;
  includeSecondaries?: boolean;
}

export interface SharedMappingsOptions {
  paths?: string[];
  tsconfig?: string;
  singleton?: boolean;
  strictVersion?: boolean;
}

export interface NativeFederationConfig {
  name?: string;
  exposes?: Record<string, string>;
  shared?: Record<string, SharedConfig> | (SharedConfig & { __ngrsShareAll: true });
  sharedMappings?: boolean | string[] | SharedMappingsOptions;
  skip?: Array<string | RegExp | ((pkg: string) => boolean)>;
  features?: {
    ignoreUnusedDeps?: boolean;
  };
}

export declare const DEFAULT_SKIP_LIST: string[];
export declare function shareAll(config?: SharedConfig): SharedConfig & { __ngrsShareAll: true };
export declare function share(record?: Record<string, SharedConfig>): Record<string, SharedConfig>;
export declare function discoverSecondaryEntryPoints(
  pkgName: string,
  pkgJsonOrDir: Record<string, unknown> | string,
  skipList?: Array<string | RegExp | ((pkg: string) => boolean)>,
): string[];
export declare function discoverTsconfigSharedMappings(
  workspaceRoot: string,
  options?: {
    tsconfigPath?: string;
    sharedMappings?: boolean | string[] | SharedMappingsOptions;
    skipList?: Array<string | RegExp | ((pkg: string) => boolean)>;
  },
): Record<string, Record<string, unknown>>;
export declare function withNativeFederation(
  config?: NativeFederationConfig,
): Required<
  Pick<NativeFederationConfig, 'name' | 'exposes' | 'shared' | 'sharedMappings' | 'skip' | 'features'>
>;
export declare function loadFederationConfig(
  workspaceRoot: string,
  projectRoot?: string,
  configPath?: string,
): Promise<{ config: ReturnType<typeof withNativeFederation>; configPath: string | null }>;
