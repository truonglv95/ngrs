import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

import {
  createConsoleLogger,
  executeApplicationBuild,
  interpolateNxTokens,
  loadWorkspace,
  normalizeApplicationOptions,
  parseTargetString,
  parseTranslationFile,
  resolveProjectName,
  resolveTargetOptions,
  translateLocalizedCode,
} from '@ngrs/build';
import { prepareBundlerTsconfig } from '@ngrs/vite';
import {
  filterUnusedSharedDependencies,
  loadFederationConfig,
  resolveSharedDependencies,
} from '../../config.mjs';
import {
  buildDevServerPreModuleImportMap,
  buildLocalImportMap,
  discoverWorkspaceManifestRemotes,
  injectPreModuleImportMap,
} from '../../import-map-html.mjs';
import { bundleSharedDependencies } from '../../shared-bundler.mjs';

const localRequire = createRequire(import.meta.url);
const { NgrsProgram } = localRequire('@ngrs/compiler');

function sanitizeExposedName(key) {
  return `exposed-${key.replace(/^\.\//, '').replace(/[^a-zA-Z0-9_-]+/g, '_')}`;
}

async function loadRolldown(workspaceRoot) {
  try {
    const mod = await import('rolldown');
    if (mod && typeof mod.rolldown === 'function') return mod;
  } catch {}
  const wsReq = createRequire(path.join(workspaceRoot, 'package.json'));
  try {
    return await import(pathToFileURL(wsReq.resolve('rolldown')).href);
  } catch {}
  // pnpm / Yarn strict non-hoisted fallback: resolve `rolldown` via `vite`'s own dependencies!
  const vitePkg = wsReq.resolve('vite/package.json');
  const viteReq = createRequire(vitePkg);
  return import(pathToFileURL(viteReq.resolve('rolldown')).href);
}

/**
 * Bundles all `exposes` entries in `federationConfig.exposes` into standalone browser ESM files
 * with all `shared` specifiers marked `external` so they resolve via the browser Import Map.
 */
export async function bundleExposedModules({
  exposes,
  sharedSpecs,
  appOptions,
  outDir,
  dev = false,
  urlPrefix = '',
  existingCompiler = null,
  bundler = undefined,
}) {
  const entries = Object.entries(exposes || {});
  if (entries.length === 0) {
    return { exposedManifestEntries: [], exposedFilesOnDisk: new Map() };
  }

  const resolvedTsconfig = path.resolve(
    appOptions.workspaceRoot,
    appOptions.tsconfigPath || 'tsconfig.app.json',
  );
  const compiler =
    existingCompiler ||
    (await NgrsProgram.openAsync(resolvedTsconfig, {
      workspaceRoot: appOptions.workspaceRoot,
      hmr: Boolean(dev),
      sourceMap: Boolean(dev && appOptions.sourceMap?.scripts),
      compilationMode: 'full',
      emitDts: false,
      skipTypecheck: true,
      oneShot: !dev,
      trackResources: Boolean(dev),
      inlineStyleLanguage: appOptions.inlineStyleLanguage,
      styleIncludePaths: (appOptions.stylePreprocessorOptions?.includePaths || []).map((p) =>
        path.resolve(appOptions.workspaceRoot, p),
      ),
    }));

  const effectiveBundler = bundler ?? appOptions?.bundler;
  const useBun =
    effectiveBundler === 'vite'
      ? false
      : effectiveBundler === 'bun' || typeof globalThis.Bun?.build === 'function';
  const sharedSpecSet = new Set(sharedSpecs);

  const inputMap = {};
  const nameToKey = new Map();
  for (const [key, relPath] of entries) {
    const cleanName = sanitizeExposedName(key);
    const candProject = path.resolve(appOptions.projectRoot || appOptions.workspaceRoot, relPath);
    const candWorkspace = path.resolve(appOptions.workspaceRoot, relPath);
    const absEntry =
      fs.existsSync(candProject) || !fs.existsSync(candWorkspace) ? candProject : candWorkspace;
    inputMap[cleanName] = absEntry;
    nameToKey.set(cleanName, key);
  }

  if (outDir) {
    await mkdir(outDir, { recursive: true });
  }

  const exposedManifestEntries = [];
  /** @type {Map<string, { absPath?: string, code: string }>} */
  const exposedFilesOnDisk = new Map();
  let emittedModuleMap = null;
  if (typeof compiler.getAllEmittedModules === 'function') {
    emittedModuleMap = new Map();
    for (const m of compiler.getAllEmittedModules(false)) {
      emittedModuleMap.set(m.path, m.code);
      const posix = m.path.replace(/\\/g, '/');
      if (posix !== m.path) emittedModuleMap.set(posix, m.code);
    }
  }

  if (useBun) {
    const stageDir = path.join(
      appOptions.workspaceRoot,
      '.angular',
      'cache',
      `.tmp-mf-bun-exposed-${process.pid}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    );
    await mkdir(stageDir, { recursive: true });

    let loadTsconfigPathMappings = () => [];
    let resolveTsconfigPathAlias = () => null;
    try {
      ({ loadTsconfigPathMappings, resolveTsconfigPathAlias } = await import('@ngrs/bun'));
    } catch {
      const fb = new URL('../../../../bun/src/index.mjs', import.meta.url);
      ({ loadTsconfigPathMappings, resolveTsconfigPathAlias } = await import(fb.href));
    }
    const pathMappings = loadTsconfigPathMappings(resolvedTsconfig);

    const emittedMap = new Map(emittedModuleMap || []);
    if (emittedMap.size === 0) {
      for (const f of compiler.getAllEmittedFiles?.() || []) {
        const code = f.js ?? f.code;
        if (!code) continue;
        const abs = path.resolve(appOptions.workspaceRoot, f.path);
        const stem = abs.replace(/\.[cm]?js$/, '');
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          emittedMap.set(`${stem}${ext}`, code);
        }
        try {
          const realDir = fs.realpathSync(path.dirname(stem));
          const realStem = path.join(realDir, path.basename(stem));
          if (realStem !== stem) {
            for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
              emittedMap.set(`${realStem}${ext}`, code);
            }
          }
        } catch {}
      }
    }

    const proxyEntrypoints = [];
    for (const [cleanName, absTarget] of Object.entries(inputMap)) {
      const proxyPath = path.join(stageDir, `${cleanName}.ts`);
      const posixTarget = absTarget.replace(/\\/g, '/');
      await writeFile(
        proxyPath,
        `export * from ${JSON.stringify(posixTarget)};\nimport * as __m from ${JSON.stringify(posixTarget)};\nexport default __m.default;\n`,
        'utf8',
      );
      proxyEntrypoints.push(proxyPath);
    }

    let bunRes;
    try {
      bunRes = await globalThis.Bun.build({
      entrypoints: proxyEntrypoints,
      target: 'browser',
      format: 'esm',
      splitting: proxyEntrypoints.length > 1,
      minify: !dev,
      naming: {
        entry: '[name].js',
        chunk: 'mf-chunk-[hash].js',
      },
      define: {
        'process.env.NODE_ENV': JSON.stringify(dev ? 'development' : 'production'),
        ...(dev ? {} : { ngDevMode: 'false', ngI18nClosureMode: 'false' }),
      },
      plugins: [
        {
          name: 'ngrs-mf:bun-exposed',
          setup(build) {
            build.onResolve({ filter: /^[^./\\]/ }, (args) => {
              if (sharedSpecSet.has(args.path)) {
                return { path: args.path, external: true };
              }
              const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
              return aliased ? { path: aliased } : undefined;
            });
            build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
              if (
                args.path.startsWith(stageDir) ||
                args.path.includes('/node_modules/') ||
                args.path.includes('\\node_modules\\')
              ) {
                return undefined;
              }
              let code =
                emittedMap.get(path.normalize(args.path)) ??
                compiler.getEmittedModule?.(args.path)?.code;
              if (code === undefined) {
                try {
                  const real = fs.realpathSync(args.path);
                  code = emittedMap.get(real) ?? compiler.getEmittedModule?.(real)?.code;
                } catch {}
              }
              if (code !== undefined) {
                if (dev && code.includes('import.meta.hot')) {
                  code = code.replace(
                    /\bimport\.meta\.hot\b/g,
                    '(globalThis.__ngrsMfHot || globalThis.__ngrsBunHot)',
                  );
                }
                return { contents: code, loader: 'ts' };
              }
              return undefined;
            });
          },
        },
      ],
    });
    } finally {
      await rm(stageDir, { recursive: true, force: true }).catch(() => {});
    }

    if (!bunRes.success) {
      const msg = (bunRes.logs || []).map((l) => l.message || String(l)).join('\n');
      throw new Error(msg || 'Bun.build failed for Module Federation exposed modules.');
    }

    for (const artifact of bunRes.outputs) {
      let fileName = path.posix.basename(artifact.path.replace(/\\/g, '/'));
      const itemName = fileName.replace(/\.js$/, '');
      const isEntry = artifact.kind === 'entry-point' && nameToKey.has(itemName);
      let chunkCode = await artifact.text();
      if (dev && chunkCode.includes('import.meta.hot')) {
        chunkCode = chunkCode.replace(
          /\bimport\.meta\.hot\b/g,
          '(globalThis.__ngrsMfHot || globalThis.__ngrsBunHot || import.meta.hot)',
        );
      }
      if (isEntry && !dev) {
        const hash8 = createHash('sha256').update(chunkCode).digest('hex').slice(0, 8);
        fileName = `${itemName}-${hash8}.js`;
      }
      if (outDir) {
        const dest = path.join(outDir, fileName);
        await writeFile(dest, chunkCode, 'utf8');
        exposedFilesOnDisk.set(fileName, { absPath: dest, code: chunkCode });
      } else {
        exposedFilesOnDisk.set(fileName, { code: chunkCode });
      }
      if (isEntry) {
        exposedManifestEntries.push({
          key: nameToKey.get(itemName),
          outFileName: urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${fileName}` : fileName,
        });
      }
    }

    return { exposedManifestEntries, exposedFilesOnDisk, compiler };
  }

  const rolldownMod = await loadRolldown(appOptions.workspaceRoot);
  const bundlerTsconfig = fs.existsSync(resolvedTsconfig)
    ? prepareBundlerTsconfig(resolvedTsconfig)
    : undefined;
  let bundle = null;

  try {
    bundle = await rolldownMod.rolldown({
      cwd: appOptions.workspaceRoot,
      input: inputMap,
      platform: 'browser',
      tsconfig: bundlerTsconfig ?? false,
      external: sharedSpecSet.size > 0 ? (id) => sharedSpecSet.has(id) : undefined,
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        tsconfigFilename: bundlerTsconfig,
        conditionNames: [
          'es2022',
          'es2015',
          'module',
          'import',
          'browser',
          dev ? 'development' : 'production',
          'default',
        ],
        mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main'],
      },
      transform: {
        target: 'es2022',
        define: {
          'process.env.NODE_ENV': JSON.stringify(dev ? 'development' : 'production'),
          ...(dev ? {} : { ngDevMode: 'false', ngI18nClosureMode: 'false' }),
        },
      },
      plugins: [
        {
          name: 'ngrs-mf:exposed-angular-compiler',
          load: {
            filter: {
              id: {
                include: /\.[cm]?tsx?(?:$|\?)/,
                exclude: [/[\\/]node_modules[\\/]/, /\.d\.[cm]?ts$/],
              },
            },
            handler(id) {
              const cleanId = id.split('?')[0];
              const posixClean = cleanId.replace(/\\/g, '/');
              const cachedCode =
                emittedModuleMap?.get(posixClean) ?? emittedModuleMap?.get(cleanId);
              if (cachedCode !== undefined) {
                return { code: cachedCode, map: null };
              }
              const mod = compiler.getEmittedModule?.(cleanId);
              if (!mod) return null;
              return { code: mod.code, map: null };
            },
          },
        },
      ],
    });

    const generated = await bundle.generate({
      format: 'es',
      minify: !dev,
      entryFileNames: '[name].js',
      chunkFileNames: 'mf-chunk-[hash].js',
    });

    for (const item of generated.output) {
      if (item.type !== 'chunk') continue;
      let fileName = item.fileName;
      let chunkCode = item.code;
      if (dev && chunkCode.includes('import.meta.hot')) {
        chunkCode = chunkCode.replace(/\bimport\.meta\.hot\b/g, '(globalThis.__ngrsMfHot || import.meta.hot)');
      }
      if (item.isEntry && !dev) {
        const hash8 = createHash('sha256').update(chunkCode).digest('hex').slice(0, 8);
        fileName = `${item.name}-${hash8}.js`;
      }
      if (outDir) {
        const dest = path.join(outDir, fileName);
        await writeFile(dest, chunkCode, 'utf8');
        exposedFilesOnDisk.set(fileName, { absPath: dest, code: chunkCode });
      } else {
        exposedFilesOnDisk.set(fileName, { code: chunkCode });
      }
      if (item.isEntry && nameToKey.has(item.name)) {
        exposedManifestEntries.push({
          key: nameToKey.get(item.name),
          outFileName: urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${fileName}` : fileName,
        });
      }
    }
  } finally {
    if (bundle) await bundle.close().catch(() => {});
  }

  return { exposedManifestEntries, exposedFilesOnDisk, compiler };
}

/**
 * Builds an Angular Native Federation Host or Remote application using `@ngrs/build` + Rolldown.
 */
export async function buildFederation(options = {}, context = {}) {
  const workspaceRoot = path.resolve(
    context?.workspaceRoot || context?.root || options?.workspaceRoot || process.cwd(),
  );
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose ?? context?.isVerbose));

  const loaded = context?.projectsConfigurations?.projects
    ? {
        workspaceRoot,
        workspace: {
          version: context.projectsConfigurations.version ?? 2,
          defaultProject: context.nxJsonConfiguration?.defaultProject,
          projects: context.projectsConfigurations.projects,
          nxJson: context.nxJsonConfiguration,
          _workspaceRoot: workspaceRoot,
        },
      }
    : await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(
    loaded.workspace,
    context?.target?.project || context?.projectName || options?.project,
  );
  const projectMetadata = loaded.workspace.projects[projectName] || {};

  let targetSpec;
  if (typeof options.target === 'string' && options.target.trim()) {
    targetSpec = parseTargetString(options.target.trim(), projectName, 'build');
  } else {
    const targetName = context?.target?.target || context?.targetName || 'build';
    const configuration =
      context?.target?.configuration || context?.configurationName || options?.configuration;
    targetSpec = {
      project: projectName,
      target: targetName,
      ...(configuration ? { configuration } : {}),
    };
  }

  const targetProjectMeta = loaded.workspace.projects[targetSpec.project] || projectMetadata;
  const targets = targetProjectMeta.architect || targetProjectMeta.targets || {};
  const workspaceTargetOpts = targets[targetSpec.target]
    ? resolveTargetOptions(loaded.workspace, targetSpec, 'production')
    : {};

  const mergedTargetOpts = interpolateNxTokens(
    {
      ...workspaceTargetOpts,
      ...options,
    },
    {
      projectRoot: targetProjectMeta.root ?? '',
      projectName: targetSpec.project,
      workspaceRoot: loaded.workspaceRoot,
    },
  );
  const rawAppOpts = { ...mergedTargetOpts };
  delete rawAppOpts.workspaceRoot;
  delete rawAppOpts.project;
  delete rawAppOpts.configuration;
  delete rawAppOpts.federationConfig;
  delete rawAppOpts.target;
  delete rawAppOpts.dev;

  const appOptions = normalizeApplicationOptions(
    rawAppOpts,
    targetProjectMeta,
    loaded.workspaceRoot,
    targetSpec.project,
  );

  const { config: fedConfig } = await loadFederationConfig(
    loaded.workspaceRoot,
    appOptions.projectRoot,
    mergedTargetOpts.federationConfig,
  );
  let sharedMap = resolveSharedDependencies(fedConfig, {
    workspaceRoot: loaded.workspaceRoot,
    projectRoot: appOptions.projectRoot,
    tsconfigPath: appOptions.tsconfigPath,
  });
  if (fedConfig.features?.ignoreUnusedDeps) {
    sharedMap = filterUnusedSharedDependencies(
      sharedMap,
      appOptions.projectSourceRoot || appOptions.projectRoot,
    );
  }
  const sharedSpecs = Object.keys(sharedMap);
  const devMode = Boolean(options.dev ?? !appOptions.optimization?.scripts);

  // Mark all shared packages AND declared remote prefixes (`shop/*`, `cart/*`) as external in the main application bundle so they resolve via Import Map
  const remoteExternals = (fedConfig.remotes || []).map((r) => `${r}/*`);
  const federatedAppOptions = {
    ...appOptions,
    externalDependencies: [
      ...new Set([...(appOptions.externalDependencies || []), ...sharedSpecs, ...(fedConfig.remotes || []), ...remoteExternals]),
    ],
  };

  const buildResult = await executeApplicationBuild(federatedAppOptions, logger);
  if (!buildResult?.success) {
    return buildResult;
  }

  const browserOutDir =
    appOptions.outputOptions?.browserDir ||
    path.join(appOptions.outputOptions.base, appOptions.outputOptions.browser || 'browser');
  await mkdir(browserOutDir, { recursive: true });

  // Multi-locale i18n federation build (`localize: true | ["vi", "en-US"]`)
  if (appOptions.localize && appOptions.i18n) {
    const i18nConfig = appOptions.i18n;
    const sourceLocale =
      typeof i18nConfig.sourceLocale === 'string'
        ? i18nConfig.sourceLocale
        : i18nConfig.sourceLocale?.code || 'en-US';
    const configuredLocales = i18nConfig.locales || {};
    const targetLocales = [
      ...new Set(
        appOptions.localize === true
          ? [sourceLocale, ...Object.keys(configuredLocales)]
          : Array.isArray(appOptions.localize)
            ? appOptions.localize
            : [],
      ),
    ];

    if (targetLocales.length > 0) {
      const [
        { sharedManifestEntries, sharedFilesOnDisk, sharedFileContents },
        { exposedManifestEntries, exposedFilesOnDisk },
      ] = await Promise.all([
          bundleSharedDependencies({
            sharedMap,
            workspaceRoot: loaded.workspaceRoot,
            projectRoot: appOptions.projectRoot,
            outDir: null,
            dev: devMode,
            bundler: federatedAppOptions.bundler,
          }),
          bundleExposedModules({
            exposes: fedConfig.exposes,
            sharedSpecs,
            appOptions: federatedAppOptions,
            outDir: null,
            dev: devMode,
            bundler: federatedAppOptions.bundler,
          }),
        ]);

      const remoteEntry = {
        name: fedConfig.name || projectName,
        shared: sharedManifestEntries,
        exposes: exposedManifestEntries,
      };
      const remoteEntriesByLocale = {};

      for (const locale of targetLocales) {
        const localeCfg = configuredLocales[locale];
        let subPath = locale;
        const translations = new Map();
        if (locale !== sourceLocale && localeCfg) {
          if (typeof localeCfg === 'object' && typeof localeCfg.subPath === 'string') {
            subPath = localeCfg.subPath;
          } else if (typeof localeCfg === 'object' && typeof localeCfg.baseHref === 'string') {
            subPath = localeCfg.baseHref.replace(/^\/+|\/+$/g, '') || locale;
          }
          const transFiles =
            typeof localeCfg === 'string'
              ? [localeCfg]
              : Array.isArray(localeCfg.translation)
                ? localeCfg.translation
                : localeCfg.translation
                  ? [localeCfg.translation]
                  : [];
          for (const relFile of transFiles) {
            const absFile = path.resolve(loaded.workspaceRoot, relFile);
            if (fs.existsSync(absFile)) {
              const parsed = await parseTranslationFile(absFile);
              for (const [k, v] of parsed.entries()) translations.set(k, v);
            }
          }
        }

        const localeDir = path.join(browserOutDir, subPath);
        await mkdir(localeDir, { recursive: true });

        if (sharedFileContents && sharedFileContents.size > 0) {
          for (const [fileName, code] of sharedFileContents.entries()) {
            await writeFile(path.join(localeDir, fileName), code, 'utf8');
          }
        } else {
          for (const [fileName, srcAbs] of sharedFilesOnDisk.entries()) {
            await copyFile(srcAbs, path.join(localeDir, fileName));
          }
        }
        for (const [fileName, entry] of exposedFilesOnDisk.entries()) {
          const localizedCode = translateLocalizedCode(entry.code, translations);
          await writeFile(path.join(localeDir, fileName), localizedCode, 'utf8');
        }

        const localeRemoteEntryPath = path.join(localeDir, 'remoteEntry.json');
        await writeFile(localeRemoteEntryPath, JSON.stringify(remoteEntry, null, 2), 'utf8');
        const localeImportMap = buildLocalImportMap({
          sharedManifestEntries,
          exposedManifestEntries,
          remoteName: remoteEntry.name,
          urlBasePrefix: './',
        });
        for (const htmlFile of ['index.html', 'index.csr.html']) {
          const absHtml = path.join(localeDir, htmlFile);
          if (fs.existsSync(absHtml)) {
            const rawHtml = await readFile(absHtml, 'utf8');
            await writeFile(absHtml, injectPreModuleImportMap(rawHtml, localeImportMap), 'utf8');
          }
        }
        remoteEntriesByLocale[locale] = localeRemoteEntryPath;
      }

      return {
        ...buildResult,
        outputPath: browserOutDir,
        remoteEntry,
        remoteEntryPath: remoteEntriesByLocale[sourceLocale] || Object.values(remoteEntriesByLocale)[0],
        remoteEntriesByLocale,
      };
    }
  }

  const [{ sharedManifestEntries }, { exposedManifestEntries }] = await Promise.all([
    bundleSharedDependencies({
      sharedMap,
      workspaceRoot: loaded.workspaceRoot,
      projectRoot: appOptions.projectRoot,
      outDir: browserOutDir,
      dev: devMode,
      bundler: federatedAppOptions.bundler,
    }),
    bundleExposedModules({
      exposes: fedConfig.exposes,
      sharedSpecs,
      appOptions: federatedAppOptions,
      outDir: browserOutDir,
      dev: devMode,
      bundler: federatedAppOptions.bundler,
    }),
  ]);

  const remoteEntry = {
    name: fedConfig.name || projectName,
    shared: sharedManifestEntries,
    exposes: exposedManifestEntries,
  };
  const remoteEntryPath = path.join(browserOutDir, 'remoteEntry.json');
  await writeFile(remoteEntryPath, JSON.stringify(remoteEntry, null, 2), 'utf8');

  // Inject pre-module `<script type="importmap">` before `<link rel="modulepreload">` / `<script type="module">`
  // in emitted HTML files so browsers resolve bare shared specifiers (and static remote URLs) before any module loads.
  const prodRemoteUrls = discoverWorkspaceManifestRemotes(
    loaded.workspaceRoot,
    appOptions.projectRoot,
    fedConfig.rawRemotes ?? fedConfig.remotes,
    null,
  );
  const prodImportMap =
    Object.keys(prodRemoteUrls).length > 0
      ? await buildDevServerPreModuleImportMap({
          hostName: remoteEntry.name || '__host__',
          sharedManifestEntries,
          exposedManifestEntries,
          urlBasePrefix: './',
          remoteUrls: prodRemoteUrls,
        })
      : buildLocalImportMap({
          sharedManifestEntries,
          exposedManifestEntries,
          remoteName: remoteEntry.name,
          urlBasePrefix: './',
        });
  for (const htmlFile of ['index.html', 'index.csr.html']) {
    const absHtml = path.join(browserOutDir, htmlFile);
    if (fs.existsSync(absHtml)) {
      const rawHtml = await readFile(absHtml, 'utf8');
      await writeFile(absHtml, injectPreModuleImportMap(rawHtml, prodImportMap), 'utf8');
    }
  }

  return {
    ...buildResult,
    outputPath: browserOutDir,
    remoteEntry,
    remoteEntryPath,
  };
}

export async function* executeFederationBuildBuilder(options = {}, context = {}) {
  const res = await buildFederation(options, context);
  yield res;
}
