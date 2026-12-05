/**
 * @ngrs/module-federation — Browser-native ESM + Import Maps Federation Runtime (~2.5 KB, zero deps)
 *
 * Compatible with the standard Native Federation `remoteEntry.json` manifest format:
 *   { name, shared: [{ packageName, outFileName, requiredVersion, version, singleton, strictVersion }], exposes: [{ key, outFileName }] }
 */

/** @type {{ initialized: boolean, importMap: { imports: Record<string, string>, scopes: Record<string, Record<string, string>> }, remotes: Map<string, { baseUrl: string, manifest: any, exposes: Map<string, string> }> }} */
const state = {
  initialized: false,
  importMap: { imports: {}, scopes: {} },
  remotes: new Map(),
  eventSources: new Map(),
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

/**
 * Fetches `remoteEntry.json` for host + all remotes, negotiates shared singleton versions,
 * and injects a W3C `<script type="importmap">` into `document.head`.
 *
 * @param {string | Record<string, string>} [manifestOrRemotes]
 * @param {{ fetchImpl?: typeof fetch, hostRemoteEntry?: string | null, injectImportMap?: boolean }} [options]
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
    } catch {
      // Host may not have its own remoteEntry.json in pure shell mode
    }
  }

  const remoteEntries = Object.entries(remotesMap);
  const fetchedRemotes = await Promise.all(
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
        baseUrl: getBaseUrl(entryUrl),
        manifest,
        isHost: false,
      };
    }),
  );
  loadedEntries.push(...fetchedRemotes);

  /** @type {Map<string, { version: string, url: string, singleton: boolean, strictVersion: boolean, requiredVersion: string, owner: string }>} */
  const globalImports = new Map();
  /** @type {Record<string, Record<string, string>>} */
  const scopes = {};

  for (const entry of loadedEntries) {
    const { baseUrl, manifest, name } = entry;
    if (!entry.isHost) {
      const exposesMap = new Map();
      for (const exp of manifest.exposes || []) {
        exposesMap.set(exp.key, resolveUrl(baseUrl, exp.outFileName));
      }
      state.remotes.set(name, { baseUrl, manifest, exposes: exposesMap });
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
          owner: name,
        });
      } else if (sh.singleton !== false || existing.singleton) {
        // Singleton negotiation: prefer higher semver; validate strictVersion if requested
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
        // Non-singleton with different version: isolate via Import Map scope!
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

  state.importMap = {
    imports,
    ...(Object.keys(scopes).length > 0 ? { scopes } : {}),
  };
  state.initialized = true;

  if (options.injectImportMap !== false && typeof document !== 'undefined' && document.head) {
    const script = document.createElement('script');
    script.type = 'importmap';
    script.textContent = JSON.stringify(state.importMap);
    document.head.appendChild(script);
  }

  // Subscribe to cross-origin dev SSE streams (`/@ngrs/mf-hmr`) exposed by remote dev-servers
  if (options.liveReload !== false && typeof globalThis.EventSource === 'function') {
    // Initialize lightweight HMR event bus for cross-origin Angular Component HMR (`ɵɵreplaceMetadata`)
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

    for (const [remoteName, remoteInfo] of state.remotes.entries()) {
      const devHmrPath = remoteInfo.manifest?.devHmr;
      if (!devHmrPath || state.eventSources.has(remoteName)) continue;
      try {
        const sseUrl = resolveUrl(remoteInfo.baseUrl, devHmrPath);
        const es = new globalThis.EventSource(sseUrl);

        // True Angular Component HMR (`.html` / `.scss` hot-swap via `ɵɵreplaceMetadata`, zero F5!)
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

        // Full module rebuild (`.ts` logic edits -> soft `onRemoteUpdate` or Shell auto-reload)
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

/**
 * Dynamically loads an exposed module from a registered remote (or ad-hoc `remoteEntry` URL).
 *
 * @param {string | { remoteName?: string, remoteEntry?: string, exposedModule: string }} remoteNameOrOptions
 * @param {string} [exposedModuleArg]
 */
export async function loadRemoteModule(remoteNameOrOptions, exposedModuleArg) {
  let remoteName = '';
  let exposedModule = '';
  let remoteEntry = '';

  if (typeof remoteNameOrOptions === 'string') {
    remoteName = remoteNameOrOptions;
    exposedModule = exposedModuleArg || '';
  } else if (remoteNameOrOptions && typeof remoteNameOrOptions === 'object') {
    remoteName = remoteNameOrOptions.remoteName || '';
    exposedModule = remoteNameOrOptions.exposedModule || '';
    remoteEntry = remoteNameOrOptions.remoteEntry || '';
  }

  if (remoteEntry && !state.remotes.has(remoteName || remoteEntry)) {
    await initFederation({ [remoteName || remoteEntry]: remoteEntry }, { hostRemoteEntry: null });
    if (!remoteName) remoteName = remoteEntry;
  }

  const remote = state.remotes.get(remoteName);
  if (!remote) {
    throw new Error(
      `[@ngrs/module-federation] Unknown remote "${remoteName}". Did you call initFederation() first?`,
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

  return import(/* @vite-ignore */ targetUrl);
}

export function getFederationState() {
  return state;
}

export function resetFederationState() {
  state.initialized = false;
  state.importMap = { imports: {}, scopes: {} };
  state.remotes.clear();
  for (const es of state.eventSources.values()) {
    try {
      es.close?.();
    } catch {}
  }
  state.eventSources.clear();
}
