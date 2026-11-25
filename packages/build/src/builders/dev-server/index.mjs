import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { angular } from '@ngrs/vite';
import { lookup as lookupMimeType } from 'mrmime';
import { createServer } from 'vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { transformIndexHtmlContent } from '../../index-html.mjs';
import { loadProxyConfiguration } from '../../proxy.mjs';
import {
  loadWorkspace,
  normalizeApplicationOptions,
  normalizeDevServerOptions,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';
import { resolvePolyfillImportSpecifier } from '../application/index.mjs';

const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
const RESOLVED_POLYFILLS_ID = '\0ngrs:dev-polyfills.js';
const RESOLVED_ENTRY_ID = '\0ngrs:dev-entry.js';

function pathnameWithoutBasePath(rawUrl, basePath) {
  const parsed = new URL(rawUrl, 'http://localhost');
  const pathname = decodeURIComponent(parsed.pathname);
  if (basePath && basePath !== '/' && pathname.startsWith(basePath)) {
    return '/' + pathname.slice(basePath.length).replace(/^\/+/, '');
  }
  return pathname;
}

function lookupMime(filePathOrUrl) {
  const clean = filePathOrUrl.split('?')[0];
  const ext = path.extname(clean).toLowerCase();
  if (ext === '.ico') {
    return 'image/x-icon';
  }
  return (ext && lookupMimeType(ext)) || undefined;
}

function weakEtag(buf) {
  const hash = createHash('sha1').update(buf).digest('hex').slice(0, 16);
  return `W/"${buf.byteLength}-${hash}"`;
}

function createDevServerPlugin(serveOptions, appOptions, extensions = {}) {
  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport +
    polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') +
    '\n';
  const entryCode =
    polyfillCode +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  /** @type {Map<string, string>} urlPathname -> sourceAbsPath */
  let assetRouteMap = new Map();

  async function refreshAssetRoutes() {
    const entries = await resolveAssets(appOptions.assets, appOptions.workspaceRoot);
    const map = new Map();
    for (const item of entries) {
      const route = '/' + toPosixPath(item.destination).replace(/^\/+/, '');
      map.set(route, item.source);
    }
    assetRouteMap = map;
  }

  return {
    name: 'ngrs:dev-server-host',
    enforce: 'pre',

    async buildStart() {
      await refreshAssetRoutes();
    },

    resolveId(source) {
      if (source === VIRTUAL_POLYFILLS_ID) {
        return RESOLVED_POLYFILLS_ID;
      }
      if (source === VIRTUAL_ENTRY_ID) {
        return RESOLVED_ENTRY_ID;
      }
      return null;
    },

    load(id) {
      if (id === RESOLVED_POLYFILLS_ID) {
        return polyfillCode;
      }
      if (id === RESOLVED_ENTRY_ID) {
        return entryCode;
      }
      return null;
    },

    configureServer(server) {
      // 1. Custom HTTP response headers middleware (`serveOptions.headers`)
      if (serveOptions.headers && Object.keys(serveOptions.headers).length > 0) {
        server.middlewares.use((_req, res, next) => {
          for (const [headerName, headerValue] of Object.entries(serveOptions.headers)) {
            res.setHeader(headerName, headerValue);
          }
          next();
        });
      }

      // 2. Optional programmatic extension middlewares
      if (Array.isArray(extensions.middleware)) {
        for (const mw of extensions.middleware) {
          server.middlewares.use(mw);
        }
      }

      // 3. Global non-module scripts middleware (`/@ngrs/scripts/<bundleName>.js`)
      server.middlewares.use(async (req, res, next) => {
        if (!req.url || res.writableEnded) {
          next();
          return;
        }
        const pathname = pathnameWithoutBasePath(req.url, server.config.base);
        if (!pathname.startsWith('/@ngrs/scripts/')) {
          next();
          return;
        }
        const bundleName = path.basename(pathname, '.js');
        const bundle = appOptions.globalScripts.find((b) => b.name === bundleName);
        if (!bundle) {
          res.statusCode = 404;
          res.end();
          return;
        }
        try {
          const chunks = [];
          for (const rawFile of bundle.files) {
            const abs = resolvePolyfillImportSpecifier(
              rawFile,
              appOptions.workspaceRoot,
              appOptions.projectRoot,
            );
            chunks.push(await readFile(abs, 'utf8'));
          }
          const body = chunks.join('\n;\n');
          res.statusCode = 200;
          res.setHeader('Content-Type', 'application/javascript; charset=utf-8');
          res.setHeader('Cache-Control', 'no-cache');
          res.end(body);
        } catch (err) {
          next(err);
        }
      });

      // 4. Angular workspace `assets` middleware (`"public"`, `"src/assets"`, `{ glob, input, output }`)
      server.middlewares.use(async (req, res, next) => {
        if (!req.url || res.writableEnded || (req.method !== 'GET' && req.method !== 'HEAD')) {
          next();
          return;
        }
        const pathname = pathnameWithoutBasePath(req.url, server.config.base);
        if (
          pathname === '/' ||
          pathname === '/index.html' ||
          pathname.startsWith('/@') ||
          pathname.startsWith('/node_modules/')
        ) {
          next();
          return;
        }

        let assetSource = assetRouteMap.get(pathname);
        if (!assetSource) {
          // Refresh lazily in case a new file was dropped into `public/` or `src/assets/`
          await refreshAssetRoutes();
          assetSource = assetRouteMap.get(pathname);
        }

        if (!assetSource || !fs.existsSync(assetSource)) {
          next();
          return;
        }

        try {
          const buf = await readFile(assetSource);
          const etag = weakEtag(buf);
          if (req.headers['if-none-match'] === etag) {
            res.statusCode = 304;
            res.end();
            return;
          }
          const mime = lookupMime(assetSource);
          if (mime) {
            res.setHeader('Content-Type', mime);
          }
          res.setHeader('ETag', etag);
          res.setHeader('Cache-Control', 'no-cache');
          res.statusCode = 200;
          res.end(req.method === 'HEAD' ? undefined : buf);
        } catch (err) {
          next(err);
        }
      });

      // 5. Post-Vite SPA `index.html` transform & fallback middleware
      return () => {
        server.middlewares.use(async (req, res, next) => {
          if (
            !req.url ||
            res.writableEnded ||
            (req.method !== 'GET' && req.method !== 'HEAD')
          ) {
            next();
            return;
          }

          const pathname = pathnameWithoutBasePath(req.url, server.config.base);
          const isExplicitIndex = pathname === '/' || pathname === '/index.html';
          if (!isExplicitIndex) {
            // Do not SPA-fallback requests with known static asset extensions
            if (lookupMime(pathname) || pathname.startsWith('/@')) {
              next();
              return;
            }
            const accept = req.headers.accept || '';
            if (
              accept &&
              !accept.includes('text/html') &&
              !accept.includes('text/*') &&
              !accept.includes('*/*')
            ) {
              next();
              return;
            }
          }

          if (!appOptions.indexHtmlOptions || !fs.existsSync(appOptions.indexHtmlOptions.input)) {
            next();
            return;
          }

          try {
            const rawHtml = await readFile(appOptions.indexHtmlOptions.input, 'utf8');
            const basePrefix = (server.config.base || '/').replace(/\/+$/, '');

            const styleLinks = [];
            for (const styleBundle of appOptions.globalStyles) {
              if (!styleBundle.initial) continue;
              for (const rawStyle of styleBundle.files) {
                const absStyle = resolvePolyfillImportSpecifier(
                  rawStyle,
                  appOptions.workspaceRoot,
                  appOptions.projectRoot,
                );
                styleLinks.push({
                  href: `${basePrefix}/@fs/${encodeURI(toPosixPath(absStyle).replace(/^\/+/, ''))}`,
                });
              }
            }

            const scriptTags = [];
            for (const scriptBundle of appOptions.globalScripts) {
              if (!scriptBundle.initial) continue;
              scriptTags.push({
                src: `${basePrefix}/@ngrs/scripts/${scriptBundle.name}.js`,
                isModule: false,
                defer: true,
              });
            }
            scriptTags.push({
              src: `${basePrefix}${VIRTUAL_ENTRY_ID}`,
              isModule: true,
            });

            let html = transformIndexHtmlContent({
              html: rawHtml,
              baseHref: appOptions.baseHref ?? serveOptions.servePath,
              deployUrl: appOptions.deployUrl,
              crossOrigin: appOptions.crossOrigin,
              sri: false,
              styles: styleLinks,
              scripts: scriptTags,
            });

            html = await server.transformIndexHtml(req.url, html, req.originalUrl);
            if (typeof extensions.indexHtmlTransformer === 'function') {
              html = await extensions.indexHtmlTransformer(html);
            }

            res.statusCode = 200;
            res.setHeader('Content-Type', 'text/html; charset=utf-8');
            res.setHeader('Cache-Control', 'no-cache');
            res.end(req.method === 'HEAD' ? undefined : html);
          } catch (err) {
            next(err);
          }
        });
      };
    },
  };
}

/**
 * Starts a Vite 8 (Rolldown) development server configured 1:1 from `angular.json` `serve` + `build` options.
 *
 * @param {import('../../workspace.mjs').NormalizedDevServerOptions} serveOptions
 * @param {import('../../workspace.mjs').NormalizedApplicationOptions} appOptions
 * @param {object} [logger]
 * @param {object} [extensions]
 */
export async function startDevServer(
  serveOptions,
  appOptions,
  logger = createConsoleLogger(serveOptions.verbose),
  extensions = {},
) {
  const proxy = await loadProxyConfiguration(
    serveOptions.workspaceRoot,
    serveOptions.proxyConfig,
  );

  let httpsConfig;
  if (serveOptions.ssl) {
    if (serveOptions.sslKey && serveOptions.sslCert) {
      const [key, cert] = await Promise.all([
        readFile(serveOptions.sslKey),
        readFile(serveOptions.sslCert),
      ]);
      httpsConfig = { key, cert };
    } else {
      httpsConfig = {};
    }
  }

  const prebundleDisabled = serveOptions.prebundle === false;
  const prebundleExclude = [
    ...appOptions.externalDependencies,
    ...(typeof serveOptions.prebundle === 'object' && Array.isArray(serveOptions.prebundle.exclude)
      ? serveOptions.prebundle.exclude
      : []),
  ];

  const defineMap = {
    ...(appOptions.define || {}),
    ...(serveOptions.define || {}),
  };

  const baseServePath = serveOptions.servePath || appOptions.baseHref || '/';
  const normalizedBase = baseServePath.startsWith('/') ? baseServePath : `/${baseServePath}`;

  const allowDirs = new Set([
    appOptions.workspaceRoot,
    appOptions.projectRoot,
    process.cwd(),
  ]);
  for (const d of [...allowDirs]) {
    try {
      allowDirs.add(fs.realpathSync(d));
    } catch {
      // Ignore missing realpath
    }
  }

  const server = await createServer({
    configFile: false,
    envDir: false,
    root: appOptions.workspaceRoot,
    base: normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`,
    mode: 'development',
    appType: 'custom',
    publicDir: false,
    cacheDir: path.join(
      appOptions.workspaceRoot,
      '.angular',
      'cache',
      'ngrs-vite',
      serveOptions.projectName,
    ),
    define: Object.keys(defineMap).length > 0 ? defineMap : undefined,
    resolve: {
      preserveSymlinks: appOptions.preserveSymlinks,
      alias: appOptions.fileReplacements.map((r) => ({
        find: r.replace,
        replacement: r.with,
      })),
      ...(appOptions.conditions ? { conditions: appOptions.conditions } : {}),
    },
    css: {
      devSourcemap: Boolean(appOptions.sourceMap.styles ?? true),
      preprocessorOptions: {
        scss: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
        sass: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
      },
    },
    optimizeDeps: {
      noDiscovery: prebundleDisabled,
      entries: prebundleDisabled ? undefined : [toPosixPath(appOptions.browserEntry)],
      include: prebundleDisabled
        ? undefined
        : appOptions.polyfills.filter(
            (p) => !p.startsWith('.') && !path.isAbsolute(p),
          ),
      exclude: prebundleExclude.length > 0 ? prebundleExclude : undefined,
    },
    plugins: [
      createDevServerPlugin(serveOptions, appOptions, extensions),
      ...angular({
        tsconfig: appOptions.tsconfigPath,
        workspaceRoot: appOptions.workspaceRoot,
        fileReplacements: appOptions.fileReplacements,
        hmr: serveOptions.hmr,
        sourceMap: Boolean(appOptions.sourceMap.scripts ?? true),
        inlineStyleLanguage: appOptions.inlineStyleLanguage,
        stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
        jit: !appOptions.aot,
      }),
      ...(extensions?.plugins || []),
    ],
    server: {
      port: serveOptions.port,
      strictPort: serveOptions.strictPort,
      host: serveOptions.host,
      open: serveOptions.open,
      https: httpsConfig,
      proxy,
      headers: serveOptions.headers,
      allowedHosts:
        Array.isArray(serveOptions.allowedHosts) && serveOptions.allowedHosts.length === 0
          ? undefined
          : serveOptions.allowedHosts,
      hmr: serveOptions.hmr ? true : false,
      ws: !serveOptions.hmr && !serveOptions.liveReload ? false : undefined,
      watch:
        serveOptions.watch === false
          ? null
          : serveOptions.poll
            ? { usePolling: true, interval: serveOptions.poll }
            : undefined,
      fs: {
        allow: [...allowDirs],
      },
    },
  });

  await server.listen();

  const addressInfo = server.httpServer?.address();
  const actualPort =
    typeof addressInfo === 'object' && addressInfo !== null
      ? addressInfo.port
      : serveOptions.port;
  const protocol = serveOptions.ssl ? 'https' : 'http';
  const displayHost =
    serveOptions.host === '0.0.0.0' || serveOptions.host === '::'
      ? 'localhost'
      : serveOptions.host;
  const baseUrl = `${protocol}://${displayHost}:${actualPort}${
    normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`
  }`;

  logger.info(
    `\n  ngrs Angular Live Development Server is listening on ${baseUrl}\n` +
      `  HMR: ${serveOptions.hmr ? 'enabled' : 'disabled'} | Project: ${serveOptions.projectName}\n`,
  );

  return {
    server,
    port: actualPort,
    baseUrl,
  };
}

/**
 * Architect-compatible `executeDevServerBuilder` / `serveApplication` async generator
 * (`@ngrs/build:dev-server`).
 */
export async function* executeDevServerBuilder(options = {}, context = {}, extensions) {
  const workspaceRoot = context?.workspaceRoot || options?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));

  const loaded = await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(
    loaded.workspace,
    context?.target?.project || options?.project,
  );
  const projectMetadata = loaded.workspace.projects[projectName] || {};
  const targets = projectMetadata.architect || projectMetadata.targets || {};

  const overrides = { ...(options || {}) };
  delete overrides.workspaceRoot;
  delete overrides.project;
  const requestedConfig = context?.target?.configuration || overrides.configuration;
  delete overrides.configuration;

  let baseServeOpts = {};
  const targetName = context?.target?.target || 'serve';
  if (targets[targetName]) {
    const serveConfigs = targets[targetName].configurations || {};
    if (requestedConfig && !serveConfigs[requestedConfig]) {
      baseServeOpts = {
        ...resolveTargetOptions(
          loaded.workspace,
          { project: projectName, target: targetName },
          'development',
        ),
        buildTarget: `${projectName}:build:${requestedConfig}`,
      };
    } else {
      baseServeOpts = resolveTargetOptions(
        loaded.workspace,
        {
          project: projectName,
          target: targetName,
          ...(requestedConfig ? { configuration: requestedConfig } : {}),
        },
        'development',
      );
    }
  } else if (requestedConfig) {
    baseServeOpts = {
      buildTarget: `${projectName}:build:${requestedConfig}`,
    };
  }

  const mergedServeOpts = {
    ...baseServeOpts,
    ...overrides,
  };

  const normalizedServe = normalizeDevServerOptions(
    mergedServeOpts,
    loaded.workspace,
    projectName,
    loaded.workspaceRoot,
  );

  // Merge target build options (ensuring dev-friendly defaults when unconfigured)
  const devBuildRaw = {
    optimization: false,
    sourceMap: true,
    outputHashing: 'none',
    ...normalizedServe.buildTargetOptions,
  };
  const targetProjectMeta =
    loaded.workspace.projects[normalizedServe.buildTarget.project] || projectMetadata;
  const normalizedApp = normalizeApplicationOptions(
    devBuildRaw,
    targetProjectMeta,
    loaded.workspaceRoot,
    normalizedServe.buildTarget.project,
  );

  const started = await startDevServer(normalizedServe, normalizedApp, logger, extensions);

  let closed = false;
  let stopResolve;
  const stopPromise = new Promise((resolve) => {
    stopResolve = resolve;
  });

  const closeServer = async () => {
    if (closed) {
      return;
    }
    closed = true;
    await started.server.close();
    stopResolve();
  };

  context?.addTeardown?.(closeServer);
  started.server.httpServer?.once('close', () => {
    closed = true;
    stopResolve();
  });

  try {
    yield {
      success: true,
      port: started.port,
      baseUrl: started.baseUrl,
      server: started.server,
      close: closeServer,
    };

    await stopPromise;
  } finally {
    await closeServer();
  }
}

export const devServerBuilder = createBuilder(executeDevServerBuilder);
export {
  executeDevServerBuilder as executeDevServer,
  executeDevServerBuilder as serveApplication,
};
export default devServerBuilder;
