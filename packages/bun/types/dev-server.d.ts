export interface ServeAngularWithBunOptions {
  workspaceRoot?: string;
  projectRoot?: string;
  tsconfig?: string;
  browser?: string;
  index?: string | false | { input: string; output?: string };
  polyfills?: string[] | string;
  styles?: Array<string | { input: string; bundleName?: string; inject?: boolean }>;
  scripts?: Array<string | { input: string; bundleName?: string; inject?: boolean }>;
  assets?: Array<string | { glob?: string; input: string; output?: string }>;
  ssr?: boolean;
  serverEntry?: string;
  styleIncludePaths?: string[];
  fileReplacements?: Array<{ replace: string; with?: string; replaceWith?: string }>;
  externalDependencies?: string[];
  externalAliasMap?: Map<string, string>;
  define?: Record<string, string>;
  headers?: Record<string, string>;
  port?: number;
  host?: string;
  ssl?: boolean;
  sslKey?: string;
  sslCert?: string;
  servePath?: string;
  baseHref?: string;
  hmr?: boolean;
  liveReload?: boolean;
  watch?: boolean;
  sourceMap?: boolean;
  typeCheck?: boolean | 'async';
  fast?: boolean;
  checkers?: number;
  maxMemory?: string;
  proxyEntries?: Array<{
    target: string;
    matches: (pathname: string) => boolean;
    rewrite?: (pathAndSearch: string) => string;
  }>;
  ssrRenderHtml?: (reqUrl: string, baseHtml: string) => Promise<string>;
  customFetch?: (req: Request, pathname: string, url: URL) => Promise<Response | null | undefined> | Response | null | undefined;
  transformIndexHtml?: (html: string, pathname: string) => Promise<string> | string;
  onWatchUpdate?: (event: {
    success: boolean;
    kind?: 'hmr' | 'full-reload';
    diagnostics?: unknown[];
    errors?: string[];
  }) => void;
}

export declare function serveAngularWithBun(options?: ServeAngularWithBunOptions): Promise<{
  success: boolean;
  port: number;
  hostname: string;
  baseUrl: string;
  durationMs: number;
  diagnostics: unknown[];
  errors: string[];
  triggerFileUpdate: (files: string | string[]) => Promise<void>;
  server: {
    port: number;
    close: () => Promise<void>;
    stop: () => void;
    raw: unknown;
  };
  close: () => Promise<void>;
}>;
