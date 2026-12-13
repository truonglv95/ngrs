import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  applyWorkspacePostCss,
  hasWorkspacePostCss,
} from '@ngrs/compiler/shared/postcss.mjs';
import { toPosixPath } from '../../workspace.mjs';
import { resolvePolyfillImportSpecifier } from './bun-bundler.mjs';
import { loadDartSassFallback, loadViteAndPlugin } from './compiler-host.mjs';

const localRequire = createRequire(import.meta.url);
const {
  compileSass: nativeCompileSass,
  compileSassString: nativeCompileSassString,
  compileSassWithDeps,
  bundleGlobalStyle: nativeBundleGlobalStyle,
  diskCacheGet,
  diskCacheSet,
} = localRequire('@ngrs/compiler');

let cachedLightningCss;
function loadLightningCss() {
  if (cachedLightningCss !== undefined) {
    return cachedLightningCss;
  }
  try {
    const vitePkgPath = localRequire.resolve('vite/package.json');
    const viteReq = createRequire(vitePkgPath);
    cachedLightningCss = viteReq('lightningcss');
  } catch {
    cachedLightningCss = null;
  }
  return cachedLightningCss;
}

export function shortContentHash(content) {
  return createHash('sha256').update(content).digest('hex').slice(0, 8).toUpperCase();
}

function resolveCssImportSpecifier(specifier, originatingFile, appOptions) {
  const cleaned = specifier.replace(/^~/, '');
  const origDir = originatingFile ? path.dirname(originatingFile) : appOptions.projectRoot;
  const tryWithCssExt = (candidate) => {
    for (const p of [candidate, `${candidate}.css`]) {
      if (fs.existsSync(p) && fs.statSync(p).isFile()) {
        return p;
      }
    }
    return null;
  };

  if (specifier.startsWith('.') || path.isAbsolute(specifier)) {
    const direct = tryWithCssExt(path.resolve(origDir, specifier));
    if (direct) return direct;
  }

  const searchDirs = [
    origDir,
    ...(appOptions.stylePreprocessorOptions?.includePaths || []),
    appOptions.projectSourceRoot,
    appOptions.projectRoot,
    appOptions.workspaceRoot,
    process.cwd(),
  ].filter(Boolean);

  for (const dir of searchDirs) {
    const localHit = tryWithCssExt(path.resolve(dir, cleaned));
    if (localHit) return localHit;
  }

  for (const dir of [origDir, appOptions.projectRoot, appOptions.workspaceRoot, process.cwd()].filter(
    Boolean,
  )) {
    try {
      const req = createRequire(path.join(dir, 'package.json'));
      return req.resolve(cleaned);
    } catch {
      try {
        const req = createRequire(path.join(dir, 'package.json'));
        return req.resolve(`${cleaned}.css`);
      } catch {}
    }
  }
  return path.resolve(origDir, cleaned);
}

function rebaseRelativeCssUrls(cssText, fromDir, toDir) {
  if (fromDir === toDir) {
    return cssText;
  }
  return cssText.replace(
    /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)/gi,
    (full, dq, sq, bare) => {
      const rawUrl = (dq ?? sq ?? bare ?? '').trim();
      if (
        !rawUrl ||
        /^(?:data:|https?:|\/\/|#|blob:|chrome:)/i.test(rawUrl) ||
        rawUrl.startsWith('/')
      ) {
        return full;
      }
      const qIdx = rawUrl.search(/[?#]/);
      const cleanRel = qIdx === -1 ? rawUrl : rawUrl.slice(0, qIdx);
      const suffix = qIdx === -1 ? '' : rawUrl.slice(qIdx);
      const absAsset = path.resolve(fromDir, cleanRel);
      let rebased = toPosixPath(path.relative(toDir, absAsset));
      if (!rebased.startsWith('.')) {
        rebased = `./${rebased}`;
      }
      const quote = dq !== undefined ? '"' : sq !== undefined ? "'" : '"';
      return `url(${quote}${rebased}${suffix}${quote})`;
    },
  );
}

async function inlineCssImportsFallback(absFile, appOptions, rootEntryDir, loadedFiles, visited) {
  const realOrAbs = path.resolve(absFile);
  if (visited.has(realOrAbs) || !fs.existsSync(realOrAbs)) {
    return '';
  }
  visited.add(realOrAbs);
  loadedFiles?.add(realOrAbs);

  const rawCss = await readFile(realOrAbs, 'utf8');
  const currentDir = path.dirname(realOrAbs);
  const externalImports = [];
  const importRe =
    /@import\s+(?:url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)|"([^"]+)"|'([^']+)')([^;\n]*);?/gi;

  const chunks = [];
  let lastIndex = 0;
  let match;
  while ((match = importRe.exec(rawCss)) !== null) {
    chunks.push(rebaseRelativeCssUrls(rawCss.slice(lastIndex, match.index), currentDir, rootEntryDir));
    lastIndex = importRe.lastIndex;
    const spec = (match[1] ?? match[2] ?? match[3] ?? match[4] ?? match[5] ?? '').trim();
    const mediaTail = (match[6] ?? '').trim();
    if (!spec || /^(?:https?:|\/\/|data:)/i.test(spec)) {
      externalImports.push(match[0]);
      continue;
    }
    const resolvedImp = resolveCssImportSpecifier(spec, realOrAbs, appOptions);
    if (fs.existsSync(resolvedImp) && fs.statSync(resolvedImp).isFile()) {
      const inlined = await inlineCssImportsFallback(
        resolvedImp,
        appOptions,
        rootEntryDir,
        loadedFiles,
        visited,
      );
      chunks.push(mediaTail ? `@media ${mediaTail} {\n${inlined}\n}` : inlined);
    } else {
      externalImports.push(match[0]);
    }
  }
  chunks.push(rebaseRelativeCssUrls(rawCss.slice(lastIndex), currentDir, rootEntryDir));
  const prefix = externalImports.length > 0 ? `${externalImports.join('\n')}\n` : '';
  return prefix + chunks.join('\n');
}

async function bundlePlainCssFile(absFile, appOptions, loadedFiles) {
  loadedFiles?.add(absFile);
  const rawPreview = await readFile(absFile, 'utf8');
  if (!/@import\b/i.test(rawPreview)) {
    return rawPreview;
  }

  const lcss = loadLightningCss();
  if (lcss && typeof lcss.bundleAsync === 'function') {
    try {
      const bundled = await lcss.bundleAsync({
        filename: absFile,
        minify: Boolean(appOptions.optimization.styles.minify),
        resolver: {
          read(filePath) {
            loadedFiles?.add(filePath);
            return fs.readFileSync(filePath, 'utf8');
          },
          resolve(specifier, originatingFile) {
            if (/^(?:https?:|\/\/|data:)/i.test(specifier)) {
              return specifier;
            }
            return resolveCssImportSpecifier(specifier, originatingFile, appOptions);
          },
        },
      });
      return Buffer.from(bundled.code).toString('utf8');
    } catch {}
  }

  return inlineCssImportsFallback(
    absFile,
    appOptions,
    path.dirname(absFile),
    loadedFiles,
    new Set(),
  );
}

function filterSilencedSassWarnings(warnings, sassCustomOpts) {
  const silenced = Array.isArray(sassCustomOpts?.silenceDeprecations)
    ? new Set(sassCustomOpts.silenceDeprecations.map(String))
    : null;
  if (!silenced) return warnings;
  return warnings.filter((w) => {
    const noteText =
      w.relatedInformation?.[0]?.message || w.related_information?.[0]?.message || '';
    if (
      (silenced.has('global-builtin') || silenced.has('import')) &&
      noteText.includes('Global built-in functions are deprecated')
    ) {
      return false;
    }
    if (
      silenced.has('color-functions') &&
      noteText.includes('https://sass-lang.com/d/color-functions')
    ) {
      return false;
    }
    return true;
  });
}

export async function compileGlobalStyleBundle(
  bundle,
  appOptions,
  onStyleDiagnostics,
  styleContext = null,
) {
  const sassCustomOpts = appOptions.stylePreprocessorOptions?.sass;
  const hasJsSassCallbacks = Boolean(
    sassCustomOpts &&
      (sassCustomOpts.functions !== undefined || sassCustomOpts.importers !== undefined),
  );
  const loadedFiles = styleContext?.loadedFiles ?? null;
  const localLoadedFiles = loadedFiles ?? new Set();
  const entryDirs = styleContext?.entryDirs ?? null;
  const workspaceUsesPostCss = hasWorkspacePostCss(
    appOptions.projectRoot,
    appOptions.workspaceRoot,
  );
  let primaryAbsStyleFile = path.join(
    appOptions.projectRoot || appOptions.workspaceRoot,
    `${bundle.name}.css`,
  );

  if (!hasJsSassCallbacks && typeof nativeBundleGlobalStyle === 'function') {
    for (let i = 0; i < bundle.files.length; i++) {
      const rawFile = bundle.files[i];
      const absFile = resolvePolyfillImportSpecifier(
        rawFile,
        appOptions.workspaceRoot,
        appOptions.projectRoot,
      );
      if (!fs.existsSync(absFile)) {
        throw new Error(`Global stylesheet "${rawFile}" could not be found at "${absFile}".`);
      }
      if (i === 0) primaryAbsStyleFile = absFile;
      entryDirs?.push(path.dirname(absFile));
      localLoadedFiles.add(absFile);
    }
    const mergedIncludePaths = [...(appOptions.stylePreprocessorOptions?.includePaths || [])];
    for (const assetCfg of appOptions.assets || []) {
      if (assetCfg && typeof assetCfg.input === 'string' && !assetCfg.output) {
        const absInput = path.resolve(appOptions.workspaceRoot, assetCfg.input);
        if (!mergedIncludePaths.includes(absInput)) {
          mergedIncludePaths.push(absInput);
        }
      }
    }
    const assetMap = {};
    const resolvedAssets = styleContext?.resolvedAssets;
    if (Array.isArray(resolvedAssets)) {
      for (const item of resolvedAssets) {
        if (item?.destination && item?.source) {
          const cleanDest = toPosixPath(item.destination).replace(/^\/+/, '');
          if (cleanDest) {
            assetMap[cleanDest] = item.source;
          }
        }
      }
    }
    try {
      const nativeRes = nativeBundleGlobalStyle(bundle.files, {
        workspaceRoot: appOptions.workspaceRoot,
        projectRoot: appOptions.projectRoot,
        projectSourceRoot: appOptions.projectSourceRoot,
        includePaths: mergedIncludePaths,
        minify: workspaceUsesPostCss ? false : Boolean(appOptions.optimization?.styles?.minify),
        removeSpecialComments: Boolean(
          appOptions.optimization?.styles?.removeSpecialComments ?? true,
        ),
        assetMap,
      });
      if (Array.isArray(nativeRes.loadedFiles)) {
        for (const lf of nativeRes.loadedFiles) {
          localLoadedFiles.add(lf);
        }
      }
      if (Array.isArray(nativeRes.warnings) && nativeRes.warnings.length > 0) {
        const filteredWarnings = filterSilencedSassWarnings(nativeRes.warnings, sassCustomOpts);
        if (filteredWarnings.length > 0) {
          onStyleDiagnostics?.(filteredWarnings);
        }
      }
      let finalCss = nativeRes.css;
      if (workspaceUsesPostCss && finalCss.trim().length > 0) {
        finalCss = await applyWorkspacePostCss(finalCss, primaryAbsStyleFile, {
          projectRoot: appOptions.projectRoot,
          workspaceRoot: appOptions.workspaceRoot,
          loadedFiles: localLoadedFiles,
        });
      }
      if (appOptions.optimization?.styles?.minify && finalCss.trim().length > 0) {
        try {
          const lcss = loadLightningCss();
          if (lcss && typeof lcss.transform === 'function') {
            const out = lcss.transform({
              filename: `${bundle.name}.css`,
              code: Buffer.from(finalCss, 'utf8'),
              minify: true,
            });
            finalCss = Buffer.from(out.code).toString('utf8');
          } else if (workspaceUsesPostCss && typeof nativeCompileSassString === 'function') {
            finalCss = nativeCompileSassString(finalCss, null, true, false);
          }
        } catch {}
      }
      return finalCss;
    } catch (nativeBundleErr) {
      const sass = await loadDartSassFallback(appOptions.workspaceRoot);
      if (!sass) {
        throw nativeBundleErr;
      }
    }
  }

  const parts = [];
  let allInputsAlreadyMinified =
    bundle.files.length > 0 && Boolean(appOptions.optimization.styles.minify);
  for (const rawFile of bundle.files) {
    const absFile = resolvePolyfillImportSpecifier(
      rawFile,
      appOptions.workspaceRoot,
      appOptions.projectRoot,
    );
    if (!fs.existsSync(absFile)) {
      throw new Error(`Global stylesheet "${rawFile}" could not be found at "${absFile}".`);
    }
    entryDirs?.push(path.dirname(absFile));
    localLoadedFiles.add(absFile);
    const lower = absFile.toLowerCase();
    if (lower.endsWith('.scss') || lower.endsWith('.sass')) {
      const sassLoadPaths = [
        ...new Set(
          [
            path.dirname(absFile),
            ...(appOptions.stylePreprocessorOptions.includePaths || []),
            appOptions.projectSourceRoot,
            appOptions.projectRoot ? path.join(appOptions.projectRoot, 'src') : null,
            appOptions.projectRoot,
            appOptions.workspaceRoot,
            appOptions.projectRoot ? path.join(appOptions.projectRoot, 'node_modules') : null,
            path.join(appOptions.workspaceRoot, 'node_modules'),
          ].filter(Boolean),
        ),
      ];
      let compiledCss = null;
      let nativeError = null;
      if (
        !hasJsSassCallbacks &&
        (typeof compileSassWithDeps === 'function' || typeof nativeCompileSass === 'function')
      ) {
        try {
          if (typeof compileSassWithDeps === 'function') {
            const minifyFlag = Boolean(appOptions.optimization.styles.minify);
            const globalSassCacheKey = appOptions.workspaceRoot
              ? createHash('sha256')
                  .update(
                    JSON.stringify([
                      absFile,
                      sassLoadPaths,
                      minifyFlag,
                      sassCustomOpts?.silenceDeprecations || null,
                    ]),
                  )
                  .digest('hex')
                  .slice(0, 32)
              : null;
            let cacheHit = false;
            if (globalSassCacheKey && typeof diskCacheGet === 'function') {
              try {
                const rawCached = diskCacheGet(
                  appOptions.workspaceRoot,
                  'global-sass',
                  globalSassCacheKey,
                );
                if (typeof rawCached === 'string') {
                  const cached = JSON.parse(rawCached);
                  if (
                    cached &&
                    typeof cached.css === 'string' &&
                    Array.isArray(cached.deps) &&
                    cached.deps.length > 0 &&
                    cached.deps.every(([depPath, savedMtime, savedSize]) => {
                      try {
                        const st = fs.statSync(depPath);
                        return st.mtimeMs === savedMtime && st.size === savedSize;
                      } catch {
                        return false;
                      }
                    })
                  ) {
                    compiledCss = cached.css;
                    for (const [depPath] of cached.deps) {
                      localLoadedFiles.add(depPath);
                    }
                    cacheHit = true;
                  }
                }
              } catch {}
            }
            if (!cacheHit) {
              const nativeRes = compileSassWithDeps(absFile, sassLoadPaths, minifyFlag);
              compiledCss = nativeRes.css;
              const depPaths = new Set([absFile]);
              if (Array.isArray(nativeRes.loadedFiles)) {
                for (const lf of nativeRes.loadedFiles) {
                  localLoadedFiles.add(lf);
                  depPaths.add(lf);
                }
              }
              let hasVisibleWarnings = false;
              if (Array.isArray(nativeRes.warnings) && nativeRes.warnings.length > 0) {
                const filteredWarnings = filterSilencedSassWarnings(
                  nativeRes.warnings,
                  sassCustomOpts,
                );
                if (filteredWarnings.length > 0) {
                  hasVisibleWarnings = true;
                  onStyleDiagnostics?.(filteredWarnings);
                }
              }
              if (
                !hasVisibleWarnings &&
                globalSassCacheKey &&
                appOptions.workspaceRoot &&
                typeof diskCacheSet === 'function'
              ) {
                try {
                  const deps = [];
                  for (const dp of depPaths) {
                    const st = fs.statSync(dp);
                    deps.push([dp, st.mtimeMs, st.size]);
                  }
                  diskCacheSet(
                    appOptions.workspaceRoot,
                    'global-sass',
                    globalSassCacheKey,
                    JSON.stringify({ css: compiledCss, deps }),
                  );
                } catch {}
              }
            }
          } else {
            compiledCss = nativeCompileSass(
              absFile,
              sassLoadPaths,
              Boolean(appOptions.optimization.styles.minify),
            );
          }
        } catch (err) {
          nativeError = err;
          compiledCss = null;
        }
      }
      if (compiledCss === null) {
        const sass = await loadDartSassFallback(appOptions.workspaceRoot);
        if (!sass) {
          if (nativeError) throw nativeError;
          if (hasJsSassCallbacks) {
            throw new Error(
              `Custom JavaScript Sass functions/importers for "${absFile}" require installing the "sass" package (e.g. npm i -D sass).`,
            );
          }
          throw new Error(
            `Global stylesheet "${absFile}" uses Sass/SCSS, and native compilation is unavailable.`,
          );
        }
        const jsSassWarnings = [];
        const userLogger = sassCustomOpts?.logger;
        const pkgImporters =
          typeof sass.NodePackageImporter === 'function'
            ? [new sass.NodePackageImporter(appOptions.workspaceRoot)]
            : [];
        const compiled = sass.compile(absFile, {
          loadPaths: sassLoadPaths,
          syntax: lower.endsWith('.sass') ? 'indented' : 'scss',
          style: appOptions.optimization.styles.minify ? 'compressed' : 'expanded',
          quietDeps: true,
          ...(sassCustomOpts || {}),
          importers: [...(sassCustomOpts?.importers || []), ...pkgImporters],
          logger: {
            ...(userLogger || {}),
            warn(text, warnOpts) {
              userLogger?.warn?.(text, warnOpts);
              const span = warnOpts?.span;
              let warnFile;
              if (span?.url && span.url.protocol === 'file:') {
                try {
                  warnFile = toPosixPath(fileURLToPath(span.url));
                } catch {
                  warnFile = undefined;
                }
              }
              const notes = [];
              if (warnOpts?.deprecation) {
                notes.push({ message: String(text || '').trimEnd() });
              } else if (warnOpts?.stack && !span) {
                notes.push({ message: String(warnOpts.stack).trimEnd() });
              }
              jsSassWarnings.push({
                code: 0,
                category: 'warning',
                message: warnOpts?.deprecation ? 'Deprecation' : String(text || '').trimEnd(),
                file: warnFile || toPosixPath(absFile),
                length: 1,
                line: span?.start ? span.start.line + 1 : undefined,
                column: span?.start ? span.start.column + 1 : undefined,
                character: span?.start ? span.start.column : undefined,
                lineText:
                  typeof span?.context === 'string'
                    ? span.context.replace(/\r?\n$/, '')
                    : undefined,
                source: 'sass',
                plugin: 'angular-sass',
                relatedInformation: notes.length > 0 ? notes : undefined,
              });
            },
          },
        });
        if (jsSassWarnings.length > 0) {
          onStyleDiagnostics?.(jsSassWarnings);
        }
        if (Array.isArray(compiled.loadedUrls)) {
          for (const u of compiled.loadedUrls) {
            if (u && u.protocol === 'file:') {
              try {
                localLoadedFiles.add(fileURLToPath(u));
              } catch {}
            }
          }
        }
        compiledCss = compiled.css;
      }
      if (/@import\b/i.test(compiledCss)) {
        const importRe =
          /@import\s+(?:url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)|"([^"]+)"|'([^']+)')([^;\n]*);?/gi;
        let lastIdx = 0;
        let m;
        const segs = [];
        const extImps = [];
        const baseDir = path.dirname(absFile);
        const originCandidates = [absFile, ...localLoadedFiles];
        while ((m = importRe.exec(compiledCss)) !== null) {
          segs.push(compiledCss.slice(lastIdx, m.index));
          lastIdx = importRe.lastIndex;
          const spec = (m[1] ?? m[2] ?? m[3] ?? m[4] ?? m[5] ?? '').trim();
          const mediaTail = (m[6] ?? '').trim();
          if (!spec || /^(?:https?:|\/\/|data:)/i.test(spec)) {
            extImps.push(m[0]);
            continue;
          }
          let resolvedImp = '';
          for (const originFile of originCandidates) {
            const cand = resolveCssImportSpecifier(spec, originFile, appOptions);
            if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
              resolvedImp = cand;
              break;
            }
          }
          if (resolvedImp) {
            const inlined = await inlineCssImportsFallback(
              resolvedImp,
              appOptions,
              baseDir,
              localLoadedFiles,
              new Set(),
            );
            segs.push(mediaTail ? `@media ${mediaTail} {\n${inlined}\n}` : inlined);
          } else {
            extImps.push(m[0]);
          }
        }
        segs.push(compiledCss.slice(lastIdx));
        compiledCss = (extImps.length > 0 ? `${extImps.join('\n')}\n` : '') + segs.join('\n');
      }
      parts.push(compiledCss);
    } else {
      allInputsAlreadyMinified = false;
      parts.push(await bundlePlainCssFile(absFile, appOptions, localLoadedFiles));
    }
  }

  let css = parts.join('\n');
  if (workspaceUsesPostCss && css.trim().length > 0) {
    css = await applyWorkspacePostCss(css, primaryAbsStyleFile, {
      projectRoot: appOptions.projectRoot,
      workspaceRoot: appOptions.workspaceRoot,
      loadedFiles: localLoadedFiles,
    });
    allInputsAlreadyMinified = false;
  }
  if (appOptions.optimization.styles.minify && !allInputsAlreadyMinified && css.trim().length > 0) {
    try {
      const lcss = loadLightningCss();
      if (lcss && typeof lcss.transform === 'function') {
        const out = lcss.transform({
          filename: `${bundle.name}.css`,
          code: Buffer.from(css, 'utf8'),
          minify: true,
        });
        css = Buffer.from(out.code).toString('utf8');
      } else if (typeof nativeCompileSassString === 'function') {
        css = nativeCompileSassString(css, null, true, false);
      } else {
        const { vite, isRolldownVite } = await loadViteAndPlugin();
        if (isRolldownVite) {
          const sass = await loadDartSassFallback(appOptions.workspaceRoot);
          if (sass) {
            css = sass.compileString(css, { style: 'compressed' }).css;
          }
        } else if (typeof vite.transformWithEsbuild === 'function') {
          const minified = await vite.transformWithEsbuild(css, `${bundle.name}.css`, {
            loader: 'css',
            minify: true,
            legalComments: appOptions.optimization.styles.removeSpecialComments ? 'none' : 'inline',
          });
          css = minified.code;
        }
      }
    } catch {}
  }
  return css;
}

export async function compileGlobalScriptBundle(bundle, appOptions) {
  const parts = [];
  for (const rawFile of bundle.files) {
    const absFile = resolvePolyfillImportSpecifier(
      rawFile,
      appOptions.workspaceRoot,
      appOptions.projectRoot,
    );
    if (!fs.existsSync(absFile)) {
      throw new Error(`Global script "${rawFile}" could not be found at "${absFile}".`);
    }
    parts.push(await readFile(absFile, 'utf8'));
  }

  let js = parts.join('\n;\n');
  if (appOptions.optimization.scripts && js.trim().length > 0) {
    const { vite } = await loadViteAndPlugin();
    if ('minify' in vite && typeof vite.minify === 'function') {
      const minified = await vite.minify(`${bundle.name}.js`, js, { sourcemap: false });
      js = minified.code;
    } else if (typeof vite.transformWithEsbuild === 'function') {
      const minified = await vite.transformWithEsbuild(js, `${bundle.name}.js`, {
        loader: 'js',
        minify: true,
      });
      js = minified.code;
    }
  }
  return js;
}

export async function rewriteAndCollectCssMediaAssets({
  css,
  targetCssFileName,
  candidateDirs,
  appOptions,
  mediaSubdir,
  hashMedia,
  emittedMediaMap,
}) {
  if (!css || !css.includes('url(')) {
    return css;
  }
  const searchDirs = [
    ...candidateDirs,
    ...(appOptions.stylePreprocessorOptions?.includePaths || []),
    appOptions.projectSourceRoot,
    appOptions.projectRoot,
    appOptions.workspaceRoot,
  ].filter(Boolean);

  const urlRe = /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)"'\s]+))\s*\)/gi;
  const matches = [...css.matchAll(urlRe)];
  if (matches.length === 0) {
    return css;
  }

  let out = '';
  let lastIndex = 0;
  const cssDirPosix = path.posix.dirname(toPosixPath(targetCssFileName));

  for (const match of matches) {
    const start = match.index ?? 0;
    out += css.slice(lastIndex, start);
    lastIndex = start + match[0].length;

    const dq = match[1];
    const sq = match[2];
    const bare = match[3];
    const rawUrl = (dq ?? sq ?? bare ?? '').trim();
    if (
      !rawUrl ||
      /^(?:data:|https?:|\/\/|#|blob:|chrome:)/i.test(rawUrl) ||
      rawUrl.startsWith('/')
    ) {
      out += match[0];
      continue;
    }

    const qIdx = rawUrl.search(/[?#]/);
    const cleanRel = qIdx === -1 ? rawUrl : rawUrl.slice(0, qIdx);
    const suffix = qIdx === -1 ? '' : rawUrl.slice(qIdx);

    let resolvedSource = null;
    for (const baseDir of searchDirs) {
      const cand = path.resolve(baseDir, cleanRel);
      if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        resolvedSource = cand;
        break;
      }
    }

    if (!resolvedSource) {
      out += match[0];
      continue;
    }

    let mediaRecord = emittedMediaMap.get(resolvedSource);
    if (!mediaRecord) {
      const buf = await readFile(resolvedSource);
      const ext = path.extname(resolvedSource);
      const stem = path.basename(resolvedSource, ext);
      const destBase = hashMedia ? `${stem}-${shortContentHash(buf)}${ext}` : `${stem}${ext}`;
      const destRelPosix = toPosixPath(
        mediaSubdir ? path.posix.join(toPosixPath(mediaSubdir), destBase) : destBase,
      );
      mediaRecord = {
        source: resolvedSource,
        destRelPosix,
        bytes: buf,
        size: buf.byteLength,
      };
      emittedMediaMap.set(resolvedSource, mediaRecord);
    }

    let relHref = path.posix.relative(cssDirPosix, mediaRecord.destRelPosix);
    if (!relHref.startsWith('.')) {
      relHref = `./${relHref}`;
    }
    const quote = dq !== undefined ? '"' : sq !== undefined ? "'" : '';
    out += `url(${quote}${relHref}${suffix}${quote})`;
  }

  out += css.slice(lastIndex);
  return out;
}
