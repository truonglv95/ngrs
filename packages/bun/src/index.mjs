import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { parse as parseJsonc } from 'jsonc-parser';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

const {
  NgrsProgram,
  needsLinking,
  linkFile,
  linkFileAsync,
  compileSass,
  purgeMemory,
} = napi;

const LINKER_CACHE_VERSION = 'ngrs-bun-ivy-v1';

/**
 * Walks the `tsconfig` `extends` chain (e.g. `tsconfig.app.json` -> `tsconfig.base.json`) and
 * extracts resolved `compilerOptions.paths` mappings for `Bun.build` / `Bun.plugin` `onResolve`.
 */
export function loadTsconfigPathMappings(tsconfigPath) {
  /** @type {Array<{ prefix: string, suffix: string, wildcard: boolean, targets: string[] }>} */
  const entries = [];
  const seen = new Set();
  let cur = tsconfigPath;

  while (cur && !seen.has(cur) && fs.existsSync(cur)) {
    seen.add(cur);
    let parsed;
    try {
      parsed = parseJsonc(fs.readFileSync(cur, 'utf8'), [], { allowTrailingComma: true });
    } catch {
      break;
    }
    const curDir = path.dirname(cur);
    const baseUrlDir = parsed?.compilerOptions?.baseUrl
      ? path.resolve(curDir, parsed.compilerOptions.baseUrl)
      : curDir;
    const rawPaths = parsed?.compilerOptions?.paths;
    if (rawPaths && typeof rawPaths === 'object') {
      for (const [pattern, rawTargets] of Object.entries(rawPaths)) {
        if (!Array.isArray(rawTargets) || rawTargets.length === 0) continue;
        const starIdx = pattern.indexOf('*');
        const wildcard = starIdx !== -1;
        const prefix = wildcard ? pattern.slice(0, starIdx) : pattern;
        const suffix = wildcard ? pattern.slice(starIdx + 1) : '';
        if (entries.some((e) => e.prefix === prefix && e.suffix === suffix && e.wildcard === wildcard)) {
          continue; // Child tsconfig overrides parent
        }
        entries.push({
          prefix,
          suffix,
          wildcard,
          targets: rawTargets
            .filter((t) => typeof t === 'string')
            .map((t) => path.resolve(baseUrlDir, t)),
        });
      }
    }

    const ext = parsed?.extends;
    if (typeof ext === 'string' && ext.trim()) {
      const cand = path.resolve(curDir, ext.trim());
      cur = fs.existsSync(cand)
        ? cand
        : fs.existsSync(`${cand}.json`)
          ? `${cand}.json`
          : null;
    } else {
      cur = null;
    }
  }

  return entries;
}

export function resolveTsconfigPathAlias(specifier, mappings) {
  if (!mappings || mappings.length === 0 || specifier.startsWith('.') || path.isAbsolute(specifier)) {
    return null;
  }
  for (const m of mappings) {
    if (!m.wildcard) {
      if (specifier !== m.prefix) continue;
      for (const target of m.targets) {
        const found = probeResolvedFile(target);
        if (found) return found;
      }
    } else if (
      specifier.startsWith(m.prefix) &&
      specifier.endsWith(m.suffix) &&
      specifier.length >= m.prefix.length + m.suffix.length
    ) {
      const captured = specifier.slice(m.prefix.length, specifier.length - m.suffix.length);
      for (const targetPattern of m.targets) {
        const expanded = targetPattern.replace('*', captured);
        const found = probeResolvedFile(expanded);
        if (found) return found;
      }
    }
  }
  return null;
}

function probeResolvedFile(candidateBase) {
  for (const cand of [
    candidateBase,
    `${candidateBase}.ts`,
    `${candidateBase}.mts`,
    `${candidateBase}.tsx`,
    `${candidateBase}.js`,
    `${candidateBase}.mjs`,
    path.join(candidateBase, 'index.ts'),
    path.join(candidateBase, 'index.mts'),
    path.join(candidateBase, 'index.js'),
    path.join(candidateBase, 'index.mjs'),
  ]) {
    try {
      if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
        return cand;
      }
    } catch {}
  }
  return null;
}

/**
 * Links an Angular Partial-Ivy `.mjs`/`.js` module inside `node_modules` with persistent disk caching
 * under `.angular/cache/ngrs-linker`.
 */
export async function linkAngularPackageFile(filePath, rawCode, options = {}) {
  if (!rawCode || (!rawCode.includes('ɵɵngDeclare') && !needsLinking(filePath, rawCode))) {
    return rawCode;
  }

  const cacheDir = options.cacheDir || null;
  const optimize = Boolean(options.optimizeForBundling);
  let cacheFile = null;

  if (cacheDir) {
    const key = createHash('sha1')
      .update(LINKER_CACHE_VERSION)
      .update(optimize ? ':1:' : ':0:')
      .update(rawCode)
      .digest('hex');
    cacheFile = path.join(cacheDir, `${key}.js`);
    if (fs.existsSync(cacheFile)) {
      const cached = await readFile(cacheFile, 'utf8').catch(() => null);
      if (cached !== null) return cached;
    }
  }

  const linkerOpts = {
    sourceMapping: false,
    optimizeForBundling: optimize,
    enableCssVarNamespacing: false,
  };
  const res =
    typeof linkFileAsync === 'function'
      ? await linkFileAsync(filePath, rawCode, linkerOpts)
      : linkFile(filePath, rawCode, linkerOpts);

  if (cacheFile && res?.code) {
    await mkdir(cacheDir, { recursive: true }).catch(() => {});
    await writeFile(cacheFile, res.code, 'utf8').catch(() => {});
  }

  return res?.code || rawCode;
}

/**
 * Creates a universal `BunPlugin` compatible with both `Bun.build()` and `Bun.plugin()` runtime loading.
 *
 * - Compiles TypeScript + Angular templates & component styles in Rust via `NgrsProgram`.
 * - Resolves multi-level `tsconfig.paths` aliases (`tsconfig.base.json` in Nx monorepos) & `fileReplacements`.
 * - Links `@angular/*` and third-party APF `fesm2022` Partial-Ivy libraries with disk caching.
 * - Compiles `.scss` / `.sass` imports natively via pure-Rust `grass_compiler`.
 */
export function angularBunPlugin(options = {}) {
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const tsconfigPath = path.resolve(
    workspaceRoot,
    options.tsconfig ||
      (fs.existsSync(path.join(workspaceRoot, 'tsconfig.app.json'))
        ? 'tsconfig.app.json'
        : 'tsconfig.json'),
  );
  const linkerCacheDir = path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = options.optimizeForBundling !== false;
  const styleIncludePaths = (options.styleIncludePaths || []).map((p) =>
    path.resolve(workspaceRoot, p),
  );
  const replacementMap = new Map();
  for (const rep of options.fileReplacements || []) {
    if (rep.replace && rep.with) {
      replacementMap.set(
        path.resolve(workspaceRoot, rep.replace),
        path.resolve(workspaceRoot, rep.with),
      );
    }
  }
  const pathMappings = loadTsconfigPathMappings(tsconfigPath);

  let activeProgram = options.program || null;

  return {
    name: 'ngrs-angular-bun',
    async setup(build) {
      if (!activeProgram) {
        activeProgram = await NgrsProgram.openAsync(tsconfigPath, {
          hmr: false,
          sourceMap: Boolean(options.sourceMap),
          emitDts: false,
          supportJitMode: Boolean(options.jit),
          deferTypecheck: false,
          oneShot: true,
          fileReplacements: options.fileReplacements,
          ...(styleIncludePaths.length > 0 ? { styleIncludePaths } : {}),
        });
      }

      if (pathMappings.length > 0) {
        build.onResolve({ filter: /^[^./\\]/ }, (args) => {
          const aliased = resolveTsconfigPathAlias(args.path, pathMappings);
          if (aliased) {
            return { path: replacementMap.get(aliased) || aliased };
          }
          return undefined;
        });
      }

      if (replacementMap.size > 0) {
        build.onResolve({ filter: /\.[cm]?tsx?$|^\.\.?\// }, (args) => {
          const base = path.isAbsolute(args.path)
            ? args.path
            : path.resolve(args.importer ? path.dirname(args.importer) : workspaceRoot, args.path);
          const resolved = probeResolvedFile(base) || base;
          const replaced = replacementMap.get(resolved);
          if (replaced) {
            return { path: replaced };
          }
          return undefined;
        });
      }

      // Snapshot all emitted JS into a fast JS Map (1 N-API call total, zero borrow conflict, handles macOS realpath!)
      const emittedCodeMap = new Map();
      for (const f of activeProgram.getAllEmittedFiles()) {
        if (!f.js) continue;
        const abs = path.resolve(workspaceRoot, f.path);
        const tsStem = abs.replace(/\.[cm]?js$/, '');
        for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
          emittedCodeMap.set(`${tsStem}${ext}`, f.js);
        }
        try {
          const realDir = fs.realpathSync(path.dirname(tsStem));
          const realStem = path.join(realDir, path.basename(tsStem));
          if (realStem !== tsStem) {
            for (const ext of ['.ts', '.mts', '.cts', '.tsx', '.js', '.mjs']) {
              emittedCodeMap.set(`${realStem}${ext}`, f.js);
            }
          }
        } catch {}
      }

      // 1. Project TypeScript Angular components, directives, pipes, services
      build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
        if (args.path.includes('/node_modules/') || args.path.includes('\\node_modules\\')) {
          return undefined;
        }
        const emitted = emittedCodeMap.get(args.path) ?? activeProgram.getEmittedCode(args.path);
        if (emitted !== null && emitted !== undefined) {
          return {
            contents: emitted,
            loader: 'js',
          };
        }
        return undefined;
      });

      // 2. Partial-Ivy APF packages inside `node_modules` (`@angular/*`, `@ngrx/*`, `@angular/material`, etc.)
      build.onLoad(
        { filter: /node_modules[\\/].*(?:\.mjs|fesm20\d\d[\\/].*\.js)$/ },
        async (args) => {
          const raw = await readFile(args.path, 'utf8');
          if (!raw.includes('ɵɵngDeclare')) {
            return { contents: raw, loader: 'js' };
          }
          const linked = await linkAngularPackageFile(args.path, raw, {
            cacheDir: linkerCacheDir,
            optimizeForBundling,
          });
          return {
            contents: linked,
            loader: 'js',
          };
        },
      );

      // 3. Direct `.scss` / `.sass` stylesheet imports
      build.onLoad({ filter: /\.(?:scss|sass)$/ }, (args) => {
        const css = compileSass(args.path, styleIncludePaths, optimizeForBundling);
        return {
          contents: css,
          loader: 'css',
        };
      });
    },
  };
}

/**
 * Standalone Ivy Linker `BunPlugin` for linking `node_modules` Partial-Ivy packages in `Bun.build()`.
 */
export function angularLinkerBunPlugin(options = {}) {
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const linkerCacheDir =
    options.cacheDir || path.join(workspaceRoot, '.angular', 'cache', 'ngrs-linker');
  const optimizeForBundling = options.optimizeForBundling !== false;

  return {
    name: 'ngrs-angular-linker-bun',
    setup(build) {
      build.onLoad(
        { filter: /node_modules[\\/].*(?:\.mjs|fesm20\d\d[\\/].*\.js)$/ },
        async (args) => {
          const raw = await readFile(args.path, 'utf8');
          if (!raw.includes('ɵɵngDeclare')) {
            return { contents: raw, loader: 'js' };
          }
          const linked = await linkAngularPackageFile(args.path, raw, {
            cacheDir: linkerCacheDir,
            optimizeForBundling,
          });
          return { contents: linked, loader: 'js' };
        },
      );
    },
  };
}

/**
 * High-speed end-to-end Angular AOT + `Bun.build()` bundler pipeline.
 */
export async function buildAngularWithBun(options = {}) {
  if (typeof globalThis.Bun?.build !== 'function') {
    throw new Error(
      '[@ngrs/bun] buildAngularWithBun() requires the Bun runtime (Bun >= 1.2). Run with `bun` or `bun --bun`.',
    );
  }

  const t0 = performance.now();
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const tsconfigPath = path.resolve(
    workspaceRoot,
    options.tsconfig ||
      (fs.existsSync(path.join(workspaceRoot, 'tsconfig.app.json'))
        ? 'tsconfig.app.json'
        : 'tsconfig.json'),
  );
  const entrypoints = (options.entrypoints || [path.join(workspaceRoot, 'src/main.ts')]).map((e) =>
    path.resolve(workspaceRoot, e),
  );
  const outdir = path.resolve(workspaceRoot, options.outdir || 'dist/browser');
  const minify = options.minify !== false;
  const splitting = options.splitting !== false;
  const sourcemap = options.sourcemap ? 'external' : 'none';
  const external = options.external || [];
  const styleIncludePaths = (options.styleIncludePaths || []).map((p) =>
    path.resolve(workspaceRoot, p),
  );

  const program =
    options.program ||
    (await NgrsProgram.openAsync(tsconfigPath, {
      hmr: false,
      sourceMap: Boolean(options.sourcemap),
      emitDts: false,
      deferTypecheck: options.typeCheck !== false,
      oneShot: true,
      fileReplacements: options.fileReplacements,
      ...(styleIncludePaths.length > 0 ? { styleIncludePaths } : {}),
    }));

  const define = {
    ...(minify ? { ngDevMode: 'false', ngJitMode: 'false' } : { ngJitMode: 'false' }),
    ...(options.define || {}),
  };

  const pluginInstance = angularBunPlugin({
    workspaceRoot,
    tsconfig: tsconfigPath,
    program,
    fileReplacements: options.fileReplacements,
    styleIncludePaths,
    optimizeForBundling: minify,
    sourceMap: Boolean(options.sourcemap),
  });

  const bunBuildResult = await globalThis.Bun.build({
    entrypoints,
    outdir,
    target: options.target || 'browser',
    format: 'esm',
    splitting,
    minify,
    sourcemap,
    define,
    external,
    naming: options.naming || {
      entry: options.outputHashing ? '[name]-[hash].[ext]' : '[name].[ext]',
      chunk: options.outputHashing ? 'chunk-[hash].[ext]' : 'chunk-[name].[ext]',
      asset: options.outputHashing ? 'media/[name]-[hash].[ext]' : 'media/[name].[ext]',
    },
    plugins: [pluginInstance, ...(options.plugins || [])],
  });

  const deferredDiagnostics =
    options.program || options.typeCheck === false
      ? program.getDiagnostics?.() || []
      : await program.finishDeferredTypecheckAsync();

  if (typeof purgeMemory === 'function') {
    purgeMemory();
  }

  const hasCompilerErrors = (deferredDiagnostics || []).some((d) => d.category === 'error');
  return {
    success: Boolean(bunBuildResult.success) && !hasCompilerErrors,
    outputs: bunBuildResult.outputs || [],
    logs: bunBuildResult.logs || [],
    diagnostics: deferredDiagnostics || [],
    outdir,
    durationMs: +(performance.now() - t0).toFixed(2),
  };
}
