import fs from 'node:fs';
import path from 'node:path';
import { getPackageConditions } from '../../resolve-conditions.mjs';
import { createAngularSsrManifestPlugin } from '../../ssr-manifest.mjs';
import { getEntryPointName } from '../../stats-table.mjs';
import {
  createVirtualEntryPlugin,
  isBundlingOptimizationDisabledByEnv,
  loadViteAndPlugin,
} from './compiler-host.mjs';

const MODULE_PRELOAD_MAX = 10;

export function collectInitialModulePreloads(emittedOutputs) {
  const chunkByFileName = new Map();
  const depthByFileName = new Map();
  const queue = [];

  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      chunkByFileName.set(item.fileName, item);
      if (item.isEntry) {
        depthByFileName.set(item.fileName, 0);
        queue.push(item.fileName);
      }
    }
  }

  for (let i = 0; i < queue.length; i++) {
    const fileName = queue[i];
    const parentDepth = depthByFileName.get(fileName) ?? 0;
    const chunk = chunkByFileName.get(fileName);
    if (!chunk) continue;
    for (const staticImp of chunk.imports || []) {
      if (!depthByFileName.has(staticImp) && chunkByFileName.has(staticImp)) {
        depthByFileName.set(staticImp, parentDepth + 1);
        queue.push(staticImp);
      }
    }
  }

  const candidates = [];
  for (const [fileName, depth] of depthByFileName.entries()) {
    const chunk = chunkByFileName.get(fileName);
    if (!chunk || chunk.isEntry || depth < 1) {
      continue;
    }
    candidates.push({ fileName, depth });
  }
  candidates.sort((a, b) => a.depth - b.depth);
  return candidates.slice(0, MODULE_PRELOAD_MAX).map((c) => c.fileName);
}

export function classifyBundlerOutputs(emittedOutputs) {
  const chunkByFileName = new Map();
  const initialChunkNames = new Map();

  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      chunkByFileName.set(item.fileName, item);
      if (item.isEntry) {
        const entryName =
          item.name ||
          (item.facadeModuleId && !item.facadeModuleId.startsWith('\0')
            ? getEntryPointName(item.facadeModuleId)
            : '-');
        initialChunkNames.set(item.fileName, entryName);
      }
    }
  }

  const queue = [...initialChunkNames.keys()];
  for (let i = 0; i < queue.length; i++) {
    const fileName = queue[i];
    const chunk = chunkByFileName.get(fileName);
    if (!chunk) continue;
    for (const staticImp of chunk.imports || []) {
      if (!initialChunkNames.has(staticImp) && chunkByFileName.has(staticImp)) {
        initialChunkNames.set(staticImp, '-');
        queue.push(staticImp);
      }
    }
  }

  const classified = [];
  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      const isInitial = initialChunkNames.has(item.fileName);
      let displayName = '-';
      if (isInitial) {
        displayName = initialChunkNames.get(item.fileName) ?? '-';
      } else if (item.isDynamicEntry) {
        if (item.facadeModuleId && !item.facadeModuleId.startsWith('\0')) {
          displayName = getEntryPointName(item.facadeModuleId);
        } else if (item.name && item.name !== 'chunk') {
          displayName = item.name.replace(/[\\/.]/g, '-');
        }
      }
      classified.push({
        kind: 'chunk',
        item,
        fileName: item.fileName,
        name: displayName,
        initial: isInitial,
        contents: item.code,
        size: Buffer.byteLength(item.code, 'utf8'),
      });
    } else if (item.type === 'asset') {
      const size =
        typeof item.source === 'string'
          ? Buffer.byteLength(item.source, 'utf8')
          : item.source.byteLength;
      const isCss = item.fileName.endsWith('.css');
      const stem = isCss
        ? path.basename(item.fileName, '.css').replace(/-[A-Za-z0-9_-]{8,}$/, '') || '-'
        : '-';
      classified.push({
        kind: 'asset',
        item,
        fileName: item.fileName,
        name: stem,
        initial: isCss,
        contents: item.source,
        size,
      });
    }
  }

  return classified;
}

export async function executeViteFallbackBrowserBuild({
  appOptions,
  browserOutDir,
  defineMap,
  browserBundlerOptions,
  prewarmedCompilerPromise,
  hasComponentStyleBudget,
  onComponentStylesCollected,
  recordDiagnostics,
  extensions,
}) {
  const { viteBuild, isRolldownVite, angular } = await loadViteAndPlugin();
  const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
  return viteBuild({
    configFile: false,
    envDir: false,
    root: appOptions.workspaceRoot,
    base: appOptions.deployUrl || appOptions.baseHref || './',
    mode: appOptions.optimization.scripts ? 'production' : 'development',
    logLevel: 'silent',
    publicDir: false,
    define: defineMap,
    resolve: {
      preserveSymlinks: appOptions.preserveSymlinks,
      alias: appOptions.fileReplacements.map((r) => ({
        find: r.replace,
        replacement: r.with,
      })),
      conditions: getPackageConditions({
        platform: 'browser',
        customConditions: appOptions.conditions,
        optimization: Boolean(appOptions.optimization.scripts),
      }),
    },
    css: {
      preprocessorOptions: {
        scss: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
        sass: { loadPaths: appOptions.stylePreprocessorOptions.includePaths },
      },
    },
    plugins: [
      createVirtualEntryPlugin(appOptions),
      ...angular({
        tsconfig: appOptions.tsconfigPath,
        workspaceRoot: appOptions.workspaceRoot,
        fileReplacements: appOptions.fileReplacements,
        hmr: false,
        sourceMap: appOptions.sourceMap.scripts,
        inlineStyleLanguage: appOptions.inlineStyleLanguage,
        stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
        jit: !appOptions.aot,
        useRolldown: isRolldownVite,
        optimizeForBundling: Boolean(
          appOptions.optimization.scripts &&
            appOptions.aot !== false &&
            !isBundlingOptimizationDisabledByEnv(),
        ),
        suppressViteDiagnosticsLog: true,
        _skipBuildTransform: !appOptions.watch,
        _prewarmedCompilerPromise: prewarmedCompilerPromise,
        onDiagnostics: recordDiagnostics,
        ...(hasComponentStyleBudget && onComponentStylesCollected
          ? { onComponentStylesCollected }
          : {}),
      }),
      ...(extensions?.plugins || []),
    ],
    build: {
      outDir: browserOutDir,
      emptyOutDir: false,
      target: 'es2022',
      minify: appOptions.optimization.scripts
        ? isRolldownVite
          ? 'oxc'
          : 'esbuild'
        : false,
      cssMinify: appOptions.optimization.styles.minify
        ? isRolldownVite
          ? 'lightningcss'
          : true
        : false,
      sourcemap: appOptions.sourceMap.scripts
        ? appOptions.sourceMap.hidden
          ? 'hidden'
          : true
        : false,
      [bundlerOptionsKey]: browserBundlerOptions,
    },
  });
}

export async function executeViteFallbackServerBuild({
  appOptions,
  serverOutDir,
  serverInputs,
  defineMap,
  recordDiagnostics,
}) {
  const {
    viteBuild: srvViteBuild,
    isRolldownVite: srvIsRolldown,
    angular: srvAngular,
  } = await loadViteAndPlugin();
  const srvBundlerKey = srvIsRolldown ? 'rolldownOptions' : 'rollupOptions';

  return srvViteBuild({
    configFile: false,
    envDir: false,
    root: appOptions.workspaceRoot,
    mode: appOptions.optimization.scripts ? 'production' : 'development',
    logLevel: 'silent',
    publicDir: false,
    define: {
      ...defineMap,
      ngServerMode: 'true',
    },
    resolve: {
      preserveSymlinks: appOptions.preserveSymlinks,
      alias: appOptions.fileReplacements.map((r) => ({
        find: r.replace,
        replacement: r.with,
      })),
    },
    plugins: [
      createAngularSsrManifestPlugin({
        serverEntry: appOptions.serverEntry || appOptions.ssrEntry,
        mainServerEntry: appOptions.server,
        hasAngularSsr: fs.existsSync(
          path.join(appOptions.workspaceRoot, 'node_modules/@angular/ssr'),
        ),
      }),
      ...srvAngular({
        tsconfig: appOptions.tsconfigPath,
        workspaceRoot: appOptions.workspaceRoot,
        fileReplacements: appOptions.fileReplacements,
        hmr: false,
        sourceMap: appOptions.sourceMap.scripts,
        inlineStyleLanguage: appOptions.inlineStyleLanguage,
        stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
        jit: !appOptions.aot,
        useRolldown: srvIsRolldown,
        optimizeForBundling: Boolean(
          appOptions.optimization.scripts &&
            appOptions.aot !== false &&
            !isBundlingOptimizationDisabledByEnv(),
        ),
        suppressViteDiagnosticsLog: true,
        onDiagnostics: recordDiagnostics,
      }),
    ],
    build: {
      ssr: true,
      outDir: serverOutDir,
      emptyOutDir: false,
      target: 'es2022',
      minify: false,
      sourcemap: appOptions.sourceMap.scripts,
      [srvBundlerKey]: {
        input: serverInputs,
        output: {
          format: 'es',
          entryFileNames: '[name].mjs',
        },
      },
    },
  });
}
