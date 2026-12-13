import { createRequire } from 'node:module';
import path from 'node:path';
import * as viteNamespace from 'vite';
import { discoverLocalLinkedPackages, isInsideRealDirPrefixes } from './bundler-tsconfig.mjs';
import { formatDiagnostics } from './diagnostics.mjs';
import { stripQueryAndHash, toPosixPath } from './sass-interceptor.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');
const {
  needsLinking,
  linkFile,
  linkFileAsync,
  linkFilesAsync,
  linkFileCached,
  linkFileCachedAsync,
  linkFilesCachedAsync,
  detectWorkspaceCssVarNamespacing,
  version: getCompilerVersion,
} = napi;

const COMPILER_CACHE_VERSION =
  typeof getCompilerVersion === 'function' ? getCompilerVersion() : '0.3.31';
const LINKER_CACHE_FORMAT_VERSION = 'ngrs-ivy-v1';
const JS_MODULE_RE = /\.[cm]?js$/;

export const isRolldownVite =
  'rolldownVersion' in viteNamespace && Boolean(viteNamespace.rolldownVersion);

/**
 * Coalesces concurrent `transform()` calls arriving within the same JS microtask tick into a single
 * multi-core Rayon `linkFilesCachedAsync` / `linkFilesAsync` batch backed by `.angular/cache/ngrs-cache.bin`.
 */
const pendingLinkerBatches = new Map();

function enqueueLinkerRayon(cacheDir, filePath, source, opts) {
  const optsKey = `${cacheDir}|${opts?.sourceMapping ? 1 : 0}:${opts?.linkerJitMode ? 1 : 0}:${opts?.unknownDeclarationVersionHandling ?? ''}:${opts?.optimizeForBundling ? 1 : 0}:${opts?.enableCssVarNamespacing === undefined ? '' : opts.enableCssVarNamespacing ? 1 : 0}`;
  let batch = pendingLinkerBatches.get(optsKey);
  if (!batch) {
    batch = { cacheDir, opts, items: [] };
    pendingLinkerBatches.set(optsKey, batch);
    queueMicrotask(() => {
      pendingLinkerBatches.delete(optsKey);
      const items = batch.items;
      if (items.length === 1) {
        const single = items[0];
        const p =
          batch.cacheDir && typeof linkFileCachedAsync === 'function'
            ? linkFileCachedAsync(batch.cacheDir, single.path, single.content, batch.opts)
            : typeof linkFileAsync === 'function'
              ? linkFileAsync(single.path, single.content, batch.opts)
              : Promise.resolve(linkFile(single.path, single.content, batch.opts));
        p.then(single.resolve, single.reject);
        return;
      }
      const batchInputs = items.map((it) => ({ path: it.path, content: it.content }));
      const batchPromise =
        batch.cacheDir && typeof linkFilesCachedAsync === 'function'
          ? linkFilesCachedAsync(batch.cacheDir, batchInputs, batch.opts)
          : linkFilesAsync(
              items.map((it) => ({ path: it.path, content: it.content ?? '' })),
              batch.opts,
            );
      batchPromise.then(
        (results) => {
          for (let i = 0; i < items.length; i++) {
            items[i].resolve(results[i]);
          }
        },
        (err) => {
          for (const it of items) {
            it.reject(err);
          }
        },
      );
    });
  }
  return new Promise((resolve, reject) => {
    batch.items.push({ path: filePath, content: source, resolve, reject });
  });
}

function parseOptionalSourceMap(sourceMapping, rawMap) {
  if (!sourceMapping || !rawMap) {
    return null;
  }
  try {
    return JSON.parse(rawMap);
  } catch {
    return null;
  }
}

/**
 * Creates a native Rolldown plugin for Vite 8+ `optimizeDeps.rolldownOptions.plugins` powered by
 * Rust `@ngrs/compiler` (`linkFileCached` / `linkFilesCachedAsync`).
 *
 * @param {import('./index.js').AngularLinkerOptions} [options]
 */
export function createRolldownLinkerPlugin(options = {}) {
  const sourceMapping = options.sourceMapping ?? false;
  const linkerJitMode = options.linkerJitMode ?? false;
  const unknownDeclarationVersionHandling =
    options.unknownDeclarationVersionHandling ?? 'ignore';
  const enableCssVarNamespacing = options.enableCssVarNamespacing;
  const cacheDir = options.cacheDir ?? '';
  const useAsyncRayon = Boolean(options.async);
  const linkedJsRealDirs = Array.isArray(options.linkedJsRealDirs) ? options.linkedJsRealDirs : [];

  const linkOpts = {
    sourceMapping,
    linkerJitMode,
    unknownDeclarationVersionHandling,
    optimizeForBundling: false,
    ...(enableCssVarNamespacing !== undefined ? { enableCssVarNamespacing } : {}),
  };

  if (!useAsyncRayon) {
    return {
      name: 'ngrs:rolldown-ivy-linker',
      version: `${LINKER_CACHE_FORMAT_VERSION}:${enableCssVarNamespacing ? 1 : 0}`,
      transform(code, id) {
        if (!id || id.startsWith('\0')) {
          return null;
        }
        const cleanId = stripQueryAndHash(id);
        const normalizedPath = toPosixPath(cleanId);
        if (!JS_MODULE_RE.test(normalizedPath)) {
          return null;
        }
        if (!needsLinking(cleanId, code) && !code.includes('\\u0275')) {
          return null;
        }
        const isNodeModules =
          normalizedPath.includes('/node_modules/') ||
          isInsideRealDirPrefixes(normalizedPath, linkedJsRealDirs);
        const linked =
          isNodeModules && cacheDir
            ? linkFileCached(cacheDir, cleanId, code, linkOpts)
            : linkFile(cleanId, code, linkOpts);
        if (!linked.linked) {
          return null;
        }
        return {
          code: linked.code,
          map: parseOptionalSourceMap(sourceMapping, linked.sourceMap),
        };
      },
    };
  }

  return {
    name: 'ngrs:rolldown-ivy-linker',
    version: `${LINKER_CACHE_FORMAT_VERSION}:${enableCssVarNamespacing ? 1 : 0}`,
    transform: {
      filter: {
        id: /\.[cm]?js(?:$|\?)/,
        code: /(?:ngDeclare|\\u0275)/,
      },
      async handler(code, id) {
        if (!id || id.startsWith('\0')) {
          return null;
        }
        const cleanId = stripQueryAndHash(id);
        const normalizedPath = toPosixPath(cleanId);
        if (!JS_MODULE_RE.test(normalizedPath)) {
          return null;
        }
        if (!needsLinking(cleanId, code) && !code.includes('\\u0275')) {
          return null;
        }
        const isNodeModules =
          normalizedPath.includes('/node_modules/') ||
          isInsideRealDirPrefixes(normalizedPath, linkedJsRealDirs);
        const linked = await enqueueLinkerRayon(
          isNodeModules ? cacheDir : '',
          cleanId,
          code,
          linkOpts,
        );
        if (!linked.linked) {
          return null;
        }
        return {
          code: linked.code,
          map: parseOptionalSourceMap(sourceMapping, linked.sourceMap),
        };
      },
    },
  };
}

/**
 * Creates a legacy esbuild plugin for Vite 6/7 `optimizeDeps.esbuildOptions.plugins` fallback.
 *
 * @param {import('./index.js').AngularLinkerOptions} [options]
 */
export function createEsbuildLinkerPlugin(options = {}) {
  const sourceMapping = options.sourceMapping ?? false;
  const linkerJitMode = options.linkerJitMode ?? false;
  const unknownDeclarationVersionHandling =
    options.unknownDeclarationVersionHandling ?? 'ignore';
  const enableCssVarNamespacing = options.enableCssVarNamespacing;
  const cacheDir = options.cacheDir ?? '';
  const linkOpts = {
    sourceMapping,
    linkerJitMode,
    unknownDeclarationVersionHandling,
    optimizeForBundling: false,
    ...(enableCssVarNamespacing !== undefined ? { enableCssVarNamespacing } : {}),
  };

  return {
    name: 'ngrs-esbuild-ivy-linker',
    version: `${COMPILER_CACHE_VERSION}:${enableCssVarNamespacing ? 1 : 0}`,
    setup(build) {
      build.onLoad({ filter: /\.[cm]?js$/ }, async (args) => {
        const normalizedPath = toPosixPath(args.path);
        if (!normalizedPath.includes('/node_modules/')) {
          return undefined;
        }
        const linked = await linkFileCachedAsync(cacheDir, args.path, null, linkOpts);
        if (!linked.linked) {
          return undefined;
        }
        let contents = linked.code;
        if (sourceMapping && linked.sourceMap) {
          const b64 = Buffer.from(linked.sourceMap, 'utf8').toString('base64');
          contents += `\n//# sourceMappingURL=data:application/json;base64,${b64}\n`;
        }
        return {
          contents,
          loader: 'js',
        };
      });
    },
  };
}

/**
 * Plugin 2: `ngrs:ivy-linker`
 *
 * 100% native Rust Angular Ivy Linker (`@ngrs/compiler`) backed by `.angular/cache/ngrs-cache.bin`.
 *
 * @param {import('./index.js').AngularVitePluginOptions} [options]
 * @returns {import('vite').Plugin}
 */
export function angularLinkerPlugin(options = {}) {
  let resolvedConfig;
  let sourceMapping = true;
  let linkerCacheDir = '';
  let enableCssVarNamespacing = options.enableCssVarNamespacing ?? false;
  let linkedJsRealDirs = [];
  const linkerJitMode = options.linkerJitMode ?? options.jit ?? Boolean(options.test);
  const unknownDeclarationVersionHandling =
    options.unknownDeclarationVersionHandling ?? 'error';

  return {
    name: 'ngrs:ivy-linker',
    enforce: 'pre',

    config(userConfig, env) {
      const configRoot = path.resolve(options.workspaceRoot || userConfig.root || process.cwd());
      const linkedPkgs = discoverLocalLinkedPackages([configRoot, process.cwd()]);
      linkedJsRealDirs = linkedPkgs.jsRealDirs;
      const existingExclude = new Set(
        Array.isArray(userConfig.optimizeDeps?.exclude) ? userConfig.optimizeDeps.exclude : [],
      );
      const autoLinkedIncludes =
        options.test || userConfig.optimizeDeps?.noDiscovery
          ? []
          : linkedPkgs.jsPackageNames.filter((name) => !existingExclude.has(name));
      const prebundleCacheDir =
        options.linkerCache === false
          ? ''
          : path.join(configRoot, '.angular', 'cache', 'ngrs-linker');
      const resolvedPrebundleNs =
        options.enableCssVarNamespacing ?? detectWorkspaceCssVarNamespacing(configRoot);
      const prebundleSourceMap =
        options.vendorSourceMap ??
        (env.command === 'serve' ? false : (options.sourceMap ?? Boolean(userConfig.build?.sourcemap)));
      const hasPluginMeta =
        Boolean(this?.meta) &&
        ('rolldownVersion' in this.meta || 'rollupVersion' in this.meta || 'viteVersion' in this.meta);
      const runtimeRolldown = hasPluginMeta ? Boolean(this.meta.rolldownVersion) : isRolldownVite;
      const useRolldown = options.useRolldown ?? runtimeRolldown;

      if (useRolldown) {
        const rolldownLinker = createRolldownLinkerPlugin({
          sourceMapping: prebundleSourceMap,
          linkerJitMode,
          unknownDeclarationVersionHandling: 'ignore',
          enableCssVarNamespacing: resolvedPrebundleNs,
          cacheDir: prebundleCacheDir,
          async: true,
          linkedJsRealDirs: linkedPkgs.jsRealDirs,
        });
        const existingPlugins = userConfig.optimizeDeps?.rolldownOptions?.plugins;
        const normalizedExisting = Array.isArray(existingPlugins)
          ? existingPlugins
          : existingPlugins
            ? [existingPlugins]
            : [];
        return {
          optimizeDeps: {
            ...(autoLinkedIncludes.length > 0 ? { include: autoLinkedIncludes } : {}),
            rolldownOptions: {
              plugins: [...normalizedExisting, rolldownLinker],
            },
          },
        };
      }

      const esbuildLinker = createEsbuildLinkerPlugin({
        sourceMapping: prebundleSourceMap,
        linkerJitMode,
        unknownDeclarationVersionHandling: 'ignore',
        enableCssVarNamespacing: resolvedPrebundleNs,
        cacheDir: prebundleCacheDir,
      });
      const existingPlugins = userConfig.optimizeDeps?.esbuildOptions?.plugins || [];
      return {
        optimizeDeps: {
          ...(autoLinkedIncludes.length > 0 ? { include: autoLinkedIncludes } : {}),
          esbuildOptions: {
            plugins: [...existingPlugins, esbuildLinker],
          },
        },
      };
    },

    configResolved(config) {
      resolvedConfig = config;
      sourceMapping =
        options.vendorSourceMap ??
        (config.command === 'serve' ? false : (options.sourceMap ?? Boolean(config.build?.sourcemap)));
      const rootDir = path.resolve(options.workspaceRoot || config.root || process.cwd());
      if (linkedJsRealDirs.length === 0) {
        linkedJsRealDirs = discoverLocalLinkedPackages([rootDir, process.cwd()]).jsRealDirs;
      }
      enableCssVarNamespacing =
        options.enableCssVarNamespacing ?? detectWorkspaceCssVarNamespacing(rootDir);
      linkerCacheDir =
        options.linkerCache === false
          ? ''
          : path.join(rootDir, '.angular', 'cache', 'ngrs-linker');
    },

    buildStart() {},

    transform: {
      filter: {
        id: /\.[cm]?js(?:$|\?)/,
        ...((options.useRolldown ?? isRolldownVite)
          ? {
              code: /(?:ngDeclare|setClassMetadata|setClassDebugInfo|static\s+ɵ|InjectionToken|\\u0275)/,
            }
          : {}),
      },
      async handler(code, id) {
        if (id.startsWith('\0')) {
          return null;
        }
        const cleanId = stripQueryAndHash(id);
        const posixId = toPosixPath(cleanId);
        if (!JS_MODULE_RE.test(posixId)) {
          return null;
        }
        const isNodeModules =
          posixId.includes('/node_modules/') ||
          isInsideRealDirPrefixes(posixId, linkedJsRealDirs);
        const isOneShot = resolvedConfig?.command === 'build' && !resolvedConfig?.build?.watch;
        const optimizeForBundling =
          options.optimizeForBundling ??
          (isOneShot && resolvedConfig?.define?.ngDevMode === 'false' && !linkerJitMode);

        const canOptimizeWithoutLinking =
          isNodeModules &&
          optimizeForBundling &&
          (posixId.includes('/node_modules/@angular/') ||
            code.includes('setClassMetadata') ||
            code.includes('setClassDebugInfo') ||
            code.includes('static ɵ') ||
            code.includes('InjectionToken'));

        if (!canOptimizeWithoutLinking && !needsLinking(cleanId, code) && !code.includes('\\u0275')) {
          return null;
        }

        const linkOpts = {
          sourceMapping,
          linkerJitMode,
          unknownDeclarationVersionHandling,
          optimizeForBundling,
          enableCssVarNamespacing,
        };

        const result = await enqueueLinkerRayon(
          isNodeModules ? linkerCacheDir : '',
          cleanId,
          code,
          linkOpts,
        );

        if (result.diagnostics?.length) {
          const { warnings, errors } = formatDiagnostics(
            result.diagnostics,
            resolvedConfig?.root ?? process.cwd(),
          );
          const logger = resolvedConfig?.logger ?? console;
          for (const warn of warnings) {
            logger.warn(warn);
          }
          if (errors.length > 0) {
            const msg = errors.join('\n');
            if (resolvedConfig?.command === 'build') {
              this.error(msg);
            } else {
              logger.error(msg);
            }
          }
        }

        if (!result.linked) {
          return null;
        }

        return {
          code: result.code,
          map: parseOptionalSourceMap(sourceMapping, result.sourceMap),
        };
      },
    },

    resolveId(source, _importer, resolveOpts) {
      if (
        (resolveOpts?.ssr || this.environment?.name === 'ssr') &&
        source.includes('@ng/component')
      ) {
        return '\0@ng/component-ssr-noop';
      }
      return null;
    },

    load(id) {
      if (id === '\0@ng/component-ssr-noop') {
        return 'export default function() {}';
      }
      return null;
    },
  };
}
