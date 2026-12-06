/**
 * @ngrs/module-federation — Browser + Node SSR Native Federation Runtime (~3.5 KB, zero deps)
 *
 * Compatible with the standard Native Federation `remoteEntry.json` manifest format:
 *   { name, shared: [{ packageName, outFileName, requiredVersion, version, singleton, strictVersion }], exposes: [{ key, outFileName }] }
 *
 * Enterprise capabilities:
 * - Fault-tolerant `initFederation()` (`Promise.allSettled`): offline remotes never crash the Host Shell.
 * - Automatic offline remote recovery + `fallback` module factory in `loadRemoteModule()`.
 * - Universal Node.js / SSR HTTP ESM loader caching remote chunks under `node_modules/.cache/ngrs-mf-ssr`
 *   so bare `@angular/*` imports resolve to the exact SSR Host singletons without experimental Node flags.
 */

const state = {
  initialized: false,
  importMap: { imports: {}, scopes: {} },
  remotes: new Map(),
  remoteStatuses: new Map(),
  eventSources: new Map(),
  ssrCachePromises: new Map(),
};

function parseSemver(v) {
  const m = String(v || '0.0.0')
    .trim()
    .replace(/^[~^>=<\s]+/, '')
    .match(/^(\d+)(?:\.(\d+))?(?:\.(\d+))?/);
  if (!m) return [0, 0, 0];
  return [Number(m[1] || 0), Number(m[2] || 0), Number(m[3] || 0)];
}

export function compareSemver(a, b) {
  const pa = parseSemver(a);
  const pb = parseSemver(b);
  for (let i = 0; i < 3; i++) {
    if (pa[i] !== pb[i]) return pa[i] - pb[i];
  }
  return 0;
}

export function satisfiesRange(version, range) {
  if (!range || range === '*' || range === 'auto') return true;
  const trimmed = String(range).trim();
  const [vMaj, vMin, vPat] = parseSemver(version);
  const [rMaj, rMin, rPat] = parseSemver(trimmed);
  if (trimmed.startsWith('^')) {
    if (rMaj > 0) return vMaj === rMaj && (vMin > rMin || (vMin === rMin && vPat >= rPat));
    return vMaj === 0 && vMin === rMin && vPat >= rPat;
  }
  if (trimmed.startsWith('~')) {
    return vMaj === rMaj && vMin === rMin && vPat >= rPat;
  }
  if (trimmed.startsWith('>=')) {
    return compareSemver(version, trimmed) >= 0;
  }
  return vMaj === rMaj && vMin === rMin && vPat === rPat;
}

function resolveUrl(baseUrl, relPath) {
  const cleanBase = baseUrl.endsWith('/') ? baseUrl : `${baseUrl}/`;
  const cleanRel = relPath.replace(/^\/+/, '');
  return `${cleanBase}${cleanRel}`;
}

function getBaseUrl(entryUrl) {
  const idx = entryUrl.lastIndexOf('/');
  return idx === -1 ? './' : entryUrl.slice(0, idx + 1);
}

function normalizeComparableUrl(rawUrl) {
  if (!rawUrl) return '';
  try {
    const base =
      typeof globalThis.document?.baseURI === 'string'
        ? globalThis.document.baseURI
        : typeof globalThis.location?.href === 'string'
          ? globalThis.location.href
          : 'http://localhost/';
    return new URL(rawUrl, base).href;
  } catch {
    return String(rawUrl);
  }
}

/**
 * Reads any `<script type="importmap">` already present in the DOM (e.g. server-injected
 * pre-module Import Map placed before `/@vite/client`) so `initFederation()` preserves pre-mapped
 * singletons and only injects delta mappings for newly discovered remotes!
 */
function readExistingDomImportMaps() {
  const imports = {};
  const scopes = {};
  if (typeof document === 'undefined' || typeof document.querySelectorAll !== 'function') {
    return { imports, scopes };
  }
  const scripts = document.querySelectorAll('script[type="importmap"]');
  for (let i = 0; i < scripts.length; i++) {
    try {
      const parsed = JSON.parse(scripts[i].textContent || '{}');
      if (parsed?.imports && typeof parsed.imports === 'object') {
        Object.assign(imports, parsed.imports);
      }
      if (parsed?.scopes && typeof parsed.scopes === 'object') {
        for (const [scopeKey, scopeMap] of Object.entries(parsed.scopes)) {
          if (scopeMap && typeof scopeMap === 'object') {
            scopes[scopeKey] = { ...(scopes[scopeKey] || {}), ...scopeMap };
          }
        }
      }
    } catch {}
  }
  return { imports, scopes };
}

/**
 * Fetches `remoteEntry.json` for host + all remotes, negotiates shared singleton versions,
 * and injects a W3C `<script type="importmap">` into `document.head` (when in a browser).
 *
 * Fault-tolerant by default (`strictRemotes: false`): if an individual remote is unreachable,
 * the Host Shell still boots cleanly and records the offline status in `getFederationHealth()`.
 *
 * @param {string | Record<string, string>} [manifestOrRemotes]
 * @param {{
 *   fetchImpl?: typeof fetch,
 *   hostRemoteEntry?: string | null,
 *   injectImportMap?: boolean,
 *   strictRemotes?: boolean,
 *   liveReload?: boolean,
 *   onRemoteUpdate?: (event: any) => void,
 *   onRemoteError?: (info: { remoteName: string, entryUrl: string, error: Error }) => void
 * }} [options]
 */
export async function initFederation(manifestOrRemotes = {}, options = {}) {
  const fetchFn = options.fetchImpl || globalThis.fetch;
  if (typeof fetchFn !== 'function') {
    throw new Error('[@ngrs/module-federation] globalThis.fetch is required for initFederation().');
  }

  /** @type {Record<string, string>} */
  let remotesMap = {};
  if (typeof manifestOrRemotes === 'string') {
    const res = await fetchFn(manifestOrRemotes);
    if (!res.ok) {
      throw new Error(
        `[@ngrs/module-federation] Failed to fetch federation manifest "${manifestOrRemotes}" (${res.status}).`,
      );
    }
    remotesMap = await res.json();
  } else if (manifestOrRemotes && typeof manifestOrRemotes === 'object') {
    remotesMap = { ...manifestOrRemotes };
  }

  const hostEntryUrl =
    options.hostRemoteEntry !== undefined ? options.hostRemoteEntry : './remoteEntry.json';

  /** @type {Array<{ name: string, baseUrl: string, manifest: any, isHost: boolean }>} */
  const loadedEntries = [];

  if (hostEntryUrl) {
    try {
      const resolvedHostUrl =
        typeof globalThis.location?.href === 'string'
          ? new URL(hostEntryUrl, globalThis.location.href).href
          : hostEntryUrl;
      if (
        Boolean(options.fetchImpl) ||
        /^https?:\/\//i.test(resolvedHostUrl) ||
        typeof globalThis.location?.href === 'string'
      ) {
        const hostRes = await fetchFn(resolvedHostUrl);
        if (hostRes.ok) {
          const hostManifest = await hostRes.json();
          loadedEntries.push({
            name: hostManifest.name || '__host__',
            baseUrl: getBaseUrl(resolvedHostUrl),
            manifest: hostManifest,
            isHost: true,
          });
        }
      }
    } catch {
      // Host may not have its own remoteEntry.json in pure shell or SSR mode
    }
  }

  const remoteEntries = Object.entries(remotesMap);
  const strictRemotes = options.strictRemotes === true;

  const settledRemotes = await Promise.allSettled(
    remoteEntries.map(async ([remoteName, entryUrl]) => {
      const res = await fetchFn(entryUrl);
      if (!res.ok) {
        throw new Error(
          `[@ngrs/module-federation] Failed to load remote "${remoteName}" from "${entryUrl}" (${res.status}).`,
        );
      }
      const manifest = await res.json();
      return {
        name: remoteName,
        entryUrl,
        baseUrl: getBaseUrl(entryUrl),
        manifest,
        isHost: false,
      };
    }),
  );

  for (let i = 0; i < settledRemotes.length; i++) {
    const outcome = settledRemotes[i];
    const [remoteName, entryUrl] = remoteEntries[i];
    if (outcome.status === 'fulfilled') {
      loadedEntries.push(outcome.value);
      state.remoteStatuses.set(remoteName, {
        status: 'healthy',
        entryUrl,
        error: null,
      });
    } else {
      const err =
        outcome.reason instanceof Error ? outcome.reason : new Error(String(outcome.reason));
      state.remoteStatuses.set(remoteName, {
        status: 'offline',
        entryUrl,
        error: err.message,
        fetchImpl: fetchFn,
      });
      if (strictRemotes) {
        throw err;
      }
      if (typeof options.onRemoteError === 'function') {
        options.onRemoteError({ remoteName, entryUrl, error: err });
      } else {
        console.warn(
          `[@ngrs/module-federation] Remote "${remoteName}" (${entryUrl}) is unreachable; continuing Shell startup in degraded mode. (${err.message})`,
        );
      }
    }
  }

  const domExisting = readExistingDomImportMaps();
  const mergedBaselineImports = {
    ...domExisting.imports,
    ...(state.importMap.imports || {}),
  };

  /** @type {Map<string, { version: string, url: string, singleton: boolean, strictVersion: boolean, requiredVersion: string, owner: string }>} */
  const globalImports = new Map(
    Object.entries(mergedBaselineImports).map(([pkg, url]) => [
      pkg,
      {
        version: '0.0.0',
        url,
        singleton: true,
        strictVersion: false,
        requiredVersion: '*',
        owner: '__existing__',
      },
    ]),
  );
  /** @type {Record<string, Record<string, string>>} */
  const scopes = {
    ...domExisting.scopes,
    ...(state.importMap.scopes || {}),
  };

  for (const entry of loadedEntries) {
    const { baseUrl, manifest, name } = entry;
    if (!entry.isHost) {
      const exposesMap = new Map();
      for (const exp of manifest.exposes || []) {
        exposesMap.set(exp.key, resolveUrl(baseUrl, exp.outFileName));
      }
      state.remotes.set(name, {
        baseUrl,
        manifest,
        exposes: exposesMap,
        fetchImpl: fetchFn,
      });
    }

    for (const sh of manifest.shared || []) {
      const pkg = sh.packageName;
      const url = resolveUrl(baseUrl, sh.outFileName);
      const existing = globalImports.get(pkg);
      if (!existing || existing.owner === '__existing__') {
        globalImports.set(pkg, {
          version: sh.version || '0.0.0',
          url,
          singleton: sh.singleton !== false,
          strictVersion: Boolean(sh.strictVersion),
          requiredVersion: sh.requiredVersion || '*',
          owner: name,
        });
      } else if (sh.singleton !== false || existing.singleton) {
        if (compareSemver(sh.version, existing.version) > 0) {
          if (existing.strictVersion && !satisfiesRange(sh.version, existing.requiredVersion)) {
            console.warn(
              `[@ngrs/module-federation] Version mismatch for singleton "${pkg}": "${existing.owner}" requires ${existing.requiredVersion} but "${name}" provides ${sh.version}.`,
            );
          } else {
            globalImports.set(pkg, {
              version: sh.version || '0.0.0',
              url,
              singleton: true,
              strictVersion: Boolean(sh.strictVersion || existing.strictVersion),
              requiredVersion: sh.requiredVersion || existing.requiredVersion,
              owner: name,
            });
          }
        } else if (sh.strictVersion && !satisfiesRange(existing.version, sh.requiredVersion)) {
          console.warn(
            `[@ngrs/module-federation] Version mismatch for singleton "${pkg}": "${name}" requires ${sh.requiredVersion} but "${existing.owner}" provides ${existing.version}.`,
          );
        }
      } else if (compareSemver(sh.version, existing.version) !== 0) {
        scopes[baseUrl] ??= {};
        scopes[baseUrl][pkg] = url;
      }
    }
  }

  /** @type {Record<string, string>} */
  const imports = {};
  for (const [pkg, info] of globalImports.entries()) {
    imports[pkg] = info.url;
  }
  // Also map `<remoteName>/<cleanExposedKey>` (e.g. `"shop/Routes"`) directly in the Import Map
  // so Webpack / `@nx/module-federation` style `import('shop/Routes')` works with zero code changes!
  for (const [remoteName, remoteObj] of state.remotes.entries()) {
    for (const [expKey, expUrl] of remoteObj.exposes.entries()) {
      const cleanSub = String(expKey).replace(/^\.\//, '');
      const fullRemoteSpec = cleanSub ? `${remoteName}/${cleanSub}` : remoteName;
      if (!imports[fullRemoteSpec]) {
        imports[fullRemoteSpec] = expUrl;
      }
    }
  }

  state.importMap = {
    imports,
    ...(Object.keys(scopes).length > 0 ? { scopes } : {}),
  };
  state.initialized = true;

  if (options.injectImportMap !== false && typeof document !== 'undefined' && document.head) {
    // If `<script type="importmap">` was already server-injected before `/@vite/client`, only emit
    // delta entries (newly discovered remote specifiers / remote-only shared libs) so browsers never
    // warn or reject re-declarations of already-resolved specifiers like `@angular/core`!
    const hasPreExistingMap = Object.keys(domExisting.imports).length > 0;
    let mapToInject = null;
    if (!hasPreExistingMap) {
      mapToInject = state.importMap;
    } else {
      const deltaImports = {};
      for (const [spec, targetUrl] of Object.entries(state.importMap.imports)) {
        const prevUrl = domExisting.imports[spec];
        if (!prevUrl) {
          deltaImports[spec] = targetUrl;
        } else if (normalizeComparableUrl(prevUrl) !== normalizeComparableUrl(targetUrl)) {
          // Only include changed URL if not already resolved by an active script; Chrome 133+ Multiple Import Maps
          // accepts unresolved updates and ignores resolved ones, while loadRemoteModule has Blob fallback.
          deltaImports[spec] = targetUrl;
        }
      }
      const deltaScopes = {};
      for (const [scopeUrl, scopeEntries] of Object.entries(state.importMap.scopes || {})) {
        const prevScope = domExisting.scopes[scopeUrl] || {};
        for (const [spec, targetUrl] of Object.entries(scopeEntries || {})) {
          if (
            !prevScope[spec] ||
            normalizeComparableUrl(prevScope[spec]) !== normalizeComparableUrl(targetUrl)
          ) {
            deltaScopes[scopeUrl] ??= {};
            deltaScopes[scopeUrl][spec] = targetUrl;
          }
        }
      }
      if (Object.keys(deltaImports).length > 0 || Object.keys(deltaScopes).length > 0) {
        mapToInject = {
          ...(Object.keys(deltaImports).length > 0 ? { imports: deltaImports } : {}),
          ...(Object.keys(deltaScopes).length > 0 ? { scopes: deltaScopes } : {}),
        };
      }
    }

    if (mapToInject) {
      const script = document.createElement('script');
      script.type = 'importmap';
      script.setAttribute?.('data-ngrs-mf', hasPreExistingMap ? 'dynamic-delta' : 'dynamic');
      script.textContent = JSON.stringify(mapToInject);
      document.head.appendChild(script);
    }
  }

  if (options.liveReload !== false && typeof globalThis.EventSource === 'function') {
    if (!globalThis.__ngrsMfHot) {
      const listeners = new Map();
      globalThis.__ngrsMfHot = {
        on(event, fn) {
          let set = listeners.get(event);
          if (!set) {
            set = new Set();
            listeners.set(event, set);
          }
          set.add(fn);
        },
        off(event, fn) {
          listeners.get(event)?.delete(fn);
        },
        emit(event, data) {
          const set = listeners.get(event);
          if (!set) return;
          for (const fn of set) {
            try {
              fn(data);
            } catch (err) {
              console.error('[@ngrs/module-federation] Component HMR error:', err);
            }
          }
        },
      };
    }

    const globalSseSet = (globalThis.__ngrsMfSseRemotes ??= new Set());
    for (const [remoteName, remoteInfo] of state.remotes.entries()) {
      const devHmrPath = remoteInfo.manifest?.devHmr;
      if (!devHmrPath || state.eventSources.has(remoteName) || globalSseSet.has(remoteName)) {
        continue;
      }
      globalSseSet.add(remoteName);
      try {
        const sseUrl = resolveUrl(remoteInfo.baseUrl, devHmrPath);
        const es = new globalThis.EventSource(sseUrl);

        es.addEventListener('mfe-hmr', (ev) => {
          let payload = { type: 'mfe-hmr', remoteName, updates: [], timestamp: Date.now() };
          try {
            payload = { ...payload, ...JSON.parse(ev.data || '{}') };
          } catch {}
          for (const upd of payload.updates || []) {
            globalThis.__ngrsMfHot.emit('angular:component-update', upd);
          }
          if (
            typeof globalThis.window !== 'undefined' &&
            typeof globalThis.CustomEvent === 'function'
          ) {
            globalThis.window.dispatchEvent(
              new globalThis.CustomEvent('ngrs:remote-hmr', { detail: payload }),
            );
          }
        });

        es.addEventListener('mfe-update', (ev) => {
          let payload = { type: 'mfe-update', remoteName, timestamp: Date.now() };
          try {
            payload = { ...payload, ...JSON.parse(ev.data || '{}') };
          } catch {}
          remoteInfo.revision = payload.timestamp || Date.now();
          if (
            typeof globalThis.window !== 'undefined' &&
            typeof globalThis.CustomEvent === 'function'
          ) {
            globalThis.window.dispatchEvent(
              new globalThis.CustomEvent('ngrs:remote-update', { detail: payload }),
            );
          }
          if (typeof options.onRemoteUpdate === 'function') {
            options.onRemoteUpdate(payload);
          } else if (typeof globalThis.location?.reload === 'function') {
            globalThis.location.reload();
          }
        });
        state.eventSources.set(remoteName, es);
      } catch {
        // Ignore EventSource connection issues in non-browser environments
      }
    }
  }

  return state.importMap;
}

const RELATIVE_IMPORT_SPEC_RE =
  /((?:import|export)\s+(?:[^'"\n;]*?\s+from\s+)?['"]|import\s*\(\s*['"])(\.\.?\/[^'"]+)(['"])/g;

async function stageHttpModuleForNodeSSR(moduleUrl, remoteName, fetchFn) {
  if (state.ssrCachePromises.has(moduleUrl)) {
    return state.ssrCachePromises.get(moduleUrl);
  }

  const promise = (async () => {
    const nodeImport = (spec) => import(/* @vite-ignore */ `node:${spec}`);
    const [{ mkdir, writeFile }, path, { pathToFileURL }, { createHash }] = await Promise.all([
      nodeImport('fs/promises'),
      nodeImport('path'),
      nodeImport('url'),
      nodeImport('crypto'),
    ]);

    const res = await fetchFn(moduleUrl);
    if (!res.ok) {
      throw new Error(
        `[@ngrs/module-federation] SSR fetch failed for "${moduleUrl}" (${res.status}).`,
      );
    }
    let code = await res.text();

    // Stage inside `<cwd>/node_modules/.cache/ngrs-mf-ssr/<remote>` so bare `@angular/*` imports
    // resolve directly to the SSR Host's `node_modules` singleton instances!
    const safeRemote = String(remoteName || 'remote').replace(/[^a-zA-Z0-9_-]/g, '_');
    const cacheDir = path.join(process.cwd(), 'node_modules', '.cache', 'ngrs-mf-ssr', safeRemote);
    await mkdir(cacheDir, { recursive: true });

    const cleanUrl = moduleUrl.split(/[?#]/)[0];
    const baseName = path.basename(cleanUrl).replace(/\.(?:js|mjs)$/i, '');
    const hash = createHash('sha1').update(moduleUrl).digest('hex').slice(0, 10);
    const localPath = path.join(cacheDir, `${baseName}-${hash}.mjs`);

    // Recursively stage relative `./chunk.js` dependencies referenced by the remote module
    const discoveredRel = new Set();
    for (const m of code.matchAll(RELATIVE_IMPORT_SPEC_RE)) {
      if (m[2]) discoveredRel.add(m[2]);
    }

    if (discoveredRel.size > 0) {
      const replacementMap = new Map();
      await Promise.all(
        [...discoveredRel].map(async (relSpec) => {
          const childUrl = new URL(relSpec, moduleUrl).href;
          const childLocalUrl = await stageHttpModuleForNodeSSR(childUrl, remoteName, fetchFn);
          replacementMap.set(relSpec, childLocalUrl);
        }),
      );
      code = code.replace(RELATIVE_IMPORT_SPEC_RE, (full, pre, spec, post) => {
        const mapped = replacementMap.get(spec);
        return mapped ? `${pre}${mapped}${post}` : full;
      });
    }

    await writeFile(localPath, code, 'utf8');
    return pathToFileURL(localPath).href;
  })();

  state.ssrCachePromises.set(moduleUrl, promise);
  return promise;
}

const BARE_OR_REL_IMPORT_RE =
  /((?:import|export)\s+(?:[^'"\n;]*?\s+from\s+)?['"]|import\s*\(\s*['"])([^'"\n]+)(['"])/g;

const browserBlobCache = new Map();

/**
 * Fallback loader for older browsers (< Chrome 133 / < Safari 18.4 / < Firefox 138) that reject
 * post-module dynamic `<script type="importmap">` when a remote registered dynamically at runtime
 * imports a specifier that was not in the initial server-injected `<script type="importmap">`.
 */
async function importBrowserModuleWithImportMapFallback(moduleUrl, fetchFn) {
  if (browserBlobCache.has(moduleUrl)) {
    return browserBlobCache.get(moduleUrl);
  }
  const promise = (async () => {
    const res = await fetchFn(moduleUrl);
    if (!res.ok) {
      throw new Error(`[@ngrs/module-federation] Failed to fetch "${moduleUrl}" (${res.status}).`);
    }
    let code = await res.text();
    const relSpecs = new Set();
    for (const m of code.matchAll(BARE_OR_REL_IMPORT_RE)) {
      if (m[2] && (m[2].startsWith('./') || m[2].startsWith('../'))) {
        relSpecs.add(m[2]);
      }
    }
    const relBlobUrls = new Map();
    await Promise.all(
      [...relSpecs].map(async (rel) => {
        const absChild = new URL(rel, moduleUrl).href;
        const childBlob = await importBrowserModuleWithImportMapFallback(absChild, fetchFn);
        relBlobUrls.set(rel, childBlob);
      }),
    );

    const importMapEntries = state.importMap?.imports || {};
    code = code.replace(BARE_OR_REL_IMPORT_RE, (full, pre, spec, post) => {
      if (relBlobUrls.has(spec)) {
        return `${pre}${relBlobUrls.get(spec)}${post}`;
      }
      const mapped = importMapEntries[spec];
      if (mapped) {
        const absMapped = normalizeComparableUrl(mapped);
        return `${pre}${absMapped}${post}`;
      }
      return full;
    });

    const blob = new Blob([code], { type: 'text/javascript' });
    return URL.createObjectURL(blob);
  })();

  browserBlobCache.set(moduleUrl, promise);
  return promise;
}

/**
 * Dynamically loads an exposed module from a registered remote (or ad-hoc `remoteEntry` URL),
 * supporting both Browser Import Maps and Node.js SSR, automatic recovery of offline remotes,
 * and optional graceful `fallback` modules.
 *
 * @param {string | { remoteName?: string, remoteEntry?: string, exposedModule: string, fallback?: any, fetchImpl?: typeof fetch }} remoteNameOrOptions
 * @param {string} [exposedModuleArg]
 * @param {{ fallback?: any, fetchImpl?: typeof fetch }} [extraOptions]
 */
export async function loadRemoteModule(remoteNameOrOptions, exposedModuleArg, extraOptions = {}) {
  let remoteName = '';
  let exposedModule = '';
  let remoteEntry = '';
  let fallback = extraOptions?.fallback;
  let customFetch = extraOptions?.fetchImpl;

  if (typeof remoteNameOrOptions === 'string') {
    remoteName = remoteNameOrOptions;
    exposedModule = exposedModuleArg || '';
  } else if (remoteNameOrOptions && typeof remoteNameOrOptions === 'object') {
    remoteName = remoteNameOrOptions.remoteName || '';
    exposedModule = remoteNameOrOptions.exposedModule || '';
    remoteEntry = remoteNameOrOptions.remoteEntry || '';
    if (remoteNameOrOptions.fallback !== undefined) {
      fallback = remoteNameOrOptions.fallback;
    }
    if (remoteNameOrOptions.fetchImpl) {
      customFetch = remoteNameOrOptions.fetchImpl;
    }
  }

  const resolveFallbackOrThrow = async (err) => {
    if (fallback !== undefined) {
      return typeof fallback === 'function' ? await fallback(err) : fallback;
    }
    throw err;
  };

  try {
    if (remoteEntry && !state.remotes.has(remoteName || remoteEntry)) {
      await initFederation(
        { [remoteName || remoteEntry]: remoteEntry },
        { hostRemoteEntry: null, strictRemotes: true, fetchImpl: customFetch },
      );
      if (!remoteName) remoteName = remoteEntry;
    }

    // Automatic recovery retry if the remote was offline at `initFederation()` startup!
    if (!state.remotes.has(remoteName) && state.remoteStatuses.get(remoteName)?.status === 'offline') {
      const prevStatus = state.remoteStatuses.get(remoteName);
      await initFederation(
        { [remoteName]: prevStatus.entryUrl },
        {
          hostRemoteEntry: null,
          strictRemotes: true,
          fetchImpl: customFetch || prevStatus.fetchImpl,
        },
      );
    }

    const remote = state.remotes.get(remoteName);
    if (!remote) {
      const isOffline = state.remoteStatuses.get(remoteName)?.status === 'offline';
      throw new Error(
        isOffline
          ? `[@ngrs/module-federation] Offline remote "${remoteName}".`
          : `[@ngrs/module-federation] Unknown remote "${remoteName}". Did you call initFederation() first?`,
      );
    }

    const normalizedKey = exposedModule.startsWith('./') ? exposedModule : `./${exposedModule}`;
    const baseTargetUrl = remote.exposes.get(exposedModule) || remote.exposes.get(normalizedKey);
    if (!baseTargetUrl) {
      throw new Error(
        `[@ngrs/module-federation] Remote "${remoteName}" does not expose "${exposedModule}". Available: ${[...remote.exposes.keys()].join(', ')}`,
      );
    }
    const targetUrl = remote.revision
      ? `${baseTargetUrl}${baseTargetUrl.includes('?') ? '&' : '?'}t=${remote.revision}`
      : baseTargetUrl;

    // Node.js SSR / Prerender execution path (no DOM `<script type="importmap">`)
    const isNodeSSR =
      typeof document === 'undefined' &&
      typeof process !== 'undefined' &&
      Boolean(process.versions?.node) &&
      /^https?:\/\//i.test(targetUrl);

    if (isNodeSSR) {
      const fetchFn = customFetch || remote.fetchImpl || globalThis.fetch;
      const localFileUrl = await stageHttpModuleForNodeSSR(targetUrl, remoteName, fetchFn);
      return await import(/* @vite-ignore */ localFileUrl);
    }

    try {
      return await import(/* @vite-ignore */ targetUrl);
    } catch (importErr) {
      const msg = String(importErr?.message || importErr || '');
      if (
        typeof Blob !== 'undefined' &&
        typeof URL?.createObjectURL === 'function' &&
        (msg.includes('Failed to resolve module specifier') ||
          msg.includes('Relative references must start with') ||
          msg.includes('not a valid URL'))
      ) {
        const fetchFn = customFetch || remote.fetchImpl || globalThis.fetch;
        const blobUrl = await importBrowserModuleWithImportMapFallback(targetUrl, fetchFn);
        return await import(/* @vite-ignore */ blobUrl);
      }
      throw importErr;
    }
  } catch (err) {
    return resolveFallbackOrThrow(err);
  }
}

export function getRemoteStatus(remoteName) {
  return state.remoteStatuses.get(remoteName) || { status: 'unknown', entryUrl: null, error: null };
}

export function getFederationHealth() {
  const healthy = [];
  const offline = [];
  for (const [remoteName, info] of state.remoteStatuses.entries()) {
    if (info.status === 'healthy') {
      healthy.push(remoteName);
    } else {
      offline.push({ remoteName, entryUrl: info.entryUrl, error: info.error });
    }
  }
  return { healthy, offline };
}

export function getFederationState() {
  return state;
}

export function resetFederationState() {
  state.initialized = false;
  state.importMap = { imports: {}, scopes: {} };
  state.remotes.clear();
  state.remoteStatuses.clear();
  state.ssrCachePromises.clear();
  for (const es of state.eventSources.values()) {
    try {
      es.close?.();
    } catch {}
  }
  state.eventSources.clear();
}
