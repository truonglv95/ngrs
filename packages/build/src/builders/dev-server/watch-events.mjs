import path from 'node:path';
import { formatEsbuildDiagnostics } from '@ngrs/vite';
import { loadProxyConfiguration } from '../../proxy.mjs';
import {
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  withProgress,
} from '../../stats-table.mjs';
import { toPosixPath } from '../../workspace.mjs';
import { loadDevServerTsconfigPathMappings } from './helpers.mjs';
import { collectFastDevServerStats } from './initial-stats.mjs';

export async function startBunNativeDevServer({
  serveOptions,
  appOptions,
  logger,
  extensions,
  colors,
  startTime,
}) {
  let serveAngularWithBun;
  try {
    ({ serveAngularWithBun } = await import('@ngrs/bun/dev-server'));
  } catch {
    const fallbackUrl = new URL('../../../../bun/src/dev-server.mjs', import.meta.url);
    ({ serveAngularWithBun } = await import(fallbackUrl.href));
  }

  const proxyEntries = serveOptions.proxyConfig
    ? await loadProxyConfiguration(serveOptions.proxyConfig, appOptions.workspaceRoot)
    : [];

  const mappedStyles = (appOptions.globalStyles || []).flatMap((b) =>
    (b.files || []).map((f) => ({
      input: f,
      bundleName: b.name,
      inject: b.initial !== false,
    })),
  );
  const mappedScripts = (appOptions.globalScripts || []).flatMap((b) =>
    (b.files || []).map((f) => ({
      input: f,
      bundleName: b.name,
      inject: b.initial !== false,
    })),
  );
  const resolvedIndexInput = appOptions.indexHtmlOptions?.input || appOptions.indexHtml;

  const bunStarted = await serveAngularWithBun({
    workspaceRoot: appOptions.workspaceRoot,
    projectRoot: appOptions.projectRoot,
    tsconfig: appOptions.tsconfigPath || appOptions.tsConfig,
    browser: appOptions.browserEntry || appOptions.browser,
    index: resolvedIndexInput ? { input: resolvedIndexInput } : false,
    polyfills: appOptions.polyfills,
    styles: mappedStyles,
    scripts: mappedScripts,
    assets: appOptions.assets,
    ssr: Boolean(appOptions.ssr || appOptions.outputMode === 'server'),
    serverEntry: appOptions.serverEntry || appOptions.ssrEntry,
    styleIncludePaths: appOptions.stylePreprocessorOptions?.includePaths,
    fileReplacements: appOptions.fileReplacements,
    externalDependencies: appOptions.externalDependencies,
    define: { ...(appOptions.define || {}), ...(serveOptions.define || {}) },
    headers: serveOptions.headers,
    port: serveOptions.port,
    host: serveOptions.host,
    ssl: serveOptions.ssl,
    sslKey: serveOptions.sslKey,
    sslCert: serveOptions.sslCert,
    servePath: serveOptions.servePath,
    baseHref: appOptions.baseHref,
    hmr: serveOptions.hmr,
    liveReload: serveOptions.liveReload,
    watch: serveOptions.watch,
    sourceMap: Boolean(appOptions.sourceMap?.scripts ?? appOptions.sourceMap ?? true),
    typeCheck: serveOptions.typeCheck,
    fast: serveOptions.fast ?? appOptions.fast,
    checkers: serveOptions.checkers ?? appOptions.checkers,
    maxMemory: serveOptions.maxMemory ?? appOptions.maxMemory,
    proxyEntries,
    externalAliasMap: extensions?.externalAliasMap,
    customFetch: extensions?.customFetch,
    transformIndexHtml: extensions?.transformIndexHtml,
    onWatchUpdate(evt) {
      if (evt.kind === 'hmr') {
        logger.info('Component update sent to client(s).');
      } else if (evt.kind === 'full-reload') {
        logger.info('Page reload sent to client(s).');
      }
      extensions?._onWatchBuildResult?.({
        success: evt.success,
        port: bunStarted.port,
        baseUrl: bunStarted.baseUrl,
      });
    },
  });

  if (bunStarted.diagnostics?.length) {
    const { warnings, errors } = formatEsbuildDiagnostics(bunStarted.diagnostics, {
      rootDir: appOptions.workspaceRoot,
      colors,
    });
    if (warnings.length > 0) logger.warn(warnings.join('\n'));
    if (errors.length > 0) logger.error(errors.join('\n'));
  }

  const elapsedSec = ((performance.now() - startTime) / 1000).toFixed(3);
  logger.info(`\nApplication bundle generation complete. [${elapsedSec} seconds]\n`);
  logger.info(`  ➜  Local (Bun):   ${bunStarted.baseUrl}`);

  return {
    success: bunStarted.success,
    port: bunStarted.port,
    baseUrl: bunStarted.baseUrl,
    server: bunStarted.server,
  };
}

export function createDevServerUpdateHandlers({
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
}) {
  return {
    wrapDevServerRebuild(info, action) {
      if (!stateRef.serverReady) return action();
      if (clearScreen) console.clear();
      if (serveOptions.verbose && info?.file) {
        logger.info(
          `Changes detected in ${toPosixPath(path.relative(appOptions.workspaceRoot, info.file))}`,
        );
      }
      if (info?.kind === 'tsconfig') {
        stateRef.cachedTsconfigMappings = null;
        devBundleState.clearResolveCaches();
      }
      return withProgress(
        'Changes detected. Rebuilding...',
        progressEnabled,
        colors,
        logger,
        action,
      );
    },

    async prepareDevServerUpdate(event) {
      if (!stateRef.serverReady) return null;
      stateRef.cachedTsconfigMappings ??= loadDevServerTsconfigPathMappings(
        appOptions.tsconfigPath || path.join(appOptions.workspaceRoot, 'tsconfig.app.json'),
      );

      if (event.kind === 'style-update') {
        const nextGlobalDiags = [];
        const styleErrors = [];
        const freshStats = await collectFastDevServerStats(
          devBundleState,
          stateRef.activeCompiler,
          appOptions,
          (ds) => {
            for (const d of ds || []) nextGlobalDiags.push(d);
          },
          {
            tsconfigMappings: stateRef.cachedTsconfigMappings,
            polyfillPkgBytesCache,
            styleErrors,
            globalStyleState,
          },
        );
        if (styleErrors.length > 0) {
          return { hasErrors: true, styleErrors, diagnostics: nextGlobalDiags };
        }
        stateRef.globalStyleDiagnostics = nextGlobalDiags;
        const compilerDiags = stateRef.activeCompiler?.getDiagnostics?.() || [];
        if (compilerDiags.some((d) => d.category === 'error')) {
          return { hasErrors: true, compilerDiags };
        }
        if (!stateRef.serverAnnounced) {
          if (devBundleState.enabled) {
            await devBundleState.rebuild(stateRef.activeCompiler);
            devBundleState.invalidateInVite(stateRef.activeViteServer);
          }
          const recoveredStats = await collectFastDevServerStats(
            devBundleState,
            stateRef.activeCompiler,
            appOptions,
            undefined,
            {
              tsconfigMappings: stateRef.cachedTsconfigMappings,
              polyfillPkgBytesCache,
              cachedGlobalStyleStats: freshStats.filter((s) => s.isGlobalStyle),
              globalStyleState,
            },
          );
          updateBaselineStats(recoveredStats);
          return { hasErrors: false, freshStats: recoveredStats, compilerDiags };
        }
        return {
          hasErrors: false,
          ...diffStatsAgainstBaseline(freshStats),
          compilerDiags,
        };
      }

      if (event.hasErrors) return null;

      if (event.kind === 'component-update') {
        devBundleState.dirty = true;
        devBundleState.invalidateInVite(stateRef.activeViteServer);
        devBundleState.touchComponentChunkForHmr(stateRef.activeCompiler, event.file);
      } else if (devBundleState.enabled) {
        await devBundleState.rebuild(stateRef.activeCompiler);
        devBundleState.invalidateInVite(stateRef.activeViteServer);
      }

      const touchesGlobalStyles =
        Boolean(event.alsoUpdatedGlobalStyles) || globalStyleState.touchesFile(event.file);
      if (touchesGlobalStyles) event.alsoUpdatedGlobalStyles = true;
      const needFreshGlobalStyles =
        !stateRef.serverAnnounced || touchesGlobalStyles || !stateRef.cachedGlobalStyleStats;
      if (needFreshGlobalStyles) stateRef.globalStyleDiagnostics = [];

      const freshStats = await collectFastDevServerStats(
        devBundleState,
        stateRef.activeCompiler,
        appOptions,
        needFreshGlobalStyles ? recordGlobalStyleDiags : undefined,
        {
          tsconfigMappings: stateRef.cachedTsconfigMappings,
          polyfillPkgBytesCache,
          cachedGlobalStyleStats: needFreshGlobalStyles ? null : stateRef.cachedGlobalStyleStats,
          globalStyleState,
        },
      );
      if (!stateRef.serverAnnounced) {
        updateBaselineStats(freshStats);
        return { freshStats };
      }
      return diffStatsAgainstBaseline(freshStats);
    },

    onDevServerUpdate(event, prepared) {
      if (!stateRef.serverReady) return;
      const rebuildSec = ((event.durationMs ?? 0) / 1000).toFixed(3);

      const recoveredFromUnannounced =
        !stateRef.serverAnnounced &&
        !event.hasErrors &&
        event.kind !== 'error' &&
        !prepared?.hasErrors;
      if (recoveredFromUnannounced) {
        stateRef.hadError = false;
        stateRef.serverAnnounced = true;
        stateRef.activeViteServer?.ws?.send({ type: 'update', updates: [] });
        const freshStats = prepared?.freshStats || [];
        const allCleanDiags = [
          ...(event.diagnostics ||
            prepared?.compilerDiags ||
            stateRef.activeCompiler?.getDiagnostics?.() ||
            []),
          ...stateRef.globalStyleDiagnostics,
        ];
        const tableStr = generateEsbuildBuildStatsTable(
          [freshStats, []],
          colors,
          true,
          false,
          undefined,
          serveOptions.verbose,
        );
        const logsOut = [];
        if (tableStr) logsOut.push(tableStr + '\n');
        logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
        logger.info(logsOut.join('\n'));
        logFormattedDiagnostics(allCleanDiags);
        if (stateRef.activeViteServer) {
          announceServerUrlsAndShortcuts(stateRef.activeViteServer);
          if (serveOptions.liveReload !== false) {
            stateRef.activeViteServer.ws?.send({ type: 'full-reload', path: '*' });
          }
        }
        extensions?._onWatchBuildResult?.({
          success: true,
          port: stateRef.resolvedPort,
          baseUrl: stateRef.resolvedServerUrl,
        });
        return;
      }

      if (event.kind === 'component-update') {
        const changedStats = prepared?.changedStats || [];
        const unchangedCount = prepared?.unchangedCount ?? 0;
        const logsOut = [];
        if (changedStats.length > 0) {
          const tableStr = generateEsbuildBuildStatsTable(
            [changedStats, []],
            colors,
            unchangedCount === 0,
            false,
            undefined,
            serveOptions.verbose,
          );
          if (tableStr) logsOut.push(tableStr + '\n');
        } else if (event.isStylesheetResource) {
          logsOut.push('\nComponent stylesheet(s) changed.\n');
        }
        logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
        logger.info(logsOut.join('\n'));
        logFormattedDiagnostics([
          ...(event.diagnostics || []),
          ...stateRef.globalStyleDiagnostics,
        ]);
        if (stateRef.hadError && stateRef.activeViteServer?.ws) {
          stateRef.hadError = false;
          stateRef.activeViteServer.ws.send({ type: 'update', updates: [] });
        }
        logger.info('Component update sent to client(s).');
        if (event.alsoUpdatedGlobalStyles) {
          sendGlobalStyleHmrUpdate();
          logger.info('Stylesheet update sent to client(s).');
        }
        extensions?._onWatchBuildResult?.({
          success: true,
          port: stateRef.resolvedPort,
          baseUrl: stateRef.resolvedServerUrl,
        });
      } else if (event.kind === 'style-update') {
        if (prepared?.hasErrors) {
          stateRef.hadError = true;
          logger.info(`Application bundle generation failed. [${rebuildSec} seconds]\n`);
          if (prepared.compilerDiags) {
            logFormattedDiagnostics([
              ...prepared.compilerDiags,
              ...stateRef.globalStyleDiagnostics,
            ]);
          } else {
            if (prepared.diagnostics?.length) logFormattedDiagnostics(prepared.diagnostics);
            const errText = (prepared.styleErrors || [])
              .map((m) => formatBuildMessage(m, 'error', colors))
              .join('\n');
            if (errText) logger.error(errText);
            stateRef.activeViteServer?.ws?.send({
              type: 'error',
              err: {
                message: errText || 'Stylesheet compilation failed.',
                stack: '',
                id: event.file,
                plugin: 'angular-sass',
              },
            });
          }
          extensions?._onWatchBuildResult?.({
            success: false,
            port: stateRef.resolvedPort,
            baseUrl: stateRef.serverAnnounced ? stateRef.resolvedServerUrl : '',
          });
          return;
        }

        const changedStats = prepared?.changedStats || [];
        const unchangedCount = prepared?.unchangedCount ?? 0;
        const logsOut = [];
        if (changedStats.length > 0) {
          const tableStr = generateEsbuildBuildStatsTable(
            [changedStats, []],
            colors,
            unchangedCount === 0,
            false,
            undefined,
            serveOptions.verbose,
          );
          if (tableStr) logsOut.push(tableStr + '\n');
        } else {
          logsOut.push('\nNo output file changes.\n');
        }
        logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
        logger.info(logsOut.join('\n'));
        logFormattedDiagnostics([
          ...(prepared?.compilerDiags || stateRef.activeCompiler?.getDiagnostics?.() || []),
          ...stateRef.globalStyleDiagnostics,
        ]);
        if (stateRef.hadError && stateRef.activeViteServer?.ws) {
          stateRef.hadError = false;
          stateRef.activeViteServer.ws.send({ type: 'update', updates: [] });
        }
        sendGlobalStyleHmrUpdate();
        logger.info('Stylesheet update sent to client(s).');
        extensions?._onWatchBuildResult?.({
          success: true,
          port: stateRef.resolvedPort,
          baseUrl: stateRef.resolvedServerUrl,
        });
      } else if (event.kind === 'reload') {
        const rebuildDiags = [
          ...(event.diagnostics || stateRef.activeCompiler?.getDiagnostics?.() || []),
          ...stateRef.globalStyleDiagnostics,
        ];
        if (event.hasErrors) {
          stateRef.hadError = true;
          logger.info(`Application bundle generation failed. [${rebuildSec} seconds]\n`);
          logFormattedDiagnostics(rebuildDiags);
          extensions?._onWatchBuildResult?.({
            success: false,
            port: stateRef.resolvedPort,
            baseUrl: stateRef.serverAnnounced ? stateRef.resolvedServerUrl : '',
          });
        } else {
          const wasInErrorState = stateRef.hadError;
          const changedStats = prepared?.changedStats || [];
          const unchangedCount = prepared?.unchangedCount ?? 0;
          const removedCount = prepared?.removedCount ?? 0;
          const hasOutputChanges = changedStats.length > 0 || removedCount > 0;
          const logsOut = [];
          if (changedStats.length > 0) {
            const tableStr = generateEsbuildBuildStatsTable(
              [changedStats, []],
              colors,
              unchangedCount === 0,
              false,
              undefined,
              serveOptions.verbose,
            );
            if (tableStr) logsOut.push(tableStr + '\n');
          } else {
            logsOut.push('\nNo output file changes.\n');
          }
          logsOut.push(`Application bundle generation complete. [${rebuildSec} seconds]\n`);
          logger.info(logsOut.join('\n'));
          logFormattedDiagnostics(rebuildDiags);
          if (wasInErrorState && stateRef.activeViteServer?.ws) {
            stateRef.hadError = false;
            stateRef.activeViteServer.ws.send({ type: 'update', updates: [] });
          }
          if ((wasInErrorState || hasOutputChanges) && serveOptions.liveReload !== false) {
            stateRef.activeViteServer?.ws?.send({ type: 'full-reload', path: '*' });
            logger.info('Page reload sent to client(s).');
          }
          extensions?._onWatchBuildResult?.({
            success: true,
            port: stateRef.resolvedPort,
            baseUrl: stateRef.resolvedServerUrl,
          });
        }
      } else if (event.kind === 'error' && event.message) {
        stateRef.hadError = true;
        logger.info(`Application bundle generation failed. [${rebuildSec} seconds]\n`);
        logger.error(formatBuildMessage(event.message, 'error', colors));
        extensions?._onWatchBuildResult?.({
          success: false,
          port: stateRef.resolvedPort,
          baseUrl: stateRef.serverAnnounced ? stateRef.resolvedServerUrl : '',
        });
      }
    },
  };
}
