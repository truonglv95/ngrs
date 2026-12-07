import fs from 'node:fs';
import path from 'node:path';
import {
  createConsoleLogger,
  interpolateNxTokens,
  loadWorkspace,
  normalizeApplicationOptions,
  parseTargetString,
  resolveProjectName,
  resolveTargetOptions,
  serveApplication,
} from '@ngrs/build';
import { isInlineComponentHmrCompatible } from '@ngrs/vite';
import { loadFederationConfig, resolveSharedDependencies } from '../../config.mjs';
import {
  buildDevServerPreModuleImportMap,
  discoverWorkspaceManifestRemotes,
  injectPreModuleImportMap,
} from '../../import-map-html.mjs';
import { createLazyDevSharedBundler } from '../../shared-bundler.mjs';
import { bundleExposedModules } from '../build/index.mjs';

/**
 * Serves an Angular Native Federation Host or Remote with Vite 8, full CORS support,
 * live `/remoteEntry.json`, lazy on-demand `/@ngrs/shared/<file>.js`, live-rebuilt
 * `/@ngrs/exposed/<file>.js`, and cross-origin SSE `/@ngrs/mf-hmr` notifications for Shell reload.
 */
export async function* serveFederation(options = {}, context = {}) {
  const workspaceRoot = path.resolve(
    context?.workspaceRoot || context?.root || options?.workspaceRoot || process.cwd(),
  );
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose ?? context?.isVerbose));

  const loaded = context?.projectsConfigurations?.projects
    ? {
        workspaceRoot,
        workspace: {
          version: context.projectsConfigurations.version ?? 2,
          defaultProject: context.nxJsonConfiguration?.defaultProject,
          projects: context.projectsConfigurations.projects,
          nxJson: context.nxJsonConfiguration,
          _workspaceRoot: workspaceRoot,
        },
      }
    : await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(
    loaded.workspace,
    context?.target?.project || context?.projectName || options?.project,
  );
  const serveProjectMeta = loaded.workspace.projects[projectName] || {};
  const serveTargets = serveProjectMeta.architect || serveProjectMeta.targets || {};
  const serveTargetName = context?.target?.target || context?.targetName || 'serve';
  const requestedConfig =
    context?.target?.configuration || context?.configurationName || options?.configuration;
  const baseServeTargetOpts = serveTargets[serveTargetName]
    ? resolveTargetOptions(
        loaded.workspace,
        {
          project: projectName,
          target: serveTargetName,
          ...(requestedConfig ? { configuration: requestedConfig } : {}),
        },
        'development',
      )
    : {};
  const effectiveServeOpts = interpolateNxTokens(
    {
      ...baseServeTargetOpts,
      ...options,
    },
    {
      projectRoot: serveProjectMeta.root ?? '',
      projectName,
      workspaceRoot: loaded.workspaceRoot,
    },
  );

  const buildTargetSpec = parseTargetString(
    effectiveServeOpts.buildTarget || `${projectName}:build`,
    projectName,
    'build',
  );
  const targetProjectMeta = loaded.workspace.projects[buildTargetSpec.project] || {};
  const targets = targetProjectMeta.architect || targetProjectMeta.targets || {};
  const resolvedBuildOpts = targets[buildTargetSpec.target]
    ? interpolateNxTokens(
        resolveTargetOptions(loaded.workspace, buildTargetSpec, 'development'),
        {
          projectRoot: targetProjectMeta.root ?? '',
          projectName: buildTargetSpec.project,
          workspaceRoot: loaded.workspaceRoot,
        },
      )
    : {};

  const appOptions = normalizeApplicationOptions(
    {
      optimization: false,
      sourceMap: true,
      outputHashing: 'none',
      ...resolvedBuildOpts,
    },
    targetProjectMeta,
    loaded.workspaceRoot,
    buildTargetSpec.project,
  );

  const { config: fedConfig } = await loadFederationConfig(
    loaded.workspaceRoot,
    appOptions.projectRoot,
    effectiveServeOpts.federationConfig,
  );
  const sharedMap = resolveSharedDependencies(fedConfig, {
    workspaceRoot: loaded.workspaceRoot,
    projectRoot: appOptions.projectRoot,
    tsconfigPath: appOptions.tsconfigPath,
  });
  const sharedSpecs = Object.keys(sharedMap);
  const remoteName = fedConfig.name || projectName;
  const hasExposes = Object.keys(fedConfig.exposes || {}).length > 0;

  const effectiveBundler =
    effectiveServeOpts.bundler === 'vite'
      ? 'vite'
      : effectiveServeOpts.bundler === 'bun' || effectiveServeOpts.bun || appOptions.bundler === 'bun'
        ? 'bun'
        : undefined;

  const [
    { sharedManifestEntries, getSharedFileCode },
    initialExposed,
  ] = await Promise.all([
    createLazyDevSharedBundler({
      sharedMap,
      workspaceRoot: loaded.workspaceRoot,
      projectRoot: appOptions.projectRoot,
      urlPrefix: '@ngrs/shared',
      bundler: effectiveBundler,
    }),
    bundleExposedModules({
      exposes: fedConfig.exposes,
      sharedSpecs,
      appOptions: { ...appOptions, ...(effectiveBundler ? { bundler: effectiveBundler } : {}) },
      outDir: null,
      dev: true,
      urlPrefix: '@ngrs/exposed',
      bundler: effectiveBundler,
    }),
  ]);

  let exposedManifestEntries = initialExposed.exposedManifestEntries;
  let exposedFilesOnDisk = initialExposed.exposedFilesOnDisk;
  let exposedCompiler = initialExposed.compiler || null;
  /** @type {Map<string, string>} encodedHmrId -> ESM update module */
  const activeHmrUpdates = new Map();

  const buildRemoteEntryJson = () =>
    JSON.stringify(
      {
        name: remoteName,
        ...(hasExposes ? { devHmr: '@ngrs/mf-hmr' } : {}),
        shared: sharedManifestEntries,
        exposes: exposedManifestEntries,
      },
      null,
      2,
    );

  let remoteEntryJson = buildRemoteEntryJson();

  /** @type {Set<import('node:http').ServerResponse>} */
  const sseClients = new Set();
  /** @type {Set<ReadableStreamDefaultController<Uint8Array>>} */
  const webSseControllers = new Set();
  const textEncoder = new TextEncoder();

  const broadcastSseEvent = (eventName, payload) => {
    const frame = `event: ${eventName}\ndata: ${JSON.stringify(payload)}\n\n`;
    for (const clientRes of sseClients) {
      try {
        if (!clientRes.writableEnded) {
          clientRes.write(frame);
        }
      } catch {
        sseClients.delete(clientRes);
      }
    }
    if (webSseControllers.size > 0) {
      const encoded = textEncoder.encode(frame);
      for (const ctrl of webSseControllers) {
        try {
          ctrl.enqueue(encoded);
        } catch {
          webSseControllers.delete(ctrl);
        }
      }
    }
  };

  let exposedWatcher = null;
  let rebuildTimer = null;
  let rebuildInFlight = null;
  let rebuildQueuedFile = null;

  const triggerExposedRebuild = async (changedFile, watchBaseDir) => {
    if (rebuildInFlight) {
      rebuildQueuedFile = changedFile;
      return;
    }
    rebuildInFlight = (async () => {
      try {
        const rawAbsChanged = watchBaseDir ? path.resolve(watchBaseDir, changedFile) : changedFile;
        let absChanged = rawAbsChanged;
        try {
          absChanged = fs.realpathSync(rawAbsChanged);
        } catch {}
        const isTemplateOrStyle = /\.(?:html?|scss|sass|css)$/i.test(changedFile);
        const isTsFile = /\.[cm]?tsx?$/i.test(changedFile) && !/\.d\.[cm]?ts$/i.test(changedFile);

        // Fast path: True Angular Component HMR (`ɵɵreplaceMetadata`) for .html / .scss / .css AND
        // inline `@Component({ template, styles })` edits inside `.ts` files!
        if (
          (isTemplateOrStyle || isTsFile) &&
          exposedCompiler &&
          typeof exposedCompiler.rebuild === 'function'
        ) {
          const prevJs = isTsFile
            ? (exposedCompiler.getEmittedJs?.(absChanged) ??
              exposedCompiler.getEmittedJs?.(rawAbsChanged) ??
              exposedCompiler.getEmittedModule?.(absChanged)?.code ??
              '')
            : '';
          const prevIds = isTsFile
            ? exposedCompiler.getHmrIdsForFile?.(absChanged) ||
              exposedCompiler.getHmrIdsForFile?.(rawAbsChanged) ||
              []
            : [];

          const rebuildRes = exposedCompiler.rebuild([absChanged]);
          const hasRebuildErrors = (rebuildRes?.diagnostics || []).some(
            (d) => d.category === 'error',
          );
          const nextJs =
            isTsFile && !hasRebuildErrors
              ? (exposedCompiler.getEmittedJs?.(absChanged) ??
                exposedCompiler.getEmittedJs?.(rawAbsChanged) ??
                exposedCompiler.getEmittedModule?.(absChanged)?.code ??
                '')
              : '';
          const nextIds =
            isTsFile && !hasRebuildErrors
              ? exposedCompiler.getHmrIdsForFile?.(absChanged) ||
                exposedCompiler.getHmrIdsForFile?.(rawAbsChanged) ||
                []
              : [];
          const canComponentHmr =
            rebuildRes &&
            !hasRebuildErrors &&
            (isTemplateOrStyle ||
              isInlineComponentHmrCompatible(prevJs, nextJs, prevIds, nextIds));

          if (canComponentHmr) {
            const hmrUpdates = [];
            const timestamp = Date.now();
            const candidateOwners = new Set(
              isTsFile
                ? [absChanged, rawAbsChanged]
                : [
                    ...(exposedCompiler.getOwnersForResource?.(absChanged) || []),
                    ...(exposedCompiler.getOwnersForResource?.(rawAbsChanged) || []),
                  ],
            );
            for (const emittedFile of rebuildRes.emittedFiles || []) {
              const rawPath =
                typeof emittedFile === 'string'
                  ? emittedFile
                  : emittedFile?.sourcePath || emittedFile?.path || '';
              if (!rawPath) continue;
              candidateOwners.add(rawPath.replace(/\.[cm]?js$/, '.ts'));
              candidateOwners.add(rawPath);
            }
            for (const owner of candidateOwners) {
              const ids = exposedCompiler.getHmrIdsForFile?.(owner) || [];
              for (const hmrId of ids) {
                const modCode = exposedCompiler.getHmrUpdateModule?.(hmrId);
                if (modCode && !hmrUpdates.some((u) => u.id === hmrId)) {
                  let decodedId = hmrId;
                  try {
                    decodedId = decodeURIComponent(hmrId);
                  } catch {}
                  activeHmrUpdates.set(hmrId, modCode);
                  activeHmrUpdates.set(decodedId, modCode);
                  hmrUpdates.push({ id: hmrId, timestamp });
                }
              }
            }
            if (hmrUpdates.length > 0) {
              // Refresh exposed chunks with the updated compiler in background so future loads stay fresh
              const next = await bundleExposedModules({
                exposes: fedConfig.exposes,
                sharedSpecs,
                appOptions: { ...appOptions, ...(effectiveBundler ? { bundler: effectiveBundler } : {}) },
                outDir: null,
                dev: true,
                urlPrefix: '@ngrs/exposed',
                existingCompiler: exposedCompiler,
                bundler: effectiveBundler,
              });
              exposedManifestEntries = next.exposedManifestEntries;
              exposedFilesOnDisk = next.exposedFilesOnDisk;
              remoteEntryJson = buildRemoteEntryJson();
              broadcastSseEvent('mfe-hmr', {
                type: 'mfe-hmr',
                remoteName,
                file: changedFile,
                updates: hmrUpdates,
                timestamp,
              });
              return;
            }
          }
        }

        const next = await bundleExposedModules({
          exposes: fedConfig.exposes,
          sharedSpecs,
          appOptions: { ...appOptions, ...(effectiveBundler ? { bundler: effectiveBundler } : {}) },
          outDir: null,
          dev: true,
          urlPrefix: '@ngrs/exposed',
          bundler: effectiveBundler,
        });
        exposedManifestEntries = next.exposedManifestEntries;
        exposedFilesOnDisk = next.exposedFilesOnDisk;
        if (next.compiler) exposedCompiler = next.compiler;
        remoteEntryJson = buildRemoteEntryJson();
        broadcastSseEvent('mfe-update', {
          type: 'mfe-update',
          remoteName,
          file: changedFile,
          timestamp: Date.now(),
        });
      } catch (err) {
        logger.error?.(
          `[@ngrs/module-federation] Failed to rebuild exposed modules for "${remoteName}": ${err?.message || err}`,
        );
      } finally {
        rebuildInFlight = null;
        if (rebuildQueuedFile !== null) {
          const queued = rebuildQueuedFile;
          rebuildQueuedFile = null;
          triggerExposedRebuild(queued, watchBaseDir);
        }
      }
    })();
    await rebuildInFlight;
  };

  if (hasExposes && options.watch !== false) {
    const watchDir = fs.existsSync(appOptions.projectSourceRoot)
      ? appOptions.projectSourceRoot
      : appOptions.projectRoot;
    if (watchDir && fs.existsSync(watchDir)) {
      try {
        exposedWatcher = fs.watch(watchDir, { recursive: true }, (_event, filename) => {
          if (!filename) return;
          const norm = String(filename).replace(/\\/g, '/');
          if (
            norm.includes('node_modules/') ||
            norm.startsWith('dist/') ||
            norm.startsWith('.angular/') ||
            norm.startsWith('.nx/') ||
            norm.startsWith('.git/')
          ) {
            return;
          }
          clearTimeout(rebuildTimer);
          rebuildTimer = setTimeout(() => {
            triggerExposedRebuild(norm, watchDir);
          }, 80);
        });
      } catch {
        // Ignore fs.watch unsupported environments
      }
    }
  }

  /** @type {Array<() => Promise<void>>} */
  const childRemoteClosers = [];

  // Auto-start workspace remotes (`remotes: ['shop', 'cart']`) when serving a Host shell, matching
  // `@nx/angular:module-federation-dev-server` ergonomics (`nx serve shell` boots remotes automatically!).
  if (
    options.devRemotes !== false &&
    !options._isAutoStartedRemote &&
    Array.isArray(fedConfig.remotes) &&
    fedConfig.remotes.length > 0
  ) {
    const initialRemoteUrls = discoverWorkspaceManifestRemotes(
      loaded.workspaceRoot,
      appOptions.projectRoot,
      fedConfig.rawRemotes ?? fedConfig.remotes,
      loaded.workspace?.projects,
    );
    for (const rName of fedConfig.remotes) {
      if (rName === projectName || !loaded.workspace?.projects?.[rName]) continue;
      const expectedEntryUrl = initialRemoteUrls[rName];
      let alreadyRunning = false;
      if (expectedEntryUrl && typeof globalThis.fetch === 'function') {
        try {
          const probe = await fetch(expectedEntryUrl, { signal: AbortSignal.timeout(150) });
          if (probe.ok) alreadyRunning = true;
        } catch {}
      }
      if (!alreadyRunning) {
        const rProj = loaded.workspace.projects[rName];
        const rServeOpts = rProj?.targets?.serve?.options || rProj?.architect?.serve?.options || {};
        const childIter = serveFederation(
          {
            port: rServeOpts.port ?? 0,
            host: options.host || rServeOpts.host || 'localhost',
            bundler: effectiveBundler,
            watch: options.watch,
            _isAutoStartedRemote: true,
          },
          {
            workspaceRoot: loaded.workspaceRoot,
            target: { project: rName, target: 'serve' },
            logger,
          },
        );
        const { value: childStarted } = await childIter.next();
        if (childStarted?.remoteEntryUrl) {
          initialRemoteUrls[rName] = childStarted.remoteEntryUrl;
        }
        childRemoteClosers.push(async () => {
          try {
            await childStarted?.close?.();
          } catch {}
          try {
            await childIter.return?.();
          } catch {}
        });
      }
    }
  }

  const cleanupFederationDev = async () => {
    clearTimeout(rebuildTimer);
    if (exposedWatcher) {
      try {
        exposedWatcher.close();
      } catch {}
      exposedWatcher = null;
    }
    for (const clientRes of sseClients) {
      try {
        if (!clientRes.writableEnded) clientRes.end();
      } catch {}
    }
    sseClients.clear();
    for (const ctrl of webSseControllers) {
      try {
        ctrl.close();
      } catch {}
    }
    webSseControllers.clear();
    for (const closeChild of childRemoteClosers.splice(0)) {
      await closeChild();
    }
  };

  const federationMiddleware = async (req, res, next) => {
    // Enable CORS for cross-origin Host <-> Remote loading in dev mode
    res.setHeader('Access-Control-Allow-Origin', '*');
    res.setHeader('Access-Control-Allow-Methods', 'GET, HEAD, OPTIONS');
    res.setHeader('Access-Control-Allow-Headers', '*');
    if (req.method === 'OPTIONS') {
      res.statusCode = 204;
      res.end();
      return;
    }

    const rawUrl = (req.url || '/').split('?')[0];

    // Cross-origin Angular Component HMR metadata endpoint (`/@ng/component` or `/@ngrs/exposed/@ng/component`)
    if (rawUrl.endsWith('/@ng/component')) {
      const parsedUrl = new URL(req.url || '/', 'http://localhost');
      const compId = parsedUrl.searchParams.get('c') || '';
      const decoded = (() => {
        try {
          return decodeURIComponent(compId);
        } catch {
          return compId;
        }
      })();
      const updateCode =
        activeHmrUpdates.get(compId) ||
        activeHmrUpdates.get(decoded) ||
        exposedCompiler?.getHmrUpdateModule?.(decoded) ||
        exposedCompiler?.getHmrUpdateModule?.(compId);
      if (updateCode) {
        res.statusCode = 200;
        res.setHeader('Content-Type', 'application/javascript; charset=utf-8');
        res.setHeader('Cache-Control', 'no-cache');
        res.end(req.method === 'HEAD' ? undefined : updateCode);
        return;
      }
      // Not an exposed remote component — fall through to `@ngrs/vite`'s host HMR middleware!
      next();
      return;
    }

    // Cross-origin SSE stream for Shell auto-reload / onRemoteUpdate / Component HMR notifications
    if (rawUrl === '/@ngrs/mf-hmr') {
      res.statusCode = 200;
      res.setHeader('Content-Type', 'text/event-stream; charset=utf-8');
      res.setHeader('Cache-Control', 'no-cache, no-transform');
      res.setHeader('Connection', 'keep-alive');
      res.flushHeaders?.();
      res.write(`: connected ${remoteName}\n\n`);
      sseClients.add(res);
      req.on('close', () => {
        sseClients.delete(res);
      });
      return;
    }

    if (rawUrl === '/remoteEntry.json') {
      res.statusCode = 200;
      res.setHeader('Content-Type', 'application/json; charset=utf-8');
      res.setHeader('Cache-Control', 'no-cache');
      res.end(req.method === 'HEAD' ? undefined : remoteEntryJson);
      return;
    }

    if (rawUrl.startsWith('/@ngrs/shared/')) {
      const fileName = rawUrl.slice('/@ngrs/shared/'.length);
      try {
        const code = await getSharedFileCode(fileName);
        if (code !== null) {
          res.statusCode = 200;
          res.setHeader('Content-Type', 'application/javascript; charset=utf-8');
          res.setHeader('Cache-Control', 'no-cache');
          res.end(req.method === 'HEAD' ? undefined : code);
          return;
        }
      } catch (err) {
        logger.error?.(
          `[@ngrs/module-federation] Failed to lazily bundle shared "${fileName}": ${err?.message || err}`,
        );
        res.statusCode = 500;
        res.end(`Failed to bundle shared module: ${err?.message || err}`);
        return;
      }
      res.statusCode = 404;
      res.end();
      return;
    }

    if (rawUrl.startsWith('/@ngrs/exposed/')) {
      const fileName = rawUrl.slice('/@ngrs/exposed/'.length);
      if (rebuildInFlight) {
        await rebuildInFlight;
      }
      const entry = exposedFilesOnDisk.get(fileName);
      if (entry?.code) {
        res.statusCode = 200;
        res.setHeader('Content-Type', 'application/javascript; charset=utf-8');
        res.setHeader('Cache-Control', 'no-cache');
        res.end(req.method === 'HEAD' ? undefined : entry.code);
        return;
      }
      res.statusCode = 404;
      res.end();
      return;
    }

    next();
  };

  const serveOpts = {
    ...effectiveServeOpts,
    headers: {
      'Access-Control-Allow-Origin': '*',
      'Access-Control-Allow-Methods': 'GET, HEAD, OPTIONS',
      'Access-Control-Allow-Headers': '*',
      ...(effectiveServeOpts.headers || {}),
    },
  };

  const baseServePrefix = (options.servePath || appOptions.baseHref || '/').replace(/\/+$/, '') || '';
  /** @type {Map<string, string>} */
  const activeImportMapUrls = new Map();
  for (const entry of sharedManifestEntries) {
    const cleanOut = String(entry.outFileName).replace(/^\/+/, '');
    activeImportMapUrls.set(entry.packageName, `${baseServePrefix}/${cleanOut}`);
  }

  const refreshNegotiatedImportMap = async () => {
    const discoveredRemotes = discoverWorkspaceManifestRemotes(
      loaded.workspaceRoot,
      appOptions.projectRoot,
      fedConfig.rawRemotes ?? fedConfig.remotes,
      loaded.workspace?.projects,
    );
    const importMap = await buildDevServerPreModuleImportMap({
      hostName: remoteName,
      sharedManifestEntries,
      exposedManifestEntries,
      urlBasePrefix: `${baseServePrefix}/`,
      remoteUrls: discoveredRemotes,
    });
    for (const [spec, targetUrl] of Object.entries(importMap.imports || {})) {
      activeImportMapUrls.set(spec, targetUrl);
    }
    return { importMap, discoveredRemotes };
  };

  // Pre-seed negotiated URLs before Vite transforms initial requests
  await refreshNegotiatedImportMap();

  const encodedLookup = (id) => {
    try {
      return encodeURIComponent(id);
    } catch {
      return id;
    }
  };

  // Isolate monorepo sibling application directories (e.g. `apps/shop`, `apps/cart` when serving
  // `apps/shell`) so editing a Remote's component only triggers that Remote's `mfe-hmr` SSE update
  // instead of causing Host `shell` or unrelated Remotes to rebuild and fire `full-reload`!
  const ownProjectRootPosix = path.resolve(appOptions.projectRoot || loaded.workspaceRoot).replace(/\\/g, '/').replace(/\/+$/, '');
  const siblingAppRootPrefixes = [];
  for (const [otherName, otherMeta] of Object.entries(loaded.workspace?.projects || {})) {
    if (otherName === projectName || !otherMeta || typeof otherMeta !== 'object') continue;
    const otherRel = otherMeta.root ?? '';
    if (!otherRel) continue;
    const otherAbsPosix = path.resolve(loaded.workspaceRoot, otherRel).replace(/\\/g, '/').replace(/\/+$/, '');
    if (
      otherAbsPosix === ownProjectRootPosix ||
      ownProjectRootPosix.startsWith(`${otherAbsPosix}/`) ||
      otherAbsPosix.startsWith(`${ownProjectRootPosix}/`)
    ) {
      continue;
    }
    const isSiblingApp =
      otherMeta.projectType === 'application' ||
      ['module-federation.config.ts', 'module-federation.config.js', 'federation.config.js', 'federation.config.mjs'].some(
        (cfg) => fs.existsSync(path.join(otherAbsPosix, cfg)),
      );
    if (isSiblingApp) {
      siblingAppRootPrefixes.push(`${otherAbsPosix}/`);
      try {
        const realOther = fs.realpathSync(otherAbsPosix).replace(/\\/g, '/').replace(/\/+$/, '');
        if (`${realOther}/` !== `${otherAbsPosix}/`) {
          siblingAppRootPrefixes.push(`${realOther}/`);
        }
      } catch {}
    }
  }

  const sharedUrlPrefix = `${baseServePrefix}/@ngrs/shared/`;
  const federationVitePlugin = {
    name: 'ngrs-mf:dev-server',
    enforce: 'pre',
    config() {
      return {
        optimizeDeps: {
          exclude: [
            '@ngrs/module-federation',
            '@ngrs/module-federation/config',
            '@ngrs/build',
            '@ngrs/compiler',
            '@ngrs/vite',
            '@ngrs/nx',
            ...sharedSpecs,
          ],
        },
        server: {
          cors: {
            origin: '*',
            methods: ['GET', 'HEAD', 'OPTIONS'],
            allowedHeaders: '*',
          },
          ...(siblingAppRootPrefixes.length > 0
            ? {
                watch: {
                  ignored: siblingAppRootPrefixes.map((prefix) => `${prefix}**`),
                },
              }
            : {}),
        },
      };
    },
    handleHotUpdate(ctx) {
      if (siblingAppRootPrefixes.length > 0 && ctx?.file) {
        const posixFile = String(ctx.file).replace(/\\/g, '/');
        if (siblingAppRootPrefixes.some((prefix) => posixFile.startsWith(prefix))) {
          return [];
        }
      }
      return undefined;
    },
    resolveId(source, importer) {
      const cleanSource = source.split('?')[0];
      const mappedUrl = activeImportMapUrls.get(cleanSource);
      if (mappedUrl) {
        return { id: mappedUrl, external: true };
      }
      if (cleanSource.startsWith('/@ngrs/shared/') || cleanSource.startsWith(sharedUrlPrefix)) {
        return cleanSource;
      }
      if (cleanSource.startsWith('/@ngrs/_shared_')) {
        return `${sharedUrlPrefix}${cleanSource.slice('/@ngrs/'.length)}`;
      }
      if (
        importer &&
        cleanSource.startsWith('./') &&
        (importer.includes('/@ngrs/shared/') || importer.startsWith(sharedUrlPrefix))
      ) {
        return `${sharedUrlPrefix}${cleanSource.slice(2)}`;
      }
      return null;
    },
    async load(id) {
      const cleanId = id.split('?')[0];
      let fileName = null;
      if (cleanId.startsWith(sharedUrlPrefix)) {
        fileName = cleanId.slice(sharedUrlPrefix.length);
      } else if (cleanId.startsWith('/@ngrs/shared/')) {
        fileName = cleanId.slice('/@ngrs/shared/'.length);
      } else if (cleanId.startsWith('/@ngrs/_shared_')) {
        fileName = cleanId.slice('/@ngrs/'.length);
      }
      if (fileName) {
        const code = await getSharedFileCode(fileName);
        if (code !== null) {
          return { code, map: null };
        }
      }
      return null;
    },
  };

  // Inject `<script type="importmap">` strictly BEFORE `/@vite/client` and any `<script type="module">`
  // so Chrome/Firefox/Safari register all shared singletons (and reachable dev remotes) BEFORE the first module loads!
  const transformFederationIndexHtml = async (html) => {
    const { importMap, discoveredRemotes } = await refreshNegotiatedImportMap();
    let outHtml = injectPreModuleImportMap(html, importMap);
    const remoteSseList = Object.entries(discoveredRemotes || {}).map(([rName, entryUrl]) => ({
      name: rName,
      sseUrl: `${String(entryUrl).replace(/\/remoteEntry\.json(?:$|\?.*)/i, '').replace(/\/+$/, '')}/@ngrs/mf-hmr`,
    }));
    if (remoteSseList.length > 0 && options.liveReload !== false && !outHtml.includes('data-ngrs-mf="dev-hmr"')) {
      const hmrTag = `<script data-ngrs-mf="dev-hmr">(()=>{const g=globalThis;if(!g.__ngrsMfHot){const m=new Map();g.__ngrsMfHot={on(e,f){let s=m.get(e);if(!s){s=new Set();m.set(e,s);}s.add(f);},emit(e,d){const s=m.get(e);if(s)for(const f of s){try{f(d);}catch{}}}};}const seen=(g.__ngrsMfSseRemotes??=new Set());if(typeof g.EventSource==="function"){for(const r of ${JSON.stringify(remoteSseList)}){if(seen.has(r.name))continue;seen.add(r.name);try{const es=new g.EventSource(r.sseUrl);es.addEventListener("mfe-hmr",(ev)=>{try{const p=JSON.parse(ev.data||"{}");for(const u of p.updates||[])g.__ngrsMfHot.emit("angular:component-update",u);}catch{}});es.addEventListener("mfe-update",()=>{if(typeof g.location?.reload==="function")g.location.reload();});}catch{}}}})();</script>`;
      outHtml = outHtml.replace(
        /(<script\b[^>]*\bdata-ngrs-mf=["']initial["'][^>]*>[\s\S]*?<\/script>)/i,
        `$1\n  ${hmrTag}`,
      );
    }
    return outHtml;
  };

  const corsHeaders = {
    'Access-Control-Allow-Origin': '*',
    'Access-Control-Allow-Methods': 'GET, HEAD, OPTIONS',
    'Access-Control-Allow-Headers': '*',
  };

  // Native Web `Request`/`Response` middleware for pure-Bun Dev-Server (`serveAngularWithBun`)
  const federationBunFetch = async (req, pathname, parsedUrl) => {
    if (req.method === 'OPTIONS') {
      return new Response(null, { status: 204, headers: corsHeaders });
    }
    if (pathname.endsWith('/@ng/component')) {
      const compId = parsedUrl.searchParams.get('c') || '';
      const decoded = (() => {
        try {
          return decodeURIComponent(compId);
        } catch {
          return compId;
        }
      })();
      const updateCode =
        activeHmrUpdates.get(compId) ||
        activeHmrUpdates.get(decoded) ||
        exposedCompiler?.getHmrUpdateModule?.(decoded) ||
        exposedCompiler?.getHmrUpdateModule?.(compId);
      if (updateCode) {
        return new Response(req.method === 'HEAD' ? null : updateCode, {
          status: 200,
          headers: {
            ...corsHeaders,
            'Content-Type': 'application/javascript; charset=utf-8',
            'Cache-Control': 'no-cache',
          },
        });
      }
      return null; // Fall through to host app's own HMR handler if not an exposed remote component
    }

    if (pathname === '/@ngrs/mf-hmr') {
      let streamCtrl = null;
      const stream = new ReadableStream({
        start(controller) {
          streamCtrl = controller;
          webSseControllers.add(controller);
          controller.enqueue(textEncoder.encode(`: connected ${remoteName}\n\n`));
        },
        cancel() {
          if (streamCtrl) webSseControllers.delete(streamCtrl);
        },
      });
      req.signal?.addEventListener('abort', () => {
        if (streamCtrl) {
          webSseControllers.delete(streamCtrl);
          try {
            streamCtrl.close();
          } catch {}
        }
      });
      return new Response(stream, {
        status: 200,
        headers: {
          ...corsHeaders,
          'Content-Type': 'text/event-stream; charset=utf-8',
          'Cache-Control': 'no-cache, no-transform',
          Connection: 'keep-alive',
        },
      });
    }

    if (pathname === '/remoteEntry.json') {
      return new Response(req.method === 'HEAD' ? null : remoteEntryJson, {
        status: 200,
        headers: {
          ...corsHeaders,
          'Content-Type': 'application/json; charset=utf-8',
          'Cache-Control': 'no-cache',
        },
      });
    }

    if (pathname.startsWith('/@ngrs/shared/')) {
      const fileName = pathname.slice('/@ngrs/shared/'.length);
      try {
        const code = await getSharedFileCode(fileName);
        if (code !== null) {
          return new Response(req.method === 'HEAD' ? null : code, {
            status: 200,
            headers: {
              ...corsHeaders,
              'Content-Type': 'application/javascript; charset=utf-8',
              'Cache-Control': 'no-cache',
            },
          });
        }
      } catch (err) {
        return new Response(`Failed to bundle shared module: ${err?.message || err}`, {
          status: 500,
          headers: corsHeaders,
        });
      }
      return new Response('Not Found', { status: 404, headers: corsHeaders });
    }

    if (pathname.startsWith('/@ngrs/exposed/')) {
      const fileName = pathname.slice('/@ngrs/exposed/'.length);
      if (rebuildInFlight) await rebuildInFlight;
      const entry = exposedFilesOnDisk.get(fileName);
      if (entry?.code) {
        return new Response(req.method === 'HEAD' ? null : entry.code, {
          status: 200,
          headers: {
            ...corsHeaders,
            'Content-Type': 'application/javascript; charset=utf-8',
            'Cache-Control': 'no-cache',
          },
        });
      }
      return new Response('Not Found', { status: 404, headers: corsHeaders });
    }

    return null;
  };

  const remoteExternals = [
    ...(fedConfig.remotes || []),
    ...(fedConfig.remotes || []).map((r) => `${r}/*`),
  ];

  try {
    for await (const result of serveApplication(
      serveOpts,
      { ...context, workspaceRoot, logger },
      {
        externalDependencies: [...sharedSpecs, ...remoteExternals],
        customFetch: federationBunFetch,
        indexHtmlTransformer: transformFederationIndexHtml,
        transformIndexHtml: transformFederationIndexHtml,
        middleware: [federationMiddleware],
        plugins: [federationVitePlugin],
      },
    )) {
      const origClose = result.close;
      const wrappedClose = origClose
        ? async () => {
            await cleanupFederationDev();
            return origClose();
          }
        : undefined;
      const out = {
        ...result,
        remoteEntryUrl: result.baseUrl ? `${result.baseUrl}remoteEntry.json` : '',
      };
      if (result.server !== undefined || wrappedClose !== undefined) {
        Object.defineProperties(out, {
          ...(result.server !== undefined
            ? { server: { value: result.server, enumerable: false, configurable: true } }
            : {}),
          ...(wrappedClose !== undefined
            ? { close: { value: wrappedClose, enumerable: false, configurable: true } }
            : {}),
        });
      }
      yield out;
    }
  } finally {
    await cleanupFederationDev();
  }
}

export async function* executeFederationDevServerBuilder(options = {}, context = {}) {
  yield* serveFederation(options, context);
}
