import type { Plugin } from 'vite';
import type { AngularVitePluginOptions } from './index.js';

export interface AngularTestingPluginOptions extends AngularVitePluginOptions {
  /**
   * Project root directory relative to `workspaceRoot` (defaults to `'.'`).
   */
  projectRoot?: string;
  /**
   * Polyfills to load before Angular TestBed initialization (e.g. `['zone.js']`).
   * Automatically appends `'zone.js/testing'` when `'zone.js'` is included.
   */
  polyfills?: string[];
  /**
   * Additional Vitest setup files to run after Angular TestBed initialization.
   */
  setupFiles?: string[];
  /**
   * Optional file default-exporting an array of global Angular `Provider`s for `TestBed`.
   */
  providersFile?: string;
  /**
   * Automatically initialize Angular `TestBed` (`BrowserTestingModule` + `platformBrowserTesting()`).
   * Defaults to `true`.
   */
  initTestBed?: boolean;
  /**
   * Destroy Angular test fixtures after each test (`teardown.destroyAfterEach`). Defaults to `true`.
   */
  teardown?: boolean;
  /**
   * Vitest test environment (`'happy-dom' | 'node'`). Defaults to `'happy-dom'`.
   */
  environment?: 'happy-dom' | 'node' | (string & {});
  /**
   * Isolate each test file in its own environment (`false` by default to match `@angular/build:unit-test`).
   */
  isolate?: boolean;
  /**
   * Vitest worker pool (`'threads' | 'forks' | 'vmThreads' | 'vmForks'`). Defaults to `'threads'`.
   */
  pool?: string;
  /**
   * Maximum number of Vitest workers. Auto-scaled to discovered spec count when omitted.
   */
  maxWorkers?: number | string;
  /**
   * Configured Playwright browser names when running Vitest Browser Mode.
   */
  browsers?: string[];
  /**
   * Hint for adaptive worker pool sizing when spec discovery already ran.
   */
  discoveredSpecCount?: number;
  /**
   * Skip loading and compiling component styles in unit-test mode for maximum test speed.
   */
  stripStyles?: boolean;
  /**
   * Test include globs.
   */
  include?: string[];
  /**
   * Test exclude globs.
   */
  exclude?: string[];
}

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
export declare function installTurboCompilerFacade(options?: {
  resolveFrom?: string;
  searchDirs?: string[];
}): unknown;
export declare function installTurboTestBed(options?: {
  ngCore?: unknown;
  coreTesting?: unknown;
}): void;
export declare function resolveVitestScratchCacheDir(workspaceRoot: string, subPath?: string): string;

export declare const VIRTUAL_INIT_COMPILER_FILE: string;
export declare const VIRTUAL_INIT_TESTBED_FILE: string;
export declare function angularTesting(options?: AngularTestingPluginOptions): Plugin[];
export default angularTesting;
