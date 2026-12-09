import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

/**
 * Vite / Rolldown plugin resolving Angular 19-21 SSR virtual manifest specifiers
 * (`angular-app-manifest` and `angular-app-engine-manifest`) to the emitted `.mjs`
 * manifest files in `dist/<project>/server/`.
 */
export function createAngularSsrManifestPlugin(options = {}) {
  const norm = (p) => {
    if (!p) return null;
    try {
      return fs.realpathSync(p).replace(/\\/g, '/');
    } catch {
      return path.resolve(p).replace(/\\/g, '/');
    }
  };
  const normServerEntry = norm(options.serverEntry);
  const normMainServerEntry = norm(options.mainServerEntry);
  const hasAngularSsr = Boolean(options.hasAngularSsr);

  return {
    name: 'ngrs:angular-ssr-manifests',
    resolveId(id) {
      if (id === 'angular-app-manifest' || id === './angular-app-manifest.mjs') {
        return { id: './angular-app-manifest.mjs', external: true };
      }
      if (id === 'angular-app-engine-manifest' || id === './angular-app-engine-manifest.mjs') {
        return { id: './angular-app-engine-manifest.mjs', external: true };
      }
      return null;
    },
    transform(code, id) {
      if (!hasAngularSsr) return null;
      const cleanId = norm(id.split('?')[0]);
      if (
        normServerEntry &&
        cleanId === normServerEntry &&
        !code.includes('ɵsetAngularAppEngineManifest')
      ) {
        return {
          code:
            `import { ɵsetAngularAppEngineManifest as __ngrsSetEngineManifest } from '@angular/ssr';\n` +
            `import __ngrsEngineManifest from './angular-app-engine-manifest.mjs';\n` +
            `__ngrsSetEngineManifest(__ngrsEngineManifest);\n` +
            code,
          map: null,
        };
      }
      if (
        normMainServerEntry &&
        cleanId === normMainServerEntry &&
        !code.includes('ɵgetOrCreateAngularServerApp')
      ) {
        return {
          code:
            code +
            `\nexport { ɵsetAngularAppManifest, ɵgetOrCreateAngularServerApp, ɵdestroyAngularServerApp, ɵextractRoutesAndCreateRouteTree } from '@angular/ssr';\n`,
          map: null,
        };
      }
      return null;
    },
  };
}

/**
 * Emits `angular-app-manifest.mjs`, `angular-app-engine-manifest.mjs`, `index.server.html`,
 * and `index.csr.html` (1:1 compatible with `@angular/build:application` & `@angular/ssr`
 * `AngularAppEngine` / `AngularNodeAppEngine`).
 */
export async function emitAngularSsrManifests({
  browserOutDir,
  serverOutDir,
  indexHtmlFile = 'index.html',
  baseHref = '/',
  inlineCriticalCss = true,
  bootstrapChunkFile = 'main.server.mjs',
  supportedLocales = { 'en-US': '' },
  allowedHosts = [],
}) {
  const normalizedBase = baseHref.startsWith('/') ? baseHref : `/${baseHref}`;
  const indexHtmlPath = path.join(browserOutDir, indexHtmlFile);
  const indexCsrPath = path.join(browserOutDir, 'index.csr.html');
  const indexServerPath = path.join(serverOutDir, 'index.server.html');

  let baseHtml = '';
  if (fs.existsSync(indexHtmlPath)) {
    baseHtml = await readFile(indexHtmlPath, 'utf8');
    if (!fs.existsSync(indexCsrPath)) {
      await copyFile(indexHtmlPath, indexCsrPath);
    }
    const serverHtml = baseHtml.includes('ng-server-context')
      ? baseHtml
      : baseHtml.replace(/<app-root\b/i, '<app-root ng-server-context="ssr"');
    await writeFile(indexServerPath, serverHtml, 'utf8');
  }

  // Collect HTML & CSS assets for `angular-app-manifest.mjs`
  const assetEntries = [];
  const registerAsset = (key, contentStr) => {
    const size = Buffer.byteLength(contentStr, 'utf8');
    const hash = createHash('sha256').update(contentStr, 'utf8').digest('hex');
    assetEntries.push(
      `    ${JSON.stringify(key)}: { size: ${size}, hash: ${JSON.stringify(hash)}, text: async () => ${JSON.stringify(contentStr)} }`,
    );
  };

  if (baseHtml) {
    registerAsset('index.csr.html', baseHtml);
    const serverHtmlContent = fs.existsSync(indexServerPath)
      ? await readFile(indexServerPath, 'utf8')
      : baseHtml;
    registerAsset('index.server.html', serverHtmlContent);
  }

  if (fs.existsSync(browserOutDir)) {
    const files = await readdir(browserOutDir, { withFileTypes: true }).catch(() => []);
    for (const ent of files) {
      if (ent.isFile() && ent.name.endsWith('.css')) {
        const cssText = await readFile(path.join(browserOutDir, ent.name), 'utf8');
        registerAsset(ent.name, cssText);
      }
    }
  }

  const cleanBootstrap = bootstrapChunkFile.startsWith('./')
    ? bootstrapChunkFile
    : `./${bootstrapChunkFile}`;

  const appManifestCode = `import * as __ngrsBootstrap from ${JSON.stringify(cleanBootstrap)};
const manifest = {
  bootstrap: () => import(${JSON.stringify(cleanBootstrap)}).then((m) => m.default ?? m),
  inlineCriticalCss: ${Boolean(inlineCriticalCss)},
  baseHref: ${JSON.stringify(normalizedBase)},
  locale: undefined,
  routes: undefined,
  entryPointToBrowserMapping: {},
  assets: {
${assetEntries.join(',\n')}
  },
};
__ngrsBootstrap.ɵsetAngularAppManifest?.(manifest);
export const ɵgetOrCreateAngularServerApp = __ngrsBootstrap.ɵgetOrCreateAngularServerApp;
export const ɵdestroyAngularServerApp = __ngrsBootstrap.ɵdestroyAngularServerApp;
export const ɵextractRoutesAndCreateRouteTree = __ngrsBootstrap.ɵextractRoutesAndCreateRouteTree;
export default manifest;
`;

  const cleanBasePath =
    normalizedBase === '/' ? '' : normalizedBase.replace(/\/+$/, '');
  const engineManifestCode = `export default {
  basePath: ${JSON.stringify(cleanBasePath)},
  supportedLocales: ${JSON.stringify(supportedLocales)},
  entryPoints: {
    '': () => import('./angular-app-manifest.mjs'),
  },
  allowedHosts: ${JSON.stringify(allowedHosts)},
};
`;

  const appManifestPath = path.join(serverOutDir, 'angular-app-manifest.mjs');
  const engineManifestPath = path.join(serverOutDir, 'angular-app-engine-manifest.mjs');
  await writeFile(appManifestPath, appManifestCode, 'utf8');
  await writeFile(engineManifestPath, engineManifestCode, 'utf8');

  return {
    appManifestPath,
    engineManifestPath,
  };
}
