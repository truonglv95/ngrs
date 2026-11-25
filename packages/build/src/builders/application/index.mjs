import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { angular } from '@ngrs/vite';
import * as vite from 'vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { checkBudgets, formatSize } from '../../budgets.mjs';
import { transformIndexHtmlContent } from '../../index-html.mjs';
import {
  isSubDirectory,
  loadWorkspace,
  normalizeApplicationOptions,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';

const localRequire = createRequire(import.meta.url);
const { compileSass: nativeCompileSass, compileSassString: nativeCompileSassString } =
  localRequire('@ngrs/napi');

const { build: viteBuild } = vite;
const isRolldownVite = 'rolldownVersion' in vite && Boolean(vite.rolldownVersion);

const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
const RESOLVED_POLYFILLS_ID = '\0ngrs:polyfills.js';
const RESOLVED_ENTRY_ID = '\0ngrs:entry.js';

let cachedDartSassPromise;
function loadDartSassFallback() {
  if (!cachedDartSassPromise) {
    cachedDartSassPromise = import('sass');
  }
  return cachedDartSassPromise;
}

let cachedLightningCss;
function loadLightningCss() {
  if (cachedLightningCss !== undefined) {
    return cachedLightningCss;
  }
  try {
    const vitePkgPath = localRequire.resolve('vite/package.json');
    const viteReq = createRequire(vitePkgPath);
    cachedLightningCss = viteReq('lightningcss');
  } catch {
    cachedLightningCss = null;
  }
  return cachedLightningCss;
}

function shortContentHash(content) {
  return createHash('sha256').update(content).digest('hex').slice(0, 8).toUpperCase();
}

export function resolvePolyfillImportSpecifier(specifier, workspaceRoot, projectRoot) {
  const candidateWorkspace = path.resolve(workspaceRoot, specifier);
  if (fs.existsSync(candidateWorkspace) && fs.statSync(candidateWorkspace).isFile()) {
    return toPosixPath(candidateWorkspace);
  }
  const candidateProject = path.resolve(projectRoot, specifier);
  if (fs.existsSync(candidateProject) && fs.statSync(candidateProject).isFile()) {
    return toPosixPath(candidateProject);
  }
  // Resolve bare module specifiers (e.g. 'zone.js', '@angular/localize/init') from project/workspace
  const bases = [projectRoot, workspaceRoot, process.cwd()];
  for (const base of bases) {
    try {
      const req = createRequire(path.join(base, 'package.json'));
      return toPosixPath(req.resolve(specifier));
    } catch {
      // Try next base
    }
  }
  return specifier;
}

function createVirtualEntryPlugin(appOptions) {
  const polyfillImports = appOptions.polyfills.map((spec) =>
    resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport +
    polyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') +
    '\n';
  const entryCode =
    (polyfillImports.length > 0 ? `import ${JSON.stringify(VIRTUAL_POLYFILLS_ID)};\n` : jitImport) +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  return {
    name: 'ngrs:application-virtual-entry',
    enforce: 'pre',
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
  };
}

async function compileGlobalStyleBundle(bundle, appOptions) {
  const parts = [];
  for (const rawFile of bundle.files) {
    const absFile = resolvePolyfillImportSpecifier(
      rawFile,
      appOptions.workspaceRoot,
      appOptions.projectRoot,
    );
    if (!fs.existsSync(absFile)) {
      throw new Error(`Global stylesheet "${rawFile}" could not be found at "${absFile}".`);
    }
    const lower = absFile.toLowerCase();
    if (lower.endsWith('.scss') || lower.endsWith('.sass')) {
      const sassCustomOpts = appOptions.stylePreprocessorOptions.sass;
      const hasJsSassCallbacks =
        sassCustomOpts &&
        (sassCustomOpts.functions !== undefined || sassCustomOpts.importers !== undefined);
      let compiledCss = null;
      if (!hasJsSassCallbacks && typeof nativeCompileSass === 'function') {
        try {
          compiledCss = nativeCompileSass(
            absFile,
            appOptions.stylePreprocessorOptions.includePaths,
            Boolean(appOptions.optimization.styles.minify),
          );
        } catch {
          compiledCss = null;
        }
      }
      if (compiledCss === null) {
        const sass = await loadDartSassFallback();
        const compiled = sass.compile(absFile, {
          loadPaths: appOptions.stylePreprocessorOptions.includePaths,
          syntax: lower.endsWith('.sass') ? 'indented' : 'scss',
          style: appOptions.optimization.styles.minify ? 'compressed' : 'expanded',
          ...(sassCustomOpts || {}),
        });
        compiledCss = compiled.css;
      }
      parts.push(compiledCss);
    } else {
      parts.push(await readFile(absFile, 'utf8'));
    }
  }

  let css = parts.join('\n');
  if (appOptions.optimization.styles.minify && css.trim().length > 0) {
    try {
      if (isRolldownVite) {
        const lcss = loadLightningCss();
        if (lcss && typeof lcss.transform === 'function') {
          const out = lcss.transform({
            filename: `${bundle.name}.css`,
            code: Buffer.from(css, 'utf8'),
            minify: true,
          });
          css = Buffer.from(out.code).toString('utf8');
        } else if (typeof nativeCompileSassString === 'function') {
          css = nativeCompileSassString(css, null, true, false);
        } else {
          const sass = await loadDartSassFallback();
          css = sass.compileString(css, { style: 'compressed' }).css;
        }
      } else if (typeof vite.transformWithEsbuild === 'function') {
        const minified = await vite.transformWithEsbuild(css, `${bundle.name}.css`, {
          loader: 'css',
          minify: true,
          legalComments: appOptions.optimization.styles.removeSpecialComments ? 'none' : 'inline',
        });
        css = minified.code;
      }
    } catch {
      // Keep compiled CSS if minifier encounters non-standard syntax
    }
  }
  return css;
}

async function compileGlobalScriptBundle(bundle, appOptions) {
  const parts = [];
  for (const rawFile of bundle.files) {
    const absFile = resolvePolyfillImportSpecifier(
      rawFile,
      appOptions.workspaceRoot,
      appOptions.projectRoot,
    );
    if (!fs.existsSync(absFile)) {
      throw new Error(`Global script "${rawFile}" could not be found at "${absFile}".`);
    }
    parts.push(await readFile(absFile, 'utf8'));
  }

  let js = parts.join('\n;\n');
  if (appOptions.optimization.scripts && js.trim().length > 0) {
    if ('minify' in vite && typeof vite.minify === 'function') {
      const minified = await vite.minify(`${bundle.name}.js`, js, {
        sourcemap: false,
      });
      js = minified.code;
    } else if (typeof vite.transformWithEsbuild === 'function') {
      const minified = await vite.transformWithEsbuild(js, `${bundle.name}.js`, {
        loader: 'js',
        minify: true,
      });
      js = minified.code;
    }
  }
  return js;
}

/**
 * Executes a single production/development browser (and optional server) build for a normalized
 * `@ngrs/build` application configuration using Vite 8's native Rust Rolldown bundler
 * (`build.rolldownOptions`, with `build.rollupOptions` fallback on Vite 6/7).
 *
 * @param {import('../../workspace.mjs').NormalizedApplicationOptions} appOptions
 * @param {object} [logger]
 * @param {object} [extensions]
 */
export async function executeApplicationBuild(
  appOptions,
  logger = createConsoleLogger(appOptions.verbose),
  extensions = {},
) {
  const startTime = performance.now();
  const { outputOptions } = appOptions;
  const browserOutDir = outputOptions.browserDir;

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

  /** @type {Array<{ file: string, css: string, size: number }>} */
  let collectedComponentStyles = [];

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

  const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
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

  const prebuildGlobalStylesPromise = Promise.all(
    appOptions.globalStyles.map((styleBundle) => compileGlobalStyleBundle(styleBundle, appOptions)),
  );
  const prebuildGlobalScriptsPromise = Promise.all(
    appOptions.globalScripts.map((scriptBundle) =>
      compileGlobalScriptBundle(scriptBundle, appOptions),
    ),
  );
  const prebuildAssetsPromise = resolveAssets(appOptions.assets, appOptions.workspaceRoot);
  // Prevent unhandled rejection noise if viteBuild fails before awaiting these tasks
  prebuildGlobalStylesPromise.catch(() => {});
  prebuildGlobalScriptsPromise.catch(() => {});
  prebuildAssetsPromise.catch(() => {});

  let buildOutput;
  try {
    buildOutput = await viteBuild({
      configFile: false,
      envDir: false,
      root: appOptions.workspaceRoot,
      base: appOptions.deployUrl || appOptions.baseHref || './',
      mode: appOptions.optimization.scripts ? 'production' : 'development',
      logLevel: appOptions.verbose ? 'info' : 'warn',
      publicDir: false,
      define: defineMap,
      resolve: {
        preserveSymlinks: appOptions.preserveSymlinks,
        alias: appOptions.fileReplacements.map((r) => ({
          find: r.replace,
          replacement: r.with,
        })),
        ...(appOptions.conditions ? { conditions: appOptions.conditions } : {}),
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
          onComponentStylesCollected(styles) {
            collectedComponentStyles = styles;
          },
        }),
        ...(extensions?.plugins || []),
      ],
      build: {
        outDir: browserOutDir,
        emptyOutDir: false,
        target: 'es2022',
        minify: appOptions.optimization.scripts ? (isRolldownVite ? 'oxc' : 'esbuild') : false,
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
  } catch (err) {
    logger.error(err instanceof Error ? err.message : String(err));
    return {
      success: false,
      outputPath: outputOptions.base,
      browserOutputPath: browserOutDir,
      errors: [err instanceof Error ? err.message : String(err)],
    };
  }

  const bundlerResults = Array.isArray(buildOutput) ? buildOutput : [buildOutput];
  const emittedOutputs = bundlerResults.flatMap((r) => r.output || []);

  // Track chunks and assets for index.html injection and Angular budget checks
  /** @type {Array<{ files: string[], names: string[], initial: boolean }>} */
  const budgetChunks = [];
  /** @type {Array<{ name: string, size: number, componentStyle?: boolean }>} */
  const budgetAssets = [];

  let polyfillsBundleFile = null;
  let polyfillsContent = '';
  let mainBundleFile = null;
  let mainContent = '';

  for (const item of emittedOutputs) {
    if (item.type === 'chunk') {
      const codeBytes = Buffer.byteLength(item.code, 'utf8');
      const isInitial = Boolean(item.isEntry);
      budgetChunks.push({
        files: [item.fileName],
        names: item.name ? [item.name] : [],
        initial: isInitial,
      });
      budgetAssets.push({
        name: item.fileName,
        size: codeBytes,
      });
      if (item.name === 'polyfills' && item.isEntry) {
        polyfillsBundleFile = item.fileName;
        polyfillsContent = item.code;
      } else if (item.name === 'main' && item.isEntry) {
        mainBundleFile = item.fileName;
        mainContent = item.code;
      }
    } else if (item.type === 'asset') {
      const sourceBytes =
        typeof item.source === 'string'
          ? Buffer.byteLength(item.source, 'utf8')
          : item.source.byteLength;
      budgetAssets.push({
        name: item.fileName,
        size: sourceBytes,
      });
    }
  }

  let compiledGlobalStyles;
  let compiledGlobalScripts;
  let resolvedAssetFiles;
  try {
    [compiledGlobalStyles, compiledGlobalScripts, resolvedAssetFiles] = await Promise.all([
      prebuildGlobalStylesPromise,
      prebuildGlobalScriptsPromise,
      prebuildAssetsPromise,
    ]);
  } catch (err) {
    logger.error(err instanceof Error ? err.message : String(err));
    return {
      success: false,
      outputPath: outputOptions.base,
      browserOutputPath: browserOutDir,
      errors: [err instanceof Error ? err.message : String(err)],
    };
  }

  // Emit global styles
  const injectedStylesForHtml = [];
  for (let i = 0; i < appOptions.globalStyles.length; i++) {
    const styleBundle = appOptions.globalStyles[i];
    const css = compiledGlobalStyles[i];
    const fileName = hashBundles
      ? `${styleBundle.name}-${shortContentHash(css)}.css`
      : `${styleBundle.name}.css`;
    await writeFile(path.join(browserOutDir, fileName), css, 'utf8');
    const size = Buffer.byteLength(css, 'utf8');
    budgetChunks.push({
      files: [fileName],
      names: [styleBundle.name],
      initial: styleBundle.initial,
    });
    budgetAssets.push({ name: fileName, size });
    if (styleBundle.initial) {
      injectedStylesForHtml.push({ href: fileName, content: css });
    }
  }

  // Emit global scripts
  const injectedScriptsForHtml = [];
  for (let i = 0; i < appOptions.globalScripts.length; i++) {
    const scriptBundle = appOptions.globalScripts[i];
    const js = compiledGlobalScripts[i];
    const fileName = hashBundles
      ? `${scriptBundle.name}-${shortContentHash(js)}.js`
      : `${scriptBundle.name}.js`;
    await writeFile(path.join(browserOutDir, fileName), js, 'utf8');
    const size = Buffer.byteLength(js, 'utf8');
    budgetChunks.push({
      files: [fileName],
      names: [scriptBundle.name],
      initial: scriptBundle.initial,
    });
    budgetAssets.push({ name: fileName, size });
    if (scriptBundle.initial) {
      injectedScriptsForHtml.push({
        src: fileName,
        isModule: false,
        defer: true,
        content: js,
      });
    }
  }

  // Copy static assets (e.g. "public", "src/assets", { glob, input, output }) into browserOutDir
  await Promise.all(
    resolvedAssetFiles.map(async (asset) => {
      const destAbs = path.join(browserOutDir, asset.destination);
      await mkdir(path.dirname(destAbs), { recursive: true });
      await copyFile(asset.source, destAbs);
    }),
  );

  // Transform and write index.html
  if (appOptions.indexHtmlOptions && fs.existsSync(appOptions.indexHtmlOptions.input)) {
    const rawHtml = await readFile(appOptions.indexHtmlOptions.input, 'utf8');
    const htmlScripts = [...injectedScriptsForHtml];
    if (polyfillsBundleFile) {
      htmlScripts.push({
        src: polyfillsBundleFile,
        isModule: true,
        content: polyfillsContent,
      });
    }
    if (mainBundleFile) {
      htmlScripts.push({
        src: mainBundleFile,
        isModule: true,
        content: mainContent,
      });
    }

    let finalHtml = transformIndexHtmlContent({
      html: rawHtml,
      baseHref: appOptions.baseHref,
      deployUrl: appOptions.deployUrl,
      crossOrigin: appOptions.crossOrigin,
      sri: appOptions.subresourceIntegrity,
      styles: injectedStylesForHtml,
      scripts: htmlScripts,
    });

    if (typeof extensions?.indexHtmlTransformer === 'function') {
      finalHtml = await extensions.indexHtmlTransformer(finalHtml);
    }

    const outHtmlPath = path.join(browserOutDir, appOptions.indexHtmlOptions.output);
    await mkdir(path.dirname(outHtmlPath), { recursive: true });
    await writeFile(outHtmlPath, finalHtml, 'utf8');
  }

  // Optional SSR server bundle when configured
  if (appOptions.ssr && appOptions.serverEntry && fs.existsSync(appOptions.serverEntry)) {
    await mkdir(outputOptions.serverDir, { recursive: true });
    await viteBuild({
      configFile: false,
      envDir: false,
      root: appOptions.workspaceRoot,
      mode: appOptions.optimization.scripts ? 'production' : 'development',
      logLevel: appOptions.verbose ? 'info' : 'warn',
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
        ...angular({
          tsconfig: appOptions.tsconfigPath,
          workspaceRoot: appOptions.workspaceRoot,
          fileReplacements: appOptions.fileReplacements,
          hmr: false,
          sourceMap: appOptions.sourceMap.scripts,
          inlineStyleLanguage: appOptions.inlineStyleLanguage,
          stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
          jit: !appOptions.aot,
        }),
      ],
      build: {
        ssr: appOptions.serverEntry,
        outDir: outputOptions.serverDir,
        emptyOutDir: false,
        target: 'es2022',
        minify: false,
        sourcemap: appOptions.sourceMap.scripts,
        [bundlerOptionsKey]: {
          output: {
            format: 'es',
            entryFileNames: '[name].mjs',
          },
        },
      },
    });
  }

  // Add component stylesheets for `anyComponentStyle` budget checks
  for (const compStyle of collectedComponentStyles) {
    budgetAssets.push({
      name: path.relative(appOptions.workspaceRoot, compStyle.file),
      size: compStyle.size,
      componentStyle: true,
    });
  }

  const budgetResults = checkBudgets(appOptions.budgets, {
    chunks: budgetChunks,
    assets: budgetAssets,
  });

  let hasBudgetError = false;
  for (const br of budgetResults) {
    if (br.severity === 'error') {
      hasBudgetError = true;
      logger.error(`Error: ${br.message}`);
    } else {
      logger.warn(`Warning: ${br.message}`);
    }
  }

  if (appOptions.statsJson) {
    await writeFile(
      path.join(outputOptions.base, 'stats.json'),
      JSON.stringify({ chunks: budgetChunks, assets: budgetAssets }, null, 2),
      'utf8',
    );
  }

  const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
  const initialTotal = budgetChunks
    .filter((c) => c.initial)
    .flatMap((c) => c.files)
    .reduce((sum, f) => {
      const asset = budgetAssets.find((a) => a.name === f && !a.componentStyle);
      return sum + (asset?.size ?? 0);
    }, 0);

  logger.info(
    `Initial chunk files | Total: ${formatSize(initialTotal)}\n` +
      `Output location: ${outputOptions.base}\n` +
      `Application bundle generation ${hasBudgetError ? 'failed' : 'complete'}. [${durationSec} seconds]`,
  );

  return {
    success: !hasBudgetError,
    outputPath: outputOptions.base,
    browserOutputPath: browserOutDir,
    stats: {
      chunks: budgetChunks,
      assets: budgetAssets,
      initialTotalBytes: initialTotal,
    },
    budgetResults,
  };
}

/**
 * Architect-compatible `buildApplication` async generator (`@ngrs/build:application`,
 * `@ngrs/build:browser-esbuild`, `@ngrs/build:browser`).
 */
export async function* buildApplication(options = {}, context = {}, extensions) {
  const workspaceRoot = context?.workspaceRoot || options?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));

  let projectName = context?.target?.project || options?.project;
  let projectMetadata = {};
  let loadedWorkspace = null;

  if (context?.getProjectMetadata && projectName) {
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
  const requestedConfig = context?.target?.configuration || effectiveOptions.configuration;
  delete effectiveOptions.configuration;

  if (!effectiveOptions.tsConfig && loadedWorkspace) {
    const targets =
      loadedWorkspace.projects?.[projectName]?.architect ||
      loadedWorkspace.projects?.[projectName]?.targets ||
      {};
    const targetName = context?.target?.target || 'build';
    if (targets[targetName]) {
      const workspaceTargetOpts = resolveTargetOptions(
        loadedWorkspace,
        {
          project: projectName,
          target: targetName,
          ...(requestedConfig ? { configuration: requestedConfig } : {}),
        },
        'production',
      );
      effectiveOptions = {
        ...workspaceTargetOpts,
        ...effectiveOptions,
      };
    }
  }

  const normalized = normalizeApplicationOptions(
    effectiveOptions,
    projectMetadata,
    workspaceRoot,
    projectName,
  );

  const firstResult = await executeApplicationBuild(normalized, logger, extensions);
  yield firstResult;

  if (!normalized.watch) {
    return;
  }

  // Watch mode: watch sourceRoot for changes and trigger rebuilds until stopped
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
    debounceTimer = setTimeout(() => {
      resolveNext?.();
    }, 100);
  });

  try {
    while (!closed) {
      await new Promise((resolve) => {
        resolveNext = resolve;
      });
      if (closed) break;
      const nextResult = await executeApplicationBuild(
        {
          ...normalized,
          outputOptions: { ...normalized.outputOptions, clean: false },
        },
        logger,
        extensions,
      );
      yield nextResult;
    }
  } finally {
    stopWatching();
  }
}

export const applicationBuilder = createBuilder(buildApplication);
export default applicationBuilder;
