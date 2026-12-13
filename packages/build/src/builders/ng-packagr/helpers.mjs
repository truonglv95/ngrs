import fs from 'node:fs';
import { copyFile, mkdir, readdir, readFile, stat } from 'node:fs/promises';
import path from 'node:path';
import { stripJsoncForTsconfig } from '@ngrs/vite';
import picomatch from 'picomatch';
import { toPosixPath } from '../../workspace.mjs';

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

export async function bundleLibraryFesmWithBun({
  compiler,
  entryFile,
  fesmDir,
  epFesmName,
  sourceMap,
}) {
  const lookupEmitted = (filePath) =>
    sourceMap
      ? compiler.getEmittedJs(filePath)
      : typeof compiler.getEmittedCode === 'function'
        ? compiler.getEmittedCode(filePath)
        : compiler.getEmittedJs(filePath);

  const res = await globalThis.Bun.build({
    entrypoints: [entryFile],
    outdir: fesmDir,
    target: 'browser',
    format: 'esm',
    splitting: false,
    minify: false,
    sourcemap: sourceMap ? 'external' : 'none',
    naming: { entry: epFesmName },
    plugins: [
      {
        name: 'ngrs-bun-ng-packagr-fesm',
        setup(build) {
          build.onResolve({ filter: /^[^./\\]/ }, (args) => {
            if (path.isAbsolute(args.path)) return undefined;
            return { path: args.path, external: true };
          });
          build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
            let code = lookupEmitted(args.path);
            if (code === null || code === undefined) {
              try {
                const real = fs.realpathSync(args.path);
                if (real !== args.path) {
                  code = lookupEmitted(real);
                }
              } catch {}
            }
            if (code !== null && code !== undefined) {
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

export async function bundleLibraryFesmWithVite({
  epDir,
  entryFile,
  activeTsconfig,
  workspaceRoot,
  compilationMode,
  epIncludePaths,
  fesmDir,
  epFesmName,
  sourceMap,
}) {
  const { vite, isRolldownVite, angular } = await loadViteLibDeps();
  const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
  await vite.build({
    configFile: false,
    envDir: false,
    root: epDir,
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
      sourcemap: sourceMap,
      lib: {
        entry: entryFile,
        formats: ['es'],
        fileName: () => epFesmName,
      },
      [bundlerOptionsKey]: {
        external: (id) => !id.startsWith('.') && !path.isAbsolute(id) && !id.startsWith('\0'),
      },
    },
  });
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

export function slugifyPackageName(pkgName) {
  return pkgName.replace(/^@/, '').replace(/[\\/]/g, '-');
}

export function resolveEntryFileForDir(dir, ngPkgConfig) {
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

export async function collectInheritedTsconfigPaths(baseTsconfigPath) {
  const inherited = {};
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
        for (const [k, arr] of Object.entries(parsedTs.compilerOptions.paths)) {
          if (!(k in inherited) && Array.isArray(arr)) {
            inherited[k] = arr.map((p) => path.resolve(curBase, p));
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
  return inherited;
}

export async function copyNgPackageAssets(assetsConfig, ngPkgDir, destDir) {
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
