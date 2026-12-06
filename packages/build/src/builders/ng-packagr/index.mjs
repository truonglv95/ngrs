import fs from 'node:fs';
import { copyFile, mkdir, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { formatDiagnostics, stripJsoncForTsconfig } from '@ngrs/vite';
import { parse as parseJsonc } from 'jsonc-parser';
import picomatch from 'picomatch';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { formatBuildMessage, resolveColorsOption } from '../../stats-table.mjs';
import {
  loadWorkspace,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';

const localRequire = createRequire(import.meta.url);
const { NgrsProgram } = localRequire('@ngrs/compiler');

let cachedViteLibDeps = null;
async function loadViteLibDeps() {
  if (!cachedViteLibDeps) {
    const [viteMod, ngrsViteMod] = await Promise.all([import('vite'), import('@ngrs/vite')]);
    cachedViteLibDeps = {
      vite: viteMod,
      isRolldownVite: 'rolldownVersion' in viteMod && Boolean(viteMod.rolldownVersion),
      angular: ngrsViteMod.angular,
    };
  }
  return cachedViteLibDeps;
}

async function bundleLibraryFesmWithBun({
  compiler,
  entryFile,
  fesmDir,
  epFesmName,
  workspaceRoot,
  sourceMap,
}) {
  const emittedCodeMap = new Map();
  for (const f of compiler.getAllEmittedFiles()) {
    if (!f.js) continue;
    const abs = path.resolve(workspaceRoot, f.path);
    const stem = abs.replace(/\.[cm]?js$/, '');
    for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
      emittedCodeMap.set(`${stem}${ext}`, f.js);
    }
    try {
      const realDir = fs.realpathSync(path.dirname(stem));
      const realStem = path.join(realDir, path.basename(stem));
      if (realStem !== stem) {
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          emittedCodeMap.set(`${realStem}${ext}`, f.js);
        }
      }
    } catch {}
  }

  const res = await globalThis.Bun.build({
    entrypoints: [entryFile],
    outdir: fesmDir,
    target: 'browser',
    format: 'esm',
    splitting: false,
    minify: false,
    sourcemap: sourceMap ? 'external' : 'none',
    naming: {
      entry: epFesmName,
    },
    plugins: [
      {
        name: 'ngrs-bun-ng-packagr-fesm',
        setup(build) {
          build.onResolve({ filter: /^[^./\\]/ }, (args) => {
            if (path.isAbsolute(args.path)) return undefined;
            return { path: args.path, external: true };
          });
          build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
            const code = emittedCodeMap.get(path.normalize(args.path));
            if (code !== undefined) {
              return { contents: code, loader: 'js' };
            }
            return undefined;
          });
        },
      },
    ],
  });

  if (!res.success) {
    const msgs = (res.logs || []).map((l) => l.message || String(l));
    throw new Error(msgs.join('\n') || `Bun.build() FESM2022 library bundle failed for ${epFesmName}`);
  }
}

const IGNORE_SCAN_DIRS = new Set([
  'node_modules',
  'dist',
  '.git',
  '.angular',
  '.nx',
  'coverage',
  'out-tsc',
]);

function slugifyPackageName(pkgName) {
  return pkgName.replace(/^@/, '').replace(/[\\/]/g, '-');
}

async function discoverSecondaryNgPackages(rootDir) {
  const found = [];

  async function walk(curDir) {
    let entries;
    try {
      entries = await readdir(curDir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (!entry.isDirectory() || IGNORE_SCAN_DIRS.has(entry.name) || entry.name.startsWith('.')) {
        continue;
      }
      const subAbs = path.join(curDir, entry.name);
      const candPkg = path.join(subAbs, 'ng-package.json');
      if (fs.existsSync(candPkg) && fs.statSync(candPkg).isFile()) {
        const subPath = toPosixPath(path.relative(rootDir, subAbs));
        found.push({ subPath, dir: subAbs, ngPkgPath: candPkg });
      }
      await walk(subAbs);
    }
  }

  await walk(rootDir);
  return found.sort((a, b) => a.subPath.localeCompare(b.subPath));
}

async function collectTsImportsInDir(dir, excludeSubdirs) {
  const imports = new Set();
  const importRe = /(?:from|import)\s*['"]([^'"]+)['"]/g;

  async function walk(curDir) {
    let entries;
    try {
      entries = await readdir(curDir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      const full = path.join(curDir, entry.name);
      if (entry.isDirectory()) {
        if (
          IGNORE_SCAN_DIRS.has(entry.name) ||
          entry.name.startsWith('.') ||
          excludeSubdirs.has(path.resolve(full))
        ) {
          continue;
        }
        await walk(full);
      } else if (
        entry.isFile() &&
        entry.name.endsWith('.ts') &&
        !entry.name.endsWith('.spec.ts') &&
        !entry.name.endsWith('.test.ts')
      ) {
        try {
          const text = await readFile(full, 'utf8');
          let m;
          while ((m = importRe.exec(text)) !== null) {
            imports.add(m[1]);
          }
        } catch {
          // Ignore unreadable file
        }
      }
    }
  }

  await walk(dir);
  return imports;
}

function topoSortEntryPoints(entries) {
  const byName = new Map(entries.map((e) => [e.moduleName, e]));
  const visited = new Set();
  const visiting = new Set();
  const sorted = [];

  function visit(entry) {
    if (visited.has(entry.moduleName)) return;
    if (visiting.has(entry.moduleName)) {
      throw new Error(
        `Circular dependency detected between library entry points involving "${entry.moduleName}".`,
      );
    }
    visiting.add(entry.moduleName);
    for (const dep of entry.deps) {
      const depEntry = byName.get(dep);
      if (depEntry) {
        visit(depEntry);
      }
    }
    visiting.delete(entry.moduleName);
    visited.add(entry.moduleName);
    sorted.push(entry);
  }

  for (const e of entries) {
    visit(e);
  }
  return sorted;
}

async function copyNgPackageAssets(assetsConfig, ngPkgDir, destDir) {
  if (!Array.isArray(assetsConfig) || assetsConfig.length === 0) {
    return;
  }

  async function walkFiles(dirAbs, relPrefix = '') {
    const out = [];
    let entries;
    try {
      entries = await readdir(dirAbs, { withFileTypes: true });
    } catch {
      return out;
    }
    for (const entry of entries) {
      if (IGNORE_SCAN_DIRS.has(entry.name)) continue;
      const full = path.join(dirAbs, entry.name);
      const rel = relPrefix ? `${relPrefix}/${entry.name}` : entry.name;
      if (entry.isDirectory()) {
        out.push(...(await walkFiles(full, rel)));
      } else if (entry.isFile()) {
        out.push({ full, rel });
      }
    }
    return out;
  }

  for (const rawAsset of assetsConfig) {
    if (typeof rawAsset === 'string') {
      const cleanPat = toPosixPath(rawAsset).replace(/^\.\//, '');
      const directAbs = path.resolve(ngPkgDir, cleanPat);
      if (!picomatch.scan(cleanPat).isGlob && fs.existsSync(directAbs)) {
        const st = await stat(directAbs);
        if (st.isFile()) {
          const destFile = path.join(destDir, cleanPat);
          await mkdir(path.dirname(destFile), { recursive: true });
          await copyFile(directAbs, destFile);
        } else if (st.isDirectory()) {
          const files = await walkFiles(directAbs);
          for (const f of files) {
            const destFile = path.join(destDir, cleanPat, f.rel);
            await mkdir(path.dirname(destFile), { recursive: true });
            await copyFile(f.full, destFile);
          }
        }
        continue;
      }
      const matcher = picomatch(cleanPat, { dot: false });
      const allFiles = await walkFiles(ngPkgDir);
      for (const f of allFiles) {
        if (matcher(f.rel)) {
          const destFile = path.join(destDir, f.rel);
          await mkdir(path.dirname(destFile), { recursive: true });
          await copyFile(f.full, destFile);
        }
      }
    } else if (rawAsset && typeof rawAsset === 'object' && typeof rawAsset.input === 'string') {
      const inputAbs = path.resolve(ngPkgDir, rawAsset.input);
      if (!fs.existsSync(inputAbs)) continue;
      const globPat = rawAsset.glob || '**/*';
      const outPrefix = toPosixPath(rawAsset.output || '').replace(/^\/+|^\.\//g, '');
      const matcher = picomatch(globPat, {
        dot: false,
        ignore: Array.isArray(rawAsset.ignore) ? rawAsset.ignore : undefined,
      });
      const files = await walkFiles(inputAbs);
      for (const f of files) {
        if (matcher(f.rel)) {
          const destFile = path.join(destDir, outPrefix, f.rel);
          await mkdir(path.dirname(destFile), { recursive: true });
          await copyFile(f.full, destFile);
        }
      }
    }
  }
}

function resolveEntryFileForDir(dir, ngPkgConfig) {
  const candidates = [
    ngPkgConfig?.lib?.entryFile && path.resolve(dir, ngPkgConfig.lib.entryFile),
    path.join(dir, 'src', 'public-api.ts'),
    path.join(dir, 'src', 'public_api.ts'),
    path.join(dir, 'src', 'index.ts'),
    path.join(dir, 'public-api.ts'),
    path.join(dir, 'public_api.ts'),
    path.join(dir, 'index.ts'),
  ].filter(Boolean);
  return candidates.find((p) => fs.existsSync(p)) || null;
}

/**
 * Builds an Angular library (`ng-package.json` + secondary entry points) into Angular Package
 * Format (APF) FESM2022 + `.d.ts` declarations + copied `assets` using Rust `NgrsProgram`.
 */
export async function executeNgPackagrBuild(rawOptions = {}, context = {}) {
  const startTime = performance.now();
  const workspaceRoot = context?.workspaceRoot || rawOptions?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(rawOptions?.verbose));

  let workspace = null;
  let projectName = context?.target?.project || rawOptions?.projectName;
  let projectMeta = {};
  try {
    const loaded = await loadWorkspace(workspaceRoot);
    workspace = loaded.workspace;
    projectName = resolveProjectName(workspace, projectName);
    projectMeta = workspace.projects?.[projectName] || {};
  } catch {
    projectName = projectName || path.basename(workspaceRoot);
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

  // Resolve primary `ng-package.json` or `package.json`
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

  const discoveredSecondaries = await discoverSecondaryNgPackages(ngPkgDir);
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
    const imps = await collectTsImportsInDir(ep.dir, excludeDirs);
    ep.deps = [...imps].filter((imp) => imp !== ep.moduleName && allModuleNames.has(imp));
  }

  const orderedEntryPoints = topoSortEntryPoints(rawEntryPoints);
  const compilationMode = options.compilationMode || 'partial';
  const useBunFesmBundler =
    typeof globalThis.Bun?.build === 'function' &&
    options.bundler !== 'vite';
  const pkgSlug = slugifyPackageName(rootPkgName);

  const builtEntryDtsMap = new Map();
  const tempTsconfigDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-ng-packagr', pkgSlug);
  if (orderedEntryPoints.length > 1) {
    await mkdir(tempTsconfigDir, { recursive: true });
  }

  let baseInheritedPaths = {};
  let baseDirForInheritedPaths = path.dirname(baseTsconfigPath);
  if (orderedEntryPoints.length > 1) {
    let curTs = baseTsconfigPath;
    const seenTs = new Set();
    while (curTs && !seenTs.has(curTs) && fs.existsSync(curTs)) {
      seenTs.add(curTs);
      try {
        const parsedTs = JSON.parse(stripJsoncForTsconfig(await readFile(curTs, 'utf8')));
        if (parsedTs?.compilerOptions?.paths) {
          const curDir = path.dirname(curTs);
          const curBase = parsedTs.compilerOptions.baseUrl
            ? path.resolve(curDir, parsedTs.compilerOptions.baseUrl)
            : curDir;
          baseDirForInheritedPaths = workspaceRoot;
          for (const [k, arr] of Object.entries(parsedTs.compilerOptions.paths)) {
            if (!(k in baseInheritedPaths) && Array.isArray(arr)) {
              baseInheritedPaths[k] = arr.map((p) =>
                toPosixPath(path.relative(workspaceRoot, path.resolve(curBase, p))),
              );
            }
          }
        }
        if (typeof parsedTs?.extends === 'string') {
          const cand = path.resolve(path.dirname(curTs), parsedTs.extends);
          curTs = fs.existsSync(cand) ? cand : fs.existsSync(`${cand}.json`) ? `${cand}.json` : null;
        } else {
          curTs = null;
        }
      } catch {
        curTs = null;
      }
    }
  }

  const secondaryExports = {};

  for (const ep of orderedEntryPoints) {
    const epIncludePaths = [
      ...(ngPkgConfig?.lib?.styleIncludePaths || []).map((p) => path.resolve(ngPkgDir, p)),
      ...(ep.ngPkgConfig?.lib?.styleIncludePaths || []).map((p) => path.resolve(ep.dir, p)),
    ];

    let activeTsconfig = baseTsconfigPath;
    if (orderedEntryPoints.length > 1) {
      const epSlug = ep.isPrimary ? 'primary' : slugifyPackageName(ep.subPath);
      activeTsconfig = path.join(tempTsconfigDir, `tsconfig.${epSlug}.json`);
      const mergedPaths = { ...baseInheritedPaths };
      for (const [modName, dtsAbs] of builtEntryDtsMap.entries()) {
        mergedPaths[modName] = [toPosixPath(path.relative(baseDirForInheritedPaths, dtsAbs))];
      }
      const excludeGlobs = [
        '**/*.spec.ts',
        '**/*.test.ts',
        ...(ep.isPrimary
          ? discoveredSecondaries.map(
              (s) => `${toPosixPath(path.relative(workspaceRoot, s.dir))}/**/*`,
            )
          : []),
      ];
      const synthTsconfig = {
        extends: toPosixPath(path.relative(tempTsconfigDir, baseTsconfigPath)),
        compilerOptions: {
          baseUrl: toPosixPath(path.relative(tempTsconfigDir, baseDirForInheritedPaths)) || '.',
          declaration: true,
          paths: mergedPaths,
        },
        files: [toPosixPath(path.relative(tempTsconfigDir, ep.entryFile))],
        include: [],
        exclude: excludeGlobs,
      };
      await writeFile(activeTsconfig, JSON.stringify(synthTsconfig, null, 2) + '\n', 'utf8');
    }

    const compiler = NgrsProgram.open(activeTsconfig, {
      compilationMode,
      emitDts: true,
      hmr: false,
      sourceMap: Boolean(options.sourceMap ?? true),
      ...(epIncludePaths.length > 0 ? { styleIncludePaths: epIncludePaths } : {}),
    });

    const diags = compiler.getDiagnostics();
    const { warnings, errors } = formatDiagnostics(diags, workspaceRoot);
    if (warnings.length > 0) {
      logger.warn(warnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
    }
    if (errors.length > 0) {
      logger.error(errors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
      return { success: false, errors };
    }

    const epFesmName = ep.isPrimary
      ? `${pkgSlug}.mjs`
      : `${pkgSlug}-${slugifyPackageName(ep.subPath)}.mjs`;

    if (useBunFesmBundler) {
      await bundleLibraryFesmWithBun({
        compiler,
        entryFile: ep.entryFile,
        fesmDir,
        epFesmName,
        workspaceRoot,
        sourceMap: Boolean(options.sourceMap ?? true),
      });
    } else {
      const { vite, isRolldownVite, angular } = await loadViteLibDeps();
      const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
      await vite.build({
        configFile: false,
        envDir: false,
        root: ep.dir,
        logLevel: 'silent',
        publicDir: false,
        plugins: [
          ...angular({
            tsconfig: activeTsconfig,
            workspaceRoot,
            compilationMode,
            hmr: false,
            emitDts: false,
            deferTypecheck: false,
            useRolldown: isRolldownVite,
            suppressViteDiagnosticsLog: true,
            ...(epIncludePaths.length > 0
              ? { stylePreprocessorOptions: { includePaths: epIncludePaths } }
              : {}),
          }),
        ],
        build: {
          outDir: fesmDir,
          emptyOutDir: false,
          target: 'es2022',
          minify: false,
          sourcemap: Boolean(options.sourceMap ?? true),
          lib: {
            entry: ep.entryFile,
            formats: ['es'],
            fileName: () => epFesmName,
          },
          [bundlerOptionsKey]: {
            external: (id) => !id.startsWith('.') && !path.isAbsolute(id) && !id.startsWith('\0'),
          },
        },
      });
    }

    const epOutDir = ep.isPrimary ? destDir : path.join(destDir, ep.subPath);
    await mkdir(epOutDir, { recursive: true });
    const rawSourceBaseDir = path.resolve(path.dirname(ep.entryFile));
    let realSourceBaseDir = rawSourceBaseDir;
    try {
      realSourceBaseDir = fs.realpathSync(rawSourceBaseDir);
    } catch {}

    for (const emitted of compiler.getAllEmittedFiles()) {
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
      const destDts = path.join(epOutDir, rel);
      await mkdir(path.dirname(destDts), { recursive: true });
      await writeFile(destDts, emitted.dts, 'utf8');
    }

    const entryDtsRelName = toPosixPath(path.relative(rawSourceBaseDir, ep.entryFile)).replace(
      /\.tsx?$/,
      '.d.ts',
    );
    const emittedEntryDtsAbs = path.join(epOutDir, entryDtsRelName);
    builtEntryDtsMap.set(ep.moduleName, emittedEntryDtsAbs);

    if (!ep.isPrimary) {
      const depth = ep.subPath.split('/').length;
      const upPrefix = Array(depth).fill('..').join('/');
      const relFesmFromSub = `${upPrefix}/fesm2022/${epFesmName}`;
      const subPkgJson = {
        name: ep.moduleName,
        typings: `./${entryDtsRelName}`,
        types: `./${entryDtsRelName}`,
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
      const rootRelDts = `./${ep.subPath}/${entryDtsRelName}`;
      const rootRelFesm = `./fesm2022/${epFesmName}`;
      secondaryExports[`./${ep.subPath}`] = {
        types: rootRelDts,
        es2022: rootRelFesm,
        esm2022: rootRelFesm,
        default: rootRelFesm,
      };
    } else {
      ep.entryDtsRel = `./${entryDtsRelName}`;
      ep.fesmRel = `./fesm2022/${epFesmName}`;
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
  await writeFile(
    path.join(destDir, 'package.json'),
    JSON.stringify(outPkgJson, null, 2) + '\n',
    'utf8',
  );

  await copyNgPackageAssets(ngPkgConfig.assets, ngPkgDir, destDir);
  for (const docName of ['README.md', 'LICENSE']) {
    const srcDoc = path.join(ngPkgDir, docName);
    const destDoc = path.join(destDir, docName);
    if (fs.existsSync(srcDoc) && !fs.existsSync(destDoc)) {
      await copyFile(srcDoc, destDoc);
    }
  }

  const sec = ((performance.now() - startTime) / 1000).toFixed(3);
  logger.info(
    `Built Angular library ${rootPkgName} (${orderedEntryPoints.length} entry point${orderedEntryPoints.length > 1 ? 's' : ''}, ${compilationMode} Ivy) to ${destDir} [${sec} seconds]`,
  );

  return {
    success: true,
    outputPath: destDir,
  };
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
