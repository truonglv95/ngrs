import fs from 'node:fs';
import path from 'node:path';
import { compareSemver, satisfiesRange } from './runtime.mjs';

function resolveUrl(baseUrl, relPath) {
  const cleanBase = baseUrl.endsWith('/') ? baseUrl : `${baseUrl}/`;
  const cleanRel = String(relPath || '').replace(/^\/+/, '');
  return `${cleanBase}${cleanRel}`;
}

function getBaseUrl(entryUrl) {
  const idx = entryUrl.lastIndexOf('/');
  return idx === -1 ? './' : entryUrl.slice(0, idx + 1);
}

/**
 * Injects `<script type="importmap">` strictly BEFORE the very first `<script>` or
 * `<link rel="modulepreload">` tag in `index.html` (such as Vite's `/@vite/client` or
 * `polyfills.js`), satisfying the WHATWG HTML Import Map acquisition rule across all browsers.
 */
export function injectPreModuleImportMap(html, importMap) {
  if (!html || !importMap || typeof importMap !== 'object') {
    return html;
  }
  const imports = importMap.imports || {};
  const scopes = importMap.scopes || {};
  if (Object.keys(imports).length === 0 && Object.keys(scopes).length === 0) {
    return html;
  }

  // Remove any stale `data-ngrs-mf="initial"` importmap or `data-ngrs-mf="eager"` modulepreloads if re-transforming
  const cleanedHtml = html
    .replace(
      /\s*<script\b[^>]*\btype=["']importmap["'][^>]*\bdata-ngrs-mf=["']initial["'][^>]*>[\s\S]*?<\/script>/gi,
      '',
    )
    .replace(/\s*<link\b[^>]*\bdata-ngrs-mf=["']eager["'][^>]*>/gi, '');

  const payload = {
    imports,
    ...(Object.keys(scopes).length > 0 ? { scopes } : {}),
  };
  // Escape `</script` defensively inside JSON
  const jsonText = JSON.stringify(payload).replace(/<\/script/gi, '<\\/script');
  const eagerPreloads = Array.isArray(importMap.eagerPreloads) ? importMap.eagerPreloads : [];
  const preloadTags = eagerPreloads
    .filter((u) => typeof u === 'string' && u.length > 0)
    .map(
      (u) =>
        `<link rel="modulepreload" href="${u.replace(/&/g, '&amp;').replace(/"/g, '&quot;')}" data-ngrs-mf="eager">`,
    );
  const tag = [`<script type="importmap" data-ngrs-mf="initial">${jsonText}</script>`, ...preloadTags].join(
    '\n  ',
  );

  // Find the earliest `<script ...>` or `<link ... rel="modulepreload" ...>` in the document
  const firstScriptMatch = /<script\b/i.exec(cleanedHtml);
  const firstPreloadMatch = /<link\b[^>]*\brel=["']modulepreload["'][^>]*>/i.exec(cleanedHtml);

  let earliestModuleIdx = -1;
  if (firstScriptMatch && firstPreloadMatch) {
    earliestModuleIdx = Math.min(firstScriptMatch.index, firstPreloadMatch.index);
  } else if (firstScriptMatch) {
    earliestModuleIdx = firstScriptMatch.index;
  } else if (firstPreloadMatch) {
    earliestModuleIdx = firstPreloadMatch.index;
  }

  const headOpenMatch = /<head\b[^>]*>/i.exec(cleanedHtml);
  if (headOpenMatch) {
    const afterHeadOpen = headOpenMatch.index + headOpenMatch[0].length;
    // If `<base ...>` appears inside `<head>` BEFORE the first `<script>`/`modulepreload`, insert right after `<base>`
    // so relative URLs inside the Import Map respect `<base href="...">`!
    const baseMatch = /<base\b[^>]*>/i.exec(cleanedHtml);
    if (
      baseMatch &&
      baseMatch.index >= afterHeadOpen &&
      (earliestModuleIdx === -1 || baseMatch.index + baseMatch[0].length <= earliestModuleIdx)
    ) {
      const insertAt = baseMatch.index + baseMatch[0].length;
      return `${cleanedHtml.slice(0, insertAt)}\n  ${tag}${cleanedHtml.slice(insertAt)}`;
    }

    if (earliestModuleIdx === -1 || afterHeadOpen <= earliestModuleIdx) {
      return `${cleanedHtml.slice(0, afterHeadOpen)}\n  ${tag}${cleanedHtml.slice(afterHeadOpen)}`;
    }
  }

  if (earliestModuleIdx !== -1) {
    return `${cleanedHtml.slice(0, earliestModuleIdx)}${tag}\n${cleanedHtml.slice(earliestModuleIdx)}`;
  }

  return `${tag}\n${cleanedHtml}`;
}

/**
 * Builds an initial Import Map from the local application's `sharedManifestEntries` (and optional
 * `exposedManifestEntries`), plus any reachable dev-time remote manifests discovered from
 * `federation.manifest.json` or `federationConfig.remotes`.
 */
export function buildLocalImportMap({
  sharedManifestEntries = [],
  exposedManifestEntries = [],
  remoteName = '',
  urlBasePrefix = '/',
}) {
  const imports = {};
  const prefix =
    urlBasePrefix === './'
      ? './'
      : urlBasePrefix.endsWith('/')
        ? urlBasePrefix
        : `${urlBasePrefix}/`;

  const eagerPreloads = [];
  for (const sh of sharedManifestEntries) {
    if (!sh?.packageName || !sh?.outFileName) continue;
    const cleanOut = String(sh.outFileName).replace(/^\/+/, '');
    const targetUrl = `${prefix}${cleanOut}`;
    imports[sh.packageName] = targetUrl;
    if (sh.eager) {
      eagerPreloads.push(targetUrl);
    }
  }

  if (remoteName) {
    for (const exp of exposedManifestEntries) {
      if (!exp?.key || !exp?.outFileName) continue;
      const cleanSub = String(exp.key).replace(/^\.\//, '');
      const spec = cleanSub ? `${remoteName}/${cleanSub}` : remoteName;
      if (!imports[spec]) {
        const cleanOut = String(exp.outFileName).replace(/^\/+/, '');
        imports[spec] = `${prefix}${cleanOut}`;
      }
    }
  }

  return {
    imports,
    ...(eagerPreloads.length > 0 ? { eagerPreloads } : {}),
  };
}

/**
 * Discovers configured remote manifest URLs from `public/federation.manifest.json` or
 * `src/assets/federation.manifest.json` (if present on disk) for dev-server pre-hydration.
 */
export function discoverWorkspaceManifestRemotes(
  workspaceRoot,
  projectRoot,
  rawRemotes,
  workspaceProjects,
) {
  /** @type {Record<string, string>} */
  const discovered = {};
  const bareRemoteNames = [];

  if (rawRemotes && typeof rawRemotes === 'object' && !Array.isArray(rawRemotes)) {
    for (const [k, v] of Object.entries(rawRemotes)) {
      if (typeof v === 'string' && /^https?:\/\//i.test(v)) {
        discovered[k] = v.endsWith('.json') ? v : `${v.replace(/\/+$/, '')}/remoteEntry.json`;
      }
    }
  } else if (Array.isArray(rawRemotes)) {
    for (const item of rawRemotes) {
      if (typeof item === 'string' && item) {
        bareRemoteNames.push(item);
      } else if (Array.isArray(item) && typeof item[0] === 'string' && typeof item[1] === 'string') {
        if (/^https?:\/\//i.test(item[1])) {
          discovered[item[0]] = item[1].endsWith('.json')
            ? item[1]
            : `${item[1].replace(/\/+$/, '')}/remoteEntry.json`;
        }
      }
    }
  }

  const candidateFiles = [];
  for (const base of [projectRoot, workspaceRoot].filter(Boolean)) {
    candidateFiles.push(
      path.join(base, 'public', 'federation.manifest.json'),
      path.join(base, 'src', 'assets', 'federation.manifest.json'),
      path.join(base, 'src', 'federation.manifest.json'),
    );
  }

  for (const file of candidateFiles) {
    if (fs.existsSync(file)) {
      try {
        const parsed = JSON.parse(fs.readFileSync(file, 'utf8'));
        if (parsed && typeof parsed === 'object') {
          for (const [k, v] of Object.entries(parsed)) {
            if (typeof v === 'string' && /^https?:\/\//i.test(v) && !discovered[k]) {
              discovered[k] = v;
            }
          }
        }
      } catch {}
    }
  }

  // Nx `@nx/module-federation` workspace project port resolution (`remotes: ['shop', 'cart']`)
  if (bareRemoteNames.length > 0 && workspaceProjects && typeof workspaceProjects === 'object') {
    for (const rName of bareRemoteNames) {
      if (discovered[rName]) continue;
      const proj = workspaceProjects[rName];
      if (!proj || typeof proj !== 'object') continue;
      const serveTarget = proj.targets?.serve || proj.architect?.serve;
      const serveOpts = serveTarget?.options || {};
      if (typeof serveOpts.publicHost === 'string' && /^https?:\/\//i.test(serveOpts.publicHost)) {
        discovered[rName] = `${serveOpts.publicHost.replace(/\/+$/, '')}/remoteEntry.json`;
      } else if (serveOpts.port) {
        const host =
          typeof serveOpts.host === 'string' &&
          serveOpts.host !== '0.0.0.0' &&
          serveOpts.host !== '::'
            ? serveOpts.host
            : 'localhost';
        const proto = serveOpts.ssl ? 'https' : 'http';
        discovered[rName] = `${proto}://${host}:${serveOpts.port}/remoteEntry.json`;
      }
    }
  }

  return discovered;
}

/**
 * Merges local shared singletons with reachable dev-time remote `remoteEntry.json` manifests so
 * the server-rendered `<script type="importmap">` before `/@vite/client` already contains
 * negotiated singletons and `<remote>/<Exposed>` specifiers!
 */
export async function buildDevServerPreModuleImportMap({
  hostName = '__host__',
  sharedManifestEntries = [],
  exposedManifestEntries = [],
  urlBasePrefix = '/',
  remoteUrls = {},
  timeoutMs = 250,
}) {
  const prefix = urlBasePrefix.endsWith('/') ? urlBasePrefix : `${urlBasePrefix}/`;

  /** @type {Map<string, { version: string, url: string, singleton: boolean, strictVersion: boolean, requiredVersion: string, owner: string }>} */
  const globalImports = new Map();
  /** @type {Record<string, Record<string, string>>} */
  const scopes = {};

  for (const sh of sharedManifestEntries) {
    if (!sh?.packageName || !sh?.outFileName) continue;
    const cleanOut = String(sh.outFileName).replace(/^\/+/, '');
    globalImports.set(sh.packageName, {
      version: sh.version || '0.0.0',
      url: `${prefix}${cleanOut}`,
      singleton: sh.singleton !== false,
      strictVersion: Boolean(sh.strictVersion),
      requiredVersion: sh.requiredVersion || '*',
      eager: Boolean(sh.eager),
      owner: hostName,
    });
  }

  const exposedImports = {};
  if (hostName && hostName !== '__host__') {
    for (const exp of exposedManifestEntries) {
      if (!exp?.key || !exp?.outFileName) continue;
      const cleanSub = String(exp.key).replace(/^\.\//, '');
      const spec = cleanSub ? `${hostName}/${cleanSub}` : hostName;
      exposedImports[spec] = `${prefix}${String(exp.outFileName).replace(/^\/+/, '')}`;
    }
  }

  const remoteEntries = Object.entries(remoteUrls || {});
  if (remoteEntries.length > 0 && typeof globalThis.fetch === 'function') {
    const settled = await Promise.allSettled(
      remoteEntries.map(async ([rName, entryUrl]) => {
        const res = await fetch(entryUrl, {
          signal: AbortSignal.timeout(timeoutMs),
        });
        if (!res.ok) return null;
        const manifest = await res.json();
        return { rName, baseUrl: getBaseUrl(entryUrl), manifest };
      }),
    );

    for (const item of settled) {
      if (item.status !== 'fulfilled' || !item.value) continue;
      const { rName, baseUrl, manifest } = item.value;

      for (const exp of manifest.exposes || []) {
        if (!exp?.key || !exp?.outFileName) continue;
        const cleanSub = String(exp.key).replace(/^\.\//, '');
        const spec = cleanSub ? `${rName}/${cleanSub}` : rName;
        if (!exposedImports[spec]) {
          exposedImports[spec] = resolveUrl(baseUrl, exp.outFileName);
        }
      }

      for (const sh of manifest.shared || []) {
        const pkg = sh.packageName;
        const url = resolveUrl(baseUrl, sh.outFileName);
        const existing = globalImports.get(pkg);
        if (!existing) {
          globalImports.set(pkg, {
            version: sh.version || '0.0.0',
            url,
            singleton: sh.singleton !== false,
            strictVersion: Boolean(sh.strictVersion),
            requiredVersion: sh.requiredVersion || '*',
            owner: rName,
          });
        } else if (sh.singleton !== false || existing.singleton) {
          if (compareSemver(sh.version, existing.version) > 0) {
            if (!(existing.strictVersion && !satisfiesRange(sh.version, existing.requiredVersion))) {
              globalImports.set(pkg, {
                version: sh.version || '0.0.0',
                url,
                singleton: true,
                strictVersion: Boolean(sh.strictVersion || existing.strictVersion),
                requiredVersion: sh.requiredVersion || existing.requiredVersion,
                owner: rName,
              });
            }
          }
        } else if (compareSemver(sh.version, existing.version) !== 0) {
          scopes[baseUrl] ??= {};
          scopes[baseUrl][pkg] = url;
        }
      }
    }
  }

  const imports = {};
  const eagerPreloads = [];
  for (const [pkg, info] of globalImports.entries()) {
    imports[pkg] = info.url;
    if (info.eager) {
      eagerPreloads.push(info.url);
    }
  }
  for (const [spec, url] of Object.entries(exposedImports)) {
    if (!imports[spec]) {
      imports[spec] = url;
    }
  }

  return {
    imports,
    ...(Object.keys(scopes).length > 0 ? { scopes } : {}),
    ...(eagerPreloads.length > 0 ? { eagerPreloads } : {}),
  };
}
