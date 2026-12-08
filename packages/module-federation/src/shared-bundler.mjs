import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { prepareBundlerTsconfig } from '@ngrs/vite';

const localRequire = createRequire(import.meta.url);
const {
  NgrsProgram,
  needsLinking,
  linkFile,
  linkFileAsync,
  diskCacheGet,
  diskCacheSet,
  purgeMemory,
  version: getCompilerVersion,
} = localRequire('@ngrs/compiler');

const CACHE_VERSION =
  typeof getCompilerVersion === 'function' ? getCompilerVersion() : '0.3.22';
const SHARED_GROUP_FORMAT = 'ngrs-mf-pkg-group-v2';

function sanitizePkgStem(spec) {
  return spec.replace(/^@/, '').replace(/[^a-zA-Z0-9_-]+/g, '_');
}

function sanitizePkgFileName(spec, hash8) {
  const safe = sanitizePkgStem(spec);
  return hash8 ? `${safe}-${hash8}.js` : `${safe}.js`;
}

function extractBasePkgName(spec) {
  if (spec.startsWith('@')) {
    const parts = spec.split('/');
    return parts.length >= 2 ? `${parts[0]}/${parts[1]}` : spec;
  }
  return spec.split('/')[0] || spec;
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
async function openWorkspaceLibsCompiler(workspaceRoot, entryPaths, baseTsconfigPath, dev) {
  const stageDir = path.join(
    workspaceRoot,
    '.angular',
    'cache',
    `.tmp-mf-wslibs-${process.pid}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
  );
  await mkdir(stageDir, { recursive: true });
  const synthTsconfigPath = path.join(stageDir, 'tsconfig.ngrs-mf-libs.json');
  const synthConfig = {
    ...(baseTsconfigPath && fs.existsSync(baseTsconfigPath)
      ? { extends: path.relative(stageDir, baseTsconfigPath).replace(/\\/g, '/') }
      : {}),
    compilerOptions: {
      target: 'ES2022',
      module: 'ES2022',
      moduleResolution: 'bundler',
      experimentalDecorators: true,
      useDefineForClassFields: false,
    },
    files: entryPaths.map((p) => path.relative(stageDir, p).replace(/\\/g, '/')),
  };
  await writeFile(synthTsconfigPath, JSON.stringify(synthConfig, null, 2), 'utf8');

  try {
    return await NgrsProgram.openAsync(synthTsconfigPath, {
      workspaceRoot,
      hmr: false,
      sourceMap: Boolean(dev),
      compilationMode: 'full',
      emitDts: false,
      skipTypecheck: true,
      oneShot: true,
      trackResources: false,
    });
  } finally {
    await rm(stageDir, { recursive: true, force: true }).catch(() => {});
  }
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
  if (typeof compiler.getAllEmittedModules === 'function') {
    for (const m of compiler.getAllEmittedModules(false)) {
      map.set(m.path, m.code);
      const posix = m.path.replace(/\\/g, '/');
      if (posix !== m.path) {
        map.set(posix, m.code);
      }
    }
    if (map.size > 0) return map;
  }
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
  dev = false,
  rolldownMod = null,
  compiler = null,
  bundler = undefined,
}) {
  const ownCompiler =
    compiler ||
    (await openWorkspaceLibsCompiler(workspaceRoot, [meta.entryPath], meta.tsconfigPath, dev));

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
  const emittedMap = snapshotCompilerEmittedMap(ownCompiler, workspaceRoot);
  const bundlerTsconfig =
    meta.tsconfigPath && fs.existsSync(meta.tsconfigPath)
      ? prepareBundlerTsconfig(meta.tsconfigPath)
      : undefined;
  let bundle = null;
  try {
    bundle = await rd.rolldown({
      cwd: workspaceRoot,
      input: meta.entryPath,
      platform: 'browser',
      tsconfig: bundlerTsconfig ?? false,
      external: otherSharedSet.size > 0 ? (id) => otherSharedSet.has(id) : undefined,
      onLog(level, log, defaultHandler) {
        if (level === 'error') defaultHandler(level, log);
      },
      resolve: {
        tsconfigFilename: bundlerTsconfig,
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
              const posixClean = cleanId.replace(/\\/g, '/');
              const hit = emittedMap.get(posixClean) ?? emittedMap.get(cleanId);
              if (hit !== undefined) {
                return { code: hit, map: null };
              }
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
 * Bundles one or more entry points belonging to the SAME npm package (`packageRoot`) in a single
 * shared-graph Rolldown or `Bun.build` pass.
 *
 * Why this is essential for Angular 19/20/21+ APF packages (`@angular/common` + `@angular/common/http`,
 * `@angular/core` + `@angular/core/primitives/*` + `@angular/core/rxjs-interop`, `@angular/cdk/*`,
 * `@angular/material/*`, `@backbase/*`, `rxjs` + `rxjs/operators`):
 * APF `fesm2022/` entry points share internal relative `.mjs` chunks (`./xhr.mjs`, `./module.mjs`,
 * `./root_effect_scheduler.mjs`, `./primitives/di.mjs`, `./signal.mjs`). Bundling all entry points of
 * a package together preserves 100% singleton identity for internal DI tokens (`XhrFactory`,
 * `_currentInjector`, `SIGNAL`, `Overlay`, etc.) via shared relative `_shared_*.js` chunks!
 *
 * @returns {Promise<Record<string, string>>} Map of `fileName -> jsCode` (both entry files and any shared internal chunks)
 */
export async function bundleNpmPackageGroup({
  specToOutFileName,
  externalSpecs,
  chunkPrefix,
  workspaceRoot,
  projectRoot,
  dev = false,
  rolldownMod = null,
  bundler = undefined,
}) {
  const specs = Object.keys(specToOutFileName);
  if (specs.length === 0) return {};

  const externalSet = new Set(externalSpecs);
  const modeEnv = dev ? 'development' : 'production';
  const multiEntry = specs.length > 1;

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
      `.tmp-mf-bun-shared-${process.pid}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    );
    await mkdir(stageDir, { recursive: true });

    try {
      const entrypoints = [];
      const entryFileSet = new Set();
      for (const spec of specs) {
        const outFile = specToOutFileName[spec];
        const entryFile = path.join(stageDir, outFile);
        await writeFile(entryFile, `export * from ${JSON.stringify(spec)};\n`, 'utf8');
        entrypoints.push(entryFile);
        entryFileSet.add(entryFile);
      }

      const bunRes = await globalThis.Bun.build({
        entrypoints,
        target: 'browser',
        format: 'esm',
        splitting: multiEntry,
        minify: !dev,
        naming: {
          entry: '[name].[ext]',
          chunk: `${chunkPrefix}-[name]-[hash].[ext]`,
        },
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
                if (entryFileSet.has(args.importer)) return undefined;
                if (externalSet.has(args.path)) {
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
        throw new Error(msg || `Bun.build failed for shared package group "${specs[0]}"`);
      }

      /** @type {Record<string, string>} */
      const files = {};
      for (const artifact of bunRes.outputs) {
        const fileName = path.posix.basename(artifact.path.replace(/\\/g, '/'));
        if (fileName.endsWith('.map')) continue;
        files[fileName] = await artifact.text();
      }
      return files;
    } finally {
      await rm(stageDir, { recursive: true, force: true }).catch(() => {});
    }
  }

  const rd = rolldownMod || (await loadRolldown(workspaceRoot));
  /** @type {Record<string, string>} */
  const inputMap = {};
  /** @type {Map<string, string>} */
  const virtualIdToSpec = new Map();
  for (const spec of specs) {
    const outFile = specToOutFileName[spec];
    const stem = outFile.replace(/\.js$/, '');
    const virtualId = `\0ngrs-mf-shared:${spec}`;
    inputMap[stem] = virtualId;
    virtualIdToSpec.set(virtualId, spec);
  }

  let bundle = null;
  try {
    bundle = await rd.rolldown({
      cwd: projectRoot || workspaceRoot,
      input: multiEntry ? inputMap : Object.values(inputMap)[0],
      platform: 'browser',
      external: externalSet.size > 0 ? (id) => externalSet.has(id) : undefined,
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
            if (virtualIdToSpec.has(source)) return source;
            return null;
          },
          load(id) {
            const spec = virtualIdToSpec.get(id);
            if (spec !== undefined) {
              return `export * from ${JSON.stringify(spec)};\n`;
            }
            return null;
          },
        },
        createRustIvyLinkerPlugin(dev),
      ],
    });

    const generated = await bundle.generate(
      multiEntry
        ? {
            format: 'es',
            minify: !dev,
            entryFileNames: '[name].js',
            chunkFileNames: `${chunkPrefix}-[name]-[hash].js`,
          }
        : {
            format: 'es',
            minify: !dev,
            codeSplitting: false,
          },
    );

    /** @type {Record<string, string>} */
    const files = {};
    if (!multiEntry) {
      const singleOut = specToOutFileName[specs[0]];
      const chunk = generated.output.find((o) => o.type === 'chunk');
      if (!chunk) {
        throw new Error(`No JS chunk emitted for shared package "${specs[0]}"`);
      }
      files[singleOut] = chunk.code;
      return files;
    }

    for (const item of generated.output) {
      if (item.type !== 'chunk') continue;
      files[item.fileName] = item.code;
    }
    return files;
  } finally {
    if (bundle) await bundle.close().catch(() => {});
  }
}

/**
 * Backwards-compatible single-package bundler wrapper.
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
  const outName = sanitizePkgFileName(spec, 'single');
  const files = await bundleNpmPackageGroup({
    specToOutFileName: { [spec]: outName },
    externalSpecs: otherSharedSpecs,
    chunkPrefix: `_shared_${sanitizePkgStem(spec)}`,
    workspaceRoot,
    projectRoot,
    dev,
    rolldownMod,
    bundler,
  });
  return files[outName] || Object.values(files)[0] || '';
}

function buildNpmPackageGroups(sharedMap, allSharedSpecs, dev) {
  /** @type {Map<string, string[]>} */
  const rawByRoot = new Map();
  for (const spec of allSharedSpecs) {
    const meta = sharedMap[spec];
    if (!meta || meta.isWorkspaceLib) continue;
    const groupKey = meta.packageRoot || `pkg:${extractBasePkgName(spec)}`;
    let list = rawByRoot.get(groupKey);
    if (!list) {
      list = [];
      rawByRoot.set(groupKey, list);
    }
    list.push(spec);
  }

  const groups = [];
  for (const [rootKey, rawSpecs] of rawByRoot.entries()) {
    const specs = [...rawSpecs].sort();
    const specSet = new Set(specs);
    const externalSpecs = allSharedSpecs.filter((s) => !specSet.has(s)).sort();
    const baseSlug = sanitizePkgStem(extractBasePkgName(specs[0]));
    const fullHash = createHash('sha256')
      .update(
        JSON.stringify([
          CACHE_VERSION,
          SHARED_GROUP_FORMAT,
          dev,
          specs.map((s) => [s, sharedMap[s]?.version || '0.0.0']),
          externalSpecs,
        ]),
      )
      .digest('hex');
    const hash8 = fullHash.slice(0, 8);
    const cacheKey = `${baseSlug}:${fullHash.slice(0, 24)}`;
    const chunkPrefix = `_shared_${baseSlug}_${hash8}`;
    /** @type {Record<string, string>} */
    const specToOutFileName = {};
    for (const s of specs) {
      specToOutFileName[s] = sanitizePkgFileName(s, hash8);
    }
    groups.push({
      rootKey,
      specs,
      externalSpecs,
      baseSlug,
      hash8,
      cacheKey,
      chunkPrefix,
      specToOutFileName,
    });
  }
  return groups;
}

async function bundleOrRestoreNpmGroup(group, sharedMap, { workspaceRoot, projectRoot, dev, rolldownMod, bundler }) {
  if (typeof diskCacheGet === 'function') {
    try {
      const rawCached = diskCacheGet(workspaceRoot, 'federation-shared', group.cacheKey);
      if (typeof rawCached === 'string') {
        const parsed = JSON.parse(rawCached);
        if (parsed && Array.isArray(parsed.validSpecs) && parsed.files && typeof parsed.files === 'object') {
          return parsed;
        }
      }
    } catch {}
  }

  let validSpecs = group.specs;
  /** @type {Record<string, string>} */
  let files;
  try {
    files = await bundleNpmPackageGroup({
      specToOutFileName: group.specToOutFileName,
      externalSpecs: group.externalSpecs,
      chunkPrefix: group.chunkPrefix,
      workspaceRoot,
      projectRoot,
      dev,
      rolldownMod,
      bundler,
    });
  } catch (err) {
    // If an auto-discovered optional secondary entry point (e.g. `primeng/editor` without `quill`)
    // failed due to an uninstalled deep transitive peer, isolate and skip only the broken secondary!
    const hasSecondary = group.specs.some((s) => sharedMap[s]?.isSecondary);
    if (!hasSecondary) {
      throw err;
    }
    const keptSpecs = [];
    /** @type {Record<string, string>} */
    const keptOutMap = {};
    for (const s of group.specs) {
      const meta = sharedMap[s];
      if (!meta?.isSecondary) {
        keptSpecs.push(s);
        keptOutMap[s] = group.specToOutFileName[s];
        continue;
      }
      try {
        await bundleNpmPackageGroup({
          specToOutFileName: { [s]: group.specToOutFileName[s] },
          externalSpecs: group.externalSpecs,
          chunkPrefix: group.chunkPrefix,
          workspaceRoot,
          projectRoot,
          dev,
          rolldownMod,
          bundler,
        });
        keptSpecs.push(s);
        keptOutMap[s] = group.specToOutFileName[s];
      } catch {
        // Skip broken optional secondary entry point
      }
    }
    validSpecs = keptSpecs;
    files =
      keptSpecs.length > 0
        ? await bundleNpmPackageGroup({
            specToOutFileName: keptOutMap,
            externalSpecs: group.externalSpecs,
            chunkPrefix: group.chunkPrefix,
            workspaceRoot,
            projectRoot,
            dev,
            rolldownMod,
            bundler,
          })
        : {};
  }

  const payload = { validSpecs, files };
  if (typeof diskCacheSet === 'function') {
    try {
      diskCacheSet(workspaceRoot, 'federation-shared', group.cacheKey, JSON.stringify(payload));
    } catch {}
  }
  return payload;
}

/**
 * Prepares a ZERO-COST lazy/on-demand shared bundler for `dev-server` mode.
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

  const sharedManifestEntries = [];
  /** @type {Map<string, string>} fileName -> jsCode */
  const memoryFiles = new Map();
  /** @type {Map<string, { spec: string, meta: any, otherShared: string[], fingerprint?: string }>} */
  const wsLibByFileName = new Map();
  /** @type {Map<string, any>} entry fileName -> npm group */
  const npmGroupByEntryFile = new Map();
  const npmGroups = buildNpmPackageGroups(sharedMap, allSharedSpecs, true);
  /** @type {Map<string, Promise<any>>} */
  const inFlight = new Map();
  let rolldownPromise = null;

  const getRolldown = () => {
    if (useBun) return Promise.resolve(null);
    if (!rolldownPromise) rolldownPromise = loadRolldown(workspaceRoot);
    return rolldownPromise;
  };

  const formatOutUrl = (outFileName) =>
    urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${outFileName}` : outFileName;

  for (const spec of allSharedSpecs) {
    const meta = sharedMap[spec];
    if (!meta?.isWorkspaceLib) continue;
    const otherShared = allSharedSpecs.filter((s) => s !== spec);
    const outFileName = sanitizePkgFileName(spec, '');
    wsLibByFileName.set(outFileName, {
      spec,
      meta,
      otherShared,
      fingerprint: null,
    });
    sharedManifestEntries.push({
      packageName: spec,
      outFileName: formatOutUrl(outFileName),
      requiredVersion: meta.requiredVersion,
      version: meta.version,
      singleton: meta.singleton,
      strictVersion: meta.strictVersion,
      ...(meta.eager ? { eager: true } : {}),
    });
  }

  for (const group of npmGroups) {
    for (const spec of group.specs) {
      const meta = sharedMap[spec];
      const outFileName = group.specToOutFileName[spec];
      npmGroupByEntryFile.set(outFileName, group);
      sharedManifestEntries.push({
        packageName: spec,
        outFileName: formatOutUrl(outFileName),
        requiredVersion: meta.requiredVersion,
        version: meta.version,
        singleton: meta.singleton,
        strictVersion: meta.strictVersion,
        ...(meta.eager ? { eager: true } : {}),
      });
    }
  }

  async function ensureNpmGroupLoaded(group) {
    if (inFlight.has(group.cacheKey)) {
      return inFlight.get(group.cacheKey);
    }
    const task = (async () => {
      const rd = await getRolldown();
      const result = await bundleOrRestoreNpmGroup(group, sharedMap, {
        workspaceRoot,
        projectRoot,
        dev: true,
        rolldownMod: rd,
        bundler,
      });
      for (const [fName, code] of Object.entries(result.files || {})) {
        memoryFiles.set(fName, code);
      }
      return result;
    })().finally(() => {
      inFlight.delete(group.cacheKey);
    });
    inFlight.set(group.cacheKey, task);
    return task;
  }

  async function getSharedFileCode(fileName) {
    const wsDesc = wsLibByFileName.get(fileName);
    if (wsDesc) {
      const currentFp = computeWorkspaceLibFingerprint(
        wsDesc.meta.libRoot || path.dirname(wsDesc.meta.entryPath),
      );
      if (wsDesc.fingerprint === currentFp && memoryFiles.has(fileName)) {
        return memoryFiles.get(fileName);
      }
      const wsCacheKey = `wslib:dev:${CACHE_VERSION}:${fileName}:${currentFp}`;
      if (typeof diskCacheGet === 'function') {
        const hit = diskCacheGet(workspaceRoot, 'federation-shared', wsCacheKey);
        if (typeof hit === 'string') {
          wsDesc.fingerprint = currentFp;
          memoryFiles.set(fileName, hit);
          return hit;
        }
      }

      if (inFlight.has(wsCacheKey)) {
        return inFlight.get(wsCacheKey);
      }
      const task = (async () => {
        const rd = await getRolldown();
        const code = await bundleWorkspaceLibrary({
          spec: wsDesc.spec,
          meta: wsDesc.meta,
          otherSharedSpecs: wsDesc.otherShared,
          workspaceRoot,
          dev: true,
          rolldownMod: rd,
          bundler,
        });
        wsDesc.fingerprint = currentFp;
        memoryFiles.set(fileName, code);
        if (typeof diskCacheSet === 'function') {
          try {
            diskCacheSet(workspaceRoot, 'federation-shared', wsCacheKey, code);
          } catch {}
        }
        return code;
      })().finally(() => {
        inFlight.delete(wsCacheKey);
      });
      inFlight.set(wsCacheKey, task);
      return task;
    }

    if (memoryFiles.has(fileName)) {
      return memoryFiles.get(fileName);
    }

    let ownerGroup = npmGroupByEntryFile.get(fileName);
    if (!ownerGroup && fileName.startsWith('_shared_')) {
      ownerGroup = npmGroups.find((g) => fileName.startsWith(`${g.chunkPrefix}-`));
    }
    if (!ownerGroup) {
      return null;
    }

    await ensureNpmGroupLoaded(ownerGroup);
    return memoryFiles.get(fileName) ?? null;
  }

  return { sharedManifestEntries, getSharedFileCode };
}

/**
 * Pre-bundles all resolved `shared` dependencies (both npm package groups AND Nx / TypeScript
 * workspace libraries) into browser ESM chunks using Rolldown / `Bun.build` + Rust Ivy Linker
 * and persists cached artifacts in `<workspaceRoot>/.angular/cache/ngrs-cache.bin`.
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
    return {
      sharedManifestEntries: [],
      sharedFilesOnDisk: new Map(),
      sharedFileContents: new Map(),
      workspaceLibsMeta: new Map(),
    };
  }

  const useBun = shouldUseBunMfBundler(bundler);
  const rolldownMod = useBun ? null : await loadRolldown(workspaceRoot);
  if (outDir) {
    await mkdir(outDir, { recursive: true });
  }

  const wsLibSpecs = allSharedSpecs.filter((s) => sharedMap[s]?.isWorkspaceLib);
  let wsLibsCompiler = null;
  if (wsLibSpecs.length > 0) {
    const entryPaths = wsLibSpecs.map((s) => sharedMap[s].entryPath);
    const baseTsconfig = sharedMap[wsLibSpecs[0]].tsconfigPath;
    wsLibsCompiler = await openWorkspaceLibsCompiler(
      workspaceRoot,
      entryPaths,
      baseTsconfig,
      dev,
    );
  }

  /** @type {Map<string, string>} outFileName -> absPath */
  const sharedFilesOnDisk = new Map();
  /** @type {Map<string, string>} outFileName -> jsCode */
  const sharedFileContents = new Map();
  /** @type {Map<string, any>} */
  const workspaceLibsMeta = new Map();
  const formatOutUrl = (outFileName) =>
    urlPrefix ? `${urlPrefix.replace(/\/+$/, '')}/${outFileName}` : outFileName;

  const wsEntries = await runBoundedPool(wsLibSpecs, concurrency, async (spec) => {
    const meta = sharedMap[spec];
    const otherShared = allSharedSpecs.filter((s) => s !== spec);
    const fingerprint = computeWorkspaceLibFingerprint(
      meta.libRoot || path.dirname(meta.entryPath),
    );
    const outFileName = dev
      ? sanitizePkgFileName(spec, '')
      : sanitizePkgFileName(spec, fingerprint.slice(0, 8));
    const wsCacheKey = `wslib:${dev ? 'dev' : 'prod'}:${CACHE_VERSION}:${outFileName}:${fingerprint}`;

    let code = typeof diskCacheGet === 'function'
      ? diskCacheGet(workspaceRoot, 'federation-shared', wsCacheKey)
      : null;
    if (typeof code !== 'string') {
      code = await bundleWorkspaceLibrary({
        spec,
        meta,
        otherSharedSpecs: otherShared,
        workspaceRoot,
        dev,
        rolldownMod,
        compiler: wsLibsCompiler,
        bundler,
      });
      if (typeof diskCacheSet === 'function') {
        try {
          diskCacheSet(workspaceRoot, 'federation-shared', wsCacheKey, code);
        } catch {}
      }
    }

    sharedFileContents.set(outFileName, code);
    if (outDir) {
      const destPath = path.join(outDir, outFileName);
      await writeFile(destPath, code, 'utf8');
      sharedFilesOnDisk.set(outFileName, destPath);
    }
    workspaceLibsMeta.set(outFileName, {
      spec,
      meta,
      otherShared,
      fingerprint,
    });
    return {
      packageName: spec,
      outFileName: formatOutUrl(outFileName),
      requiredVersion: meta.requiredVersion,
      version: meta.version,
      singleton: meta.singleton,
      strictVersion: meta.strictVersion,
      ...(meta.eager ? { eager: true } : {}),
    };
  });

  const npmGroups = buildNpmPackageGroups(sharedMap, allSharedSpecs, dev);
  const npmGroupResults = await runBoundedPool(npmGroups, concurrency, async (group) => {
    const { validSpecs, files } = await bundleOrRestoreNpmGroup(group, sharedMap, {
      workspaceRoot,
      projectRoot,
      dev,
      rolldownMod,
      bundler,
    });

    for (const [fileName, code] of Object.entries(files || {})) {
      sharedFileContents.set(fileName, code);
      if (outDir) {
        const destPath = path.join(outDir, fileName);
        await writeFile(destPath, code, 'utf8');
        sharedFilesOnDisk.set(fileName, destPath);
      }
    }

    const validSet = new Set(validSpecs);
    const entries = [];
    for (const spec of group.specs) {
      if (!validSet.has(spec)) continue;
      const meta = sharedMap[spec];
      const outFileName = group.specToOutFileName[spec];
      if (!files?.[outFileName]) continue;
      entries.push({
        packageName: spec,
        outFileName: formatOutUrl(outFileName),
        requiredVersion: meta.requiredVersion,
        version: meta.version,
        singleton: meta.singleton,
        strictVersion: meta.strictVersion,
        ...(meta.eager ? { eager: true } : {}),
      });
    }
    return entries;
  });

  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }

  return {
    sharedManifestEntries: [...wsEntries, ...npmGroupResults.flat()].filter(Boolean),
    sharedFilesOnDisk,
    sharedFileContents,
    workspaceLibsMeta,
  };
}
