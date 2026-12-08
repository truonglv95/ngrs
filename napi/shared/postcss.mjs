import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const POSTCSS_CONFIG_FILES = [
  'postcss.config.mjs',
  'postcss.config.js',
  'postcss.config.cjs',
  '.postcssrc.mjs',
  '.postcssrc.js',
  '.postcssrc.cjs',
  '.postcssrc.json',
  '.postcssrc',
];

const TAILWIND_CONFIG_FILES = [
  'tailwind.config.mjs',
  'tailwind.config.js',
  'tailwind.config.cjs',
  'tailwind.config.ts',
];

const TAILWIND_CSS_DIRECTIVE_RE =
  /@(?:import\s+['"]tailwindcss(?:\/[^'"]*)?['"]|tailwind\b|apply\b|reference\b|config\b|plugin\b|utility\b|custom-variant\b)/;

/** @type {Map<string, { configPath: string | null, pkgPostcss: any, hasTailwindPkg: boolean, hasTailwindV4Postcss: boolean, hasTailwindConfig: boolean }>} */
const dirMetaCache = new Map();

function tryResolveFrom(specifier, dirs) {
  for (const dir of dirs) {
    if (!dir) continue;
    try {
      const req = createRequire(path.join(dir, 'package.json'));
      return req.resolve(specifier);
    } catch {}
  }
  return null;
}

function inspectPostCssWorkspaceMeta(projectRoot, workspaceRoot) {
  const normProj = path.resolve(projectRoot || workspaceRoot || process.cwd());
  const normWs = path.resolve(workspaceRoot || normProj);
  const cacheKey = `${normProj}::${normWs}`;
  const cached = dirMetaCache.get(cacheKey);
  if (cached) return cached;

  const searchDirs = normProj === normWs ? [normWs] : [normProj, normWs];
  let configPath = null;
  let pkgPostcss = null;
  let hasTailwindConfig = false;

  for (const dir of searchDirs) {
    if (!configPath) {
      for (const name of POSTCSS_CONFIG_FILES) {
        const cand = path.join(dir, name);
        if (fs.existsSync(cand) && fs.statSync(cand).isFile()) {
          configPath = cand;
          break;
        }
      }
    }
    if (!configPath && !pkgPostcss) {
      const pkgPath = path.join(dir, 'package.json');
      if (fs.existsSync(pkgPath)) {
        try {
          const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
          if (pkg?.postcss && typeof pkg.postcss === 'object') {
            pkgPostcss = { dir, config: pkg.postcss };
          }
        } catch {}
      }
    }
    if (!hasTailwindConfig) {
      for (const twName of TAILWIND_CONFIG_FILES) {
        if (fs.existsSync(path.join(dir, twName))) {
          hasTailwindConfig = true;
          break;
        }
      }
    }
  }

  const hasTailwindV4Postcss = Boolean(tryResolveFrom('@tailwindcss/postcss', searchDirs));
  const hasTailwindPkg = hasTailwindV4Postcss || Boolean(tryResolveFrom('tailwindcss', searchDirs));

  const meta = {
    configPath,
    pkgPostcss,
    hasTailwindPkg,
    hasTailwindV4Postcss,
    hasTailwindConfig,
    searchDirs,
  };
  dirMetaCache.set(cacheKey, meta);
  return meta;
}

export function clearPostCssWorkspaceCache() {
  dirMetaCache.clear();
}

export function cssHasTailwindDirectives(cssText) {
  if (!cssText || !cssText.includes('@')) return false;
  return TAILWIND_CSS_DIRECTIVE_RE.test(cssText);
}

/**
 * Fast synchronous check returning `true` when the project/workspace declares a PostCSS config
 * or has Tailwind CSS installed.
 */
export function hasWorkspacePostCss(projectRoot, workspaceRoot) {
  const meta = inspectPostCssWorkspaceMeta(projectRoot, workspaceRoot);
  return Boolean(meta.configPath || meta.pkgPostcss || meta.hasTailwindPkg);
}

/**
 * Returns `true` when `cssText` needs to pass through PostCSS (either an explicit PostCSS config
 * exists in the workspace, or Tailwind CSS is installed and `cssText` uses Tailwind directives).
 */
export function shouldProcessCssWithPostCss(cssText, projectRoot, workspaceRoot) {
  const meta = inspectPostCssWorkspaceMeta(projectRoot, workspaceRoot);
  if (meta.configPath || meta.pkgPostcss) {
    return true;
  }
  if (meta.hasTailwindPkg && cssHasTailwindDirectives(cssText)) {
    return true;
  }
  return false;
}

async function loadModuleDefault(resolvedPath) {
  if (/\.(?:cjs|json)$/i.test(resolvedPath)) {
    const req = createRequire(resolvedPath);
    const mod = req(resolvedPath);
    return mod?.default ?? mod;
  }
  const mod = await import(pathToFileURL(resolvedPath).href);
  return mod?.default ?? mod;
}

async function instantiatePostCssPlugins(rawPlugins, resolveDirs) {
  if (!rawPlugins) return [];
  if (Array.isArray(rawPlugins)) {
    const out = [];
    for (const item of rawPlugins) {
      if (!item) continue;
      if (typeof item === 'function' || typeof item === 'object') {
        out.push(item);
      } else if (typeof item === 'string') {
        const resolved = tryResolveFrom(item, resolveDirs);
        if (!resolved) {
          throw new Error(`PostCSS plugin "${item}" could not be resolved from ${resolveDirs.join(', ')}.`);
        }
        const loaded = await loadModuleDefault(resolved);
        out.push(typeof loaded === 'function' ? loaded() : loaded);
      }
    }
    return out;
  }
  if (typeof rawPlugins === 'object') {
    const out = [];
    for (const [pluginName, pluginOpts] of Object.entries(rawPlugins)) {
      if (pluginOpts === false) continue;
      const resolved = tryResolveFrom(pluginName, resolveDirs);
      if (!resolved) {
        throw new Error(
          `PostCSS plugin "${pluginName}" could not be resolved from ${resolveDirs.join(', ')}.`,
        );
      }
      const loaded = await loadModuleDefault(resolved);
      if (typeof loaded === 'function') {
        out.push(
          pluginOpts === true || pluginOpts === undefined ? loaded() : loaded(pluginOpts),
        );
      } else if (loaded) {
        out.push(loaded);
      }
    }
    return out;
  }
  return [];
}

/**
 * Processes `cssText` through the workspace's configured PostCSS pipeline (or zero-config
 * Tailwind CSS v4 `@tailwindcss/postcss` / Tailwind v3 `tailwindcss` when Tailwind directives
 * appear in `cssText`). No-op if neither PostCSS nor Tailwind applies.
 *
 * @param {string} cssText
 * @param {string} fromFile
 * @param {{ projectRoot?: string, workspaceRoot?: string, loadedFiles?: Set<string> }} [options]
 * @returns {Promise<string>}
 */
export async function applyWorkspacePostCss(cssText, fromFileOrOptions, maybeOptions = {}) {
  const isObjSecondArg =
    fromFileOrOptions !== null &&
    typeof fromFileOrOptions === 'object' &&
    !Array.isArray(fromFileOrOptions);
  const options = isObjSecondArg ? fromFileOrOptions : maybeOptions || {};
  const fromFile = isObjSecondArg
    ? options.filePath || options.from || 'styles.css'
    : fromFileOrOptions;
  const workspaceRoot = path.resolve(options.workspaceRoot || process.cwd());
  const projectRoot = path.resolve(options.projectRoot || workspaceRoot);
  if (!shouldProcessCssWithPostCss(cssText, projectRoot, workspaceRoot)) {
    return cssText;
  }

  const meta = inspectPostCssWorkspaceMeta(projectRoot, workspaceRoot);
  const postcssEntry = tryResolveFrom('postcss', meta.searchDirs);
  if (!postcssEntry) {
    return cssText;
  }
  const postcss = await loadModuleDefault(postcssEntry);
  if (typeof postcss !== 'function') {
    return cssText;
  }

  let plugins = [];
  let extraProcessOpts = {};

  if (meta.configPath) {
    let rawCfg;
    const lower = meta.configPath.toLowerCase();
    if (lower.endsWith('.json') || path.basename(lower) === '.postcssrc') {
      rawCfg = JSON.parse(fs.readFileSync(meta.configPath, 'utf8'));
    } else {
      rawCfg = await loadModuleDefault(meta.configPath);
    }
    if (typeof rawCfg === 'function') {
      rawCfg = await rawCfg({ env: process.env.NODE_ENV || 'development', cwd: projectRoot });
    }
    const cfgDirs = [path.dirname(meta.configPath), ...meta.searchDirs];
    plugins = await instantiatePostCssPlugins(rawCfg?.plugins, cfgDirs);
    if (rawCfg?.parser) extraProcessOpts.parser = rawCfg.parser;
    if (rawCfg?.syntax) extraProcessOpts.syntax = rawCfg.syntax;
    options.loadedFiles?.add(meta.configPath);
  } else if (meta.pkgPostcss) {
    plugins = await instantiatePostCssPlugins(meta.pkgPostcss.config?.plugins, [
      meta.pkgPostcss.dir,
      ...meta.searchDirs,
    ]);
  } else if (meta.hasTailwindV4Postcss) {
    const tw4Entry = tryResolveFrom('@tailwindcss/postcss', meta.searchDirs);
    if (tw4Entry) {
      const tw4Plugin = await loadModuleDefault(tw4Entry);
      plugins.push(typeof tw4Plugin === 'function' ? tw4Plugin({ base: projectRoot }) : tw4Plugin);
    }
  } else if (meta.hasTailwindPkg) {
    const tw3Entry = tryResolveFrom('tailwindcss', meta.searchDirs);
    if (tw3Entry) {
      const tw3Plugin = await loadModuleDefault(tw3Entry);
      plugins.push(typeof tw3Plugin === 'function' ? tw3Plugin() : tw3Plugin);
      const apEntry = tryResolveFrom('autoprefixer', meta.searchDirs);
      if (apEntry) {
        const apPlugin = await loadModuleDefault(apEntry);
        plugins.push(typeof apPlugin === 'function' ? apPlugin() : apPlugin);
      }
    }
  }

  if (plugins.length === 0) {
    return cssText;
  }

  const res = await postcss(plugins).process(cssText, {
    from: fromFile,
    map: false,
    ...extraProcessOpts,
  });

  if (options.loadedFiles && Array.isArray(res.messages)) {
    for (const msg of res.messages) {
      if (msg?.type === 'dependency' && typeof msg.file === 'string') {
        options.loadedFiles.add(msg.file);
      }
    }
  }

  return res.css;
}
