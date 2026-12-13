import fs from 'node:fs';
import { readFile } from 'node:fs/promises';
import { transformIndexHtmlContent } from '../../index-html.mjs';
import { resolveAssets, toPosixPath } from '../../workspace.mjs';
import { compileGlobalStyleBundle, resolvePolyfillImportSpecifier } from '../application/index.mjs';
import {
  lookupMime,
  pathnameWithoutBasePath,
  resolveDevPolyfillSpecifier,
  stripDevQueryAndHash,
  weakEtag,
} from './helpers.mjs';
import {
  RESOLVED_ENTRY_ID,
  RESOLVED_POLYFILLS_ID,
  VIRTUAL_ENTRY_ID,
  VIRTUAL_POLYFILLS_ID,
} from './tls.mjs';

export function createDevServerPlugin(
  serveOptions,
  appOptions,
  extensions = {},
  globalStyleState = null,
  devBundleState = null,
  getActiveCompiler = () => null,
) {
  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolveDevPolyfillSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport + polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') + '\n';
  const mainEntryCode =
    (polyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  let assetRouteMap = new Map();
  let latestResolvedAssets = [];

  async function refreshAssetRoutes() {
    const entries = await resolveAssets(appOptions.assets, appOptions.workspaceRoot);
    latestResolvedAssets = entries;
    if (globalStyleState) {
      globalStyleState.resolvedAssets = entries;
    }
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

    resolveId(source, importer) {
      if (!source) return null;
      const cleanSource = stripDevQueryAndHash(source);
      if (devBundleState?.hasChunks) {
        if (
          cleanSource === VIRTUAL_POLYFILLS_ID ||
          cleanSource === VIRTUAL_ENTRY_ID ||
          cleanSource.startsWith('/@ngrs/chunk-')
        ) {
          return cleanSource;
        }
        if (importer && cleanSource.startsWith('./')) {
          const cleanImporter = stripDevQueryAndHash(importer);
          if (cleanImporter.startsWith('/@ngrs/')) {
            return `/@ngrs/${cleanSource.slice(2)}`;
          }
        }
      }
      if (cleanSource === VIRTUAL_POLYFILLS_ID) return RESOLVED_POLYFILLS_ID;
      if (cleanSource === VIRTUAL_ENTRY_ID) return RESOLVED_ENTRY_ID;
      return null;
    },

    async load(id) {
      if (!id) return null;
      const cleanId = stripDevQueryAndHash(id);
      if (
        devBundleState?.enabled &&
        cleanId.startsWith('/@ngrs/') &&
        !cleanId.startsWith('/@ngrs/scripts/')
      ) {
        if (devBundleState.dirty) {
          const comp = getActiveCompiler();
          if (comp) {
            await devBundleState.rebuild(comp);
          }
        }
        const chunk = devBundleState.chunks.get(cleanId);
        if (chunk) {
          return { code: chunk.code, map: null };
        }
      }
      if (id === RESOLVED_POLYFILLS_ID) return polyfillCode;
      if (id === RESOLVED_ENTRY_ID) return mainEntryCode;
      return null;
    },

    configureServer(server) {
      if (serveOptions.headers && Object.keys(serveOptions.headers).length > 0) {
        server.middlewares.use((_req, res, next) => {
          for (const [headerName, headerValue] of Object.entries(serveOptions.headers)) {
            res.setHeader(headerName, headerValue);
          }
          next();
        });
      }

      if (Array.isArray(extensions.middleware)) {
        for (const mw of extensions.middleware) {
          server.middlewares.use(mw);
        }
      }

      server.middlewares.use(async (req, res, next) => {
        if (
          !devBundleState?.enabled ||
          !req.url ||
          res.writableEnded ||
          (req.method !== 'GET' && req.method !== 'HEAD')
        ) {
          next();
          return;
        }
        const pathname = pathnameWithoutBasePath(req.url, server.config.base);
        if (
          pathname.startsWith('/@ngrs/') &&
          !pathname.startsWith('/@ngrs/scripts/') &&
          pathname.endsWith('.js.map')
        ) {
          if (devBundleState.dirty) {
            const comp = getActiveCompiler();
            if (comp) await devBundleState.rebuild(comp);
          }
          const jsKey = pathname.slice(0, -'.map'.length);
          const mapBuf = devBundleState.chunks.get(jsKey)?.mapBuffer;
          if (mapBuf) {
            res.statusCode = 200;
            res.setHeader('Content-Type', 'application/json; charset=utf-8');
            res.setHeader('Cache-Control', 'no-cache');
            res.end(req.method === 'HEAD' ? undefined : mapBuf);
            return;
          }
          res.statusCode = 404;
          res.end();
          return;
        }
        next();
      });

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
        if (pathname.startsWith('/@ngrs/media/')) {
          const mediaKey = decodeURIComponent(pathname.slice('/@ngrs/media/'.length));
          const absMedia = globalStyleState?.mediaRouteMap?.get(mediaKey);
          if (absMedia && fs.existsSync(absMedia)) {
            try {
              const data = await readFile(absMedia);
              res.statusCode = 200;
              res.setHeader('Content-Type', lookupMime(absMedia) || 'application/octet-stream');
              res.setHeader('Cache-Control', 'no-cache');
              res.end(req.method === 'HEAD' ? undefined : data);
              return;
            } catch (err) {
              next(err);
              return;
            }
          }
          res.statusCode = 404;
          res.end();
          return;
        }
        if (pathname.startsWith('/@ngrs/scripts/') || pathname.endsWith('.js')) {
          const isExplicitVirtual = pathname.startsWith('/@ngrs/scripts/');
          const candidateScriptName = isExplicitVirtual
            ? pathname.slice('/@ngrs/scripts/'.length, -'.js'.length)
            : pathname.slice(1, -'.js'.length);
          const scriptBundle = appOptions.globalScripts.find(
            (b) => b.name === candidateScriptName && (isExplicitVirtual || !b.initial),
          );
          if (scriptBundle) {
            try {
              const chunks = [];
              for (const rawFile of scriptBundle.files) {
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
              res.end(req.method === 'HEAD' ? undefined : body);
              return;
            } catch (err) {
              next(err);
              return;
            }
          }
          if (isExplicitVirtual) {
            res.statusCode = 404;
            res.end();
            return;
          }
        }

        if (pathname.endsWith('.css') && !pathname.startsWith('/@') && !pathname.startsWith('/src/')) {
          const candidateStyleName = pathname.slice(1, -'.css'.length);
          const styleBundle = appOptions.globalStyles.find((b) => b.name === candidateStyleName);
          if (styleBundle) {
            try {
              let css = globalStyleState?.getFreshCss(styleBundle.name) ?? null;
              if (css === null) {
                if (!latestResolvedAssets.length && appOptions.assets?.length) {
                  await refreshAssetRoutes();
                }
                const loadedFiles = new Set();
                const entryDirs = [];
                css = await compileGlobalStyleBundle(
                  styleBundle,
                  {
                    ...appOptions,
                    optimization: {
                      ...appOptions.optimization,
                      styles: { ...appOptions.optimization.styles, minify: false },
                    },
                  },
                  undefined,
                  {
                    loadedFiles,
                    entryDirs,
                    resolvedAssets: globalStyleState?.resolvedAssets ?? latestResolvedAssets,
                  },
                );
                css =
                  globalStyleState?.storeBundle(
                    styleBundle.name,
                    css,
                    loadedFiles,
                    server,
                    entryDirs,
                  ) ?? css;
              }
              res.statusCode = 200;
              res.setHeader('Content-Type', 'text/css; charset=utf-8');
              res.setHeader('Cache-Control', 'no-cache');
              res.end(req.method === 'HEAD' ? undefined : css);
              return;
            } catch (err) {
              next(err);
              return;
            }
          }
        }

        next();
      });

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
          pathname.endsWith('/@ng/component') ||
          pathname.startsWith('/node_modules/')
        ) {
          next();
          return;
        }

        let assetSource = assetRouteMap.get(pathname);
        if (!assetSource) {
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
          if (mime) res.setHeader('Content-Type', mime);
          res.setHeader('ETag', etag);
          res.setHeader('Cache-Control', 'no-cache');
          res.statusCode = 200;
          res.end(req.method === 'HEAD' ? undefined : buf);
        } catch (err) {
          next(err);
        }
      });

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
              styleLinks.push({ href: `${styleBundle.name}.css` });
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
            if (appOptions.polyfills.length > 0) {
              scriptTags.push({ src: `${basePrefix}${VIRTUAL_POLYFILLS_ID}`, isModule: true });
            }
            scriptTags.push({ src: `${basePrefix}${VIRTUAL_ENTRY_ID}`, isModule: true });

            let html = await server.transformIndexHtml(req.url, rawHtml, req.originalUrl);
            html = transformIndexHtmlContent({
              html,
              baseHref: appOptions.baseHref ?? serveOptions.servePath,
              deployUrl: appOptions.deployUrl,
              crossOrigin: appOptions.crossOrigin,
              sri: false,
              styles: styleLinks,
              scripts: scriptTags,
            });
            if (typeof extensions.indexHtmlTransformer === 'function') {
              html = await extensions.indexHtmlTransformer(html);
            }

            if (appOptions.ssr && appOptions.serverEntry && fs.existsSync(appOptions.serverEntry)) {
              try {
                const ssrMod = await server.ssrLoadModule(appOptions.serverEntry);
                const reqUrl = req.originalUrl || req.url || '/';
                let ssrHtml = null;
                if (typeof ssrMod?.renderRoute === 'function') {
                  ssrHtml = await ssrMod.renderRoute(reqUrl, html);
                } else if (typeof ssrMod?.default === 'function') {
                  if (ssrMod.default.length >= 2) {
                    ssrHtml = await ssrMod.default(reqUrl, html);
                  } else {
                    const ps = await server.ssrLoadModule('@angular/platform-server');
                    if (typeof ps?.renderApplication === 'function') {
                      ssrHtml = await ps.renderApplication(ssrMod.default, {
                        document: html,
                        url: reqUrl,
                      });
                    } else {
                      ssrHtml = await ssrMod.default(reqUrl, html);
                    }
                  }
                } else if (typeof ssrMod?.angularAppEngine?.handle === 'function') {
                  const hostHeader = req.headers?.host || 'localhost';
                  const abortCtrl = new AbortController();
                  const onClose = () => abortCtrl.abort();
                  req.on?.('close', onClose);
                  try {
                    const signal =
                      typeof AbortSignal.any === 'function' &&
                      typeof AbortSignal.timeout === 'function'
                        ? AbortSignal.any([abortCtrl.signal, AbortSignal.timeout(30_000)])
                        : abortCtrl.signal;
                    const ssrRes = await ssrMod.angularAppEngine.handle(
                      new Request(`http://${hostHeader}${reqUrl}`, { signal }),
                    );
                    if (ssrRes) ssrHtml = await ssrRes.text();
                  } finally {
                    req.off?.('close', onClose);
                  }
                }
                if (typeof ssrHtml === 'string' && ssrHtml.length > 0) {
                  html = ssrHtml;
                }
              } catch (ssrErr) {
                server.ssrFixStacktrace?.(ssrErr);
                console.warn(
                  `[ngrs:ssr] Dev SSR render warning on "${req.url}": ${ssrErr?.message || ssrErr}`,
                );
              }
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
