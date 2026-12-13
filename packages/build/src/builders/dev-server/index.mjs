import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import * as ngrsCompiler from '@ngrs/compiler';
import {
  angular,
  discoverLocalLinkedPackages,
  formatEsbuildDiagnostics,
} from '@ngrs/vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { loadProxyConfiguration } from '../../proxy.mjs';
import { getDevServerConditions } from '../../resolve-conditions.mjs';
import {
  generateEsbuildBuildStatsTable,
  isInteractiveLogger,
  resolveColorsOption,
  withProgress,
} from '../../stats-table.mjs';
import { resolveAssets, toPosixPath } from '../../workspace.mjs';
import { compileGlobalStyleBundle, loadDirectRolldown } from '../application/index.mjs';
import { createExecuteDevServerBuilder } from './architect-runner.mjs';
import { createDevServerAppBundler } from './dev-app-bundler.mjs';
import {
  canResolveBareSpecifier,
  isSpecExcludedFromPrebundle,
  loadDevServerTsconfigPathMappings,
} from './helpers.mjs';
import {
  collectFastDevServerStats,
  createAngularViteCustomLogger,
  createGlobalStyleState,
} from './initial-stats.mjs';
import { createDevServerPlugin } from './middlewares.mjs';
import { getOrCreateSelfSignedTls, loadViteDevRuntime, realpathNative } from './tls.mjs';
import { createDevServerUpdateHandlers, startBunNativeDevServer } from './watch-events.mjs';

const { NgrsProgram, purgeMemory } = ngrsCompiler;

/**
 * Starts a Vite 8 (Rolldown) or native Bun development server configured 1:1 from `angular.json`.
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

  if (
    appOptions.aot !== false &&
    serveOptions.liveReload !== false &&
    serveOptions.hmr !== false
  ) {
    logger.warn('Component HMR has been enabled, see https://angular.dev/hmr for more info.');
  }

  if (
    (serveOptions.bundler === 'bun' || appOptions.bundler === 'bun') &&
    typeof globalThis.Bun !== 'undefined'
  ) {
    return startBunNativeDevServer({
      serveOptions,
      appOptions,
      logger,
      extensions,
      colors,
      startTime,
    });
  }

  const { createViteLogger, createServer, isRolldownVite } = await loadViteDevRuntime();

  const stateRef = {
    activeCompiler: null,
    initialDiagnostics: [],
    globalStyleDiagnostics: [],
    serverReady: false,
    serverAnnounced: false,
    hadError: false,
    resolvedServerUrl: '',
    resolvedPort: serveOptions.port,
    activeViteServer: null,
    previousChunkHashes: new Map(),
    cachedGlobalStyleStats: null,
    cachedTsconfigMappings: loadDevServerTsconfigPathMappings(
      appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
    ),
  };

  const logFormattedDiagnostics = (diags) => {
    const { warnings, errors, firstError } = formatEsbuildDiagnostics(diags, {
      rootDir: appOptions.workspaceRoot,
      colors,
    });
    if (warnings.length > 0) logger.warn(warnings.join('\n'));
    if (errors.length > 0) logger.error(errors.join('\n'));
    return { warnings, errors, firstError };
  };

  const announceServerUrlsAndShortcuts = (srv) => {
    logger.info(
      'NOTE: Raw file sizes do not reflect development server per-request transformations.',
    );
    srv.printUrls();

    if (
      process.stdin.isTTY &&
      process.stdout.isTTY &&
      isInteractiveLogger(logger) &&
      typeof srv.bindCLIShortcuts === 'function'
    ) {
      srv.bindCLIShortcuts({
        print: true,
        customShortcuts: [
          {
            key: 'r',
            description: 'force reload browser',
            action(s) {
              s.ws.send({ type: 'full-reload', path: '*' });
            },
          },
        ],
      });
    }
  };

  const recordGlobalStyleDiags = (diags) => {
    for (const d of diags || []) stateRef.globalStyleDiagnostics.push(d);
  };

  const polyfillPkgBytesCache = new Map();
  const globalStyleState = createGlobalStyleState(appOptions, () => stateRef.activeViteServer);

  const sendGlobalStyleHmrUpdate = () => {
    if (!stateRef.activeViteServer?.ws) return;
    if (serveOptions.hmr !== false) {
      const timestamp = Date.now();
      const basePrefix = (stateRef.activeViteServer.config.base || '/').replace(/\/+$/, '');
      const updates = appOptions.globalStyles
        .filter((b) => b.initial)
        .map((b) => {
          const cssPath = `${basePrefix}/${b.name}.css`;
          return { type: 'css-update', timestamp, path: cssPath, acceptedPath: cssPath };
        });
      if (updates.length > 0) {
        stateRef.activeViteServer.ws.send({ type: 'update', updates });
      }
    } else if (serveOptions.liveReload !== false) {
      stateRef.activeViteServer.ws.send({ type: 'full-reload', path: '*' });
    }
  };

  const updateBaselineStats = (stats) => {
    stateRef.previousChunkHashes = new Map(stats.map((s) => [s.stats[0], s.hash]));
    stateRef.cachedGlobalStyleStats = stats.filter((s) => s.isGlobalStyle);
  };

  const diffStatsAgainstBaseline = (freshStats) => {
    const changedStats = [];
    let unchangedCount = 0;
    for (const item of freshStats) {
      const file = item.stats[0];
      const prevHash = stateRef.previousChunkHashes.get(file);
      if (prevHash === undefined || prevHash !== item.hash) {
        changedStats.push(item);
      } else {
        unchangedCount += 1;
      }
    }
    let removedCount = 0;
    const freshFiles = new Set(freshStats.map((s) => s.stats[0]));
    for (const prevFile of stateRef.previousChunkHashes.keys()) {
      if (!freshFiles.has(prevFile)) removedCount += 1;
    }
    updateBaselineStats(freshStats);
    return { changedStats, unchangedCount, removedCount };
  };

  const typeCheckEnabled = serveOptions.typeCheck !== false;
  const asyncTypeCheck = serveOptions.typeCheck === 'async';
  let finishDeferredTypecheck = null;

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
          httpsConfig = await getOrCreateSelfSignedTls();
        }
      }

      const prebundleDisabled = serveOptions.prebundle === false;
      const prebundleInclude =
        typeof serveOptions.prebundle === 'object' && Array.isArray(serveOptions.prebundle.include)
          ? serveOptions.prebundle.include.filter((s) => typeof s === 'string' && s.length > 0)
          : [];
      const prebundleExclude = [
        ...appOptions.externalDependencies,
        ...(typeof serveOptions.prebundle === 'object' &&
        Array.isArray(serveOptions.prebundle.exclude)
          ? serveOptions.prebundle.exclude
          : []),
      ];

      const defineMap = { ...(appOptions.define || {}), ...(serveOptions.define || {}) };
      const baseServePath = serveOptions.servePath || appOptions.baseHref || '/';
      const normalizedBase = baseServePath.startsWith('/') ? baseServePath : `/${baseServePath}`;

      const linkedPkgs = discoverLocalLinkedPackages([
        appOptions.projectRoot,
        appOptions.workspaceRoot,
        process.cwd(),
      ]);

      const allowDirs = new Set([
        appOptions.workspaceRoot,
        appOptions.projectRoot,
        process.cwd(),
        ...linkedPkgs.allowDirs,
      ]);
      for (const d of [...allowDirs]) {
        try {
          allowDirs.add(fs.realpathSync(d));
          allowDirs.add(realpathNative(d));
        } catch {}
      }

      const devBundleState = createDevServerAppBundler({
        appOptions,
        serveOptions,
        defineMap,
        getTsconfigMappings: () => {
          stateRef.cachedTsconfigMappings ??= loadDevServerTsconfigPathMappings(
            appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
          );
          return stateRef.cachedTsconfigMappings;
        },
        linkedPkgs,
        isRolldownVite,
      });

      const hasCustomJsSass = Boolean(
        appOptions.stylePreprocessorOptions?.sass?.functions !== undefined ||
          appOptions.stylePreprocessorOptions?.sass?.importers !== undefined,
      );
      const resolvedDevTsconfig = path.resolve(
        appOptions.workspaceRoot,
        appOptions.tsconfigPath || 'tsconfig.app.json',
      );
      const silenceSassDeprecations = Array.isArray(
        appOptions.stylePreprocessorOptions?.sass?.silenceDeprecations,
      )
        ? appOptions.stylePreprocessorOptions.sass.silenceDeprecations.map(String)
        : undefined;

      const useDeferredDevTypecheck =
        typeCheckEnabled &&
        typeof NgrsProgram?.prototype?.finishDeferredTypecheckAsync === 'function';
      let prewarmedCompilerPromise = null;
      let prebuildGlobalStylesPromise = null;
      let needsPostBuildStartRebundle = false;
      if (
        devBundleState.enabled &&
        !hasCustomJsSass &&
        typeof NgrsProgram?.openAsync === 'function' &&
        fs.existsSync(resolvedDevTsconfig)
      ) {
        const prewarmProgramOptions = {
          workspaceRoot: appOptions.workspaceRoot,
          fileReplacements: (appOptions.fileReplacements || []).map((entry) => ({
            replace: path.resolve(appOptions.workspaceRoot, entry.replace),
            with: path.resolve(appOptions.workspaceRoot, entry.with),
          })),
          hmr: serveOptions.hmr !== false,
          sourceMap: Boolean(appOptions.sourceMap.scripts ?? true),
          compilationMode: 'full',
          emitDts: false,
          deferTypecheck: useDeferredDevTypecheck,
          ...(typeCheckEnabled ? {} : { skipTypecheck: true }),
          ...(serveOptions.checkers ? { checkers: serveOptions.checkers } : {}),
          ...(serveOptions.maxMemory ? { maxMemory: serveOptions.maxMemory } : {}),
          ...(serveOptions.fast || appOptions.fast ? { fast: true } : {}),
          oneShot: false,
          trackResources: true,
          inlineStyleLanguage: appOptions.inlineStyleLanguage,
          styleIncludePaths: (appOptions.stylePreprocessorOptions?.includePaths || []).map((p) =>
            path.resolve(appOptions.workspaceRoot, p),
          ),
          disableNativeExternalSass: false,
          emitOnError: true,
          ...(silenceSassDeprecations ? { silenceSassDeprecations } : {}),
        };
        prewarmedCompilerPromise = NgrsProgram.openAsync(
          resolvedDevTsconfig,
          prewarmProgramOptions,
        );
        prewarmedCompilerPromise.catch(() => {});
        loadDirectRolldown().catch(() => {});
        prebuildGlobalStylesPromise = (async () => {
          if (!appOptions.globalStyles.length) return [];
          const devAppOpts = {
            ...appOptions,
            optimization: {
              ...appOptions.optimization,
              scripts: false,
              styles: { ...appOptions.optimization.styles, minify: false },
            },
          };
          const resolvedAssets = await resolveAssets(appOptions.assets, appOptions.workspaceRoot);
          globalStyleState.resolvedAssets = resolvedAssets;
          const styleStats = [];
          for (const styleBundle of appOptions.globalStyles) {
            try {
              const loadedFiles = new Set();
              const entryDirs = [];
              const css = await compileGlobalStyleBundle(
                styleBundle,
                devAppOpts,
                recordGlobalStyleDiags,
                { loadedFiles, entryDirs, resolvedAssets },
              );
              const rewrittenCss = globalStyleState.storeBundle(
                styleBundle.name,
                css,
                loadedFiles,
                undefined,
                entryDirs,
              );
              styleStats.push({
                initial: styleBundle.initial,
                stats: [
                  `${styleBundle.name}.css`,
                  styleBundle.name,
                  Buffer.byteLength(rewrittenCss, 'utf8'),
                  '-',
                ],
                hash: createHash('sha256').update(rewrittenCss).digest('hex'),
                isGlobalStyle: true,
              });
            } catch (err) {
              recordGlobalStyleDiags([
                {
                  category: 'error',
                  code: 0,
                  message: err instanceof Error ? err.message : String(err),
                  plugin: 'angular-sass',
                },
              ]);
            }
          }
          return styleStats;
        })();
        prebuildGlobalStylesPromise.catch(() => {});
        try {
          const prewarmedOpened = await prewarmedCompilerPromise;
          const uncompiledFallbackScss =
            prewarmedOpened?.getUncompiledExternalSassFiles?.() || [];
          needsPostBuildStartRebundle = uncompiledFallbackScss.length > 0;
          if (prewarmedOpened) {
            await devBundleState.rebuild(prewarmedOpened);
            if (typeof purgeMemory === 'function') purgeMemory();
          }
        } catch {
          prewarmedCompilerPromise = null;
        }
      }

      const bareSearchDirs = [appOptions.projectRoot, appOptions.workspaceRoot, process.cwd()];
      const aliasNames = linkedPkgs.missingNodeModulesAliases.map((a) => a.pkgName);
      const optimizeDepsIncludeSet = new Set();
      if (!prebundleDisabled) {
        for (const p of appOptions.polyfills) {
          if (
            !p.startsWith('.') &&
            !path.isAbsolute(p) &&
            !isSpecExcludedFromPrebundle(p, prebundleExclude) &&
            canResolveBareSpecifier(p, bareSearchDirs, aliasNames)
          ) {
            optimizeDepsIncludeSet.add(p);
          }
        }
        for (const inc of prebundleInclude) {
          if (!isSpecExcludedFromPrebundle(inc, prebundleExclude)) {
            optimizeDepsIncludeSet.add(inc);
          }
        }
        for (const pkg of linkedPkgs.jsPackageNames) {
          if (!isSpecExcludedFromPrebundle(pkg, prebundleExclude)) {
            optimizeDepsIncludeSet.add(pkg);
          }
        }
        for (const bareSpec of devBundleState.discoveredBareImports) {
          if (
            !isSpecExcludedFromPrebundle(bareSpec, prebundleExclude) &&
            canResolveBareSpecifier(bareSpec, bareSearchDirs, aliasNames)
          ) {
            optimizeDepsIncludeSet.add(bareSpec);
          }
        }
      }
      const optimizeDepsInclude = [...optimizeDepsIncludeSet];

      const customLogger = createAngularViteCustomLogger(
        createViteLogger,
        logger,
        Boolean(serveOptions.verbose),
        clearScreen,
        colors,
      );

      const updateHandlers = createDevServerUpdateHandlers({
        serveOptions,
        appOptions,
        logger,
        extensions,
        colors,
        progressEnabled,
        clearScreen,
        devBundleState,
        globalStyleState,
        polyfillPkgBytesCache,
        stateRef,
        logFormattedDiagnostics,
        announceServerUrlsAndShortcuts,
        recordGlobalStyleDiags,
        updateBaselineStats,
        diffStatsAgainstBaseline,
        sendGlobalStyleHmrUpdate,
      });

      const viteServer = await createServer({
        configFile: false,
        envDir: false,
        root: appOptions.workspaceRoot,
        base: normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`,
        mode: 'development',
        appType: 'custom',
        publicDir: false,
        ...(devBundleState.enabled ? { oxc: false } : {}),
        customLogger,
        clearScreen,
        cacheDir: path.join(
          appOptions.workspaceRoot,
          '.angular',
          'cache',
          'ngrs-vite-v1',
          serveOptions.projectName,
        ),
        define: Object.keys(defineMap).length > 0 ? defineMap : undefined,
        resolve: {
          preserveSymlinks: appOptions.preserveSymlinks,
          alias: [
            ...appOptions.fileReplacements.map((r) => ({
              find: r.replace,
              replacement: r.with,
            })),
            ...linkedPkgs.missingNodeModulesAliases.map((a) => ({
              find: a.pkgName,
              replacement: a.targetDir,
            })),
          ],
          conditions: getDevServerConditions(appOptions).browser,
        },
        ssr: {
          resolve: {
            conditions: getDevServerConditions(appOptions).server,
          },
        },
        ...(isRolldownVite
          ? { dev: { sourcemap: { css: Boolean(appOptions.sourceMap.styles ?? true) } } }
          : {}),
        css: {
          ...(!isRolldownVite
            ? { devSourcemap: Boolean(appOptions.sourceMap.styles ?? true) }
            : {}),
          preprocessorOptions: {
            scss: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
            sass: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
          },
        },
        optimizeDeps: {
          noDiscovery: prebundleDisabled,
          entries: prebundleDisabled
            ? undefined
            : devBundleState.hasChunks
              ? []
              : [toPosixPath(appOptions.browserEntry)],
          include:
            prebundleDisabled || optimizeDepsInclude.length === 0
              ? undefined
              : optimizeDepsInclude,
          exclude: prebundleExclude.length > 0 ? prebundleExclude : undefined,
        },
        plugins: [
          createDevServerPlugin(
            serveOptions,
            appOptions,
            extensions,
            globalStyleState,
            devBundleState,
            () => stateRef.activeCompiler,
          ),
          ...(extensions?.plugins || []),
          ...angular({
            tsconfig: appOptions.tsconfigPath,
            workspaceRoot: appOptions.workspaceRoot,
            fileReplacements: appOptions.fileReplacements,
            hmr: serveOptions.hmr,
            sourceMap: Boolean(appOptions.sourceMap.scripts ?? true),
            vendorSourceMap: Boolean(appOptions.sourceMap.vendor),
            typeCheck: typeCheckEnabled,
            deferTypecheck: useDeferredDevTypecheck,
            ...(serveOptions.checkers ? { checkers: serveOptions.checkers } : {}),
            ...(serveOptions.maxMemory ? { maxMemory: serveOptions.maxMemory } : {}),
            ...(serveOptions.fast || appOptions.fast ? { fast: true } : {}),
            inlineStyleLanguage: appOptions.inlineStyleLanguage,
            stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
            jit: !appOptions.aot,
            useRolldown: isRolldownVite,
            suppressViteDiagnosticsLog: true,
            devServerControlsReload: true,
            ...(prewarmedCompilerPromise
              ? { _prewarmedCompilerPromise: prewarmedCompilerPromise }
              : {}),
            onDeferredTypecheckReady(finishFn) {
              finishDeferredTypecheck = finishFn;
            },
            onCompilerReady(compiler) {
              stateRef.activeCompiler = compiler;
            },
            onDiagnostics(diags) {
              if (!stateRef.serverReady) {
                stateRef.initialDiagnostics = diags || [];
              }
            },
            ...updateHandlers,
          }),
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
              : (() => {
                  const isWin = process.platform === 'win32';
                  const normCmp = (s) => (isWin ? s.toLowerCase() : s);
                  const wsPrefix = normCmp(
                    `${toPosixPath(path.resolve(appOptions.workspaceRoot)).replace(/\/+$/, '')}/`,
                  );
                  let wsCanonPrefix = wsPrefix;
                  try {
                    wsCanonPrefix = normCmp(
                      `${toPosixPath(realpathNative(appOptions.workspaceRoot)).replace(/\/+$/, '')}/`,
                    );
                  } catch {}
                  const WS_IGNORED_SEG_RE =
                    /(?:^|\/)(?:\.angular|\.nx|dist|out-tsc|coverage|tmp)(?:\/|$)/;
                  return {
                    ignored: [
                      '**/node_modules/**',
                      '**/.git/**',
                      '**/.angular/**',
                      '**/.nx/**',
                      (watchedPath) => {
                        const posix = toPosixPath(String(watchedPath));
                        const cmp = normCmp(posix);
                        let rel = '';
                        if (cmp.startsWith(wsPrefix)) rel = posix.slice(wsPrefix.length);
                        else if (cmp.startsWith(wsCanonPrefix))
                          rel = posix.slice(wsCanonPrefix.length);
                        else return false;
                        return WS_IGNORED_SEG_RE.test(rel);
                      },
                    ],
                    ...(serveOptions.poll ? { usePolling: true, interval: serveOptions.poll } : {}),
                  };
                })(),
          fs: { allow: [...allowDirs] },
        },
      });

      await viteServer.listen();
      stateRef.activeViteServer = viteServer;

      if (serveOptions.watch !== false && typeof viteServer.watcher?.add === 'function') {
        const isLinuxInotify = process.platform === 'linux';
        const posixWsRoot = toPosixPath(path.resolve(appOptions.workspaceRoot)).replace(/\/+$/, '');
        const extraWatchDirs = new Set();
        const maybeWatchDir = (rawPath) => {
          if (!rawPath) return;
          const abs = path.resolve(appOptions.workspaceRoot, rawPath);
          const posixAbs = toPosixPath(abs);
          if (
            posixAbs.includes('/node_modules/') ||
            (!isLinuxInotify &&
              (posixAbs === posixWsRoot || posixAbs.startsWith(`${posixWsRoot}/`)))
          ) {
            return;
          }
          const dir =
            fs.existsSync(abs) && fs.statSync(abs).isDirectory() ? abs : path.dirname(abs);
          const posixDir = toPosixPath(dir);
          if (
            !posixDir.includes('/node_modules/') &&
            (isLinuxInotify ||
              (posixDir !== posixWsRoot && !posixDir.startsWith(`${posixWsRoot}/`))) &&
            fs.existsSync(dir)
          ) {
            extraWatchDirs.add(dir);
          }
        };
        if (isLinuxInotify && appOptions.projectSourceRoot) {
          maybeWatchDir(appOptions.projectSourceRoot);
          maybeWatchDir(appOptions.browserEntry);
        }
        for (const incDir of appOptions.stylePreprocessorOptions?.includePaths || []) {
          maybeWatchDir(incDir);
        }
        for (const resPath of stateRef.activeCompiler?.getAllResources?.() || []) {
          maybeWatchDir(resPath);
        }
        for (const emPath of stateRef.activeCompiler?.getEmittedSourcePaths?.() || []) {
          maybeWatchDir(emPath);
        }
        if (extraWatchDirs.size > 0) {
          viteServer.watcher.add([...extraWatchDirs]);
          if (isLinuxInotify && typeof viteServer.watcher.once === 'function') {
            await Promise.race([
              new Promise((resolve) => viteServer.watcher.once('ready', resolve)),
              new Promise((resolve) => setTimeout(resolve, 120)),
            ]);
          }
        }
      }

      if (
        devBundleState.enabled &&
        stateRef.activeCompiler &&
        (!devBundleState.hasChunks || needsPostBuildStartRebundle || hasCustomJsSass)
      ) {
        await devBundleState.rebuild(stateRef.activeCompiler);
      }

      if (typeof purgeMemory === 'function') purgeMemory();
      const prebuiltGlobalStyleStats = prebuildGlobalStylesPromise
        ? await prebuildGlobalStylesPromise
        : null;
      const [stats] = await Promise.all([
        collectFastDevServerStats(
          devBundleState,
          stateRef.activeCompiler,
          appOptions,
          prebuiltGlobalStyleStats ? undefined : recordGlobalStyleDiags,
          {
            tsconfigMappings: stateRef.cachedTsconfigMappings,
            polyfillPkgBytesCache,
            globalStyleState,
            ...(prebuiltGlobalStyleStats ? { cachedGlobalStyleStats: prebuiltGlobalStyleStats } : {}),
          },
        ),
        !asyncTypeCheck && typeof finishDeferredTypecheck === 'function'
          ? finishDeferredTypecheck()
          : Promise.resolve(),
      ]);

      const hasInitError = (stateRef.initialDiagnostics || []).some((d) => d.category === 'error');
      if (hasInitError && devBundleState.enabled) {
        devBundleState.clear();
        devBundleState.invalidateInVite(viteServer);
      }
      if (typeof purgeMemory === 'function') purgeMemory();
      return { server: viteServer, browserStats: hasInitError ? [] : stats };
    },
  );

  stateRef.activeViteServer = server;
  stateRef.serverReady = true;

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

  const baseServePath = serveOptions.servePath || appOptions.baseHref || '/';
  const normalizedBase = baseServePath.startsWith('/') ? baseServePath : `/${baseServePath}`;
  const addressInfo = server.httpServer?.address();
  const actualPort =
    typeof addressInfo === 'object' && addressInfo !== null ? addressInfo.port : serveOptions.port;
  const protocol = serveOptions.ssl ? 'https' : 'http';
  const displayHost =
    serveOptions.host === '0.0.0.0' || serveOptions.host === '::'
      ? 'localhost'
      : serveOptions.host;
  const baseUrl =
    server.resolvedUrls?.local?.[0] ||
    `${protocol}://${displayHost}:${actualPort}${
      normalizedBase.endsWith('/') ? normalizedBase : `${normalizedBase}/`
    }`;
  stateRef.resolvedPort = actualPort;
  stateRef.resolvedServerUrl = baseUrl;

  const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
  const mergedInitDiagnostics = [
    ...stateRef.initialDiagnostics,
    ...stateRef.globalStyleDiagnostics,
  ];
  const { warnings: initWarnings, errors: initErrors, firstError } = formatEsbuildDiagnostics(
    mergedInitDiagnostics,
    { rootDir: appOptions.workspaceRoot, colors },
  );
  const hasError = initErrors.length > 0;
  stateRef.hadError = hasError;

  if (hasError) {
    stateRef.serverAnnounced = false;
    logger.info(`Application bundle generation failed. [${durationSec} seconds]\n`);
    if (initWarnings.length > 0) logger.warn(initWarnings.join('\n'));
    logger.error(initErrors.join('\n'));
    if (serveOptions.watch !== false && progressEnabled) {
      logger.info('Watch mode enabled. Watching for file changes...');
    }
    if (server.ws) {
      server.ws.send({
        type: 'error',
        err: {
          message: initErrors.join('\n'),
          stack: '',
          id: firstError?.file,
          loc:
            firstError?.file && firstError?.line
              ? { file: firstError.file, line: firstError.line, column: firstError.column ?? 1 }
              : undefined,
          plugin: 'angular-compiler',
        },
      });
    }
    return { server, port: actualPort, baseUrl: '', success: false };
  }

  stateRef.serverAnnounced = true;
  updateBaselineStats(browserStats);
  const tableText = generateEsbuildBuildStatsTable(
    [browserStats, []],
    colors,
    true,
    false,
    undefined,
    serveOptions.verbose,
  );

  const logs = [];
  if (tableText) logs.push(tableText + '\n');
  logs.push(`Application bundle generation complete. [${durationSec} seconds]\n`);
  logger.info(logs.join('\n'));
  if (initWarnings.length > 0) logger.warn(initWarnings.join('\n'));
  if (serveOptions.watch !== false && progressEnabled) {
    logger.info('Watch mode enabled. Watching for file changes...');
  }
  announceServerUrlsAndShortcuts(server);

  if (asyncTypeCheck && typeof finishDeferredTypecheck === 'function') {
    const bgFinish = finishDeferredTypecheck;
    finishDeferredTypecheck = null;
    bgFinish()
      .then(() => {
        const bgDiags = [...(stateRef.initialDiagnostics || []), ...stateRef.globalStyleDiagnostics];
        const formattedBg = formatEsbuildDiagnostics(bgDiags, {
          rootDir: appOptions.workspaceRoot,
          colors,
        });
        if (formattedBg.warnings.length > 0) logger.warn(formattedBg.warnings.join('\n'));
        if (formattedBg.errors.length > 0) {
          stateRef.hadError = true;
          logger.error(formattedBg.errors.join('\n'));
          server.ws?.send({
            type: 'error',
            err: {
              message: formattedBg.firstError?.message || formattedBg.errors[0],
              stack: '',
              plugin: formattedBg.firstError?.plugin || 'angular-compiler',
              id: formattedBg.firstError?.file,
              loc: formattedBg.firstError?.loc,
            },
          });
        }
        if (typeof purgeMemory === 'function') purgeMemory();
      })
      .catch(() => {});
  }

  return { server, port: actualPort, baseUrl, success: true };
}

export const executeDevServerBuilder = createExecuteDevServerBuilder(startDevServer);
export const devServerBuilder = createBuilder(executeDevServerBuilder);
export {
  executeDevServerBuilder as executeDevServer,
  executeDevServerBuilder as serveApplication,
};
export default devServerBuilder;
