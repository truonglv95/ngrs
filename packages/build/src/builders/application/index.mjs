import fs from 'node:fs';
import { mkdir, rm } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { formatEsbuildDiagnostics } from '@ngrs/vite';
import { hasWorkspacePostCss } from '@ngrs/compiler/shared/postcss.mjs';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import {
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  resolveColorsOption,
  withProgress,
} from '../../stats-table.mjs';
import {
  interpolateNxTokens,
  isSubDirectory,
  loadWorkspace,
  normalizeApplicationOptions,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';
import {
  executeBunNativeBrowserBuild,
  executeBunNativeServerBuild,
  resolvePolyfillImportSpecifier,
} from './bun-bundler.mjs';
import {
  COMPILER_CACHE_VERSION,
  loadDirectRolldown,
  prepareOpenedApplicationCompiler,
  VIRTUAL_ENTRY_ID,
  VIRTUAL_POLYFILLS_ID,
} from './compiler-host.mjs';
import { compileGlobalScriptBundle, compileGlobalStyleBundle } from './global-styles.mjs';
import { finalizeApplicationBuildArtifacts } from './post-process.mjs';
import {
  executeDirectRolldownBrowserBuild,
  executeDirectRolldownServerBuild,
} from './rolldown-bundler.mjs';
import { executeViteFallbackBrowserBuild } from './vite-bundler.mjs';

const localRequire = createRequire(import.meta.url);
const { NgrsProgram, purgeMemory } = localRequire('@ngrs/compiler');

export {
  COMPILER_CACHE_VERSION,
  compileGlobalStyleBundle,
  loadDirectRolldown,
  resolvePolyfillImportSpecifier,
};

/**
 * Executes a single production/development browser (and optional server) build for a normalized
 * `@ngrs/build` application configuration.
 */
export async function executeApplicationBuild(
  appOptions,
  logger = createConsoleLogger(appOptions.verbose),
  extensions = {},
) {
  const colors = resolveColorsOption(appOptions.colors);
  const progressTitle = extensions?.rebuild ? 'Changes detected. Rebuilding...' : 'Building...';
  const startTime = performance.now();
  const { outputOptions } = appOptions;
  const browserOutDir = outputOptions.browserDir;

  const compilerWarnings = [];
  const compilerErrors = [];

  const recordDiagnostics = (diags) => {
    const formatted = formatEsbuildDiagnostics(diags, {
      rootDir: appOptions.workspaceRoot,
      colors,
    });
    for (const w of formatted.warnings) {
      if (!compilerWarnings.includes(w)) compilerWarnings.push(w);
    }
    for (const e of formatted.errors) {
      if (!compilerErrors.includes(e)) compilerErrors.push(e);
    }
  };

  let executionOutcome;
  try {
    executionOutcome = await withProgress(
      progressTitle,
      appOptions.progress ?? true,
      colors,
      logger,
      async () => {
        let collectedComponentStyles = [];
        const hasComponentStyleBudget =
          Array.isArray(appOptions.budgets) &&
          appOptions.budgets.some((b) => b?.type === 'anyComponentStyle');
        const hasCustomJsSass = Boolean(
          appOptions.stylePreprocessorOptions?.sass?.functions !== undefined ||
            appOptions.stylePreprocessorOptions?.sass?.importers !== undefined,
        );
        const workspaceUsesPostCss = hasWorkspacePostCss(
          appOptions.projectRoot,
          appOptions.workspaceRoot,
        );
        const shouldBuildServer = Boolean(
          (appOptions.ssr ||
            appOptions.prerender ||
            appOptions.appShell ||
            appOptions.outputMode === 'server' ||
            appOptions.outputMode === 'static') &&
            (appOptions.serverEntry || appOptions.ssrEntry) &&
            fs.existsSync(appOptions.serverEntry || appOptions.ssrEntry),
        );
        const serverInputs = {};
        let primaryServerStem = 'server';
        if (shouldBuildServer) {
          const primaryServer = appOptions.serverEntry || appOptions.ssrEntry;
          primaryServerStem = path.basename(primaryServer).replace(/\.[cm]?[jt]sx?$/, '');
          serverInputs[primaryServerStem] = primaryServer;
          if (
            appOptions.ssrEntry &&
            appOptions.ssrEntry !== primaryServer &&
            fs.existsSync(appOptions.ssrEntry)
          ) {
            const ssrStem = path.basename(appOptions.ssrEntry).replace(/\.[cm]?[jt]sx?$/, '');
            serverInputs[ssrStem] = appOptions.ssrEntry;
          }
          if (appOptions.serverRoutesEntry && fs.existsSync(appOptions.serverRoutesEntry)) {
            serverInputs['app.routes.server'] = appOptions.serverRoutesEntry;
          }
        }

        const resolvedTsconfig = appOptions.tsconfigPath
          ? path.resolve(appOptions.workspaceRoot, appOptions.tsconfigPath)
          : path.resolve(appOptions.workspaceRoot, 'tsconfig.app.json');
        const programOpts = {
          fileReplacements: (appOptions.fileReplacements || []).map((entry) => ({
            replace: path.resolve(appOptions.workspaceRoot, entry.replace),
            with: path.resolve(appOptions.workspaceRoot, entry.with),
          })),
          hmr: false,
          workspaceRoot: appOptions.workspaceRoot,
          sourceMap: Boolean(appOptions.sourceMap.scripts),
          compilationMode: 'full',
          emitDts: false,
          deferTypecheck: true,
          oneShot: true,
          trackResources: hasComponentStyleBudget || hasCustomJsSass || workspaceUsesPostCss,
          inlineStyleLanguage: appOptions.inlineStyleLanguage,
          styleIncludePaths: (appOptions.stylePreprocessorOptions?.includePaths || []).map((p) =>
            path.resolve(appOptions.workspaceRoot, p),
          ),
          disableNativeExternalSass: hasCustomJsSass,
          ...(shouldBuildServer ? { extraRootNames: Object.values(serverInputs) } : {}),
          ...(appOptions.fast ? { fast: true } : {}),
          ...(appOptions.checkers ? { checkers: appOptions.checkers } : {}),
          ...(appOptions.maxMemory ? { maxMemory: appOptions.maxMemory } : {}),
          ...(appOptions.optimization.scripts
            ? { supportTestBed: false, supportJitMode: !appOptions.aot }
            : {}),
        };

        const useBunNativeBundler =
          appOptions.bundler === 'bun' &&
          typeof globalThis.Bun?.build === 'function' &&
          !appOptions.watch &&
          !(Array.isArray(extensions?.plugins) && extensions.plugins.length > 0);
        const canTryDirectRolldown =
          !useBunNativeBundler &&
          !appOptions.watch &&
          !(Array.isArray(extensions?.plugins) && extensions.plugins.length > 0);
        const prewarmedCompilerPromise =
          !appOptions.watch && typeof NgrsProgram?.openAsync === 'function'
            ? NgrsProgram.openAsync(resolvedTsconfig, programOpts)
            : null;
        prewarmedCompilerPromise?.catch(() => {});

        const directRolldownPromise = canTryDirectRolldown
          ? loadDirectRolldown()
          : Promise.resolve(null);
        directRolldownPromise.catch(() => {});

        const styleContexts = appOptions.globalStyles.map(() => ({
          loadedFiles: new Set(),
          entryDirs: [],
        }));
        const prebuildAssetsPromise = resolveAssets(appOptions.assets, appOptions.workspaceRoot);
        const prebuildGlobalStylesPromise = prebuildAssetsPromise.then((resolvedAssetFiles) =>
          Promise.all(
            appOptions.globalStyles.map((styleBundle, idx) => {
              styleContexts[idx].resolvedAssets = resolvedAssetFiles;
              return compileGlobalStyleBundle(
                styleBundle,
                appOptions,
                recordDiagnostics,
                styleContexts[idx],
              );
            }),
          ),
        );
        const prebuildGlobalScriptsPromise = Promise.all(
          appOptions.globalScripts.map((scriptBundle) =>
            compileGlobalScriptBundle(scriptBundle, appOptions),
          ),
        );
        prebuildGlobalStylesPromise.catch(() => {});
        prebuildGlobalScriptsPromise.catch(() => {});
        prebuildAssetsPromise.catch(() => {});

        if (
          outputOptions.clean &&
          outputOptions.base !== appOptions.workspaceRoot &&
          isSubDirectory(appOptions.workspaceRoot, outputOptions.base)
        ) {
          await rm(outputOptions.base, { recursive: true, force: true });
        }
        await mkdir(browserOutDir, { recursive: true });

        const hashBundles =
          appOptions.outputHashing === 'all' || appOptions.outputHashing === 'bundles';
        const hashMedia =
          appOptions.outputHashing === 'all' || appOptions.outputHashing === 'media';

        const entryInputs = {
          ...(appOptions.polyfills.length > 0 ? { polyfills: VIRTUAL_POLYFILLS_ID } : {}),
          main: VIRTUAL_ENTRY_ID,
        };

        const defineMap = {
          ...(appOptions.optimization.scripts
            ? {
                ngDevMode: 'false',
                ngI18nClosureMode: 'false',
                ...(appOptions.aot !== false ? { ngJitMode: 'false' } : {}),
              }
            : {}),
          ngServerMode: 'false',
          ...(appOptions.define || {}),
        };

        const externalPatterns = appOptions.externalDependencies.map(
          (dep) => new RegExp(`^${dep.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?:$|\\/)`),
        );

        const browserBundlerOptions = {
          input: entryInputs,
          external: externalPatterns.length > 0 ? externalPatterns : undefined,
          output: {
            format: 'es',
            entryFileNames: hashBundles ? '[name]-[hash].js' : '[name].js',
            chunkFileNames: appOptions.namedChunks
              ? hashBundles
                ? '[name]-[hash].js'
                : '[name].js'
              : hashBundles
                ? 'chunk-[hash].js'
                : 'chunk-[name].js',
            assetFileNames: hashMedia
              ? `${outputOptions.media}/[name]-[hash][extname]`
              : `${outputOptions.media}/[name][extname]`,
          },
        };

        const directRolldownMod = await directRolldownPromise;
        const readyCompilerPromise =
          useBunNativeBundler || directRolldownMod
            ? prepareOpenedApplicationCompiler({
                prewarmedCompilerPromise,
                resolvedTsconfig,
                programOpts,
                appOptions,
                hasComponentStyleBudget,
                hasCustomJsSass,
                workspaceUsesPostCss,
                setCollectedStyles(styles) {
                  collectedComponentStyles = styles;
                },
              })
            : null;
        readyCompilerPromise?.catch(() => {});

        let prebuiltServerOut = null;
        let buildOutput;
        if (useBunNativeBundler || directRolldownMod) {
          const browserP = useBunNativeBundler
            ? executeBunNativeBrowserBuild({
                appOptions,
                browserOutDir,
                hashBundles,
                hashMedia,
                outputOptions,
                defineMap,
                resolvedTsconfig,
                readyCompilerPromise,
                deferTypecheckJoinToCaller: shouldBuildServer,
                recordDiagnostics,
                compilerErrors,
              })
            : executeDirectRolldownBrowserBuild({
                rolldownMod: directRolldownMod,
                appOptions,
                browserOutDir,
                entryInputs,
                externalPatterns,
                defineMap,
                browserBundlerOptions,
                resolvedTsconfig,
                readyCompilerPromise,
                deferTypecheckJoinToCaller: shouldBuildServer,
                recordDiagnostics,
                compilerErrors,
              });

          if (shouldBuildServer) {
            await mkdir(outputOptions.serverDir, { recursive: true });
            const serverP = useBunNativeBundler
              ? executeBunNativeServerBuild({
                  appOptions,
                  serverOutDir: outputOptions.serverDir,
                  serverInputs,
                  defineMap,
                  resolvedTsconfig,
                  readyCompilerPromise,
                  compilerErrors,
                })
              : executeDirectRolldownServerBuild({
                  rolldownMod: directRolldownMod,
                  appOptions,
                  serverOutDir: outputOptions.serverDir,
                  serverInputs,
                  externalPatterns,
                  defineMap,
                  resolvedTsconfig,
                  readyCompilerPromise,
                  recordDiagnostics,
                  compilerErrors,
                });
            serverP.catch(() => {});
            [buildOutput, prebuiltServerOut] = await Promise.all([browserP, serverP]);
            const ready = await readyCompilerPromise;
            const diags = await ready.finishTypecheck();
            if (typeof purgeMemory === 'function') purgeMemory();
            recordDiagnostics(diags);
            if (compilerErrors.length > 0) {
              throw new Error(compilerErrors.join('\n'));
            }
          } else {
            buildOutput = await browserP;
          }
        } else {
          buildOutput = await executeViteFallbackBrowserBuild({
            appOptions,
            browserOutDir,
            defineMap,
            browserBundlerOptions,
            prewarmedCompilerPromise,
            hasComponentStyleBudget,
            onComponentStylesCollected(styles) {
              collectedComponentStyles = styles;
            },
            recordDiagnostics,
            extensions,
          });
        }

        return finalizeApplicationBuildArtifacts({
          appOptions,
          outputOptions,
          browserOutDir,
          hashBundles,
          hashMedia,
          buildOutput,
          prebuiltServerOut,
          shouldBuildServer,
          serverInputs,
          primaryServerStem,
          defineMap,
          prebuildGlobalStylesPromise,
          prebuildGlobalScriptsPromise,
          prebuildAssetsPromise,
          styleContexts,
          collectedComponentStyles,
          compilerErrors,
          recordDiagnostics,
          logger,
          extensions,
        });
      },
    );
  } catch (err) {
    const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
    const rawMsg = err instanceof Error ? err.message : String(err);
    logger.info(`Application bundle generation failed. [${durationSec} seconds]\n`);
    const allErrors = compilerErrors.length > 0 ? compilerErrors : [rawMsg];
    if (compilerWarnings.length > 0) {
      logger.warn(compilerWarnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
    }
    logger.error(allErrors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
    return {
      success: false,
      outputPath: outputOptions.base,
      browserOutputPath: browserOutDir,
      errors: allErrors,
    };
  }

  const {
    budgetChunks,
    budgetAssets,
    budgetResults,
    browserStats,
    serverStats,
    showTransferSizes,
    analyzeReportPath,
  } = executionOutcome;

  const warnings = [...compilerWarnings];
  const errors = [...compilerErrors];
  let hasBudgetError = false;
  for (const br of budgetResults) {
    if (br.severity === 'error') {
      hasBudgetError = true;
      errors.push(br.message);
    } else {
      warnings.push(br.message);
    }
  }

  const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
  const initialTotal = budgetChunks
    .filter((c) => c.initial)
    .flatMap((c) => c.files)
    .reduce((sum, f) => {
      const asset = budgetAssets.find((a) => a.name === f && !a.componentStyle);
      return sum + (asset?.size ?? 0);
    }, 0);

  const hasError = hasBudgetError || errors.length > 0;
  const tableText = hasError
    ? ''
    : generateEsbuildBuildStatsTable(
        [browserStats, serverStats],
        colors,
        true,
        showTransferSizes,
        budgetResults,
        appOptions.verbose,
      );

  const logs = [];
  if (tableText) logs.push(tableText + '\n');
  logs.push(
    `Application bundle generation ${hasError ? 'failed' : 'complete'}. [${durationSec} seconds]\n`,
  );
  logger.info(logs.join('\n'));

  if (warnings.length > 0) {
    logger.warn(warnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
  }
  if (errors.length > 0) {
    logger.error(errors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
  }

  if (appOptions.watch && !extensions?.rebuild && (appOptions.progress ?? true)) {
    logger.info('Watch mode enabled. Watching for file changes...');
  }
  if (!hasError && !extensions?.skipOutputLocationLog) {
    logger.info(`Output location: ${outputOptions.base}\n`);
    if (analyzeReportPath) logger.info(`Bundle analysis report: ${analyzeReportPath}\n`);
  }

  return {
    success: !hasError,
    outputPath: outputOptions.base,
    browserOutputPath: browserOutDir,
    ...(analyzeReportPath ? { analyzeReportPath } : {}),
    stats: { chunks: budgetChunks, assets: budgetAssets, initialTotalBytes: initialTotal },
    budgetResults,
  };
}

/**
 * Architect-compatible `buildApplication` async generator (`@ngrs/build:application`,
 * `@ngrs/build:browser-esbuild`, `@ngrs/build:browser`).
 */
export async function* buildApplication(options = {}, context = {}, extensions) {
  const workspaceRoot = path.resolve(
    context?.workspaceRoot || context?.root || options?.workspaceRoot || process.cwd(),
  );
  const logger =
    context?.logger || createConsoleLogger(Boolean(options?.verbose ?? context?.isVerbose));

  let projectName = context?.target?.project || context?.projectName || options?.project;
  let projectMetadata = {};
  let loadedWorkspace = null;

  if (context?.projectsConfigurations?.projects) {
    loadedWorkspace = {
      version: context.projectsConfigurations.version ?? 2,
      defaultProject: context.nxJsonConfiguration?.defaultProject,
      projects: context.projectsConfigurations.projects,
      nxJson: context.nxJsonConfiguration,
      _workspaceRoot: workspaceRoot,
    };
    projectName = resolveProjectName(loadedWorkspace, projectName);
    projectMetadata = loadedWorkspace.projects[projectName] || {};
  } else if (context?.getProjectMetadata && projectName) {
    projectMetadata = await context.getProjectMetadata(projectName);
  } else {
    try {
      const loaded = await loadWorkspace(workspaceRoot);
      loadedWorkspace = loaded.workspace;
      projectName = resolveProjectName(loaded.workspace, projectName);
      projectMetadata = loaded.workspace.projects[projectName] || {};
    } catch {
      projectName = projectName || 'app';
    }
  }

  let effectiveOptions = { ...(options || {}) };
  delete effectiveOptions.workspaceRoot;
  delete effectiveOptions.project;
  const requestedConfig =
    context?.target?.configuration || context?.configurationName || effectiveOptions.configuration;
  delete effectiveOptions.configuration;

  if (!effectiveOptions.tsConfig) {
    const targetName = context?.target?.target || context?.targetName || 'build';
    const targetSpec = {
      project: projectName,
      target: targetName,
      ...(requestedConfig ? { configuration: requestedConfig } : {}),
    };
    if (loadedWorkspace) {
      const targets =
        loadedWorkspace.projects?.[projectName]?.architect ||
        loadedWorkspace.projects?.[projectName]?.targets ||
        {};
      if (targets[targetName]) {
        effectiveOptions = {
          ...resolveTargetOptions(loadedWorkspace, targetSpec, 'production'),
          ...effectiveOptions,
        };
      }
    } else if (typeof context?.getTargetOptions === 'function') {
      try {
        effectiveOptions = {
          ...((await context.getTargetOptions(targetSpec)) || {}),
          ...effectiveOptions,
        };
      } catch {}
    }
  }

  effectiveOptions = interpolateNxTokens(effectiveOptions, {
    projectRoot: projectMetadata.root ?? '',
    projectName,
    workspaceRoot,
  });

  const normalized = normalizeApplicationOptions(
    effectiveOptions,
    projectMetadata,
    workspaceRoot,
    projectName,
  );

  yield await executeApplicationBuild(normalized, logger, extensions);
  if (!normalized.watch) return;

  let closed = false;
  let watcher;
  let resolveNext;
  const stopWatching = () => {
    closed = true;
    watcher?.close();
    resolveNext?.();
  };
  context?.addTeardown?.(stopWatching);

  const watchDir = fs.existsSync(normalized.projectSourceRoot)
    ? normalized.projectSourceRoot
    : normalized.projectRoot;

  let debounceTimer = null;
  watcher = fs.watch(watchDir, { recursive: true }, (_event, filename) => {
    if (!filename) return;
    const norm = toPosixPath(filename);
    if (norm.includes('node_modules/') || norm.startsWith('dist/')) return;
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => resolveNext?.(), 100);
  });

  try {
    while (!closed) {
      await new Promise((resolve) => {
        resolveNext = resolve;
      });
      if (closed) break;
      if (normalized.clearScreen) console.clear();
      yield await executeApplicationBuild(
        { ...normalized, outputOptions: { ...normalized.outputOptions, clean: false } },
        logger,
        { ...(extensions || {}), rebuild: true },
      );
    }
  } finally {
    stopWatching();
  }
}

export const applicationBuilder = createBuilder(buildApplication);
export default applicationBuilder;
