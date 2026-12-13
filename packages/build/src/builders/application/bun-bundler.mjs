import fs from 'node:fs';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { toPosixPath } from '../../workspace.mjs';

const localRequire = createRequire(import.meta.url);
const {
  needsLinking,
  linkFile,
  linkFileAsync,
  linkFileCachedAsync,
  purgeMemory,
} = localRequire('@ngrs/compiler');

export function resolvePolyfillImportSpecifier(specifier, workspaceRoot, projectRoot) {
  const candidateWorkspace = path.resolve(workspaceRoot, specifier);
  if (fs.existsSync(candidateWorkspace) && fs.statSync(candidateWorkspace).isFile()) {
    return toPosixPath(candidateWorkspace);
  }
  const candidateProject = path.resolve(projectRoot, specifier);
  if (fs.existsSync(candidateProject) && fs.statSync(candidateProject).isFile()) {
    return toPosixPath(candidateProject);
  }
  const bases = [projectRoot, workspaceRoot, process.cwd()].filter(Boolean);
  for (const base of bases) {
    try {
      const req = createRequire(path.join(base, 'package.json'));
      return toPosixPath(req.resolve(specifier));
    } catch {
      // Fall through to `style` / `sass` package exports & direct `node_modules` lookup
    }
  }

  // Handle packages (such as `@angular/material/prebuilt-themes/azure-blue.css` or `@angular/cdk/overlay-prebuilt.css`)
  // whose `package.json` `exports` map uses `"style"` / `"sass"` conditions not matched by CJS `require.resolve`.
  const cleanSpec = specifier.replace(/^~/, '');
  const parts = cleanSpec.split('/');
  const pkgName = cleanSpec.startsWith('@') && parts.length >= 2 ? `${parts[0]}/${parts[1]}` : parts[0];
  const subRel = cleanSpec.slice(pkgName.length).replace(/^\/+/, '');

  for (const rawBase of bases) {
    let dir = path.resolve(rawBase);
    while (true) {
      const directNmFile = path.join(dir, 'node_modules', ...cleanSpec.split('/'));
      if (fs.existsSync(directNmFile) && fs.statSync(directNmFile).isFile()) {
        return toPosixPath(directNmFile);
      }
      const pkgDir = path.join(dir, 'node_modules', ...pkgName.split('/'));
      const pkgJsonPath = path.join(pkgDir, 'package.json');
      if (fs.existsSync(pkgJsonPath)) {
        try {
          const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
          const key = subRel ? `./${subRel}` : '.';
          const expEntry = pkg?.exports?.[key];
          const targetRel =
            typeof expEntry === 'string'
              ? expEntry
              : expEntry?.style ||
                expEntry?.sass ||
                expEntry?.css ||
                expEntry?.default ||
                expEntry?.import ||
                expEntry?.require ||
                (!subRel ? pkg?.style || pkg?.sass : null);
          if (typeof targetRel === 'string') {
            const resolved = path.resolve(pkgDir, targetRel);
            if (fs.existsSync(resolved) && fs.statSync(resolved).isFile()) {
              return toPosixPath(resolved);
            }
          }
        } catch {
          // Ignore malformed package.json
        }
      }
      const parent = path.dirname(dir);
      if (!parent || parent === dir) break;
      dir = parent;
    }
  }

  return specifier;
}

async function loadNgrsBunHelpers() {
  try {
    return await import('@ngrs/bun');
  } catch {
    const fallbackUrl = new URL('../../../../bun/src/index.mjs', import.meta.url);
    return import(fallbackUrl.href);
  }
}

export async function executeBunNativeBrowserBuild({
  appOptions,
  browserOutDir,
  hashBundles,
  hashMedia,
  outputOptions,
  defineMap,
  resolvedTsconfig,
  readyCompilerPromise,
  deferTypecheckJoinToCaller = false,
  recordDiagnostics,
  compilerErrors,
}) {
  const [
    {
      loadTsconfigPathMappings,
      registerOptionalPeerFallbackOnLoad,
      resolveExternalSymlinkPeer,
      resolveTsconfigPathAlias,
    },
    { opened, emittedModuleMap, finishTypecheck },
  ] = await Promise.all([loadNgrsBunHelpers(), readyCompilerPromise]);
  let realWorkspaceRoot = appOptions.workspaceRoot;
  try {
    realWorkspaceRoot = fs.realpathSync(appOptions.workspaceRoot);
  } catch {}

  const pathMappings = loadTsconfigPathMappings(resolvedTsconfig);
  const stageDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-entry-'));

  const entrypoints = [];
  if (appOptions.polyfills.length > 0) {
    const polyPath = path.join(stageDir, 'polyfills.js');
    const polyLines = appOptions.polyfills.map(
      (spec) =>
        `import ${JSON.stringify(resolvePolyfillImportSpecifier(spec, appOptions.workspaceRoot, appOptions.projectRoot))};`,
    );
    await writeFile(polyPath, `${polyLines.join('\n')}\n`, 'utf8');
    entrypoints.push(polyPath);
  }

  const mainPath = path.join(stageDir, 'main.js');
  await writeFile(
    mainPath,
    `import ${JSON.stringify(toPosixPath(appOptions.browserEntry))};\n`,
    'utf8',
  );
  entrypoints.push(mainPath);

  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && appOptions.aot !== false,
  );
  const replacementMap = new Map(
    appOptions.fileReplacements.map((r) => [r.replace, r.with]),
  );
  const wantSourceMap = Boolean(appOptions.sourceMap.scripts);
  const lookupEmitted = (filePath) => {
    if (emittedModuleMap && !wantSourceMap) {
      const hit = emittedModuleMap.get(toPosixPath(filePath)) ?? emittedModuleMap.get(filePath);
      if (hit) return hit.code;
    }
    return wantSourceMap
      ? opened.getEmittedJs?.(filePath) ?? opened.getEmittedCode?.(filePath)
      : opened.getEmittedCode?.(filePath) ?? opened.getEmittedJs?.(filePath);
  };

  const externalExactSet = new Set();
  const externalPrefixes = [];
  for (const ext of appOptions.externalDependencies || []) {
    if (ext.endsWith('/*')) externalPrefixes.push(ext.slice(0, -1));
    else externalExactSet.add(ext);
  }
  const isExternalSpec = (spec) =>
    externalExactSet.has(spec) || externalPrefixes.some((p) => spec.startsWith(p));
  let bunRes;
  let deferredDiags;
  try {
    bunRes = await globalThis.Bun.build({
      entrypoints,
      outdir: browserOutDir,
      target: 'browser',
      format: 'esm',
      splitting: true,
      minify: Boolean(appOptions.optimization.scripts),
      sourcemap: wantSourceMap ? 'external' : 'none',
      define: defineMap,
      external: appOptions.externalDependencies || [],
      naming: {
        entry: hashBundles ? '[name]-[hash].[ext]' : '[name].[ext]',
        chunk: appOptions.namedChunks ? '[name]-[hash].[ext]' : 'chunk-[hash].[ext]',
        asset: hashMedia
          ? `${outputOptions.media}/[name]-[hash].[ext]`
          : `${outputOptions.media}/[name].[ext]`,
      },
      plugins: [
        {
          name: 'ngrs-bun-app-builder',
          setup(build) {
            registerOptionalPeerFallbackOnLoad(build);
            build.onResolve({ filter: /^[^./\\]/ }, (args) => {
              if (isExternalSpec(args.path)) {
                return { path: args.path, external: true };
              }
              if (pathMappings.length > 0) {
                const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
                if (aliased) {
                  return { path: replacementMap.get(aliased) || aliased };
                }
              }
              return resolveExternalSymlinkPeer(args, appOptions.workspaceRoot, realWorkspaceRoot);
            });
            if (replacementMap.size > 0) {
              build.onResolve({ filter: /\.[cm]?tsx?$|^\.\.?\// }, (args) => {
                const abs = path.isAbsolute(args.path)
                  ? args.path
                  : path.resolve(
                      args.importer ? path.dirname(args.importer) : appOptions.workspaceRoot,
                      args.path,
                    );
                for (const ext of ['', '.ts', '.mts', '.js', '.mjs']) {
                  const mapped = replacementMap.get(abs + ext);
                  if (mapped) return { path: mapped };
                }
                return undefined;
              });
            }
            build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
              if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
                return undefined;
              }
              let code = lookupEmitted(args.path);
              if (code === undefined || code === null) {
                try {
                  const real = fs.realpathSync(args.path);
                  if (real !== args.path) {
                    code = lookupEmitted(real);
                  }
                } catch {}
              }
              if (code !== undefined && code !== null) {
                return { contents: code, loader: 'ts' };
              }
              return undefined;
            });
            // Links Partial-Ivy APF packages in `node_modules`, `file://` symlinks, and `dist/*` libs
            build.onLoad(
              { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
              async (args) => {
                if (args.path.startsWith(stageDir)) return undefined;
                if (typeof linkFileCachedAsync === 'function') {
                  const res = await linkFileCachedAsync(linkerCacheDir, args.path, null, {
                    sourceMapping: false,
                    linkerJitMode: !appOptions.aot,
                    optimizeForBundling,
                    enableCssVarNamespacing: false,
                  });
                  if (!res?.linked) return undefined;
                  return { contents: res.code, loader: 'js' };
                }
                const raw = await readFile(args.path, 'utf8');
                if (
                  !raw.includes('ɵɵngDeclare') &&
                  !raw.includes('\\u0275\\u0275ngDeclare') &&
                  !needsLinking(args.path, raw)
                ) {
                  return undefined;
                }
                const linked =
                  typeof linkFileAsync === 'function'
                    ? await linkFileAsync(args.path, raw, {
                        sourceMapping: false,
                        optimizeForBundling,
                      })
                    : linkFile(args.path, raw, {
                        sourceMapping: false,
                        optimizeForBundling,
                      });
                return { contents: linked.code, loader: 'js' };
              },
            );
          },
        },
      ],
    });
    if (!deferTypecheckJoinToCaller) {
      deferredDiags = await finishTypecheck();
    }
  } catch (bunErr) {
    if (Array.isArray(bunErr?.errors) && bunErr.errors.length > 0) {
      for (const item of bunErr.errors) {
        compilerErrors.push(item?.message ? `${item.message} (${item.position?.file || ''})` : String(item));
      }
    }
    throw bunErr;
  } finally {
    await rm(stageDir, { recursive: true, force: true }).catch(() => {});
  }

  if (!deferTypecheckJoinToCaller) {
    if (typeof purgeMemory === 'function') {
      purgeMemory();
    }
    recordDiagnostics(deferredDiags);
  }
  if (!bunRes.success) {
    for (const log of bunRes.logs || []) {
      compilerErrors.push(log.message || String(log));
    }
    throw new Error(compilerErrors.join('\n') || 'Bun.build() failed.');
  }
  if (compilerErrors.length > 0) {
    throw new Error(compilerErrors.join('\n'));
  }

  const output = [];
  for (const artifact of bunRes.outputs || []) {
    const relFileName = toPosixPath(path.relative(browserOutDir, artifact.path));
    if (relFileName.endsWith('.map')) {
      output.push({
        type: 'asset',
        fileName: relFileName,
        name: path.basename(relFileName),
        source: await artifact.text(),
      });
      continue;
    }
    if (artifact.kind === 'entry-point' || artifact.kind === 'chunk') {
      const code = await artifact.text();
      const baseStem = path
        .basename(relFileName, path.extname(relFileName))
        .replace(/-[0-9a-zA-Z]{6,}$/, '');
      output.push({
        type: 'chunk',
        fileName: relFileName,
        name: artifact.kind === 'entry-point' ? baseStem : baseStem.replace(/^chunk-/, ''),
        isEntry: artifact.kind === 'entry-point',
        isDynamicEntry: artifact.kind === 'chunk',
        code,
        moduleIds: [],
      });
    } else {
      const buf = Buffer.from(await artifact.arrayBuffer());
      output.push({
        type: 'asset',
        fileName: relFileName,
        name: path.basename(relFileName),
        source: buf,
      });
    }
  }

  return { output };
}

export async function executeBunNativeServerBuild({
  appOptions,
  serverOutDir,
  serverInputs,
  defineMap,
  resolvedTsconfig,
  readyCompilerPromise,
  compilerErrors,
}) {
  const [
    {
      loadTsconfigPathMappings,
      registerOptionalPeerFallbackOnLoad,
      resolveExternalSymlinkPeer,
      resolveTsconfigPathAlias,
    },
    { opened, emittedModuleMap },
  ] = await Promise.all([loadNgrsBunHelpers(), readyCompilerPromise]);
  let realWorkspaceRoot = appOptions.workspaceRoot;
  try {
    realWorkspaceRoot = fs.realpathSync(appOptions.workspaceRoot);
  } catch {}
  const pathMappings = loadTsconfigPathMappings(resolvedTsconfig);
  const stageDir = await mkdtemp(path.join(os.tmpdir(), 'ngrs-bun-ssr-entry-'));

  const entrypoints = [];
  for (const [stemName, absTarget] of Object.entries(serverInputs)) {
    const proxyEntry = path.join(stageDir, `${stemName}.ts`);
    await writeFile(
      proxyEntry,
      `export * from ${JSON.stringify(toPosixPath(absTarget))};\nimport * as __m from ${JSON.stringify(toPosixPath(absTarget))};\nexport default __m.default;\n`,
      'utf8',
    );
    entrypoints.push(proxyEntry);
  }

  const linkerCacheDir = path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = Boolean(
    appOptions.optimization.scripts && appOptions.aot !== false,
  );
  const replacementMap = new Map(
    appOptions.fileReplacements.map((r) => [r.replace, r.with]),
  );
  const wantSourceMap = Boolean(appOptions.sourceMap.scripts);
  const lookupEmitted = (filePath) => {
    if (emittedModuleMap && !wantSourceMap) {
      const hit = emittedModuleMap.get(toPosixPath(filePath)) ?? emittedModuleMap.get(filePath);
      if (hit) return hit.code;
    }
    return wantSourceMap
      ? opened.getEmittedJs?.(filePath) ?? opened.getEmittedCode?.(filePath)
      : opened.getEmittedCode?.(filePath) ?? opened.getEmittedJs?.(filePath);
  };

  let bunRes;
  try {
    bunRes = await globalThis.Bun.build({
      entrypoints,
      outdir: serverOutDir,
      target: 'node',
      format: 'esm',
      splitting: entrypoints.length > 1,
      minify: false,
      sourcemap: wantSourceMap ? 'external' : 'none',
      define: {
        ...defineMap,
        ngServerMode: 'true',
      },
      external: ['express', ...(appOptions.externalDependencies || [])],
      naming: {
        entry: '[name].mjs',
        chunk: 'chunk-[hash].mjs',
        asset: 'media/[name]-[hash].[ext]',
      },
      plugins: [
        {
          name: 'ngrs-bun-ssr-server-builder',
          setup(build) {
            registerOptionalPeerFallbackOnLoad(build);
            build.onResolve(
              { filter: /^(?:\.\/)?angular-app(?:-engine)?-manifest(?:\.mjs)?$/ },
              (args) => {
                const clean = args.path.replace(/^\.\//, '').replace(/\.mjs$/, '');
                return { path: `./${clean}.mjs`, external: true };
              },
            );
            build.onResolve({ filter: /^[^./\\]/ }, (args) => {
              if (pathMappings.length > 0) {
                const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
                if (aliased) {
                  return { path: replacementMap.get(aliased) || aliased };
                }
              }
              return resolveExternalSymlinkPeer(args, appOptions.workspaceRoot, realWorkspaceRoot);
            });
            if (replacementMap.size > 0) {
              build.onResolve({ filter: /\.[cm]?tsx?$|^\.\.?\// }, (args) => {
                const abs = path.isAbsolute(args.path)
                  ? args.path
                  : path.resolve(
                      args.importer ? path.dirname(args.importer) : appOptions.workspaceRoot,
                      args.path,
                    );
                for (const ext of ['', '.ts', '.mts', '.js', '.mjs']) {
                  const mapped = replacementMap.get(abs + ext);
                  if (mapped) return { path: mapped };
                }
                return undefined;
              });
            }
            build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
              if (
                args.path.startsWith(stageDir) ||
                args.path.includes('/node_modules/') ||
                args.path.includes('\\node_modules\\')
              ) {
                return undefined;
              }
              let code = lookupEmitted(args.path);
              if (code === undefined || code === null) {
                try {
                  const real = fs.realpathSync(args.path);
                  if (real !== args.path) {
                    code = lookupEmitted(real);
                  }
                } catch {}
              }
              if (code !== undefined && code !== null) {
                return { contents: code, loader: 'ts' };
              }
              return undefined;
            });
            build.onLoad(
              { filter: /(?:\.mjs|(?:fesm20\d\d|esm20\d\d)[\\/].*\.js|node_modules[\\/].*\.js)$/ },
              async (args) => {
                if (args.path.startsWith(stageDir)) return undefined;
                if (typeof linkFileCachedAsync === 'function') {
                  const res = await linkFileCachedAsync(linkerCacheDir, args.path, null, {
                    sourceMapping: false,
                    linkerJitMode: !appOptions.aot,
                    optimizeForBundling,
                    enableCssVarNamespacing: false,
                  });
                  if (!res?.linked) return undefined;
                  return { contents: res.code, loader: 'js' };
                }
                const raw = await readFile(args.path, 'utf8');
                if (
                  !raw.includes('ɵɵngDeclare') &&
                  !raw.includes('\\u0275\\u0275ngDeclare') &&
                  !needsLinking(args.path, raw)
                ) {
                  return undefined;
                }
                const linked =
                  typeof linkFileAsync === 'function'
                    ? await linkFileAsync(args.path, raw, {
                        sourceMapping: false,
                        optimizeForBundling,
                      })
                    : linkFile(args.path, raw, {
                        sourceMapping: false,
                        optimizeForBundling,
                      });
                return { contents: linked.code, loader: 'js' };
              },
            );
          },
        },
      ],
    });
  } finally {
    await rm(stageDir, { recursive: true, force: true }).catch(() => {});
  }

  if (!bunRes.success) {
    for (const log of bunRes.logs || []) {
      compilerErrors.push(log.message || String(log));
    }
    throw new Error(compilerErrors.join('\n') || 'Bun.build() server SSR build failed.');
  }

  const output = [];
  for (const artifact of bunRes.outputs || []) {
    const relFileName = toPosixPath(path.relative(serverOutDir, artifact.path));
    if (relFileName.endsWith('.map')) continue;
    if (artifact.kind === 'entry-point' || artifact.kind === 'chunk') {
      const code = await artifact.text();
      output.push({
        type: 'chunk',
        fileName: relFileName,
        name: path.basename(relFileName, path.extname(relFileName)),
        isEntry: artifact.kind === 'entry-point',
        isDynamicEntry: artifact.kind === 'chunk',
        code,
        moduleIds: [],
      });
    }
  }
  return { output };
}
