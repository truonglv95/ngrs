export declare function createBunSsrFetchHandler(options: {
  browserDistDir: string;
  serverEntryPath: string;
  indexHtmlFile?: string;
  immutableCacheMaxAge?: number;
}): Promise<(req: Request) => Promise<Response>>;

export declare function serveAngularSsrWithBun(options?: {
  distDir?: string;
  browserDistDir?: string;
  serverEntryPath?: string;
  indexHtmlFile?: string;
  port?: number;
  hostname?: string;
}): Promise<unknown>;
