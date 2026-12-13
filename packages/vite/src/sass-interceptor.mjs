import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');
const { compileSassWithDeps, compileSassSourceWithDeps } = napi;

export const realpathNative =
  typeof fs.realpathSync.native === 'function' ? fs.realpathSync.native : fs.realpathSync;

export const SASS_FILE_RE = /\.(?:scss|sass)$/i;
const VITE_SASS_LANG_RE = /\.(scss|sass)(?:$|\?)/i;
const VITE_CSS_MODULE_SASS_RE = /\.module\.(?:scss|sass)(?:$|\?)/i;
const VITE_CSS_SKIP_QUERY_RE = /(?:^|[?&])(?:raw|url|worker|sharedworker|commonjs-proxy)(?:&|=|$)/;
const NGRS_SASS_WRAPPED = Symbol.for('ngrs:vite-css-sass-wrapped');

export function toPosixPath(p) {
  return p.replace(/\\/g, '/');
}

export function stripQueryAndHash(id) {
  const qIdx = id.indexOf('?');
  const withoutQuery = qIdx === -1 ? id : id.slice(0, qIdx);
  const hIdx = withoutQuery.indexOf('#');
  return hIdx === -1 ? withoutQuery : withoutQuery.slice(0, hIdx);
}

export function getQueryString(id) {
  const qIdx = id.indexOf('?');
  return qIdx === -1 ? '' : id.slice(qIdx + 1);
}

let cachedSassModule;
async function loadSassPreprocessor(fromRoot) {
  if (cachedSassModule !== undefined) {
    return cachedSassModule;
  }
  const candidates = [
    () => {
      const rootReq = createRequire(path.join(fromRoot, 'package.json'));
      return Promise.resolve(rootReq('sass-embedded'));
    },
    () => {
      const rootReq = createRequire(path.join(fromRoot, 'package.json'));
      return Promise.resolve(rootReq('sass'));
    },
    () => import('sass-embedded'),
    () => import('sass'),
  ];
  for (const loader of candidates) {
    try {
      const mod = await loader();
      cachedSassModule = typeof mod?.compile === 'function' ? mod : (mod?.default ?? mod);
      return cachedSassModule;
    } catch {
      // Try next candidate
    }
  }
  cachedSassModule = null;
  return null;
}

function toCssLangId(id) {
  return id.replace(/\.(?:scss|sass)(?=$|\?)/i, '.css');
}

function normalizeNativeSassError(err, fallbackFile) {
  const rawMsg = err instanceof Error ? err.message : String(err);
  const cleaned = rawMsg.replace(/^Error:\s*/i, '');
  const wrapped = new Error(`[sass] ${cleaned}`);
  const lines = rawMsg.trim().split(/\r?\n/);
  const lastLine = lines[lines.length - 1] || '';
  const locMatch = /^(?:\.\/+)?(.+):(\d+):(\d+)\s*$/.exec(lastLine);
  if (locMatch) {
    let errFile = locMatch[1];
    if (!path.isAbsolute(errFile) && fallbackFile) {
      errFile = path.resolve(path.dirname(fallbackFile), errFile);
    }
    const line = Number.parseInt(locMatch[2], 10);
    const column = Number.parseInt(locMatch[3], 10);
    wrapped.id = errFile;
    wrapped.loc = { file: errFile, line, column };
    wrapped.frame = cleaned;
  } else if (fallbackFile) {
    wrapped.id = fallbackFile;
  }
  return wrapped;
}

function wrapVitePluginTransform(plugin, wrapFn) {
  if (!plugin || plugin[NGRS_SASS_WRAPPED]) {
    return;
  }
  if (typeof plugin.transform === 'function') {
    plugin.transform = wrapFn(plugin.transform);
    plugin[NGRS_SASS_WRAPPED] = true;
  } else if (
    plugin.transform &&
    typeof plugin.transform === 'object' &&
    typeof plugin.transform.handler === 'function'
  ) {
    plugin.transform = {
      ...plugin.transform,
      handler: wrapFn(plugin.transform.handler),
    };
    plugin[NGRS_SASS_WRAPPED] = true;
  }
}

export function installNativeViteSassInterceptor(config, getContextOptions) {
  if (!Array.isArray(config?.plugins)) {
    return;
  }
  const cssPlugin = config.plugins.find((p) => p && p.name === 'vite:css');
  if (!cssPlugin || cssPlugin[NGRS_SASS_WRAPPED]) {
    return;
  }
  const cssPostPlugin = config.plugins.find((p) => p && p.name === 'vite:css-post');
  const nativeCssModuleIds = new Set();

  wrapVitePluginTransform(cssPlugin, (origCssTransform) => {
    return async function ngrsViteCssTransform(raw, id, ...rest) {
      const sassMatch = typeof id === 'string' ? VITE_SASS_LANG_RE.exec(id) : null;
      if (!sassMatch) {
        return origCssTransform.call(this, raw, id, ...rest);
      }
      const query = getQueryString(id);
      if (query && VITE_CSS_SKIP_QUERY_RE.test(query)) {
        return origCssTransform.call(this, raw, id, ...rest);
      }

      const lang = sassMatch[1].toLowerCase();
      const { workspaceRoot, includePaths, ngSassOptions } = getContextOptions();
      const viteLangOpts = config.css?.preprocessorOptions?.[lang];
      const hasCustomJsSass = Boolean(
        ngSassOptions?.functions !== undefined ||
          ngSassOptions?.importers !== undefined ||
          viteLangOpts?.functions !== undefined ||
          viteLangOpts?.importer !== undefined ||
          (Array.isArray(viteLangOpts?.importers)
            ? viteLangOpts.importers.length > 0
            : viteLangOpts?.importers !== undefined),
      );

      const canCompileNatively =
        !hasCustomJsSass &&
        (typeof compileSassSourceWithDeps === 'function' ||
          typeof compileSassWithDeps === 'function');
      if (!canCompileNatively) {
        return origCssTransform.call(this, raw, id, ...rest);
      }

      const cleanFilename = stripQueryAndHash(id);
      let sourceToCompile = raw;
      const additionalData = viteLangOpts?.additionalData;
      if (additionalData) {
        if (typeof additionalData === 'function') {
          const updated = await additionalData(raw, cleanFilename);
          sourceToCompile =
            typeof updated === 'string' ? updated : (updated?.content ?? raw);
        } else if (typeof additionalData === 'string') {
          sourceToCompile =
            lang === 'sass' ? `${additionalData}\n${raw}` : `${additionalData}${raw}`;
        }
      }

      const mergedLoadPaths = [...includePaths];
      const extraVitePaths = [
        ...(Array.isArray(viteLangOpts?.loadPaths) ? viteLangOpts.loadPaths : []),
        ...(Array.isArray(viteLangOpts?.includePaths) ? viteLangOpts.includePaths : []),
      ];
      for (const p of extraVitePaths) {
        if (typeof p === 'string' && p.length > 0) {
          const absP = path.resolve(workspaceRoot, p);
          if (!mergedLoadPaths.includes(absP)) {
            mergedLoadPaths.push(absP);
          }
        }
      }
      if (!mergedLoadPaths.includes(workspaceRoot)) {
        mergedLoadPaths.push(workspaceRoot);
      }

      let compiled;
      try {
        compiled =
          typeof compileSassSourceWithDeps === 'function'
            ? compileSassSourceWithDeps(
                sourceToCompile,
                cleanFilename,
                mergedLoadPaths,
                false,
                lang === 'sass',
              )
            : compileSassWithDeps(cleanFilename, mergedLoadPaths, false);
      } catch (nativeErr) {
        const jsSass = await loadSassPreprocessor(workspaceRoot);
        if (jsSass) {
          return origCssTransform.call(this, raw, id, ...rest);
        }
        throw normalizeNativeSassError(nativeErr, cleanFilename);
      }

      const normSelf = toPosixPath(cleanFilename);
      let canonSelf = normSelf;
      try {
        canonSelf = toPosixPath(realpathNative(cleanFilename));
      } catch {
        // Ignore virtual or non-existent entry paths
      }
      if (typeof this?.addWatchFile === 'function') {
        for (const dep of compiled.loadedFiles || []) {
          const normDep = toPosixPath(dep);
          if (normDep !== normSelf && normDep !== canonSelf) {
            this.addWatchFile(dep);
          }
        }
      }

      const cssLangId = toCssLangId(id);
      if (VITE_CSS_MODULE_SASS_RE.test(id)) {
        nativeCssModuleIds.add(id);
      }
      return origCssTransform.call(this, compiled.css, cssLangId, ...rest);
    };
  });

  if (cssPostPlugin) {
    wrapVitePluginTransform(cssPostPlugin, (origPostTransform) => {
      return async function ngrsViteCssPostTransform(css, id, ...rest) {
        if (!nativeCssModuleIds.has(id)) {
          return origPostTransform.call(this, css, id, ...rest);
        }
        const cssLangId = toCssLangId(id);
        if (config.command === 'serve') {
          const res = await origPostTransform.call(this, css, cssLangId, ...rest);
          if (res && typeof res === 'object' && typeof res.code === 'string') {
            return {
              ...res,
              code: res.code.replace(JSON.stringify(cssLangId), JSON.stringify(id)),
            };
          }
          return res;
        }
        const res = await origPostTransform.call(this, css, cssLangId, ...rest);
        if (!/[?&]inline\b/.test(id)) {
          await origPostTransform.call(this, css, id, ...rest);
        }
        return res;
      };
    });
  }
}

export async function compileSassResource(filePath, includePaths, sassOptions, workspaceRoot) {
  const hasJsSassCallbacks =
    sassOptions &&
    (sassOptions.functions !== undefined || sassOptions.importers !== undefined);

  let nativeError = null;
  if (!hasJsSassCallbacks && typeof compileSassWithDeps === 'function') {
    try {
      const nativeRes = compileSassWithDeps(filePath, includePaths, false);
      return {
        css: nativeRes.css,
        loadedFiles: (nativeRes.loadedFiles || []).map((p) => toPosixPath(p)),
        warnings: nativeRes.warnings || [],
      };
    } catch (err) {
      nativeError = err;
    }
  }

  const sass = await loadSassPreprocessor(workspaceRoot);
  if (!sass) {
    if (nativeError) {
      throw nativeError;
    }
    if (hasJsSassCallbacks) {
      throw new Error(
        `Custom JavaScript Sass functions/importers for "${filePath}" require installing the "sass" package (e.g. npm i -D sass).`,
      );
    }
    throw new Error(
      `Component stylesheet "${filePath}" uses Sass/SCSS, and native compilation is unavailable.`,
    );
  }
  const isIndented = filePath.toLowerCase().endsWith('.sass');
  const jsSassWarnings = [];
  const userLogger = sassOptions?.logger;
  const result = sass.compile(filePath, {
    loadPaths: includePaths,
    syntax: isIndented ? 'indented' : 'scss',
    style: 'expanded',
    quietDeps: true,
    ...(sassOptions || {}),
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
          file: warnFile || toPosixPath(filePath),
          length: 1,
          line: span?.start ? span.start.line + 1 : undefined,
          column: span?.start ? span.start.column + 1 : undefined,
          character: span?.start ? span.start.column : undefined,
          lineText: typeof span?.context === 'string' ? span.context.replace(/\r?\n$/, '') : undefined,
          source: 'sass',
          plugin: 'angular-sass',
          relatedInformation: notes.length > 0 ? notes : undefined,
        });
      },
    },
  });

  const loadedFiles = [];
  if (Array.isArray(result.loadedUrls)) {
    for (const u of result.loadedUrls) {
      if (u && u.protocol === 'file:') {
        try {
          loadedFiles.push(toPosixPath(fileURLToPath(u)));
        } catch {
          // Ignore non-file URLs
        }
      }
    }
  }

  return {
    css: result.css,
    loadedFiles,
    warnings: jsSassWarnings,
  };
}
