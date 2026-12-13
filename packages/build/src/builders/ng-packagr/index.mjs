import fs from 'node:fs';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { formatDiagnostics } from '@ngrs/vite';
import { parse as parseJsonc } from 'jsonc-parser';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { formatBuildMessage, resolveColorsOption } from '../../stats-table.mjs';
import {
  loadWorkspace,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';
import {
  bundleLibraryFesmWithBun,
  bundleLibraryFesmWithVite,
  collectInheritedTsconfigPaths,
  copyNgPackageAssets,
  resolveEntryFileForDir,
  slugifyPackageName,
} from './helpers.mjs';

const localRequire = createRequire(import.meta.url);
const {
  NgrsProgram,
  discoverSecondaryNgPackages: nativeDiscoverSecondaryNgPackages,
  collectTsImportsInDir: nativeCollectTsImportsInDir,
  groupApfEntryPointsByTopoWave: nativeGroupApfEntryPointsByTopoWave,
  rollupApfEntryPointDts: nativeRollupApfEntryPointDts,
} = localRequire('@ngrs/compiler');

/**
 * Groups library entry points into DAG topological waves via native Rust `groupApfEntryPointsByTopoWave`.
 */
export function groupEntryPointsByTopoWave(entries) {
  const byName = new Map(entries.map((e) => [e.moduleName, e]));
  const depInputs = entries.map((e) => ({
    moduleName: e.moduleName,
    deps: Array.isArray(e.deps) ? e.deps : [],
  }));
  const nameWaves = nativeGroupApfEntryPointsByTopoWave(depInputs);
  return nameWaves.map((wave) => wave.map((name) => byName.get(name)).filter(Boolean));
}

/**
 * Rolls up an entry point's local `.d.ts` graph into a single flat APF `.d.ts` bundle via Rust AST.
 */
export function bundleEntryPointDts(entryDtsRelName, emittedDtsMap) {
  if (!emittedDtsMap || !emittedDtsMap.has(entryDtsRelName)) {
    return null;
  }
  const list = [];
  for (const [relPath, dts] of emittedDtsMap.entries()) {
    list.push({ path: relPath, dts });
  }
  return nativeRollupApfEntryPointDts(entryDtsRelName, list) ?? null;
}

/**
 * Builds an Angular library (`ng-package.json` + secondary entry points) into Angular Package
 * Format (APF) FESM2022 + `.d.ts` declarations + copied `assets` using Rust `NgrsProgram`.
 */
export async function executeNgPackagrBuild(rawOptions = {}, context = {}) {
  const startTime = performance.now();
  const workspaceRoot = context?.workspaceRoot || rawOptions?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(rawOptions?.verbose));

  let workspace = context?._workspace || null;
  let projectName = context?.target?.project || rawOptions?.projectName;
  let projectMeta = {};
  if (workspace) {
    projectName = resolveProjectName(workspace, projectName);
    projectMeta = workspace.projects?.[projectName] || {};
  } else {
    try {
      const loaded = await loadWorkspace(workspaceRoot);
      workspace = loaded.workspace;
      projectName = resolveProjectName(workspace, projectName);
      projectMeta = workspace.projects?.[projectName] || {};
    } catch {
      if (typeof context?.getProjectMetadata === 'function' && projectName) {
        try {
          projectMeta = (await context.getProjectMetadata(projectName)) || {};
        } catch {}
      }
      projectName = projectName || path.basename(workspaceRoot);
    }
  }

  let options = { ...(rawOptions || {}) };
  if (workspace && projectName) {
    const targetName = context?.target?.target || 'build';
    const targets = projectMeta.architect || projectMeta.targets || {};
    if (targets[targetName]) {
      const resolvedTarget = resolveTargetOptions(
        workspace,
        {
          project: projectName,
          target: targetName,
          ...(context?.target?.configuration || options.configuration
            ? { configuration: context?.target?.configuration || options.configuration }
            : {}),
        },
        'production',
      );
      options = { ...resolvedTarget, ...options };
    }
  }

  const colors = resolveColorsOption(options.colors);
  const projectRoot = path.resolve(workspaceRoot, projectMeta.root || '');

  let ngPkgConfig = {};
  let ngPkgDir = projectRoot;
  if (typeof options.project === 'string') {
    const absProj = path.resolve(workspaceRoot, options.project);
    ngPkgDir =
      fs.existsSync(absProj) && fs.statSync(absProj).isDirectory()
        ? absProj
        : path.dirname(absProj);
    const candNgPkg = absProj.endsWith('.json') ? absProj : path.join(ngPkgDir, 'ng-package.json');
    if (fs.existsSync(candNgPkg)) {
      ngPkgConfig =
        parseJsonc(await readFile(candNgPkg, 'utf8'), [], { allowTrailingComma: true }) || {};
    }
  } else {
    const candNgPkg = path.join(projectRoot, 'ng-package.json');
    if (fs.existsSync(candNgPkg)) {
      ngPkgConfig =
        parseJsonc(await readFile(candNgPkg, 'utf8'), [], { allowTrailingComma: true }) || {};
    }
  }

  const libPkgPath = path.join(ngPkgDir, 'package.json');
  const fallbackPkgPath = path.join(projectRoot, 'package.json');
  const effectivePkgPath = fs.existsSync(libPkgPath) ? libPkgPath : fallbackPkgPath;
  const libPkgJson = fs.existsSync(effectivePkgPath)
    ? JSON.parse(await readFile(effectivePkgPath, 'utf8'))
    : { name: projectName, version: '0.0.1' };
  const rootPkgName = libPkgJson.name || projectName;

  const destDir = options.outputPath
    ? path.resolve(workspaceRoot, options.outputPath)
    : ngPkgConfig.dest
      ? path.resolve(ngPkgDir, ngPkgConfig.dest)
      : path.join(workspaceRoot, 'dist', projectMeta.root || projectName);

  const primaryEntryFile = resolveEntryFileForDir(ngPkgDir, ngPkgConfig);
  if (!primaryEntryFile) {
    const msg = `Could not find library entry file (e.g. src/public-api.ts or src/index.ts) in "${ngPkgDir}".`;
    logger.error(formatBuildMessage(msg, 'error', colors));
    return { success: false, error: msg };
  }

  const tsconfigCandidates = [
    options.tsConfig && path.resolve(workspaceRoot, options.tsConfig),
    path.join(ngPkgDir, 'tsconfig.lib.prod.json'),
    path.join(ngPkgDir, 'tsconfig.lib.json'),
    path.join(projectRoot, 'tsconfig.lib.prod.json'),
    path.join(projectRoot, 'tsconfig.lib.json'),
    path.join(ngPkgDir, 'tsconfig.json'),
    path.join(projectRoot, 'tsconfig.json'),
  ].filter(Boolean);
  const baseTsconfigPath = tsconfigCandidates.find((p) => fs.existsSync(p));
  if (!baseTsconfigPath) {
    const msg = `Could not find library tsconfig.json in "${ngPkgDir}".`;
    logger.error(formatBuildMessage(msg, 'error', colors));
    return { success: false, error: msg };
  }

  if (options.deleteOutputPath ?? ngPkgConfig.deleteDestPath ?? true) {
    await rm(destDir, { recursive: true, force: true });
  }
  const fesmDir = path.join(destDir, 'fesm2022');
  await mkdir(fesmDir, { recursive: true });

  const discoveredSecondaries = nativeDiscoverSecondaryNgPackages(ngPkgDir);
  const secondaryDirSet = new Set(discoveredSecondaries.map((s) => path.resolve(s.dir)));

  const rawEntryPoints = [
    {
      isPrimary: true,
      subPath: '',
      moduleName: rootPkgName,
      dir: ngPkgDir,
      ngPkgConfig,
      entryFile: primaryEntryFile,
    },
  ];

  for (const sec of discoveredSecondaries) {
    const secCfg =
      parseJsonc(await readFile(sec.ngPkgPath, 'utf8'), [], { allowTrailingComma: true }) || {};
    const secEntryFile = resolveEntryFileForDir(sec.dir, secCfg);
    if (!secEntryFile) {
      const msg = `Could not find secondary entry file for "${rootPkgName}/${sec.subPath}" in "${sec.dir}".`;
      logger.error(formatBuildMessage(msg, 'error', colors));
      return { success: false, error: msg };
    }
    rawEntryPoints.push({
      isPrimary: false,
      subPath: sec.subPath,
      moduleName: `${rootPkgName}/${sec.subPath}`,
      dir: sec.dir,
      ngPkgConfig: secCfg,
      entryFile: secEntryFile,
    });
  }

  const allModuleNames = new Set(rawEntryPoints.map((e) => e.moduleName));
  for (const ep of rawEntryPoints) {
    const excludeDirs = ep.isPrimary
      ? secondaryDirSet
      : new Set(
          [...secondaryDirSet].filter(
            (d) => d !== path.resolve(ep.dir) && d.startsWith(path.resolve(ep.dir) + path.sep),
          ),
        );
    const imps = nativeCollectTsImportsInDir(ep.dir, [...excludeDirs]);
    ep.deps = imps.filter((imp) => imp !== ep.moduleName && allModuleNames.has(imp));
  }

  const topoWaves = groupEntryPointsByTopoWave(rawEntryPoints);
  const orderedEntryPoints = topoWaves.flat();
  const compilationMode = options.compilationMode || 'partial';
  const shouldFlattenDts = options.flattenDts !== false;
  const useBunFesmBundler =
    typeof globalThis.Bun?.build === 'function' && options.bundler !== 'vite';
  const pkgSlug = slugifyPackageName(rootPkgName);

  const builtEntryDtsMap = new Map();
  const tempTsconfigDir = path.join(
    destDir,
    `.ngrs-tsconfig-${process.pid}-${Date.now().toString(36)}`,
  );
  if (orderedEntryPoints.length > 1) {
    await mkdir(tempTsconfigDir, { recursive: true });
  }

  const baseInheritedAbsPaths =
    orderedEntryPoints.length > 1 ? await collectInheritedTsconfigPaths(baseTsconfigPath) : {};

  const toTsconfigRelPath = (fromDir, targetAbs) => {
    const rel = toPosixPath(path.relative(fromDir, targetAbs));
    return rel.startsWith('.') ? rel : `./${rel}`;
  };

  const secondaryExports = {};
  const typesOutDir = path.join(destDir, 'types');

  async function buildSingleEntryPoint(ep, builtPathsSnapshot) {
    const epIncludePaths = [
      ...(ngPkgConfig?.lib?.styleIncludePaths || []).map((p) => path.resolve(ngPkgDir, p)),
      ...(ep.ngPkgConfig?.lib?.styleIncludePaths || []).map((p) => path.resolve(ep.dir, p)),
    ];

    let activeTsconfig = baseTsconfigPath;
    if (orderedEntryPoints.length > 1) {
      const epSlug = ep.isPrimary ? 'primary' : slugifyPackageName(ep.subPath);
      activeTsconfig = path.join(tempTsconfigDir, `tsconfig.${epSlug}.json`);
      const mergedPaths = {};
      for (const [k, absArr] of Object.entries(baseInheritedAbsPaths)) {
        mergedPaths[k] = absArr.map((absTarget) => toTsconfigRelPath(tempTsconfigDir, absTarget));
      }
      for (const [modName, dtsAbs] of builtPathsSnapshot.entries()) {
        mergedPaths[modName] = [toTsconfigRelPath(tempTsconfigDir, dtsAbs)];
      }
      const excludeGlobs = [
        '**/*.spec.ts',
        '**/*.test.ts',
        ...(ep.isPrimary
          ? discoveredSecondaries.map((s) => `${toTsconfigRelPath(tempTsconfigDir, s.dir)}/**/*`)
          : []),
      ];
      const synthTsconfig = {
        extends: toTsconfigRelPath(tempTsconfigDir, baseTsconfigPath),
        compilerOptions: { declaration: true, paths: mergedPaths },
        files: [toTsconfigRelPath(tempTsconfigDir, ep.entryFile)],
        include: [],
        exclude: excludeGlobs,
      };
      await writeFile(activeTsconfig, JSON.stringify(synthTsconfig, null, 2) + '\n', 'utf8');
    }

    const sourceMapEnabled = Boolean(options.sourceMap ?? true);
    const compilerOpts = {
      compilationMode,
      emitDts: true,
      hmr: false,
      sourceMap: sourceMapEnabled,
      ...(epIncludePaths.length > 0 ? { styleIncludePaths: epIncludePaths } : {}),
    };
    const compiler =
      typeof NgrsProgram.openAsync === 'function'
        ? await NgrsProgram.openAsync(activeTsconfig, compilerOpts)
        : NgrsProgram.open(activeTsconfig, compilerOpts);

    const diags = compiler.getDiagnostics();
    const { warnings, errors } = formatDiagnostics(diags, workspaceRoot);
    if (warnings.length > 0) {
      logger.warn(warnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
    }
    if (errors.length > 0) {
      logger.error(errors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
      return { ok: false, errors };
    }

    const epFlatBase = ep.isPrimary
      ? pkgSlug
      : `${pkgSlug}-${slugifyPackageName(ep.subPath)}`;
    const epFesmName = `${epFlatBase}.mjs`;

    if (useBunFesmBundler) {
      await bundleLibraryFesmWithBun({
        compiler,
        entryFile: ep.entryFile,
        fesmDir,
        epFesmName,
        sourceMap: sourceMapEnabled,
      });
    } else {
      await bundleLibraryFesmWithVite({
        epDir: ep.dir,
        entryFile: ep.entryFile,
        activeTsconfig,
        workspaceRoot,
        compilationMode,
        epIncludePaths,
        fesmDir,
        epFesmName,
        sourceMap: sourceMapEnabled,
      });
    }

    const epOutDir = ep.isPrimary ? destDir : path.join(destDir, ep.subPath);
    await mkdir(epOutDir, { recursive: true });
    const rawSourceBaseDir = path.resolve(path.dirname(ep.entryFile));
    let realSourceBaseDir = rawSourceBaseDir;
    try {
      realSourceBaseDir = fs.realpathSync(rawSourceBaseDir);
    } catch {}

    const emittedDtsMap = new Map();
    const emittedDtsList =
      typeof compiler.getAllEmittedDtsFiles === 'function'
        ? compiler.getAllEmittedDtsFiles()
        : compiler.getAllEmittedFiles();
    for (const emitted of emittedDtsList) {
      if (!emitted.dts) continue;
      const absOut = path.resolve(workspaceRoot, emitted.path);
      const matchedBase = absOut.startsWith(rawSourceBaseDir)
        ? rawSourceBaseDir
        : absOut.startsWith(realSourceBaseDir)
          ? realSourceBaseDir
          : null;
      if (!matchedBase) continue;
      if (
        ep.isPrimary &&
        [...secondaryDirSet].some((d) => {
          let rd = d;
          try {
            rd = fs.realpathSync(d);
          } catch {}
          return absOut.startsWith(d + path.sep) || absOut.startsWith(rd + path.sep);
        })
      ) {
        continue;
      }
      if (/\.(?:spec|test)\.[cm]?[jt]sx?$/.test(absOut)) continue;
      const rel = toPosixPath(path.relative(matchedBase, absOut)).replace(
        /\.[cm]?[jt]sx?$/,
        '.d.ts',
      );
      emittedDtsMap.set(rel, emitted.dts);
      const destDts = path.join(epOutDir, rel);
      await mkdir(path.dirname(destDts), { recursive: true });
      await writeFile(destDts, emitted.dts, 'utf8');
    }

    const entryDtsRelName = toPosixPath(path.relative(rawSourceBaseDir, ep.entryFile)).replace(
      /\.tsx?$/,
      '.d.ts',
    );
    let emittedEntryDtsAbs = path.join(epOutDir, entryDtsRelName);
    let rootTypesRel = ep.isPrimary ? `./${entryDtsRelName}` : `./${ep.subPath}/${entryDtsRelName}`;
    let subTypesRel = `./${entryDtsRelName}`;

    if (shouldFlattenDts) {
      const rolledDts = bundleEntryPointDts(entryDtsRelName, emittedDtsMap);
      if (rolledDts) {
        await mkdir(typesOutDir, { recursive: true });
        const flatDtsAbs = path.join(typesOutDir, `${epFlatBase}.d.ts`);
        await writeFile(flatDtsAbs, rolledDts, 'utf8');
        emittedEntryDtsAbs = flatDtsAbs;
        rootTypesRel = `./types/${epFlatBase}.d.ts`;
        if (!ep.isPrimary) {
          const depth = ep.subPath.split('/').length;
          const upPrefix = Array(depth).fill('..').join('/');
          subTypesRel = `${upPrefix}/types/${epFlatBase}.d.ts`;
        } else {
          subTypesRel = rootTypesRel;
        }
      }
    }

    if (!ep.isPrimary) {
      const depth = ep.subPath.split('/').length;
      const upPrefix = Array(depth).fill('..').join('/');
      const relFesmFromSub = `${upPrefix}/fesm2022/${epFesmName}`;
      const subPkgJson = {
        name: ep.moduleName,
        typings: subTypesRel,
        types: subTypesRel,
        main: relFesmFromSub,
        module: relFesmFromSub,
        es2022: relFesmFromSub,
        esm2022: relFesmFromSub,
        fesm2022: relFesmFromSub,
        sideEffects: false,
      };
      await writeFile(
        path.join(epOutDir, 'package.json'),
        JSON.stringify(subPkgJson, null, 2) + '\n',
        'utf8',
      );
      const rootRelFesm = `./fesm2022/${epFesmName}`;
      return {
        ok: true,
        ep,
        emittedEntryDtsAbs,
        secondaryKey: `./${ep.subPath}`,
        secondaryExport: {
          types: rootTypesRel,
          es2022: rootRelFesm,
          esm2022: rootRelFesm,
          default: rootRelFesm,
        },
      };
    }

    ep.entryDtsRel = rootTypesRel;
    ep.fesmRel = `./fesm2022/${epFesmName}`;
    return { ok: true, ep, emittedEntryDtsAbs };
  }

  try {
    for (const wave of topoWaves) {
      const snapshot = new Map(builtEntryDtsMap);
      const waveResults = await Promise.all(
        wave.map((ep) => buildSingleEntryPoint(ep, snapshot)),
      );
      for (const res of waveResults) {
        if (!res.ok) return { success: false, errors: res.errors };
      }
      for (const res of waveResults) {
        builtEntryDtsMap.set(res.ep.moduleName, res.emittedEntryDtsAbs);
        if (res.secondaryKey) {
          secondaryExports[res.secondaryKey] = res.secondaryExport;
        }
      }
    }
  } finally {
    if (orderedEntryPoints.length > 1) {
      await rm(tempTsconfigDir, { recursive: true, force: true });
    }
  }

  const keepLifecycleScripts = Boolean(
    options.keepLifecycleScripts ?? ngPkgConfig.keepLifecycleScripts ?? false,
  );
  const allowedNonPeer =
    options.allowedNonPeerDependencies ?? ngPkgConfig.allowedNonPeerDependencies ?? [];
  if (libPkgJson.dependencies && typeof libPkgJson.dependencies === 'object') {
    const allowedRegexes = ['^tslib$', ...allowedNonPeer].map((p) => {
      try {
        return new RegExp(p);
      } catch {
        return new RegExp(`^${String(p).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`);
      }
    });
    for (const depName of Object.keys(libPkgJson.dependencies)) {
      if (!allowedRegexes.some((re) => re.test(depName))) {
        logger.warn(
          formatBuildMessage(
            `Distributing npm packages with 'dependencies' is not recommended ("${depName}"). Please consider adding ${depName} to 'peerDependencies' or 'allowedNonPeerDependencies'.`,
            'warning',
            colors,
          ),
        );
      }
    }
  }

  const primaryEp = orderedEntryPoints.find((e) => e.isPrimary);
  const outPkgJson = {
    ...libPkgJson,
    sideEffects: libPkgJson.sideEffects ?? false,
    module: primaryEp.fesmRel,
    es2022: primaryEp.fesmRel,
    esm2022: primaryEp.fesmRel,
    fesm2022: primaryEp.fesmRel,
    typings: primaryEp.entryDtsRel,
    types: primaryEp.entryDtsRel,
    exports: {
      './package.json': { default: './package.json' },
      '.': {
        types: primaryEp.entryDtsRel,
        es2022: primaryEp.fesmRel,
        esm2022: primaryEp.fesmRel,
        default: primaryEp.fesmRel,
      },
      ...secondaryExports,
      ...(libPkgJson.exports || {}),
    },
  };
  if (!keepLifecycleScripts) {
    delete outPkgJson.scripts;
  }
  await writeFile(
    path.join(destDir, 'package.json'),
    JSON.stringify(outPkgJson, null, 2) + '\n',
    'utf8',
  );

  await copyNgPackageAssets(ngPkgConfig.assets, ngPkgDir, destDir);
  for (const docName of ['README.md', 'LICENSE']) {
    const srcDoc = fs.existsSync(path.join(ngPkgDir, docName))
      ? path.join(ngPkgDir, docName)
      : path.join(projectRoot, docName);
    const destDoc = path.join(destDir, docName);
    if (fs.existsSync(srcDoc) && !fs.existsSync(destDoc)) {
      await copyFile(srcDoc, destDoc);
    }
  }

  const sec = ((performance.now() - startTime) / 1000).toFixed(3);
  logger.info(
    `Built Angular library ${rootPkgName} (${orderedEntryPoints.length} entry point${orderedEntryPoints.length > 1 ? 's' : ''}, ${compilationMode} Ivy) to ${destDir} [${sec} seconds]`,
  );

  return { success: true, outputPath: destDir };
}

export async function* executeNgPackagrBuilder(options = {}, context = {}) {
  const firstRes = await executeNgPackagrBuild(options, context);
  yield firstRes;

  if (!options.watch) {
    return;
  }

  const workspaceRoot = context?.workspaceRoot || options?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));
  const rawProject = options.project || 'ng-package.json';
  const watchDir = path.dirname(path.resolve(workspaceRoot, rawProject));

  let closed = false;
  let wakeNext = null;
  const queue = [];
  let timer = null;
  let building = false;
  let pendingRebuild = false;

  const triggerRebuild = () => {
    if (closed) return;
    if (building) {
      pendingRebuild = true;
      return;
    }
    building = true;
    executeNgPackagrBuild(options, context)
      .then((res) => {
        queue.push(res);
        if (wakeNext) {
          const w = wakeNext;
          wakeNext = null;
          w();
        }
      })
      .catch((err) => {
        logger.error(err?.message || String(err));
        queue.push({ success: false, error: err?.message || String(err) });
        if (wakeNext) {
          const w = wakeNext;
          wakeNext = null;
          w();
        }
      })
      .finally(() => {
        building = false;
        if (pendingRebuild && !closed) {
          pendingRebuild = false;
          triggerRebuild();
        }
      });
  };

  let watcher = null;
  try {
    watcher = fs.watch(watchDir, { recursive: true }, (_event, filename) => {
      if (!filename) return;
      const norm = String(filename).replace(/\\/g, '/');
      if (
        norm.startsWith('dist/') ||
        norm.includes('/dist/') ||
        norm.includes('node_modules/') ||
        norm.startsWith('.git/')
      ) {
        return;
      }
      if (!/\.(?:ts|html|css|scss|sass|less|json)$/i.test(norm)) {
        return;
      }
      if (timer) clearTimeout(timer);
      timer = setTimeout(triggerRebuild, 80);
    });
  } catch (err) {
    logger.warn(`[ngrs:ng-packagr] Watch initialization warning: ${err?.message || err}`);
    return;
  }

  const stopWatch = () => {
    if (closed) return;
    closed = true;
    if (timer) clearTimeout(timer);
    try {
      watcher?.close();
    } catch {}
    if (wakeNext) {
      const w = wakeNext;
      wakeNext = null;
      w();
    }
  };
  context?.addTeardown?.(stopWatch);

  logger.info(`[ngrs:ng-packagr] Watching ${watchDir} for library changes...`);
  try {
    while (!closed) {
      if (queue.length === 0) {
        await new Promise((resolve) => {
          wakeNext = resolve;
        });
      }
      while (queue.length > 0 && !closed) {
        yield queue.shift();
      }
    }
  } finally {
    stopWatch();
  }
}

export const ngPackagrBuilder = createBuilder(executeNgPackagrBuilder);
export default ngPackagrBuilder;
