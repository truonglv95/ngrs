import type { ViteDevServer } from 'vite';
import type {
  BudgetEntry,
  NormalizedApplicationOptions,
  NormalizedDevServerOptions,
} from './workspace.mjs';

export * from './workspace.mjs';

export declare const BuilderSymbol: unique symbol;
export declare const BuilderVersionSymbol: unique symbol;

export interface BuilderOutput {
  success: boolean;
  error?: string;
  [key: string]: unknown;
}

export interface ApplicationBuildOutput extends BuilderOutput {
  outputPath: string;
  browserOutputPath: string;
  stats?: {
    chunks: Array<{ files: string[]; names: string[]; initial: boolean }>;
    assets: Array<{ name: string; size: number; componentStyle?: boolean }>;
    initialTotalBytes: number;
  };
  budgetResults?: BudgetCalculatorResult[];
}

export interface DevServerBuilderOutput extends BuilderOutput {
  port: number;
  baseUrl: string;
  server?: ViteDevServer;
  close?: () => Promise<void>;
}

export interface BudgetCalculatorResult {
  severity: 'warning' | 'error';
  label?: string;
  message: string;
}

export declare function createBuilder<OptT = Record<string, any>, OutT = BuilderOutput>(
  handlerFn: (options: OptT, context: any) => AsyncIterable<OutT> | Promise<OutT> | OutT,
): any;

export declare function createConsoleLogger(verbose?: boolean): Record<string, any>;
export declare function createWorkspaceBuilderContext(options: {
  workspaceRoot: string;
  workspace: Record<string, any>;
  target?: { project: string; target: string; configuration?: string };
  builderName?: string;
  logger?: Record<string, any>;
}): any;

export declare function formatSize(bytes: number): string;
export declare function calculateBytes(
  input: string,
  baseline?: string,
  factor?: 1 | -1,
): number;
export declare function checkBudgets(
  budgets: BudgetEntry[],
  stats: {
    chunks?: Array<{ files?: string[]; names?: string[]; initial?: boolean }>;
    assets?: Array<{ name: string; size: number; componentStyle?: boolean }>;
  },
): BudgetCalculatorResult[];

export declare function transformIndexHtmlContent(params: {
  html: string;
  baseHref?: string;
  deployUrl?: string;
  crossOrigin?: 'none' | 'anonymous' | 'use-credentials';
  sri?: boolean;
  styles?: Array<{ href: string; content?: string }>;
  scripts?: Array<{ src: string; isModule?: boolean; defer?: boolean; content?: string }>;
}): string;

export declare function loadProxyConfiguration(
  workspaceRoot: string,
  proxyConfig?: string,
): Promise<Record<string, object> | undefined>;

export declare function normalizeProxyConfiguration(
  rawProxy: Record<string, object> | object[],
): Record<string, object>;

export declare function makeUrlRegExpFromGlob(globPattern: string): string;

export declare function executeApplicationBuild(
  appOptions: NormalizedApplicationOptions,
  logger?: Record<string, any>,
  extensions?: Record<string, any>,
): Promise<ApplicationBuildOutput>;

export declare function buildApplication(
  options?: Record<string, any>,
  context?: any,
  extensions?: Record<string, any>,
): AsyncGenerator<ApplicationBuildOutput>;

export declare function startDevServer(
  serveOptions: NormalizedDevServerOptions,
  appOptions: NormalizedApplicationOptions,
  logger?: Record<string, any>,
  extensions?: Record<string, any>,
): Promise<{ server: ViteDevServer; port: number; baseUrl: string }>;

export declare function executeDevServerBuilder(
  options?: Record<string, any>,
  context?: any,
  extensions?: Record<string, any>,
): AsyncGenerator<DevServerBuilderOutput>;

export declare function serveApplication(
  options?: Record<string, any>,
  context?: any,
  extensions?: Record<string, any>,
): AsyncGenerator<DevServerBuilderOutput>;

export declare function executeExtractI18nBuilder(
  options: Record<string, any>,
  context: any,
): Promise<{ success: boolean; outputFiles: string[] }>;

export declare const applicationBuilder: any;
export declare const devServerBuilder: any;
export declare const extractI18nBuilder: any;
export declare const unitTestBuilder: any;
export declare function executeUnitTestBuilder(
  options?: Record<string, any>,
  context?: any,
): AsyncGenerator<BuilderOutput>;

export declare const BUILDER_MIGRATIONS: Readonly<Record<string, string>>;
export declare function migrateWorkspaceJsoncText(
  rawText: string,
  options?: { project?: string },
): {
  updatedText: string;
  changed: boolean;
  updates: Array<{ project: string; target: string; from: string; to: string }>;
  alreadyConfiguredCount: number;
};
export declare function ngAdd(options?: { project?: string }): (tree: any, context?: any) => any;
export declare function initWorkspaceWithNgrsBuild(options?: {
  workspaceRoot?: string;
  project?: string;
  dryRun?: boolean;
  logger?: Record<string, any>;
}): Promise<{
  workspaceFile: string;
  updatedText: string;
  changed: boolean;
  updates: Array<{ project: string; target: string; from: string; to: string }>;
  alreadyConfiguredCount: number;
}>;
