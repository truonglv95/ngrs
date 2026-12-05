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
 * live `/remoteEntry.json`, pre-bundled `/@ngrs/shared/<file>.js`, and live `/@ngrs/exposed/<file>.js`.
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

  const [
    { sharedManifestEntries, getSharedFileCode },
    { exposedManifestEntries, exposedFilesOnDisk },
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

  const remoteEntryJson = JSON.stringify(
    {
      name: fedConfig.name || projectName,
      shared: sharedManifestEntries,
      exposes: exposedManifestEntries,
    },
    null,
    2,
  );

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

  for await (const result of serveApplication(
    serveOpts,
    { ...context, workspaceRoot, logger },
    {
      externalDependencies: sharedSpecs,
      middleware: [federationMiddleware],
      plugins: [federationVitePlugin],
    },
  )) {
    const out = {
      ...result,
      remoteEntryUrl: result.baseUrl ? `${result.baseUrl}remoteEntry.json` : '',
    };
    if (result.server !== undefined || result.close !== undefined) {
      Object.defineProperties(out, {
        ...(result.server !== undefined
          ? { server: { value: result.server, enumerable: false, configurable: true } }
          : {}),
        ...(result.close !== undefined
          ? { close: { value: result.close, enumerable: false, configurable: true } }
          : {}),
      });
    }
    yield out;
  }
}

export async function* executeFederationDevServerBuilder(options = {}, context = {}) {
  yield* serveFederation(options, context);
}
