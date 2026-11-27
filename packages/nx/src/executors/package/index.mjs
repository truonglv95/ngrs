import fs from 'node:fs';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { formatBuildMessage, resolveColorsOption, toPosixPath } from '@ngrs/build';
import { angular, formatDiagnostics } from '@ngrs/vite';
import { parse as parseJsonc } from 'jsonc-parser';
import * as vite from 'vite';
import { toArchitectContext } from '../context-adapter.mjs';

const localRequire = createRequire(import.meta.url);
const { NapiProjectCompiler } = localRequire('@ngrs/compiler');
const isRolldownVite = 'rolldownVersion' in vite && Boolean(vite.rolldownVersion);

function slugifyPackageName(pkgName) {
  return pkgName.replace(/^@/, '').replace(/[\\/]/g, '-');
}

/**
 * `@ngrs/nx:package` executor — builds publishable/buildable Nx Angular libraries (`ng-package.json`
 * or `libs/<name>/package.json`) into Angular Package Format (APF) FESM2022 + `.d.ts` declarations
 * using native Rust `NapiProjectCompiler` (`compilationMode: 'partial'`).
 */
export async function packageExecutor(options = {}, context = {}) {
  const startTime = performance.now();
  const { workspaceRoot, workspace, projectName, logger } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:package',
  );
  const colors = resolveColorsOption(options.colors);
  const projectMeta = workspace.projects?.[projectName] || {};
  const projectRoot = path.resolve(workspaceRoot, projectMeta.root || '');

  // Resolve `ng-package.json` or `package.json`
  let ngPkgConfig = {};
  let ngPkgDir = projectRoot;
  if (typeof options.project === 'string') {
    const absProj = path.resolve(workspaceRoot, options.project);
    ngPkgDir = fs.existsSync(absProj) && fs.statSync(absProj).isDirectory() ? absProj : path.dirname(absProj);
    const candNgPkg = absProj.endsWith('.json') ? absProj : path.join(ngPkgDir, 'ng-package.json');
    if (fs.existsSync(candNgPkg)) {
      ngPkgConfig = parseJsonc(await readFile(candNgPkg, 'utf8'), [], { allowTrailingComma: true }) || {};
    }
  } else {
    const candNgPkg = path.join(projectRoot, 'ng-package.json');
    if (fs.existsSync(candNgPkg)) {
      ngPkgConfig = parseJsonc(await readFile(candNgPkg, 'utf8'), [], { allowTrailingComma: true }) || {};
    }
  }

  const libPkgPath = path.join(projectRoot, 'package.json');
  const libPkgJson = fs.existsSync(libPkgPath)
    ? JSON.parse(await readFile(libPkgPath, 'utf8'))
    : { name: projectName, version: '0.0.1' };

  const destDir = options.outputPath
    ? path.resolve(workspaceRoot, options.outputPath)
    : ngPkgConfig.dest
      ? path.resolve(ngPkgDir, ngPkgConfig.dest)
      : path.join(workspaceRoot, 'dist', projectMeta.root || projectName);

  const entryCandidates = [
    ngPkgConfig?.lib?.entryFile && path.resolve(ngPkgDir, ngPkgConfig.lib.entryFile),
    path.join(projectRoot, 'src', 'index.ts'),
    path.join(projectRoot, 'src', 'public-api.ts'),
    path.join(projectRoot, 'index.ts'),
  ].filter(Boolean);
  const entryFile = entryCandidates.find((p) => fs.existsSync(p));
  if (!entryFile) {
    const msg = `Could not find library entry file (e.g. src/index.ts or src/public-api.ts) in "${projectRoot}".`;
    logger.error(formatBuildMessage(msg, 'error', colors));
    return { success: false, error: msg };
  }

  const tsconfigCandidates = [
    options.tsConfig && path.resolve(workspaceRoot, options.tsConfig),
    path.join(projectRoot, 'tsconfig.lib.prod.json'),
    path.join(projectRoot, 'tsconfig.lib.json'),
    path.join(projectRoot, 'tsconfig.json'),
  ].filter(Boolean);
  const tsconfigPath = tsconfigCandidates.find((p) => fs.existsSync(p));
  if (!tsconfigPath) {
    const msg = `Could not find library tsconfig.json in "${projectRoot}".`;
    logger.error(formatBuildMessage(msg, 'error', colors));
    return { success: false, error: msg };
  }

  if (options.deleteOutputPath ?? true) {
    await rm(destDir, { recursive: true, force: true });
  }
  const fesmDir = path.join(destDir, 'fesm2022');
  await mkdir(fesmDir, { recursive: true });

  const compilationMode = options.compilationMode || 'partial';
  const compiler = NapiProjectCompiler.open(tsconfigPath, {
    compilationMode,
    emitDts: true,
    hmr: false,
    sourceMap: Boolean(options.sourceMap ?? true),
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

  const slug = slugifyPackageName(libPkgJson.name || projectName);
  const fesmFileName = `${slug}.mjs`;
  const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';

  // Bundle FESM2022 module keeping bare npm imports external (standard Angular Package Format)
  await vite.build({
    configFile: false,
    envDir: false,
    root: projectRoot,
    logLevel: 'silent',
    publicDir: false,
    plugins: [
      ...angular({
        tsconfig: tsconfigPath,
        workspaceRoot,
        compilationMode,
        hmr: false,
        emitDts: false,
        deferTypecheck: false,
        suppressViteDiagnosticsLog: true,
      }),
    ],
    build: {
      outDir: fesmDir,
      emptyOutDir: false,
      target: 'es2022',
      minify: false,
      sourcemap: Boolean(options.sourceMap ?? true),
      lib: {
        entry: entryFile,
        formats: ['es'],
        fileName: () => fesmFileName,
      },
      [bundlerOptionsKey]: {
        external: (id) => !id.startsWith('.') && !path.isAbsolute(id) && !id.startsWith('\0'),
      },
    },
  });

  // Emit `.d.ts` files generated by `NapiProjectCompiler` (`emitDts: true`)
  const sourceBaseDir = path.resolve(path.dirname(entryFile));
  for (const emitted of compiler.getAllEmittedFiles()) {
    if (!emitted.dts) continue;
    const absOut = path.resolve(workspaceRoot, emitted.path);
    if (!absOut.startsWith(sourceBaseDir)) continue;
    if (/\.(?:spec|test)\.[cm]?[jt]sx?$/.test(absOut)) continue;
    const rel = toPosixPath(path.relative(sourceBaseDir, absOut)).replace(
      /\.[cm]?[jt]sx?$/,
      '.d.ts',
    );
    const destDts = path.join(destDir, rel);
    await mkdir(path.dirname(destDts), { recursive: true });
    await writeFile(destDts, emitted.dts, 'utf8');
  }

  const entryDtsRel =
    './' + toPosixPath(path.relative(sourceBaseDir, entryFile)).replace(/\.tsx?$/, '.d.ts');
  const fesmRel = `./fesm2022/${fesmFileName}`;

  const outPkgJson = {
    ...libPkgJson,
    sideEffects: libPkgJson.sideEffects ?? false,
    module: fesmRel,
    es2022: fesmRel,
    fesm2022: fesmRel,
    typings: entryDtsRel,
    types: entryDtsRel,
    exports: {
      './package.json': { default: './package.json' },
      '.': {
        types: entryDtsRel,
        es2022: fesmRel,
        esm2022: fesmRel,
        default: fesmRel,
      },
      ...(libPkgJson.exports || {}),
    },
  };
  await writeFile(path.join(destDir, 'package.json'), JSON.stringify(outPkgJson, null, 2) + '\n', 'utf8');

  const readmeSrc = path.join(projectRoot, 'README.md');
  if (fs.existsSync(readmeSrc)) {
    await copyFile(readmeSrc, path.join(destDir, 'README.md'));
  }

  const sec = ((performance.now() - startTime) / 1000).toFixed(3);
  logger.info(
    `Built Angular library ${libPkgJson.name || projectName} (${compilationMode} Ivy) to ${destDir} [${sec} seconds]`,
  );

  return {
    success: true,
    outputPath: destDir,
  };
}

export default packageExecutor;
