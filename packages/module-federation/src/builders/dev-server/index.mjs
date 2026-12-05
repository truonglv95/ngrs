import fs from 'node:fs';
import path from 'node:path';
import {
  createConsoleLogger,
  loadWorkspace,
  normalizeApplicationOptions,
  parseTargetString,
  resolveProjectName,
  resolveTargetOptions,
  serveApplication,
} from '@ngrs/build';
import { loadFederationConfig, resolveSharedDependencies } from '../../config.mjs';
import { createLazyDevSharedBundler } from '../../shared-bundler.mjs';
import { bundleExposedModules } from '../build/index.mjs';

/**
 * Serves an Angular Native Federation Host or Remote with Vite 8, full CORS support,
 * live `/remoteEntry.json`, lazy on-demand `/@ngrs/shared/<file>.js`, live-rebuilt
 * `/@ngrs/exposed/<file>.js`, and cross-origin SSE `/@ngrs/mf-hmr` notifications for Shell reload.
 */
export async function* serveFederation(options = {}, context = {}) {
  const workspaceRoot = context?.workspaceRoot || options?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));

  const loaded = await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(
    loaded.workspace,
    context?.target?.project || options?.project,
  );
  const buildTargetSpec = parseTargetString(
    options.buildTarget || `${projectName}:build:development`,
    projectName,
    'build',
  );
  const targetProjectMeta = loaded.workspace.projects[buildTargetSpec.project] || {};
  const targets = targetProjectMeta.architect || targetProjectMeta.targets || {};
  const resolvedBuildOpts = targets[buildTargetSpec.target]
    ? resolveTargetOptions(loaded.workspace, buildTargetSpec, 'development')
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
    options.federationConfig,
  );
  const sharedMap = resolveSharedDependencies(fedConfig, {
    workspaceRoot: loaded.workspaceRoot,
    projectRoot: appOptions.projectRoot,
  });
  const sharedSpecs = Object.keys(sharedMap);
  const remoteName = fedConfig.name || projectName;
  const hasExposes = Object.keys(fedConfig.exposes || {}).length > 0;

  const [
    { sharedManifestEntries, getSharedFileCode },
    initialExposed,
  ] = await Promise.all([
    createLazyDevSharedBundler({
      sharedMap,
      workspaceRoot: loaded.workspaceRoot,
      projectRoot: appOptions.projectRoot,
      urlPrefix: '@ngrs/shared',
    }),
    bundleExposedModules({
      exposes: fedConfig.exposes,
      sharedSpecs,
      appOptions,
      outDir: null,
      dev: true,
      urlPrefix: '@ngrs/exposed',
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
        const absChanged = watchBaseDir ? path.resolve(watchBaseDir, changedFile) : changedFile;
        const isTemplateOrStyle = /\.(?:html?|scss|sass|css)$/i.test(changedFile);

        // Fast path: True Angular Component HMR (`ɵɵreplaceMetadata`) for .html / .scss / .css edits!
        if (isTemplateOrStyle && exposedCompiler && typeof exposedCompiler.rebuild === 'function') {
          const rebuildRes = exposedCompiler.rebuild([absChanged]);
          if (rebuildRes && rebuildRes.exitCode === 0) {
            const hmrUpdates = [];
            const timestamp = Date.now();
            for (const emittedFile of rebuildRes.emittedFiles || []) {
              const rawPath =
                typeof emittedFile === 'string'
                  ? emittedFile
                  : emittedFile?.sourcePath || emittedFile?.path || '';
              if (!rawPath) continue;
              const tsCandidate = rawPath.replace(/\.js$/, '.ts');
              const ids =
                exposedCompiler.getHmrIdsForFile?.(tsCandidate) ||
                exposedCompiler.getHmrIdsForFile?.(rawPath) ||
                [];
              for (const hmrId of ids) {
                const modCode = exposedCompiler.getHmrUpdateModule?.(hmrId);
                if (modCode) {
                  activeHmrUpdates.set(hmrId, modCode);
                  activeHmrUpdates.set(encodeURIComponent(hmrId), modCode);
                  hmrUpdates.push({ id: hmrId, timestamp });
                }
              }
            }
            if (hmrUpdates.length > 0) {
              // Refresh exposed chunks with the updated compiler in background so future loads stay fresh
              const next = await bundleExposedModules({
                exposes: fedConfig.exposes,
                sharedSpecs,
                appOptions,
                outDir: null,
                dev: true,
                urlPrefix: '@ngrs/exposed',
                existingCompiler: exposedCompiler,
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
          appOptions,
          outDir: null,
          dev: true,
          urlPrefix: '@ngrs/exposed',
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

  const cleanupFederationDev = () => {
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

    // Cross-origin Angular Component HMR metadata endpoint (`/@ng/component?c=<id>&t=<ts>`)
    if (rawUrl === '/@ng/component') {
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
      res.statusCode = 404;
      res.end();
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
    ...options,
    headers: {
      'Access-Control-Allow-Origin': '*',
      'Access-Control-Allow-Methods': 'GET, HEAD, OPTIONS',
      'Access-Control-Allow-Headers': '*',
      ...(options.headers || {}),
    },
  };

  /** @type {Map<string, string>} */
  const sharedSpecToUrl = new Map();
  for (const entry of sharedManifestEntries) {
    const urlPath = entry.outFileName.startsWith('/') ? entry.outFileName : `/${entry.outFileName}`;
    sharedSpecToUrl.set(entry.packageName, urlPath);
  }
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
        },
      };
    },
    resolveId(source) {
      const mappedUrl = sharedSpecToUrl.get(source);
      if (mappedUrl) {
        return { id: mappedUrl, external: true };
      }
      return null;
    },
  };

  try {
    for await (const result of serveApplication(
      serveOpts,
      { ...context, workspaceRoot, logger },
      {
        externalDependencies: sharedSpecs,
        middleware: [federationMiddleware],
        plugins: [federationVitePlugin],
      },
    )) {
      const origClose = result.close;
      const wrappedClose = origClose
        ? async () => {
            cleanupFederationDev();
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
    cleanupFederationDev();
  }
}

export async function* executeFederationDevServerBuilder(options = {}, context = {}) {
  yield* serveFederation(options, context);
}
