import fs from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parse as parseJsonc, printParseErrorCode } from 'jsonc-parser';
import picomatch from 'picomatch';

function isDynamicGlob(pattern) {
  return /[*?[\]{}()]/.test(pattern);
}

/**
 * Converts a glob pattern to a regex source string matching URL pathnames while permitting optional
 * query strings (1:1 port of `@angular/build/src/utils/load-proxy-config.ts`).
 */
export function makeUrlRegExpFromGlob(globPattern) {
  const { source } = picomatch.makeRe(globPattern);
  return source
    .replaceAll('(?=.)', '(?=[^?])')
    .replaceAll('[^/]', '[^/?]')
    .replaceAll('[^.\\/]', '[^.\\/?]')
    .replaceAll('\\.).)*?', '\\.)[^?])*?')
    .replace(/(?<!\\)\$/g, '(?:\\?.*)?$');
}

function pathRewriter(pathRewriteEntries, reqPath) {
  for (const [pattern, replacement] of pathRewriteEntries) {
    const updated = reqPath.replace(pattern, replacement);
    if (reqPath !== updated) {
      return updated;
    }
  }
  return reqPath;
}

/**
 * Normalizes Angular/Webpack object or array proxy configurations into Vite's `server.proxy` map.
 */
export function normalizeProxyConfiguration(rawProxy) {
  let proxyMap = {};

  if (Array.isArray(rawProxy)) {
    for (const entry of rawProxy) {
      if (!entry || typeof entry !== 'object' || !('context' in entry)) {
        continue;
      }
      const contexts =
        typeof entry.context === 'string'
          ? [entry.context]
          : Array.isArray(entry.context)
            ? entry.context
            : [];
      const cloned = { ...entry };
      delete cloned.context;
      for (const ctx of contexts) {
        if (typeof ctx === 'string') {
          proxyMap[ctx] = { ...cloned };
        }
      }
    }
  } else if (rawProxy && typeof rawProxy === 'object') {
    for (const [k, v] of Object.entries(rawProxy)) {
      proxyMap[k] = typeof v === 'object' && v !== null ? { ...v } : v;
    }
  }

  const orderedProxy = {};
  for (const [key, value] of Object.entries(proxyMap)) {
    const contextKey =
      key[0] !== '^' && isDynamicGlob(key) ? makeUrlRegExpFromGlob(key) : key;
    orderedProxy[contextKey] = value;
  }

  for (const entry of Object.values(orderedProxy)) {
    if (
      entry &&
      typeof entry === 'object' &&
      entry.pathRewrite &&
      typeof entry.pathRewrite === 'object'
    ) {
      const rewritePairs = Object.entries(entry.pathRewrite).map(([pat, val]) => [
        new RegExp(pat),
        String(val),
      ]);
      entry.rewrite = pathRewriter.bind(undefined, rewritePairs);
      delete entry.pathRewrite;
    }
  }

  return orderedProxy;
}

/**
 * Loads `.json` (JSONC), `.js`, `.cjs`, or `.mjs` Angular proxy configuration files and converts
 * them into Vite `server.proxy` format.
 */
export async function loadProxyConfiguration(workspaceRoot, proxyConfig) {
  if (!proxyConfig) {
    return undefined;
  }

  const proxyPath = path.resolve(workspaceRoot, proxyConfig);
  if (!fs.existsSync(proxyPath)) {
    throw new Error(`Proxy configuration file ${proxyPath} does not exist.`);
  }

  const ext = path.extname(proxyPath).toLowerCase();
  let loaded;

  if (ext === '.json') {
    const content = await readFile(proxyPath, 'utf8');
    const parseErrors = [];
    loaded = parseJsonc(content, parseErrors, { allowTrailingComma: true });
    if (parseErrors.length > 0) {
      const details = parseErrors
        .map((e) => `${printParseErrorCode(e.error)} at offset ${e.offset}`)
        .join(', ');
      throw new Error(`Proxy configuration file ${proxyPath} contains parse errors: ${details}`);
    }
  } else if (ext === '.cjs') {
    const req = createRequire(import.meta.url);
    loaded = req(proxyPath);
  } else {
    loaded = await import(pathToFileURL(proxyPath).href);
  }

  if (loaded && typeof loaded === 'object' && 'default' in loaded) {
    loaded = loaded.default;
  }
  if (typeof loaded === 'function') {
    loaded = await loaded();
  }

  return normalizeProxyConfiguration(loaded);
}
