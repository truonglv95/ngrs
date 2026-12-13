import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { prepareBundlerTsconfig } from '@ngrs/vite';
import { getDevServerConditions } from '../../resolve-conditions.mjs';
import { getEntryPointName } from '../../stats-table.mjs';
import { toPosixPath } from '../../workspace.mjs';
import { loadDirectRolldown } from '../application/index.mjs';
import {
  DEV_ASSET_OR_STYLE_EXT_RE,
  DEV_VITE_SPECIAL_QUERY_RE,
  getDevQueryAndHash,
  isInsideDirPrefixes,
  isSpecExcludedFromPrebundle,
  resolveDevPolyfillSpecifier,
  resolveNodeModulesPolyfillBytes,
  resolveProjectImportSpecifier,
  stripDevQueryAndHash,
  toViteRootOrFsUrl,
} from './helpers.mjs';
import { realpathNative, VIRTUAL_ENTRY_ID, VIRTUAL_POLYFILLS_ID } from './tls.mjs';

export function createDevServerAppBundler({
  appOptions,
  serveOptions,
  defineMap,
  getTsconfigMappings,
  linkedPkgs,
  isRolldownVite,
}) {
  const enabled = Boolean(serveOptions.bundle ?? true) && Boolean(isRolldownVite);
  const emptyReplacementMap = new Map();
  const nonTsReplacementMap = new Map();
  const aliasRecord = {};
  let hasAliasEntries = false;
  for (const r of appOptions.fileReplacements || []) {
    const repAbs = path.resolve(appOptions.workspaceRoot, r.replace);
    if (/\.[cm]?tsx?$/i.test(repAbs) && !/\.d\.[cm]?ts$/i.test(repAbs)) {
      continue;
    }
    const withAbs = path.resolve(appOptions.workspaceRoot, r.with);
    nonTsReplacementMap.set(repAbs, withAbs);
    aliasRecord[repAbs] = [withAbs];
    hasAliasEntries = true;
  }

  const devPolyfillImports = appOptions.polyfills.map((spec) =>
    resolveDevPolyfillSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot),
  );
  const jitImport = appOptions.aot === false ? `import '@angular/compiler';\n` : '';
  const polyfillCode =
    jitImport + devPolyfillImports.map((imp) => `import ${JSON.stringify(imp)};`).join('\n') + '\n';
  const mainEntryCode =
    (devPolyfillImports.length === 0 ? jitImport : '') +
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`;

  const entryInputs = {
    ...(devPolyfillImports.length > 0 ? { polyfills: VIRTUAL_POLYFILLS_ID } : {}),
    entry: VIRTUAL_ENTRY_ID,
  };
  const wantSourceMap = Boolean(appOptions.sourceMap.scripts ?? true);
  const resolvedTsconfig = path.resolve(
    appOptions.workspaceRoot,
    appOptions.tsconfigPath || 'tsconfig.app.json',
  );
  const linkedJsRealDirs = linkedPkgs?.jsRealDirs || [];

  let chunks = new Map();
  let chunkMeta = new Map();
  let moduleToChunk = new Map();
  let discoveredBareImports = new Set();
  let dirty = false;
  let activeRebuildPromise = null;

  const realpathCache = new Map();
  const localJsBundleableCache = new Map();
  const bareResolveCache = new Map();
  const relPathResolveCache = new Map();

  const posixWsRoot = toPosixPath(path.resolve(appOptions.workspaceRoot)).replace(/\/+$/, '');
  let canonWsRoot = posixWsRoot;
  try {
    canonWsRoot = toPosixPath(realpathNative(appOptions.workspaceRoot)).replace(/\/+$/, '');
  } catch {}

  function cachedRealpathPosix(absPath) {
    const posix = toPosixPath(absPath);
    const hit = realpathCache.get(posix);
    if (hit !== undefined) return hit;
    let real = posix;
    try {
      real = toPosixPath(realpathNative(absPath));
    } catch {
      real = posix;
    }
    realpathCache.set(posix, real);
    return real;
  }

  function canBundleLocalJsFile(absJsPath) {
    const key = toPosixPath(absJsPath);
    const hit = localJsBundleableCache.get(key);
    if (hit !== undefined) return hit;
    let ok = false;
    try {
      const text = fs.readFileSync(absJsPath, 'utf8');
      ok = !text.includes('ɵɵngDeclare') && !text.includes('\\u0275\\u0275ngDeclare');
    } catch {
      ok = false;
    }
    localJsBundleableCache.set(key, ok);
    return ok;
  }

  function clearResolveCaches() {
    realpathCache.clear();
    localJsBundleableCache.clear();
    bareResolveCache.clear();
    relPathResolveCache.clear();
  }

  async function runRebuild(compiler) {
    if (!enabled || !compiler) return false;
    const rolldownMod = await loadDirectRolldown();
    if (!rolldownMod || typeof rolldownMod.rolldown !== 'function') {
      return false;
    }

    const emittedSourceSet = new Set();
    const rawEmittedPaths =
      typeof compiler.getEmittedSourcePaths === 'function'
        ? compiler.getEmittedSourcePaths()
        : null;
    if (Array.isArray(rawEmittedPaths)) {
      for (let i = 0; i < rawEmittedPaths.length; i++) {
        const p = toPosixPath(rawEmittedPaths[i]);
        emittedSourceSet.add(p);
        if (canonWsRoot !== posixWsRoot) {
          if (p.startsWith(`${posixWsRoot}/`)) {
            emittedSourceSet.add(`${canonWsRoot}${p.slice(posixWsRoot.length)}`);
          } else if (p.startsWith(`${canonWsRoot}/`)) {
            emittedSourceSet.add(`${posixWsRoot}${p.slice(canonWsRoot.length)}`);
          }
        }
      }
    }
    const hasEmittedSource = (absPath) => {
      if (rawEmittedPaths === null) {
        return Boolean(compiler.getEmittedModule?.(absPath));
      }
      const p = toPosixPath(absPath);
      if (emittedSourceSet.has(p)) return true;
      const real = cachedRealpathPosix(absPath);
      return real !== p && emittedSourceSet.has(real);
    };

    const tsconfigMappings = getTsconfigMappings() || [];
    const nextBareImports = new Set();
    const recordBareImport = (spec) => {
      const clean = stripDevQueryAndHash(spec);
      if (
        clean &&
        !clean.startsWith('.') &&
        !clean.startsWith('/') &&
        !clean.startsWith('\0') &&
        !clean.startsWith('node:') &&
        !/^(?:https?:|data:|blob:)/i.test(clean)
      ) {
        nextBareImports.add(clean);
      }
    };

    const devConditions = getDevServerConditions({
      conditions: appOptions.conditions,
      optimization: false,
      ssr: appOptions.ssr,
    });

    let bundle = null;
    try {
      const bundlerTsconfig = fs.existsSync(resolvedTsconfig)
        ? prepareBundlerTsconfig(resolvedTsconfig)
        : undefined;
      bundle = await rolldownMod.rolldown({
        cwd: appOptions.workspaceRoot,
        input: entryInputs,
        platform: 'browser',
        tsconfig: bundlerTsconfig ?? false,
        treeshake: false,
        experimental: { incrementalBuild: true },
        onLog(level, log, defaultHandler) {
          if (level === 'error') defaultHandler(level, log);
        },
        resolve: {
          symlinks: !appOptions.preserveSymlinks,
          tsconfigFilename: bundlerTsconfig,
          alias: hasAliasEntries ? aliasRecord : undefined,
          conditionNames: devConditions.browser,
          mainFields: ['fesm2022', 'es2022', 'es2020', 'module', 'browser', 'main'],
        },
        transform: {
          target: 'es2022',
          define: { ...defineMap, 'process.env.NODE_ENV': '"development"' },
        },
        plugins: [
          {
            name: 'ngrs:dev-app-bundler',
            resolveId(source, importer) {
              if (!source) return null;
              if (source === VIRTUAL_POLYFILLS_ID || source === VIRTUAL_ENTRY_ID) {
                return source;
              }
              if (source.startsWith('\0') || /^(?:https?:|data:|blob:|node:)/i.test(source)) {
                return { id: source, external: true };
              }

              const cleanSource = stripDevQueryAndHash(source);
              const querySuffix = getDevQueryAndHash(source);
              const fromFile =
                importer && !importer.startsWith('/@ngrs/') && !importer.startsWith('\0')
                  ? stripDevQueryAndHash(importer)
                  : appOptions.browserEntry;

              if (
                (querySuffix && DEV_VITE_SPECIAL_QUERY_RE.test(querySuffix)) ||
                DEV_ASSET_OR_STYLE_EXT_RE.test(cleanSource)
              ) {
                if (cleanSource.startsWith('.')) {
                  const absTarget = path.resolve(path.dirname(fromFile), cleanSource);
                  return {
                    id: toViteRootOrFsUrl(absTarget, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                if (path.isAbsolute(cleanSource)) {
                  return {
                    id: toViteRootOrFsUrl(cleanSource, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                const mappedAsset = resolveProjectImportSpecifier(
                  fromFile,
                  cleanSource,
                  nonTsReplacementMap,
                  tsconfigMappings,
                );
                if (mappedAsset) {
                  return {
                    id: toViteRootOrFsUrl(mappedAsset, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                return { id: source, external: true };
              }

              const isRelativeOrAbs =
                cleanSource.startsWith('.') ||
                cleanSource.startsWith('/') ||
                path.isAbsolute(cleanSource);

              if (!isRelativeOrAbs) {
                if (
                  appOptions.externalDependencies?.length > 0 &&
                  isSpecExcludedFromPrebundle(cleanSource, appOptions.externalDependencies)
                ) {
                  return { id: source, external: true };
                }
                const cachedBare = bareResolveCache.get(source);
                if (cachedBare !== undefined) {
                  if (typeof cachedBare === 'object' && cachedBare?.external) {
                    recordBareImport(cleanSource);
                  }
                  return cachedBare;
                }
                const mapped = resolveProjectImportSpecifier(
                  fromFile,
                  cleanSource,
                  emptyReplacementMap,
                  tsconfigMappings,
                );
                if (mapped) {
                  const posixMapped = toPosixPath(mapped);
                  const realMapped = cachedRealpathPosix(mapped);
                  if (
                    !posixMapped.includes('/node_modules/') &&
                    !realMapped.includes('/node_modules/') &&
                    !isInsideDirPrefixes(realMapped, linkedJsRealDirs)
                  ) {
                    if (/\.[cm]?tsx?$/i.test(mapped)) {
                      if (hasEmittedSource(mapped)) {
                        bareResolveCache.set(source, mapped);
                        return mapped;
                      }
                    } else if (/\.json$/i.test(mapped)) {
                      const targetJson = nonTsReplacementMap.get(mapped) ?? mapped;
                      bareResolveCache.set(source, targetJson);
                      return targetJson;
                    } else if (/\.[cm]?js$/i.test(mapped)) {
                      const effectiveJs = nonTsReplacementMap.get(mapped) ?? mapped;
                      if (canBundleLocalJsFile(effectiveJs)) {
                        bareResolveCache.set(source, effectiveJs);
                        return effectiveJs;
                      }
                    }
                  }
                }
                recordBareImport(cleanSource);
                const extRes = { id: source, external: true };
                bareResolveCache.set(source, extRes);
                return extRes;
              }

              let candidateAbs;
              if (cleanSource.startsWith('.')) {
                const relKey = `${path.dirname(fromFile)}\0${cleanSource}`;
                const cachedRel = relPathResolveCache.get(relKey);
                if (cachedRel !== undefined) {
                  candidateAbs = cachedRel ?? path.resolve(path.dirname(fromFile), cleanSource);
                } else {
                  const hit = resolveProjectImportSpecifier(
                    fromFile,
                    cleanSource,
                    emptyReplacementMap,
                    tsconfigMappings,
                  );
                  relPathResolveCache.set(relKey, hit);
                  candidateAbs = hit ?? path.resolve(path.dirname(fromFile), cleanSource);
                }
              } else {
                candidateAbs = path.resolve(cleanSource);
              }

              const posixCand = toPosixPath(candidateAbs);
              const realCand = cachedRealpathPosix(candidateAbs);

              if (
                posixCand.includes('/node_modules/') ||
                realCand.includes('/node_modules/') ||
                isInsideDirPrefixes(realCand, linkedJsRealDirs)
              ) {
                return {
                  id: `/@fs/${posixCand.replace(/^\/+/, '')}${querySuffix}`,
                  external: true,
                };
              }

              if (/\.[cm]?tsx?$/i.test(candidateAbs) && hasEmittedSource(candidateAbs)) {
                return candidateAbs;
              }
              if (/\.[cm]?js$/i.test(candidateAbs) && fs.existsSync(candidateAbs)) {
                const effectiveJs = nonTsReplacementMap.get(candidateAbs) ?? candidateAbs;
                if (!canBundleLocalJsFile(effectiveJs)) {
                  return {
                    id: toViteRootOrFsUrl(effectiveJs, appOptions.workspaceRoot, querySuffix),
                    external: true,
                  };
                }
                return effectiveJs;
              }
              return null;
            },
            load: {
              filter: {
                id: {
                  include: /\.[cm]?tsx?(?:$|\?)|^\/@ngrs\/(?:polyfills|entry)\.js$/,
                  exclude: [/[\\/]node_modules[\\/]/, /\.d\.[cm]?ts$/],
                },
              },
              handler(id) {
                if (id === VIRTUAL_POLYFILLS_ID) return { code: polyfillCode, moduleType: 'js' };
                if (id === VIRTUAL_ENTRY_ID) return { code: mainEntryCode, moduleType: 'js' };
                if (id.startsWith('\0')) return null;
                const cleanId = stripDevQueryAndHash(id);
                const posixId = toPosixPath(cleanId);
                if (
                  posixId.includes('/node_modules/') ||
                  /\.d\.[cm]?ts$/i.test(posixId) ||
                  !/\.[cm]?tsx?$/i.test(posixId)
                ) {
                  return null;
                }
                const mod = compiler.getEmittedModule?.(cleanId);
                if (!mod) return null;
                return {
                  code: mod.code,
                  map: wantSourceMap && mod.map ? mod.map : null,
                };
              },
            },
          },
        ],
      });

      const generated = await bundle.generate({
        format: 'es',
        sourcemap: wantSourceMap ? 'hidden' : false,
        sourcemapPathTransform(relSourcePath, sourcemapPath) {
          return toPosixPath(path.resolve(path.dirname(sourcemapPath), relSourcePath));
        },
        entryFileNames: '[name].js',
        chunkFileNames: 'chunk-[hash].js',
      });

      const nextChunks = new Map();
      const nextChunkMeta = new Map();
      const nextModuleToChunk = new Map();
      const initialChunkFiles = new Set(['entry.js', 'polyfills.js']);
      for (const item of generated.output || []) {
        if (item.type !== 'chunk') continue;
        if (item.fileName === 'entry.js' || item.fileName === 'polyfills.js') {
          for (const imp of item.imports || []) initialChunkFiles.add(imp);
        }
      }
      for (const item of generated.output || []) {
        if (item.type !== 'chunk') continue;
        const mapBuffer =
          wantSourceMap && item.map
            ? Buffer.from(
                typeof item.map === 'string' ? item.map : item.map.toString(),
                'utf8',
              )
            : null;
        const codeWithMapUrl = mapBuffer
          ? `${item.code}\n//# sourceMappingURL=${item.fileName}.map\n`
          : item.code;
        nextChunks.set(`/@ngrs/${item.fileName}`, { code: codeWithMapUrl, mapBuffer });

        const isMain = item.fileName === 'entry.js';
        const isPolyfills = item.fileName === 'polyfills.js';
        const displayFile = isMain ? 'main.js' : item.fileName;
        const displayName = isMain
          ? 'main'
          : isPolyfills
            ? 'polyfills'
            : item.isDynamicEntry && item.facadeModuleId
              ? getEntryPointName(item.facadeModuleId)
              : '-';
        const rawBytes = Buffer.byteLength(item.code, 'utf8');
        const hash = createHash('sha1').update(item.code).digest('hex');
        nextChunkMeta.set(displayFile, {
          initial: initialChunkFiles.has(item.fileName),
          file: displayFile,
          name: displayName,
          bytes: rawBytes,
          hash,
          isPolyfills,
        });
        for (const modId of item.moduleIds || []) {
          if (modId && !modId.startsWith('\0')) {
            nextModuleToChunk.set(toPosixPath(stripDevQueryAndHash(modId)), displayFile);
          }
        }
      }

      if (nextChunks.size > 0) {
        chunks = nextChunks;
        chunkMeta = nextChunkMeta;
        moduleToChunk = nextModuleToChunk;
        discoveredBareImports = nextBareImports;
        dirty = false;
        return true;
      }
      return false;
    } catch (err) {
      if (process.env.NGRS_DEBUG_DEV_BUNDLE) {
        console.error('[ngrs:dev-app-bundler]', err);
      }
      return false;
    } finally {
      if (bundle) {
        await bundle.close().catch(() => {});
      }
    }
  }

  function invalidateGraph(graph) {
    if (!graph) return;
    const seen = new Set();
    const visitNode = (mod) => {
      if (!mod || seen.has(mod)) return;
      const idOrUrl = String(mod.id || mod.url || '');
      if (idOrUrl.startsWith('/@ngrs/') && !idOrUrl.startsWith('/@ngrs/scripts/')) {
        seen.add(mod);
        try {
          graph.invalidateModule(mod);
        } catch {}
      }
    };
    if (graph.idToModuleMap instanceof Map) {
      for (const mod of graph.idToModuleMap.values()) visitNode(mod);
    }
    if (graph.urlToModuleMap instanceof Map) {
      for (const mod of graph.urlToModuleMap.values()) visitNode(mod);
    }
  }

  return {
    enabled,
    get hasChunks() {
      return enabled && chunks.size > 0;
    },
    get chunks() {
      return chunks;
    },
    get discoveredBareImports() {
      return discoveredBareImports;
    },
    get dirty() {
      return dirty;
    },
    set dirty(val) {
      dirty = Boolean(val);
    },
    async rebuild(compiler) {
      if (!enabled || !compiler) return false;
      if (activeRebuildPromise) await activeRebuildPromise;
      const p = runRebuild(compiler);
      activeRebuildPromise = p;
      try {
        return await p;
      } finally {
        if (activeRebuildPromise === p) activeRebuildPromise = null;
      }
    },
    clear() {
      chunks = new Map();
      chunkMeta = new Map();
      moduleToChunk = new Map();
      dirty = false;
    },
    clearResolveCaches,
    getBundleChunkStats(appOpts, polyfillPkgBytesCache) {
      const out = [];
      let extraPolyBytes = 0;
      const seenPolyFiles = new Set();
      for (const spec of appOpts.polyfills || []) {
        if (spec.startsWith('.') || path.isAbsolute(spec)) continue;
        if (polyfillPkgBytesCache?.has(spec)) {
          extraPolyBytes += polyfillPkgBytesCache.get(spec);
        } else {
          const b = resolveNodeModulesPolyfillBytes(
            spec,
            appOpts.workspaceRoot,
            appOpts.projectRoot,
            seenPolyFiles,
          );
          if (polyfillPkgBytesCache && seenPolyFiles.size <= 1) {
            polyfillPkgBytesCache.set(spec, b);
          }
          extraPolyBytes += b;
        }
      }
      for (const meta of chunkMeta.values()) {
        const bytes = meta.isPolyfills ? meta.bytes + extraPolyBytes : meta.bytes;
        out.push({
          initial: meta.initial,
          stats: [meta.file, meta.name, bytes, '-'],
          hash: meta.hash,
        });
      }
      return out;
    },
    touchComponentChunkForHmr(compiler, changedResourceFile) {
      if (!compiler || !changedResourceFile || chunkMeta.size === 0) return;
      const owners = /\.[cm]?tsx?$/i.test(changedResourceFile)
        ? [changedResourceFile]
        : compiler.getAffectedComponentsForResource?.(changedResourceFile) || [];
      for (const owner of owners) {
        const normOwner = toPosixPath(path.resolve(appOptions.workspaceRoot, owner));
        let displayFile = moduleToChunk.get(normOwner) ?? moduleToChunk.get(toPosixPath(owner));
        if (!displayFile) {
          try {
            displayFile =
              moduleToChunk.get(toPosixPath(realpathNative(normOwner))) ??
              moduleToChunk.get(toPosixPath(fs.realpathSync(normOwner)));
          } catch {}
        }
        const meta = displayFile ? chunkMeta.get(displayFile) : chunkMeta.get('main.js');
        if (meta) {
          const updatedJs =
            compiler.getEmittedJs?.(owner) || compiler.getEmittedCode?.(owner) || '';
          meta.hash = createHash('sha1').update(meta.hash).update('\0').update(updatedJs).digest('hex');
        }
      }
    },
    invalidateInVite(viteServer) {
      if (!viteServer) return;
      invalidateGraph(viteServer.moduleGraph);
      invalidateGraph(viteServer.environments?.client?.moduleGraph);
    },
  };
}
