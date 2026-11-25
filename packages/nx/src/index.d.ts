export declare const createNodesV2: readonly [
  string,
  (
    configFiles: readonly string[],
    options: Record<string, unknown> | undefined,
    context: { workspaceRoot?: string },
  ) => Promise<Array<[string, Record<string, unknown>]>>,
];

export declare const createNodes: readonly [
  string,
  (
    configFile: string,
    options: Record<string, unknown> | undefined,
    context: { workspaceRoot?: string },
  ) => Promise<Record<string, unknown>>,
];

export declare const NX_EXECUTOR_MIGRATIONS: Readonly<Record<string, string>>;

export declare function applicationExecutor(
  options?: Record<string, any>,
  context?: any,
  extensions?: Record<string, any>,
): AsyncGenerator<any>;

export declare function devServerExecutor(
  options?: Record<string, any>,
  context?: any,
  extensions?: Record<string, any>,
): AsyncGenerator<any>;

export declare function unitTestExecutor(
  options?: Record<string, any>,
  context?: any,
): AsyncGenerator<any>;

export declare function extractI18nExecutor(
  options?: Record<string, any>,
  context?: any,
): Promise<{ success: boolean; outputFiles: string[] }>;

export declare function packageExecutor(
  options?: Record<string, any>,
  context?: any,
): Promise<{ success: boolean; outputPath?: string; error?: string }>;

export declare function initGenerator(treeOrOptions?: any, maybeOptions?: any): any;

export declare function migrateNxWorkspaceOnDisk(
  workspaceRoot: string,
  options?: { project?: string; addPlugin?: boolean; dryRun?: boolean; logger?: any },
): Promise<{ updates: Array<Record<string, string>> }>;
