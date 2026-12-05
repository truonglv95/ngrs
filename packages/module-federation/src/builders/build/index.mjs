import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, mkdir, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

import {
  createConsoleLogger,
  executeApplicationBuild,
  loadWorkspace,
  normalizeApplicationOptions,
  parseTargetString,
  parseTranslationFile,
  resolveProjectName,
  resolveTargetOptions,
  translateLocalizedCode,
} from '@ngrs/build';
import {
  filterUnusedSharedDependencies,
  loadFederationConfig,
  resolveSharedDependencies,
} from '../../config.mjs';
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

  const rolldownMod = await loadRolldown(appOptions.workspaceRoot);
  const sharedSpecSet = new Set(sharedSpecs);

  const inputMap = {};
  const nameToKey = new Map();
  for (const [key, relPath] of entries) {
    const cleanName = sanitizeExposedName(key);
    const absEntry = path.resolve(appOptions.projectRoot || appOptions.workspaceRoot, relPath);
    inputMap[cleanName] = absEntry;
    nameToKey.set(cleanName, key);
  }

  if (outDir) {
    await mkdir(outDir, { recursive: true });
  }

  let bundle = null;
  const exposedManifestEntries = [];
  /** @type {Map<string, { absPath?: string, code: string }>} */
  const exposedFilesOnDisk = new Map();

  try {
    bundle = await rolldownMod.rolldown({
      cwd: appOptions.workspaceRoot,
      input: inputMap,
      platform: 'browser',
      external: sharedSpecSet.size > 0 ? (id) => sharedSpecSet.has(id) : undefined,
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        tsconfigFilename: fs.existsSync(resolvedTsconfig) ? resolvedTsconfig : undefined,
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
  const workspaceRoot = context?.workspaceRoot || options?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));

  const loaded = await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(
    loaded.workspace,
    context?.target?.project || options?.project,
  );
  const projectMetadata = loaded.workspace.projects[projectName] || {};

  let targetSpec;
  if (typeof options.target === 'string' && options.target.trim()) {
    targetSpec = parseTargetString(options.target.trim(), projectName, 'build');
  } else {
    const targetName = context?.target?.target || 'build';
    const configuration = context?.target?.configuration || options?.configuration;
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

  const rawAppOpts = {
    ...workspaceTargetOpts,
    ...options,
  };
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
    options.federationConfig,
  );
  let sharedMap = resolveSharedDependencies(fedConfig, {
    workspaceRoot: loaded.workspaceRoot,
    projectRoot: appOptions.projectRoot,
  });
  if (fedConfig.features?.ignoreUnusedDeps) {
    sharedMap = filterUnusedSharedDependencies(
      sharedMap,
      appOptions.projectSourceRoot || appOptions.projectRoot,
    );
  }
  const sharedSpecs = Object.keys(sharedMap);
  const devMode = Boolean(options.dev ?? !appOptions.optimization?.scripts);

  // Mark all shared packages as external in the main application bundle so they resolve via Import Map
  const federatedAppOptions = {
    ...appOptions,
    externalDependencies: [
      ...new Set([...(appOptions.externalDependencies || []), ...sharedSpecs]),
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
      const [{ sharedManifestEntries, sharedFilesOnDisk }, { exposedManifestEntries, exposedFilesOnDisk }] =
        await Promise.all([
          bundleSharedDependencies({
            sharedMap,
            workspaceRoot: loaded.workspaceRoot,
            projectRoot: appOptions.projectRoot,
            outDir: null,
            dev: devMode,
          }),
          bundleExposedModules({
            exposes: fedConfig.exposes,
            sharedSpecs,
            appOptions: federatedAppOptions,
            outDir: null,
            dev: devMode,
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

        for (const [fileName, srcAbs] of sharedFilesOnDisk.entries()) {
          await copyFile(srcAbs, path.join(localeDir, fileName));
        }
        for (const [fileName, entry] of exposedFilesOnDisk.entries()) {
          const localizedCode = translateLocalizedCode(entry.code, translations);
          await writeFile(path.join(localeDir, fileName), localizedCode, 'utf8');
        }

        const localeRemoteEntryPath = path.join(localeDir, 'remoteEntry.json');
        await writeFile(localeRemoteEntryPath, JSON.stringify(remoteEntry, null, 2), 'utf8');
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
    }),
    bundleExposedModules({
      exposes: fedConfig.exposes,
      sharedSpecs,
      appOptions: federatedAppOptions,
      outDir: browserOutDir,
      dev: devMode,
    }),
  ]);

  const remoteEntry = {
    name: fedConfig.name || projectName,
    shared: sharedManifestEntries,
    exposes: exposedManifestEntries,
  };
  const remoteEntryPath = path.join(browserOutDir, 'remoteEntry.json');
  await writeFile(remoteEntryPath, JSON.stringify(remoteEntry, null, 2), 'utf8');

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
