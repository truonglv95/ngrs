import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const localRequire = createRequire(import.meta.url);
const {
  NgrsProgram,
  needsLinking,
  linkFile,
  linkFileAsync,
  purgeMemory,
  version: getCompilerVersion,
} = localRequire('@ngrs/compiler');

const CACHE_VERSION =
  typeof getCompilerVersion === 'function' ? getCompilerVersion() : '0.3.18';

function sanitizePkgFileName(spec, hash8) {
  const safe = spec
    .replace(/^@/, '')
    .replace(/[^a-zA-Z0-9_-]+/g, '_');
  return hash8 ? `${safe}-${hash8}.js` : `${safe}.js`;
}

function getDefaultConcurrency() {
  const cpus =
    typeof os.availableParallelism === 'function'
      ? os.availableParallelism()
      : os.cpus()?.length || 4;
  return Math.max(1, Math.min(cpus, 6));
}

async function runBoundedPool(items, concurrency, worker) {
  const results = new Array(items.length);
  let nextIdx = 0;
  const workerCount = Math.max(1, Math.min(concurrency, items.length));
  await Promise.all(
    Array.from({ length: workerCount }, async () => {
      while (true) {
        const idx = nextIdx++;
        if (idx >= items.length) break;
        results[idx] = await worker(items[idx], idx);
      }
    }),
  );
  return results;
}

/**
 * Computes a fast mtime+size fingerprint of all source files inside an Nx workspace library.
 */
export function computeWorkspaceLibFingerprint(libRoot) {
  const hash = createHash('sha256');
  const walk = (dir) => {
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    entries.sort((a, b) => a.name.localeCompare(b.name));
    for (const ent of entries) {
      if (ent.name === 'node_modules' || ent.name === 'dist' || ent.name.startsWith('.')) {
        continue;
      }
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        walk(full);
      } else if (ent.isFile()) {
        try {
          const st = fs.statSync(full);
          hash.update(`${path.relative(libRoot, full)}:${st.size}:${Math.floor(st.mtimeMs)}\n`);
        } catch {}
      }
    }
  };
  walk(libRoot);
  return hash.digest('hex').slice(0, 12);
}

async function loadRolldown(workspaceRoot) {
  const candidates = [
    () => import('rolldown'),
    () => {
      const wsReq = createRequire(path.join(workspaceRoot, 'package.json'));
      return import(pathToFileURL(wsReq.resolve('rolldown')).href);
    },
    () => {
      // pnpm / Yarn strict non-hoisted fallback: resolve `rolldown` via `vite`'s own dependencies!
      const wsReq = createRequire(path.join(workspaceRoot, 'package.json'));
      const viteReq = createRequire(wsReq.resolve('vite/package.json'));
      return import(pathToFileURL(viteReq.resolve('rolldown')).href);
    },
  ];
  for (const loader of candidates) {
    try {
      const mod = await loader();
      if (mod && typeof mod.rolldown === 'function') {
        return mod;
      }
    } catch {
      // Try next candidate
    }
  }
  throw new Error(
    '[@ngrs/module-federation] Could not load `rolldown`. Ensure Vite 8 (`vite@^8.0.0`) is installed.',
  );
}

function createRustIvyLinkerPlugin(dev) {
  const linkFn = typeof linkFileAsync === 'function' ? linkFileAsync : linkFile;
  return {
    name: 'ngrs-mf:rust-ivy-linker',
    transform: {
      filter: {
        id: /\.[cm]?js(?:$|\?)/,
        code: /(?:ngDeclare|setClassMetadata|setClassDebugInfo|static\s+ɵ|\\u0275)/,
      },
      async handler(src, id) {
        if (id.startsWith('\0')) return null;
        const cleanId = id.split('?')[0];
        if (!needsLinking(cleanId, src)) return null;
        const res = await linkFn(cleanId, src, {
          sourceMapping: false,
          linkerJitMode: false,
          unknownDeclarationVersionHandling: 'error',
          optimizeForBundling: !dev,
        });
        return res.linked ? { code: res.code, map: null } : null;
      },
    },
  };
}

/**
 * Opens a Rust `NgrsProgram` covering the given workspace library `.ts` entry points by generating
 * a lightweight synthetic tsconfig extending the workspace's `tsconfig.base.json`.
 */
async function openWorkspaceLibsCompiler(workspaceRoot, entryPaths, baseTsconfigPath, cacheRoot, dev) {
  const synthTsconfigPath = path.join(
    cacheRoot,
    `tsconfig.ngrs-mf-libs-${createHash('sha1').update(entryPaths.join('\0')).digest('hex').slice(0, 8)}.json`,
  );
  const synthConfig = {
    ...(baseTsconfigPath && fs.existsSync(baseTsconfigPath)
      ? { extends: path.relative(cacheRoot, baseTsconfigPath).replace(/\\/g, '/') }
      : {}),
    compilerOptions: {
      target: 'ES2022',
      module: 'ES2022',
      moduleResolution: 'bundler',
      experimentalDecorators: true,
      useDefineForClassFields: false,
    },
    files: entryPaths.map((p) => path.relative(cacheRoot, p).replace(/\\/g, '/')),
  };
  await writeFile(synthTsconfigPath, JSON.stringify(synthConfig, null, 2), 'utf8');

  return NgrsProgram.openAsync(synthTsconfigPath, {
    workspaceRoot,
    hmr: false,
    sourceMap: Boolean(dev),
    compilationMode: 'full',
    emitDts: false,
    skipTypecheck: true,
    oneShot: true,
    trackResources: false,
  });
}

function createBunIvyLinkerPlugin(dev) {
  const linkFn = typeof linkFileAsync === 'function' ? linkFileAsync : linkFile;
  return {
    name: 'ngrs-mf:bun-ivy-linker',
    setup(build) {
      build.onLoad(
        { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
        async (args) => {
          const src = await readFile(args.path, 'utf8');
          if (
            !src.includes('ɵɵngDeclare') &&
            !src.includes('\\u0275\\u0275ngDeclare') &&
            !needsLinking(args.path, src)
          ) {
            return undefined;
          }
          const res = await linkFn(args.path, src, {
            sourceMapping: false,
            linkerJitMode: false,
            unknownDeclarationVersionHandling: 'error',
            optimizeForBundling: !dev,
          });
          return res.linked ? { contents: res.code, loader: 'js' } : undefined;
        },
      );
    },
  };
}

function shouldUseBunMfBundler(explicitBundler) {
  if (explicitBundler === 'vite') return false;
  if (explicitBundler === 'bun') {
    if (typeof globalThis.Bun?.build !== 'function') {
      throw new Error('[@ngrs/module-federation] bundler:"bun" requires running under the Bun runtime.');
    }
    return true;
  }
  return typeof globalThis.Bun?.build === 'function';
}

function snapshotCompilerEmittedMap(compiler, workspaceRoot) {
  const map = new Map();
  for (const f of compiler.getAllEmittedFiles?.() || []) {
    const code = f.js ?? f.code;
    if (!code) continue;
    const abs = path.resolve(workspaceRoot, f.path);
    const stem = abs.replace(/\.[cm]?js$/, '');
    for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
      map.set(`${stem}${ext}`, code);
    }
    try {
      const realDir = fs.realpathSync(path.dirname(stem));
      const realStem = path.join(realDir, path.basename(stem));
      if (realStem !== stem) {
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          map.set(`${realStem}${ext}`, code);
        }
      }
    } catch {}
  }
  return map;
}

/**
 * Compiles and bundles a single Nx / TypeScript workspace library into a standalone browser ESM file.
 */
export async function bundleWorkspaceLibrary({
  spec,
  meta,
  otherSharedSpecs,
  workspaceRoot,
  cacheRoot,
  dev = false,
  rolldownMod = null,
  compiler = null,
  bundler = undefined,
}) {
  const ownCompiler =
    compiler ||
    (await openWorkspaceLibsCompiler(
      workspaceRoot,
      [meta.entryPath],
      meta.tsconfigPath,
      cacheRoot,
      dev,
    ));

  const otherSharedSet = new Set(otherSharedSpecs);
  const modeEnv = dev ? 'development' : 'production';

  if (shouldUseBunMfBundler(bundler)) {
    const emittedMap = snapshotCompilerEmittedMap(ownCompiler, workspaceRoot);
    const bunRes = await globalThis.Bun.build({
      entrypoints: [meta.entryPath],
      target: 'browser',
      format: 'esm',
      splitting: false,
      minify: !dev,
      define: {
        'process.env.NODE_ENV': JSON.stringify(modeEnv),
        ...(dev ? {} : { ngDevMode: 'false', ngI18nClosureMode: 'false' }),
      },
      plugins: [
        {
          name: 'ngrs-mf:bun-workspace-lib',
          setup(build) {
            if (otherSharedSet.size > 0) {
              build.onResolve({ filter: /^[^./\\]/ }, (args) =>
                otherSharedSet.has(args.path) ? { path: args.path, external: true } : undefined,
              );
            }
            build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
              if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
                return undefined;
              }
              let code =
                emittedMap.get(path.normalize(args.path)) ??
                ownCompiler.getEmittedModule?.(args.path)?.code;
              if (code === undefined) {
                try {
                  const real = fs.realpathSync(args.path);
                  code = emittedMap.get(real) ?? ownCompiler.getEmittedModule?.(real)?.code;
                } catch {}
              }
              return code !== undefined ? { contents: code, loader: 'ts' } : undefined;
            });
          },
        },
        createBunIvyLinkerPlugin(dev),
      ],
    });
    if (!bunRes.success || !bunRes.outputs?.length) {
      const msg = (bunRes.logs || []).map((l) => l.message || String(l)).join('\n');
      throw new Error(msg || `Bun.build failed for workspace shared library "${spec}"`);
    }
    return bunRes.outputs[0].text();
  }

  const rd = rolldownMod || (await loadRolldown(workspaceRoot));
  let bundle = null;
  try {
    bundle = await rd.rolldown({
      cwd: workspaceRoot,
      input: meta.entryPath,
      platform: 'browser',
      external: otherSharedSet.size > 0 ? (id) => otherSharedSet.has(id) : undefined,
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        tsconfigFilename:
          meta.tsconfigPath && fs.existsSync(meta.tsconfigPath) ? meta.tsconfigPath : undefined,
        conditionNames: ['es2022', 'es2015', 'module', 'import', 'browser', modeEnv, 'default'],
        mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main'],
      },
      transform: {
        target: 'es2022',
        define: {
          'process.env.NODE_ENV': JSON.stringify(modeEnv),
          ...(dev ? {} : { ngDevMode: 'false', ngI18nClosureMode: 'false' }),
        },
      },
      plugins: [
        {
          name: 'ngrs-mf:workspace-lib-angular-compiler',
          load: {
            filter: {
              id: {
                include: /\.[cm]?tsx?(?:$|\?)/,
                exclude: [/[\\/]node_modules[\\/]/, /\.d\.[cm]?ts$/],
              },
            },
            handler(id) {
              const cleanId = id.split('?')[0];
              const mod = ownCompiler.getEmittedModule?.(cleanId);
              if (!mod) return null;
              return { code: mod.code, map: null };
            },
          },
        },
        createRustIvyLinkerPlugin(dev),
      ],
    });

    const generated = await bundle.generate({
      format: 'es',
      minify: !dev,
      codeSplitting: false,
    });
    const chunk = generated.output.find((o) => o.type === 'chunk');
    if (!chunk) {
      throw new Error(`No JS chunk emitted for workspace shared library "${spec}"`);
    }
    return chunk.code;
  } finally {
    if (bundle) await bundle.close().catch(() => {});
  }
}

/**
 * Bundles a single npm shared package into a standalone browser ESM file using Rolldown + Rust Ivy Linker.
 */
export async function bundleNpmSharedPackage({
  spec,
  otherSharedSpecs,
  workspaceRoot,
  projectRoot,
  dev = false,
  rolldownMod = null,
  bundler = undefined,
}) {
  const otherSharedSet = new Set(otherSharedSpecs);
  const modeEnv = dev ? 'development' : 'production';

  if (shouldUseBunMfBundler(bundler)) {
    let registerOptionalPeerFallbackOnLoad = () => {};
    let resolveExternalSymlinkPeer = () => undefined;
    try {
      ({ registerOptionalPeerFallbackOnLoad, resolveExternalSymlinkPeer } = await import('@ngrs/bun'));
    } catch {
      const fb = new URL('../../bun/src/index.mjs', import.meta.url);
      ({ registerOptionalPeerFallbackOnLoad, resolveExternalSymlinkPeer } = await import(fb.href));
    }
    let realWs = workspaceRoot;
    try {
      realWs = fs.realpathSync(workspaceRoot);
    } catch {}

    const stageDir = path.join(
      workspaceRoot,
      '.angular',
      'cache',
      'ngrs-federation',
      'bun-shared-entries',
    );
    await mkdir(stageDir, { recursive: true });
    const entryFile = path.join(stageDir, `entry-${sanitizePkgFileName(spec, '')}`);
    await writeFile(entryFile, `export * from ${JSON.stringify(spec)};\n`, 'utf8');

    const bunRes = await globalThis.Bun.build({
      entrypoints: [entryFile],
      target: 'browser',
      format: 'esm',
      splitting: false,
      minify: !dev,
      define: {
        'process.env.NODE_ENV': JSON.stringify(modeEnv),
        ...(dev ? {} : { ngDevMode: 'false', ngI18nClosureMode: 'false' }),
      },
      plugins: [
        {
          name: 'ngrs-mf:bun-shared-ext',
          setup(build) {
            registerOptionalPeerFallbackOnLoad(build);
            build.onResolve({ filter: /^[^./\\]/ }, (args) => {
              if (args.importer === entryFile && args.path === spec) return undefined;
              if (otherSharedSet.has(args.path)) {
                return { path: args.path, external: true };
              }
              return resolveExternalSymlinkPeer(args, workspaceRoot, realWs);
            });
          },
        },
        createBunIvyLinkerPlugin(dev),
      ],
    });
    if (!bunRes.success || !bunRes.outputs?.length) {
      const msg = (bunRes.logs || []).map((l) => l.message || String(l)).join('\n');
      throw new Error(msg || `Bun.build failed for shared package "${spec}"`);
    }
    return bunRes.outputs[0].text();
  }

  const rd = rolldownMod || (await loadRolldown(workspaceRoot));
  const virtualEntryId = `\0ngrs-mf-shared:${spec}`;

  let bundle = null;
  try {
    bundle = await rd.rolldown({
      cwd: projectRoot || workspaceRoot,
      input: virtualEntryId,
      platform: 'browser',
      external: otherSharedSet.size > 0 ? (id) => otherSharedSet.has(id) : undefined,
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        conditionNames: ['es2022', 'es2015', 'module', 'import', 'browser', modeEnv, 'default'],
        mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main'],
      },
      transform: {
        target: 'es2022',
        define: {
          'process.env.NODE_ENV': JSON.stringify(modeEnv),
          ...(dev ? {} : { ngDevMode: 'false', ngI18nClosureMode: 'false' }),
        },
      },
      plugins: [
        {
          name: 'ngrs-mf:shared-entry',
          resolveId(source) {
            if (source === virtualEntryId) return virtualEntryId;
            return null;
          },
          load(id) {
            if (id === virtualEntryId) {
              return `export * from ${JSON.stringify(spec)};\n`;
            }
            return null;
          },
        },
        createRustIvyLinkerPlugin(dev),
      ],
    });

    const generated = await bundle.generate({
      format: 'es',
      minify: !dev,
      codeSplitting: false,
    });
    const chunk = generated.output.find((o) => o.type === 'chunk');
    if (!chunk) {
      throw new Error(`No JS chunk emitted for shared package "${spec}"`);
    }
    return chunk.code;
  } finally {
    if (bundle) await bundle.close().catch(() => {});
  }
}

function computeSharedNpmOutFileName(spec, version, dev, otherCount) {
  const cacheKey = createHash('sha256')
    .update(JSON.stringify([CACHE_VERSION, spec, version, dev, otherCount]))
    .digest('hex')
    .slice(0, 12);
  return sanitizePkgFileName(spec, cacheKey.slice(0, 8));
}

/**
 * Prepares a ZERO-COST lazy/on-demand shared bundler for `dev-server` mode.
 *
 * Instead of pre-bundling 100+ shared packages (e.g. all of `@angular/material/*` & `@angular/cdk/*`)
 * before the dev server opens its port, this computes the exact `sharedManifestEntries` in < 2ms and
 * bundles each package lazily on its first HTTP request (with workspace-wide disk caching, in-flight
 * request deduplication, and automatic fingerprint invalidation for Nx workspace TS libs).
 */
export async function createLazyDevSharedBundler({
  sharedMap,
  workspaceRoot,
  projectRoot,
  urlPrefix = '@ngrs/shared',
  bundler = undefined,
}) {
  const useBun = shouldUseBunMfBundler(bundler);
  const allSharedSpecs = Object.keys(sharedMap);
  const cacheRoot = path.join(
    workspaceRoot,
    '.angular',
    'cache',
    'ngrs-federation',
    `${CACHE_VERSION}-dev`,
  );
  await mkdir(cacheRoot, { recursive: true });

  const sharedManifestEntries = [];
  /** @type {Map<string, { spec: string, meta: any, otherShared: string[], cachedFile: string, fingerprint?: string }>} */
  const descriptorsByFileName = new Map();
  /** @type {Map<string, Promise<string>>} */
  const inFlight = new Map();
  let rolldownPromise = null;

  const getRolldown = () => {
    if (useBun) return Promise.resolve(null);
    if (!rolldownPromise) rolldownPromise = loadRolldown(workspaceRoot);
    return rolldownPromise;
  };

  for (const spec of allSharedSpecs) {
    const meta = sharedMap[spec];
    const otherShared = allSharedSpecs.filter((s) => s !== spec);
    const outFileName = meta.isWorkspaceLib
      ? sanitizePkgFileName(spec, '')
      : computeSharedNpmOutFileName(spec, meta.version, true, otherShared.length);

    descriptorsByFileName.set(outFileName, {
      spec,
      meta,
      otherShared,
      cachedFile: path.join(cacheRoot, outFileName),
      fingerprint: null,
    });

    sharedManifestEntries.push({
      packageName: spec,
      outFileName: urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${outFileName}` : outFileName,
      requiredVersion: meta.requiredVersion,
      version: meta.version,
      singleton: meta.singleton,
      strictVersion: meta.strictVersion,
    });
  }

  /**
   * Resolves (or lazily bundles & caches) the ESM JS code for a requested `/@ngrs/shared/<fileName>`.
   */
  async function getSharedFileCode(fileName) {
    const desc = descriptorsByFileName.get(fileName);
    if (!desc) return null;

    if (desc.meta.isWorkspaceLib) {
      const currentFp = computeWorkspaceLibFingerprint(
        desc.meta.libRoot || path.dirname(desc.meta.entryPath),
      );
      const fpCacheFile = path.join(cacheRoot, `${fileName}.${currentFp}.cache.js`);
      if (fs.existsSync(fpCacheFile)) {
        desc.fingerprint = currentFp;
        return readFile(fpCacheFile, 'utf8');
      }

      const inflightKey = `${fileName}:${currentFp}`;
      if (inFlight.has(inflightKey)) {
        return inFlight.get(inflightKey);
      }

      const task = (async () => {
        const rd = await getRolldown();
        const code = await bundleWorkspaceLibrary({
          spec: desc.spec,
          meta: desc.meta,
          otherSharedSpecs: desc.otherShared,
          workspaceRoot,
          cacheRoot,
          dev: true,
          rolldownMod: rd,
          bundler,
        });
        await writeFile(fpCacheFile, code, 'utf8');
        desc.fingerprint = currentFp;
        return code;
      })().finally(() => {
        inFlight.delete(inflightKey);
      });

      inFlight.set(inflightKey, task);
      return task;
    }

    if (fs.existsSync(desc.cachedFile)) {
      return readFile(desc.cachedFile, 'utf8');
    }

    if (inFlight.has(fileName)) {
      return inFlight.get(fileName);
    }

    const task = (async () => {
      const rd = await getRolldown();
      const code = await bundleNpmSharedPackage({
        spec: desc.spec,
        otherSharedSpecs: desc.otherShared,
        workspaceRoot,
        projectRoot,
        dev: true,
        rolldownMod: rd,
        bundler,
      });
      await writeFile(desc.cachedFile, code, 'utf8');
      return code;
    })().finally(() => {
      inFlight.delete(fileName);
    });

    inFlight.set(fileName, task);
    return task;
  }

  return { sharedManifestEntries, getSharedFileCode };
}

/**
 * Pre-bundles all resolved `shared` dependencies (both npm packages from `node_modules` AND Nx /
 * TypeScript workspace libraries from `tsconfig.base.json#paths`) into standalone browser ESM chunks
 * using Rolldown + `@ngrs/compiler` Rust AOT & async Ivy Linker with bounded parallel concurrency
 * and a persistent workspace-wide disk cache at `<workspaceRoot>/.angular/cache/ngrs-federation/`.
 */
export async function bundleSharedDependencies({
  sharedMap,
  workspaceRoot,
  projectRoot,
  outDir,
  dev = false,
  urlPrefix = '',
  concurrency = getDefaultConcurrency(),
  bundler = undefined,
}) {
  const allSharedSpecs = Object.keys(sharedMap);
  if (allSharedSpecs.length === 0) {
    return { sharedManifestEntries: [], sharedFilesOnDisk: new Map(), workspaceLibsMeta: new Map() };
  }

  const useBun = shouldUseBunMfBundler(bundler);
  const rolldownMod = useBun ? null : await loadRolldown(workspaceRoot);
  const cacheRoot = path.join(
    workspaceRoot,
    '.angular',
    'cache',
    'ngrs-federation',
    `${CACHE_VERSION}-${dev ? 'dev' : 'prod'}`,
  );
  await mkdir(cacheRoot, { recursive: true });
  if (outDir) {
    await mkdir(outDir, { recursive: true });
  }

  // Open a single shared Rust NgrsProgram for any uncached workspace TS libs
  const wsLibSpecs = allSharedSpecs.filter((s) => sharedMap[s]?.isWorkspaceLib);
  let wsLibsCompiler = null;
  if (wsLibSpecs.length > 0) {
    const entryPaths = wsLibSpecs.map((s) => sharedMap[s].entryPath);
    const baseTsconfig = sharedMap[wsLibSpecs[0]].tsconfigPath;
    wsLibsCompiler = await openWorkspaceLibsCompiler(
      workspaceRoot,
      entryPaths,
      baseTsconfig,
      cacheRoot,
      dev,
    );
  }

  /** @type {Map<string, string>} outFileName -> absPath */
  const sharedFilesOnDisk = new Map();
  /** @type {Map<string, { spec: string, meta: any, otherShared: string[], fingerprint: string, cacheRoot: string }>} */
  const workspaceLibsMeta = new Map();

  const sharedManifestEntries = await runBoundedPool(
    allSharedSpecs,
    concurrency,
    async (spec) => {
      const meta = sharedMap[spec];
      const otherShared = allSharedSpecs.filter((s) => s !== spec);

      if (meta.isWorkspaceLib) {
        const fingerprint = computeWorkspaceLibFingerprint(
          meta.libRoot || path.dirname(meta.entryPath),
        );
        const outFileName = dev
          ? sanitizePkgFileName(spec, '')
          : sanitizePkgFileName(spec, fingerprint.slice(0, 8));
        const cachedFile = path.join(cacheRoot, `${outFileName}.${fingerprint}.cache.js`);

        let code = null;
        if (fs.existsSync(cachedFile)) {
          code = await readFile(cachedFile, 'utf8');
        } else {
          code = await bundleWorkspaceLibrary({
            spec,
            meta,
            otherSharedSpecs: otherShared,
            workspaceRoot,
            cacheRoot,
            dev,
            rolldownMod,
            compiler: wsLibsCompiler,
            bundler,
          });
          await writeFile(cachedFile, code, 'utf8');
        }

        const destPath = outDir ? path.join(outDir, outFileName) : cachedFile;
        if (outDir && destPath !== cachedFile) {
          await writeFile(destPath, code, 'utf8');
        }
        sharedFilesOnDisk.set(outFileName, destPath);
        workspaceLibsMeta.set(outFileName, {
          spec,
          meta,
          otherShared,
          fingerprint,
          cacheRoot,
        });
        return {
          packageName: spec,
          outFileName: urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${outFileName}` : outFileName,
          requiredVersion: meta.requiredVersion,
          version: meta.version,
          singleton: meta.singleton,
          strictVersion: meta.strictVersion,
        };
      }

      const outFileName = computeSharedNpmOutFileName(spec, meta.version, dev, otherShared.length);
      const cachedFile = path.join(cacheRoot, outFileName);

      let code = null;
      if (fs.existsSync(cachedFile)) {
        code = await readFile(cachedFile, 'utf8');
      } else {
        try {
          code = await bundleNpmSharedPackage({
            spec,
            otherSharedSpecs: otherShared,
            workspaceRoot,
            projectRoot,
            dev,
            rolldownMod,
            bundler,
          });
          await writeFile(cachedFile, code, 'utf8');
        } catch (err) {
          // If an auto-discovered secondary entry point (`includeSecondaries: true`, e.g. `primeng/editor`
          // when optional `quill` is not installed) fails to bundle due to an uninstalled transitive peer,
          // skip emitting only that unused secondary entry point rather than aborting production MFE builds.
          if (meta.isSecondary) {
            return null;
          }
          throw err;
        }
      }

      const destPath = outDir ? path.join(outDir, outFileName) : cachedFile;
      if (outDir && destPath !== cachedFile) {
        await writeFile(destPath, code, 'utf8');
      }
      sharedFilesOnDisk.set(outFileName, destPath);
      return {
        packageName: spec,
        outFileName: urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${outFileName}` : outFileName,
        requiredVersion: meta.requiredVersion,
        version: meta.version,
        singleton: meta.singleton,
        strictVersion: meta.strictVersion,
      };
    },
  );

  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }

  return {
    sharedManifestEntries: sharedManifestEntries.filter(Boolean),
    sharedFilesOnDisk,
    workspaceLibsMeta,
  };
}
