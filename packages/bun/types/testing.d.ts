export interface ShallowComponentOptions {
  keep?: unknown[];
  remove?: unknown[];
  replace?: Array<[unknown, unknown]>;
  add?: unknown[];
  stripDirectives?: boolean;
  stripPipes?: boolean;
}

export declare function shallowComponent<T>(
  componentType: new (...args: any[]) => T,
  options?: ShallowComponentOptions,
): new (...args: any[]) => T;

export declare function installTurboCompilerFacade(options?: { resolveFrom?: string }): unknown;
export declare function installTurboTestBed(options?: {
  ngCore?: unknown;
  coreTesting?: unknown;
}): void;

export declare function registerAngularBunTestPlugin(options?: {
  workspaceRoot?: string;
  tsconfig?: string;
  aot?: boolean;
  styleIncludePaths?: string[];
}): void;

export declare function setupAngularBunTestEnv(options?: {
  workspaceRoot?: string;
  zoneless?: boolean;
  injectGlobals?: boolean;
  providersFile?: string;
  teardown?: boolean;
}): Promise<void>;
