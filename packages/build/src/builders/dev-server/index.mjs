import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { angular, formatDiagnostics } from '@ngrs/vite';
import { lookup as lookupMimeType } from 'mrmime';
import { createLogger as createViteLogger, createServer } from 'vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { transformIndexHtmlContent } from '../../index-html.mjs';
import { loadProxyConfiguration } from '../../proxy.mjs';
import {
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  getEntryPointName,
  isInteractiveLogger,
  resolveColorsOption,
  withProgress,
} from '../../stats-table.mjs';
import {
  loadWorkspace,
  normalizeApplicationOptions,
  normalizeDevServerOptions,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';
import {
  compileGlobalStyleBundle,
  resolvePolyfillImportSpecifier,
} from '../application/index.mjs';

const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
const RESOLVED_POLYFILLS_ID = '\0ngrs:dev-polyfills.js';
const RESOLVED_ENTRY_ID = '\0ngrs:dev-entry.js';

const STATIC_IMPORT_RE =
  /(?:^|[\n;])\s*(?:import|export)\s+(?:[^'"\n;]*?\s+from\s+)?['"](\.[^'"]+)['"]/g;
const DYNAMIC_IMPORT_RE = /\bimport\s*\(\s*['"](\.[^'"]+)['"]\s*\)/g;
const INLINE_MAP_TAIL_RE =
  /\n?\/\/# sourceMappingURL=data:application\/json;(?:charset=utf-8;)?base64,[A-Za-z0-9+/=]+\s*$/;

function shortHash(text) {
  return createHash('sha256').update(text).digest('hex').slice(0, 8).toUpperCase();
}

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

function resolveLocalModulePath(fromFile, specifier, replacementMap) {
  const base = path.resolve(path.dirname(fromFile), specifier);
  const candidates = [base];
  if (/\.[cm]?js$/.test(base)) {
    candidates.push(base.replace(/\.[cm]?js$/, '.ts'));
    candidates.push(base.replace(/\.[cm]?js$/, '.mts'));
  } else if (!path.extname(base) || !/\.[cm]?[jt]sx?$/.test(base)) {
    candidates.push(
      `${base}.ts`,
      `${base}.tsx`,
      `${base}.mts`,
      `${base}.js`,
      `${base}.mjs`,
      path.join(base, 'index.ts'),
      path.join(base, 'index.js'),
    );
  }

  for (const cand of candidates) {
    const replaced = replacementMap.get(cand) ?? cand;
    if (fs.existsSync(replaced) && fs.statSync(replaced).isFile()) {
      return replaced;
    }
  }
  return null;
}

/**
 * Computes initial dev-mode bundle statistics (`Initial chunk files` + `Lazy chunk files`) in
 * sub-millisecond time directly from `NgrsProgram`'s warm emitted JS graph + global entries.
 */
async function collectDevServerInitialStats(compiler, appOptions) {
  const replacementMap = new Map();
  for (const rep of appOptions.fileReplacements || []) {
    replacementMap.set(path.resolve(rep.replace), path.resolve(rep.with));
  }

  const moduleInfoCache = new Map();
  function inspectModule(absFile) {
    const resolved = replacementMap.get(absFile) ?? absFile;
    if (moduleInfoCache.has(resolved)) {
      return moduleInfoCache.get(resolved);
    }
    let rawCode = compiler?.getEmittedJs(resolved) ?? null;
    if ((rawCode === null || rawCode === undefined) && /\.[cm]?js$/.test(resolved)) {
      try {
        rawCode = fs.readFileSync(resolved, 'utf8');
      } catch {
        rawCode = '';
      }
    }
    const cleanCode = (rawCode || '').replace(INLINE_MAP_TAIL_RE, '\n');
    const size = Buffer.byteLength(cleanCode, 'utf8');
    const staticImports = [];
    const dynamicImports = [];

    STATIC_IMPORT_RE.lastIndex = 0;
    let m;
    while ((m = STATIC_IMPORT_RE.exec(cleanCode)) !== null) {
      const target = resolveLocalModulePath(resolved, m[1], replacementMap);
      if (target) staticImports.push(target);
    }
    DYNAMIC_IMPORT_RE.lastIndex = 0;
    while ((m = DYNAMIC_IMPORT_RE.exec(cleanCode)) !== null) {
      const target = resolveLocalModulePath(resolved, m[1], replacementMap);
      if (target) dynamicImports.push(target);
    }

    const info = { file: resolved, size, staticImports, dynamicImports };
    moduleInfoCache.set(resolved, info);
    return info;
  }

  const mainModules = new Set();
  const discoveredLazyEntries = new Set();

  if (fs.existsSync(appOptions.browserEntry)) {
    const queue = [appOptions.browserEntry];
    mainModules.add(appOptions.browserEntry);
    for (let i = 0; i < queue.length; i++) {
      const info = inspectModule(queue[i]);
      for (const imp of info.staticImports) {
        if (!mainModules.has(imp)) {
          mainModules.add(imp);
          queue.push(imp);
        }
      }
      for (const dyn of info.dynamicImports) {
        if (!mainModules.has(dyn)) {
          discoveredLazyEntries.add(dyn);
        }
      }
    }
  }

  // Walk lazy entries (including nested dynamic imports inside lazy routes)
  const lazyQueue = [...discoveredLazyEntries];
  const lazySubgraphs = new Map();
  for (let idx = 0; idx < lazyQueue.length; idx++) {
    const lazyEntry = lazyQueue[idx];
    if (mainModules.has(lazyEntry) || lazySubgraphs.has(lazyEntry)) {
      continue;
    }
    const sub = new Set([lazyEntry]);
    const bfs = [lazyEntry];
    for (let j = 0; j < bfs.length; j++) {
      const info = inspectModule(bfs[j]);
      for (const imp of info.staticImports) {
        if (!mainModules.has(imp) && !sub.has(imp)) {
          sub.add(imp);
          bfs.push(imp);
        }
      }
      for (const dyn of info.dynamicImports) {
        if (!mainModules.has(dyn) && !discoveredLazyEntries.has(dyn)) {
          discoveredLazyEntries.add(dyn);
          lazyQueue.push(dyn);
        }
      }
    }
    lazySubgraphs.set(lazyEntry, sub);
  }

  // Identify modules shared across >=2 lazy entries (and not themselves a lazy entry)
  const lazyConsumersByModule = new Map();
  for (const [lazyEntry, sub] of lazySubgraphs.entries()) {
    for (const mod of sub) {
      let consumers = lazyConsumersByModule.get(mod);
      if (!consumers) {
        consumers = [];
        lazyConsumersByModule.set(mod, consumers);
      }
      consumers.push(lazyEntry);
    }
  }

  const browserStats = [];
  let mainBytes = 0;
  for (const mod of mainModules) {
    mainBytes += inspectModule(mod).size;
  }
  if (mainBytes > 0) {
    browserStats.push({
      initial: true,
      stats: ['main.js', 'main', mainBytes, '-'],
    });
  }

  if (appOptions.polyfills.length > 0) {
    let polyBytes = 0;
    for (const spec of appOptions.polyfills) {
      const resolved = resolvePolyfillImportSpecifier(
        spec,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
      );
      if (
        !resolved.includes('/node_modules/') &&
        fs.existsSync(resolved) &&
        fs.statSync(resolved).isFile()
      ) {
        polyBytes += inspectModule(resolved).size || fs.statSync(resolved).size;
      } else {
        polyBytes += Buffer.byteLength(`import ${JSON.stringify(spec)};\n`, 'utf8');
      }
    }
    browserStats.push({
      initial: true,
      stats: ['polyfills.js', 'polyfills', polyBytes, '-'],
    });
  }

  // Global styles (compiled in dev mode without minification)
  const devAppOpts = {
    ...appOptions,
    optimization: {
      ...appOptions.optimization,
      scripts: false,
      styles: { ...appOptions.optimization.styles, minify: false },
    },
  };
  for (const styleBundle of appOptions.globalStyles) {
    try {
      const css = await compileGlobalStyleBundle(styleBundle, devAppOpts);
      browserStats.push({
        initial: styleBundle.initial,
        stats: [`${styleBundle.name}.css`, styleBundle.name, Buffer.byteLength(css, 'utf8'), '-'],
      });
    } catch {
      // Style error will surface on request/diagnostics
    }
  }

  for (const scriptBundle of appOptions.globalScripts) {
    let scriptBytes = 0;
    for (const rawFile of scriptBundle.files) {
      const abs = resolvePolyfillImportSpecifier(
        rawFile,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
      );
      try {
        scriptBytes += fs.statSync(abs).size;
      } catch {
        // Ignore missing file here
      }
    }
    browserStats.push({
      initial: scriptBundle.initial,
      stats: [`${scriptBundle.name}.js`, scriptBundle.name, scriptBytes, '-'],
    });
  }

  // Shared lazy chunks (modules imported by >= 2 lazy routes)
  const sharedGroups = new Map();
  const sharedModuleSet = new Set();
  for (const [mod, consumers] of lazyConsumersByModule.entries()) {
    if (consumers.length >= 2 && !lazySubgraphs.has(mod)) {
      sharedModuleSet.add(mod);
      const key = consumers.slice().sort().join('\0');
      let grp = sharedGroups.get(key);
      if (!grp) {
        grp = [];
        sharedGroups.set(key, grp);
      }
      grp.push(mod);
    }
  }

  for (const [key, mods] of sharedGroups.entries()) {
    const bytes = mods.reduce((sum, m) => sum + inspectModule(m).size, 0);
    if (bytes > 0) {
      browserStats.push({
        initial: false,
        stats: [`chunk-${shortHash(key)}.js`, '-', bytes, '-'],
      });
    }
  }

  // Named lazy route chunks
  for (const [lazyEntry, sub] of lazySubgraphs.entries()) {
    let bytes = 0;
    for (const mod of sub) {
      if (!sharedModuleSet.has(mod)) {
        bytes += inspectModule(mod).size;
      }
    }
    if (bytes > 0) {
      const chunkFile = `chunk-${shortHash(lazyEntry)}.js`;
      const chunkName = getEntryPointName(lazyEntry);
      browserStats.push({
        initial: false,
        stats: [chunkFile, chunkName, bytes, '-'],
      });
    }
  }

  return browserStats;
}

function createAngularViteCustomLogger(logger, verbose = false, clearScreen = false) {
  const base = createViteLogger('info', { allowClearScreen: clearScreen });
  const isInternalViteChatter = (msg) => {
    const plain = String(msg);
    return (
      plain.includes('[vite]') &&
      (plain.includes('hmr update') ||
        plain.includes('page reload') ||
        plain.includes('connected.') ||
        plain.includes('optimizing dependencies') ||
        plain.includes('optimized dependencies changed'))
    );
  };

  return {
    ...base,
    info(msg) {
      if (!verbose && isInternalViteChatter(msg)) {
        return;
      }
      logger.info(msg);
    },
    warn(msg) {
      base.hasWarned = true;
      logger.warn(msg);
    },
    warnOnce(msg) {
      if (!verbose && isInternalViteChatter(msg)) {
        return;
      }
      base.hasWarned = true;
      logger.warn(msg);
    },
    error(msg) {
      logger.error(msg);
    },
    clearScreen(type) {
      if (clearScreen) {
        base.clearScreen(type);
      }
    },
  };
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

      // 3. Global non-module scripts (`/@ngrs/scripts/<bundleName>.js` & lazy `/<bundleName>.js`)
      //    and named / lazy (`inject: false`) global style bundles (`/<bundleName>.css`)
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
              const css = await compileGlobalStyleBundle(styleBundle, {
                ...appOptions,
                optimization: {
                  ...appOptions.optimization,
                  styles: { ...appOptions.optimization.styles, minify: false },
                },
              });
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
  const colors = resolveColorsOption(serveOptions.colors ?? appOptions.colors);
  const progressEnabled = serveOptions.progress ?? appOptions.progress ?? true;
  const clearScreen = Boolean(serveOptions.clearScreen ?? appOptions.clearScreen ?? false);
  const startTime = performance.now();

  let activeCompiler = null;
  let initialDiagnostics = [];
  let serverReady = false;

  const logFormattedDiagnostics = (diags) => {
    const { warnings, errors } = formatDiagnostics(diags, appOptions.workspaceRoot);
    if (warnings.length > 0) {
      logger.warn(warnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
    }
    if (errors.length > 0) {
      logger.error(errors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
    }
    return { warnings, errors };
  };

  const { server, browserStats } = await withProgress(
    'Building...',
    progressEnabled,
    colors,
    logger,
    async () => {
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
        ...(typeof serveOptions.prebundle === 'object' &&
        Array.isArray(serveOptions.prebundle.exclude)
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

      const customLogger = createAngularViteCustomLogger(
        logger,
        Boolean(serveOptions.verbose),
        clearScreen,
      );

      const viteServer = await createServer({
        configFile: false,
        envDir: false,
        root: appOptions.workspaceRoot,
        base: normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`,
        mode: 'development',
        appType: 'custom',
        publicDir: false,
        customLogger,
        clearScreen,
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
          ...(appOptions.conditions?.length ? { conditions: appOptions.conditions } : {}),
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
            : appOptions.polyfills.filter((p) => !p.startsWith('.') && !path.isAbsolute(p)),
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
            suppressViteDiagnosticsLog: true,
            onCompilerReady(compiler) {
              activeCompiler = compiler;
            },
            onDiagnostics(diags) {
              if (!serverReady) {
                initialDiagnostics = diags || [];
              } else {
                logFormattedDiagnostics(diags || []);
              }
            },
            onDevServerUpdate(event) {
              if (!serverReady) return;
              if (event.kind === 'component-update') {
                logger.info('Component update sent to client(s).');
              } else if (event.kind === 'style-update') {
                logger.info('Stylesheet update sent to client(s).');
              } else if (event.kind === 'reload') {
                const rebuildSec = ((event.durationMs ?? 0) / 1000).toFixed(3);
                logger.info(
                  `Application bundle generation complete. [${rebuildSec} seconds] - ${new Date().toISOString()}\n`,
                );
                if (serveOptions.liveReload !== false) {
                  logger.info('Page reload sent to client(s).');
                }
              } else if (event.kind === 'error' && event.message) {
                logger.error(formatBuildMessage(event.message, 'error', colors));
              }
            },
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

      await viteServer.listen();
      const stats = await collectDevServerInitialStats(activeCompiler, appOptions);
      return { server: viteServer, browserStats: stats };
    },
  );

  serverReady = true;

  // Browser client logging & HMR invalidation handlers (1:1 with `@angular/build` `dev-server/vite/index.ts`)
  server.hot?.on('angular:log', (data) => {
    if (typeof data?.text !== 'string') {
      logger.warn('Development server client sent invalid internal log event.');
      return;
    }
    switch (data.kind) {
      case 'error':
        logger.error(`[CLIENT ERROR]: ${data.text}`);
        break;
      case 'warning':
        logger.warn(`[CLIENT WARNING]: ${data.text}`);
        break;
      default:
        logger.info(`[CLIENT INFO]: ${data.text}`);
        break;
    }
  });

  server.hot?.on('angular:invalidate', (data) => {
    if (data?.error) {
      logger.error(
        `Component update failed${data.message ? `: ${data.message}` : '.'}` +
          '\nPlease consider reporting the error at https://github.com/angular/angular-cli/issues',
      );
    } else {
      logger.warn(`Component update unsupported${data?.message ? `: ${data.message}` : '.'}`);
    }
    server.ws?.send({ type: 'full-reload', path: '*' });
    logger.info('Page reload sent to client(s).');
  });

  const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
  const { warnings: initWarnings, errors: initErrors } = formatDiagnostics(
    initialDiagnostics,
    appOptions.workspaceRoot,
  );
  const hasError = initErrors.length > 0;

  const tableText = generateEsbuildBuildStatsTable(
    [browserStats, []],
    colors,
    true,
    false,
    undefined,
    serveOptions.verbose,
  );

  const logs = [];
  if (tableText) {
    logs.push(tableText + '\n');
  }
  logs.push(
    `Application bundle generation ${hasError ? 'failed' : 'complete'}. [${durationSec} seconds] - ${new Date().toISOString()}\n`,
  );
  logger.info(logs.join('\n'));

  if (initWarnings.length > 0) {
    logger.warn(initWarnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
  }
  if (initErrors.length > 0) {
    logger.error(initErrors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
  }

  if (serveOptions.watch !== false && progressEnabled) {
    logger.info('Watch mode enabled. Watching for file changes...');
  }
  logger.info(
    'NOTE: Raw file sizes do not reflect development server per-request transformations.',
  );

  const baseServePath = serveOptions.servePath || appOptions.baseHref || '/';
  const normalizedBase = baseServePath.startsWith('/') ? baseServePath : `/${baseServePath}`;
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
  const resolvedLocal = server.resolvedUrls?.local?.[0];
  const baseUrl =
    resolvedLocal ||
    `${protocol}://${displayHost}:${actualPort}${
      normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`
    }`;

  server.printUrls();

  if (
    process.stdin.isTTY &&
    process.stdout.isTTY &&
    isInteractiveLogger(logger) &&
    typeof server.bindCLIShortcuts === 'function'
  ) {
    server.bindCLIShortcuts({
      print: true,
      customShortcuts: [
        {
          key: 'r',
          description: 'force reload browser',
          action(srv) {
            srv.ws.send({
              type: 'full-reload',
              path: '*',
            });
          },
        },
      ],
    });
  }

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
