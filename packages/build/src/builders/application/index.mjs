import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { angular, formatDiagnostics } from '@ngrs/vite';
import * as vite from 'vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { checkBudgets } from '../../budgets.mjs';
import { transformIndexHtmlContent } from '../../index-html.mjs';
import {
  calculateEstimatedTransferSizes,
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  getEntryPointName,
  resolveColorsOption,
  withProgress,
} from '../../stats-table.mjs';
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
  localRequire('@ngrs/compiler');

const { build: viteBuild } = vite;
const isRolldownVite = 'rolldownVersion' in vite && Boolean(vite.rolldownVersion);

const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
const RESOLVED_POLYFILLS_ID = '\0ngrs:polyfills.js';
const RESOLVED_ENTRY_ID = '\0ngrs:entry.js';

let cachedDartSassModule;
async function loadDartSassFallback(workspaceRoot) {
  if (cachedDartSassModule !== undefined) {
    return cachedDartSassModule;
  }
  const loaders = [
    () => {
      if (!workspaceRoot) throw new Error('No workspaceRoot');
      const rootReq = createRequire(path.join(workspaceRoot, 'package.json'));
      return Promise.resolve(rootReq('sass'));
    },
    () => import('sass'),
  ];
  for (const load of loaders) {
    try {
      const mod = await load();
      const resolved = typeof mod?.compile === 'function' ? mod : mod?.default;
      if (resolved && typeof resolved.compile === 'function') {
        cachedDartSassModule = resolved;
        return resolved;
      }
    } catch {
      // Optional fallback when user provides custom JS Sass callbacks
    }
  }
  cachedDartSassModule = null;
  return null;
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

export async function compileGlobalStyleBundle(bundle, appOptions) {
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
      let nativeError = null;
      if (!hasJsSassCallbacks && typeof nativeCompileSass === 'function') {
        try {
          compiledCss = nativeCompileSass(
            absFile,
            appOptions.stylePreprocessorOptions.includePaths,
            Boolean(appOptions.optimization.styles.minify),
          );
        } catch (err) {
          nativeError = err;
          compiledCss = null;
        }
      }
      if (compiledCss === null) {
        const sass = await loadDartSassFallback(appOptions.workspaceRoot);
        if (!sass) {
          if (nativeError) {
            throw nativeError;
          }
          if (hasJsSassCallbacks) {
            throw new Error(
              `Custom JavaScript Sass functions/importers for "${absFile}" require installing the "sass" package (e.g. npm i -D sass).`,
            );
          }
          throw new Error(
            `Global stylesheet "${absFile}" uses Sass/SCSS, and native compilation is unavailable.`,
          );
        }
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
          const sass = await loadDartSassFallback(appOptions.workspaceRoot);
          if (sass) {
            css = sass.compileString(css, { style: 'compressed' }).css;
          }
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

function classifyBundlerOutputs(emittedOutputs) {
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

  // BFS transitive static imports from entry chunks (1:1 with `findTransitiveInitialFiles` in @angular/build)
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
  const colors = resolveColorsOption(appOptions.colors);
  const progressTitle = extensions?.rebuild ? 'Changes detected. Rebuilding...' : 'Building...';
  const startTime = performance.now();
  const { outputOptions } = appOptions;
  const browserOutDir = outputOptions.browserDir;

  const compilerWarnings = [];
  const compilerErrors = [];

  const recordDiagnostics = (diags) => {
    const formatted = formatDiagnostics(diags, appOptions.workspaceRoot);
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
        const hasComponentStyleBudget =
          Array.isArray(appOptions.budgets) &&
          appOptions.budgets.some((b) => b?.type === 'anyComponentStyle');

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
          appOptions.globalStyles.map((styleBundle) =>
            compileGlobalStyleBundle(styleBundle, appOptions),
          ),
        );
        const prebuildGlobalScriptsPromise = Promise.all(
          appOptions.globalScripts.map((scriptBundle) =>
            compileGlobalScriptBundle(scriptBundle, appOptions),
          ),
        );
        const prebuildAssetsPromise = resolveAssets(appOptions.assets, appOptions.workspaceRoot);
        prebuildGlobalStylesPromise.catch(() => {});
        prebuildGlobalScriptsPromise.catch(() => {});
        prebuildAssetsPromise.catch(() => {});

        const buildOutput = await viteBuild({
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
            ...(appOptions.conditions?.length ? { conditions: appOptions.conditions } : {}),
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
              suppressViteDiagnosticsLog: true,
              _skipBuildTransform: !appOptions.watch,
              onDiagnostics: recordDiagnostics,
              ...(hasComponentStyleBudget
                ? {
                    onComponentStylesCollected(styles) {
                      collectedComponentStyles = styles;
                    },
                  }
                : {}),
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

        const bundlerResults = Array.isArray(buildOutput) ? buildOutput : [buildOutput];
        const emittedOutputs = bundlerResults.flatMap((r) => r.output || []);
        const classifiedBrowser = classifyBundlerOutputs(emittedOutputs);

        /** @type {Array<{ files: string[], names: string[], initial: boolean }>} */
        const budgetChunks = [];
        /** @type {Array<{ name: string, size: number, componentStyle?: boolean }>} */
        const budgetAssets = [];
        /** @type {Array<{ path: string, contents: Buffer | Uint8Array | string, size: number, initial: boolean, name: string }>} */
        const statsFiles = [];

        let polyfillsBundleFile = null;
        let polyfillsContent = '';
        let mainBundleFile = null;
        let mainContent = '';

        for (const entry of classifiedBrowser) {
          if (entry.kind === 'chunk') {
            budgetChunks.push({
              files: [entry.fileName],
              names: entry.name !== '-' ? [entry.name] : [],
              initial: entry.initial,
            });
            budgetAssets.push({
              name: entry.fileName,
              size: entry.size,
            });
            statsFiles.push({
              path: entry.fileName,
              contents: entry.contents,
              size: entry.size,
              initial: entry.initial,
              name: entry.name,
            });
            if (entry.item.name === 'polyfills' && entry.item.isEntry) {
              polyfillsBundleFile = entry.fileName;
              polyfillsContent = entry.contents;
            } else if (entry.item.name === 'main' && entry.item.isEntry) {
              mainBundleFile = entry.fileName;
              mainContent = entry.contents;
            }
          } else {
            budgetAssets.push({
              name: entry.fileName,
              size: entry.size,
            });
            if (/\.(?:css|m?js)$/.test(entry.fileName)) {
              statsFiles.push({
                path: entry.fileName,
                contents: entry.contents,
                size: entry.size,
                initial: entry.initial,
                name: entry.name,
              });
            }
          }
        }

        const [compiledGlobalStyles, compiledGlobalScripts, resolvedAssetFiles] =
          await Promise.all([
            prebuildGlobalStylesPromise,
            prebuildGlobalScriptsPromise,
            prebuildAssetsPromise,
          ]);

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
          statsFiles.push({
            path: fileName,
            contents: css,
            size,
            initial: styleBundle.initial,
            name: styleBundle.name,
          });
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
          statsFiles.push({
            path: fileName,
            contents: js,
            size,
            initial: scriptBundle.initial,
            name: scriptBundle.name,
          });
          if (scriptBundle.initial) {
            injectedScriptsForHtml.push({
              src: fileName,
              isModule: false,
              defer: true,
              content: js,
            });
          }
        }

        // Copy static assets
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
        const serverStats = [];
        if (appOptions.ssr && appOptions.serverEntry && fs.existsSync(appOptions.serverEntry)) {
          await mkdir(outputOptions.serverDir, { recursive: true });
          const serverBuildOut = await viteBuild({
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
              ...angular({
                tsconfig: appOptions.tsconfigPath,
                workspaceRoot: appOptions.workspaceRoot,
                fileReplacements: appOptions.fileReplacements,
                hmr: false,
                sourceMap: appOptions.sourceMap.scripts,
                inlineStyleLanguage: appOptions.inlineStyleLanguage,
                stylePreprocessorOptions: appOptions.stylePreprocessorOptions,
                jit: !appOptions.aot,
                suppressViteDiagnosticsLog: true,
                onDiagnostics: recordDiagnostics,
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

          const srvResults = Array.isArray(serverBuildOut) ? serverBuildOut : [serverBuildOut];
          const srvClassified = classifyBundlerOutputs(
            srvResults.flatMap((r) => r.output || []),
          );
          for (const entry of srvClassified) {
            if (/\.(?:css|m?js)$/.test(entry.fileName)) {
              serverStats.push({
                initial: entry.initial,
                stats: [entry.fileName, entry.name, entry.size, '-'],
              });
            }
          }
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

        const showTransferSizes = Boolean(
          appOptions.optimization.scripts || appOptions.optimization.styles.minify,
        );
        const estimatedTransferSizes = showTransferSizes
          ? await calculateEstimatedTransferSizes(statsFiles)
          : undefined;

        const browserStats = statsFiles.map((f) => ({
          initial: f.initial,
          stats: [
            f.path,
            f.name ?? '-',
            f.size,
            estimatedTransferSizes?.get(f.path) ?? '-',
          ],
        }));

        if (appOptions.statsJson) {
          await writeFile(
            path.join(outputOptions.base, 'stats.json'),
            JSON.stringify({ chunks: budgetChunks, assets: budgetAssets }, null, 2),
            'utf8',
          );
        }

        return {
          budgetChunks,
          budgetAssets,
          budgetResults,
          browserStats,
          serverStats,
          showTransferSizes,
        };
      },
    );
  } catch (err) {
    const durationSec = ((performance.now() - startTime) / 1000).toFixed(3);
    const rawMsg = err instanceof Error ? err.message : String(err);
    logger.info(
      `Application bundle generation failed. [${durationSec} seconds] - ${new Date().toISOString()}\n`,
    );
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

  const tableText = generateEsbuildBuildStatsTable(
    [browserStats, serverStats],
    colors,
    true,
    showTransferSizes,
    budgetResults,
    appOptions.verbose,
  );

  const hasError = hasBudgetError || errors.length > 0;
  const logs = [];
  if (tableText) {
    logs.push(tableText + '\n');
  }
  logs.push(
    `Application bundle generation ${hasError ? 'failed' : 'complete'}. [${durationSec} seconds] - ${new Date().toISOString()}\n`,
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
  }

  return {
    success: !hasError,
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
      if (normalized.clearScreen) {
        console.clear();
      }
      const nextResult = await executeApplicationBuild(
        {
          ...normalized,
          outputOptions: { ...normalized.outputOptions, clean: false },
        },
        logger,
        { ...(extensions || {}), rebuild: true },
      );
      yield nextResult;
    }
  } finally {
    stopWatching();
  }
}

export const applicationBuilder = createBuilder(buildApplication);
export default applicationBuilder;
