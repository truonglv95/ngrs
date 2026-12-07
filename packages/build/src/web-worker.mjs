import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { prepareBundlerTsconfig } from '@ngrs/vite';

const WORKER_URL_RE =
  /(new\s+(?:Worker|SharedWorker)\s*\(\s*new\s+URL\s*\(\s*)(['"])([^'"]+)\2(\s*,\s*import\.meta\.url\s*\))/g;

function resolveWorkerSourceFile(specifier, importerAbs) {
  const baseDir = path.dirname(importerAbs);
  const rawAbs = path.resolve(baseDir, specifier);
  const candidates = [
    rawAbs,
    `${rawAbs}.ts`,
    `${rawAbs}.mts`,
    `${rawAbs}.js`,
    `${rawAbs}.mjs`,
  ];
  for (const c of candidates) {
    if (fs.existsSync(c) && fs.statSync(c).isFile()) {
      return c;
    }
  }
  return null;
}

/**
 * Rolldown plugin that detects Angular-style `new Worker(new URL('./app.worker', import.meta.url))`
 * expressions, compiles & bundles each TypeScript/JS worker entry with Rolldown (honoring
 * `webWorkerTsConfig`), and emits the worker bundle alongside browser output chunks.
 */
export function createAngularWebWorkerPlugin({
  rolldownMod,
  workspaceRoot,
  webWorkerTsConfig,
  tsconfigPath,
  minify = true,
  sourceMap = false,
  outputHashing = 'none',
  define = {},
}) {
  /** @type {Map<string, { fileName: string, code: string }>} */
  const builtWorkers = new Map();
  const rawTsconfig =
    webWorkerTsConfig && fs.existsSync(webWorkerTsConfig)
      ? webWorkerTsConfig
      : tsconfigPath && fs.existsSync(tsconfigPath)
        ? tsconfigPath
        : undefined;
  const effectiveTsconfig = rawTsconfig ? prepareBundlerTsconfig(rawTsconfig) : undefined;

  return {
    name: 'ngrs:angular-web-worker',
    async transform(code, id) {
      if (!code || (!code.includes('new Worker') && !code.includes('new SharedWorker'))) {
        return null;
      }
      if (id.startsWith('\0') || id.includes('node_modules')) {
        return null;
      }
      const cleanId = id.split('?')[0];
      WORKER_URL_RE.lastIndex = 0;
      const matches = [...code.matchAll(WORKER_URL_RE)];
      if (matches.length === 0) return null;

      let rewritten = code;
      for (const m of matches) {
        const [fullMatch, prefix, quote, specifier, suffix] = m;
        if (!specifier.startsWith('.')) continue;
        const absWorkerFile = resolveWorkerSourceFile(specifier, cleanId);
        if (!absWorkerFile) continue;

        let built = builtWorkers.get(absWorkerFile);
        if (!built) {
          let workerBundle = null;
          try {
            workerBundle = await rolldownMod.rolldown({
              cwd: workspaceRoot,
              input: absWorkerFile,
              platform: 'browser',
              tsconfig: effectiveTsconfig ?? false,
              resolve: {
                tsconfigFilename: effectiveTsconfig,
                conditionNames: ['es2022', 'module', 'import', 'browser', 'default'],
                mainFields: ['es2022', 'module', 'browser', 'main'],
              },
              transform: {
                target: 'es2022',
                define,
              },
            });
            const generated = await workerBundle.generate({
              format: 'es',
              minify,
              sourcemap: sourceMap,
              codeSplitting: false,
            });
            const chunk = generated.output.find((o) => o.type === 'chunk');
            if (!chunk) continue;
            const baseName = path.basename(absWorkerFile).replace(/\.[cm]?[jt]sx?$/, '');
            const useHash = outputHashing === 'all' || outputHashing === 'bundles';
            const hash8 = createHash('sha256').update(chunk.code).digest('hex').slice(0, 8);
            const fileName = useHash ? `${baseName}-${hash8}.js` : `${baseName}.js`;
            built = { fileName, code: chunk.code };
            builtWorkers.set(absWorkerFile, built);
          } finally {
            if (workerBundle) await workerBundle.close().catch(() => {});
          }
        }

        rewritten = rewritten.replace(
          fullMatch,
          `${prefix}${quote}./${built.fileName}${quote}${suffix}`,
        );
      }

      return rewritten !== code ? { code: rewritten, map: null } : null;
    },
    generateBundle() {
      for (const { fileName, code } of builtWorkers.values()) {
        this.emitFile({
          type: 'asset',
          fileName,
          source: code,
        });
      }
    },
  };
}
