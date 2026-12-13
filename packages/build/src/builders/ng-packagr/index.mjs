import fs from 'node:fs';
import { copyFile, mkdir, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { formatDiagnostics, stripJsoncForTsconfig } from '@ngrs/vite';
import { parse as parseJsonc } from 'jsonc-parser';
import picomatch from 'picomatch';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import { formatBuildMessage, resolveColorsOption } from '../../stats-table.mjs';
import {
  loadWorkspace,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';

const localRequire = createRequire(import.meta.url);
const { NgrsProgram } = localRequire('@ngrs/compiler');

let cachedViteLibDeps = null;
async function loadViteLibDeps() {
  if (!cachedViteLibDeps) {
    const [viteMod, ngrsViteMod] = await Promise.all([import('vite'), import('@ngrs/vite')]);
    cachedViteLibDeps = {
      vite: viteMod,
      isRolldownVite: 'rolldownVersion' in viteMod && Boolean(viteMod.rolldownVersion),
      angular: ngrsViteMod.angular,
    };
  }
  return cachedViteLibDeps;
}

async function bundleLibraryFesmWithBun({
  compiler,
  entryFile,
  fesmDir,
  epFesmName,
  sourceMap,
}) {
  const lookupEmitted = (filePath) =>
    sourceMap
      ? compiler.getEmittedJs(filePath)
      : typeof compiler.getEmittedCode === 'function'
        ? compiler.getEmittedCode(filePath)
        : compiler.getEmittedJs(filePath);

  const res = await globalThis.Bun.build({
    entrypoints: [entryFile],
    outdir: fesmDir,
    target: 'browser',
    format: 'esm',
    splitting: false,
    minify: false,
    sourcemap: sourceMap ? 'external' : 'none',
    naming: {
      entry: epFesmName,
    },
    plugins: [
      {
        name: 'ngrs-bun-ng-packagr-fesm',
        setup(build) {
          build.onResolve({ filter: /^[^./\\]/ }, (args) => {
            if (path.isAbsolute(args.path)) return undefined;
            return { path: args.path, external: true };
          });
          build.onLoad({ filter: /\.[cm]?tsx?$/ }, (args) => {
            let code = lookupEmitted(args.path);
            if (code === null || code === undefined) {
              try {
                const real = fs.realpathSync(args.path);
                if (real !== args.path) {
                  code = lookupEmitted(real);
                }
              } catch {}
            }
            if (code !== null && code !== undefined) {
              return { contents: code, loader: 'js' };
            }
            return undefined;
          });
        },
      },
    ],
  });

  if (!res.success) {
    const msgs = (res.logs || []).map((l) => l.message || String(l));
    throw new Error(msgs.join('\n') || `Bun.build() FESM2022 library bundle failed for ${epFesmName}`);
  }
}

const IGNORE_SCAN_DIRS = new Set([
  'node_modules',
  'dist',
  '.git',
  '.angular',
  '.nx',
  'coverage',
  'out-tsc',
]);

function slugifyPackageName(pkgName) {
  return pkgName.replace(/^@/, '').replace(/[\\/]/g, '-');
}

async function discoverSecondaryNgPackages(rootDir) {
  const found = [];

  async function walk(curDir) {
    let entries;
    try {
      entries = await readdir(curDir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (!entry.isDirectory() || IGNORE_SCAN_DIRS.has(entry.name) || entry.name.startsWith('.')) {
        continue;
      }
      const subAbs = path.join(curDir, entry.name);
      const candPkg = path.join(subAbs, 'ng-package.json');
      if (fs.existsSync(candPkg) && fs.statSync(candPkg).isFile()) {
        const subPath = toPosixPath(path.relative(rootDir, subAbs));
        found.push({ subPath, dir: subAbs, ngPkgPath: candPkg });
      }
      await walk(subAbs);
    }
  }

  await walk(rootDir);
  return found.sort((a, b) => a.subPath.localeCompare(b.subPath));
}

async function collectTsImportsInDir(dir, excludeSubdirs) {
  const imports = new Set();
  const importRe = /(?:from|import)\s*['"]([^'"]+)['"]/g;

  async function walk(curDir) {
    let entries;
    try {
      entries = await readdir(curDir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      const full = path.join(curDir, entry.name);
      if (entry.isDirectory()) {
        if (
          IGNORE_SCAN_DIRS.has(entry.name) ||
          entry.name.startsWith('.') ||
          excludeSubdirs.has(path.resolve(full))
        ) {
          continue;
        }
        await walk(full);
      } else if (
        entry.isFile() &&
        entry.name.endsWith('.ts') &&
        !entry.name.endsWith('.spec.ts') &&
        !entry.name.endsWith('.test.ts')
      ) {
        try {
          const text = await readFile(full, 'utf8');
          let m;
          while ((m = importRe.exec(text)) !== null) {
            imports.add(m[1]);
          }
        } catch {
          // Ignore unreadable file
        }
      }
    }
  }

  await walk(dir);
  return imports;
}

function topoSortEntryPoints(entries) {
  const byName = new Map(entries.map((e) => [e.moduleName, e]));
  const visited = new Set();
  const visiting = new Set();
  const sorted = [];

  function visit(entry) {
    if (visited.has(entry.moduleName)) return;
    if (visiting.has(entry.moduleName)) {
      throw new Error(
        `Circular dependency detected between library entry points involving "${entry.moduleName}".`,
      );
    }
    visiting.add(entry.moduleName);
    for (const dep of entry.deps) {
      const depEntry = byName.get(dep);
      if (depEntry) {
        visit(depEntry);
      }
    }
    visiting.delete(entry.moduleName);
    visited.add(entry.moduleName);
    sorted.push(entry);
  }

  for (const e of entries) {
    visit(e);
  }
  return sorted;
}

/**
 * Groups library entry points into DAG topological waves so all independent entry points
 * within the same wave compile and bundle concurrently across threads.
 */
export function groupEntryPointsByTopoWave(entries) {
  const sorted = topoSortEntryPoints(entries);
  const byName = new Map(sorted.map((e) => [e.moduleName, e]));
  const waveOf = new Map();
  const waves = [];

  for (const ep of sorted) {
    let level = 0;
    for (const dep of ep.deps || []) {
      if (byName.has(dep)) {
        level = Math.max(level, (waveOf.get(dep) ?? 0) + 1);
      }
    }
    waveOf.set(ep.moduleName, level);
    while (waves.length <= level) {
      waves.push([]);
    }
    waves[level].push(ep);
  }

  return waves;
}

function resolveLocalDtsRel(fromRel, spec, emittedDtsMap) {
  if (!spec.startsWith('.')) return null;
  const fromDir = path.posix.dirname(fromRel);
  const cleanSpec = spec.replace(/\.(?:d\.ts|[cm]?[jt]s)$/, '');
  const base = path.posix.normalize(
    fromDir === '.' ? cleanSpec : path.posix.join(fromDir, cleanSpec),
  );
  for (const cand of [`${base}.d.ts`, `${base}/index.d.ts`, path.posix.normalize(fromDir === '.' ? spec : path.posix.join(fromDir, spec))]) {
    if (emittedDtsMap.has(cand)) {
      return cand;
    }
  }
  return null;
}

/**
 * Rolls up an entry point's local `.d.ts` graph into a single flat APF `.d.ts` bundle
 * (`types/<flatName>.d.ts`), deduplicating `import * as i0` Ivy namespace imports and keeping
 * internal non-re-exported helper symbols unexported. Returns `null` if an unresolvable
 * identifier collision is detected so the caller can fall back safely to multi-file `.d.ts`.
 */
export function bundleEntryPointDts(entryDtsRelName, emittedDtsMap) {
  if (!emittedDtsMap.has(entryDtsRelName)) {
    return null;
  }

  const starExportedFiles = new Set([entryDtsRelName]);
  const starQueue = [entryDtsRelName];
  const exportStarRe = /^\s*export\s+\*\s+from\s+['"]([^'"]+)['"]\s*;?\s*$/gm;

  while (starQueue.length > 0) {
    const cur = starQueue.shift();
    const text = emittedDtsMap.get(cur) || '';
    exportStarRe.lastIndex = 0;
    let m;
    while ((m = exportStarRe.exec(text)) !== null) {
      const target = resolveLocalDtsRel(cur, m[1], emittedDtsMap);
      if (target && !starExportedFiles.has(target)) {
        starExportedFiles.add(target);
        starQueue.push(target);
      }
    }
  }

  // Topological post-order walk of all reachable local `.d.ts` files.
  const orderedFiles = [];
  const visited = new Set();
  const relRefRe = /^\s*(?:import|export)\s+(?:[^'"]*?\s+from\s+)?['"](\.[^'"]+)['"]\s*;?\s*$/gm;

  function visitFile(rel) {
    if (visited.has(rel)) return;
    visited.add(rel);
    const text = emittedDtsMap.get(rel) || '';
    relRefRe.lastIndex = 0;
    let m;
    while ((m = relRefRe.exec(text)) !== null) {
      const target = resolveLocalDtsRel(rel, m[1], emittedDtsMap);
      if (target) {
        visitFile(target);
      }
    }
    orderedFiles.push(rel);
  }
  visitFile(entryDtsRelName);

  const canonicalNsByPkg = new Map();
  let nextNsIdx = 0;
  const externalNamedByPkg = new Map(); // pkg -> Set<specifier>
  const seenLocalImportOwner = new Map(); // localIdent -> pkg
  const externalDefaultByPkg = new Map(); // pkg -> ident
  const sideEffectImports = new Set();
  const deferredExports = new Set();
  const declaredTopLevelIdents = new Set();
  const bodyChunks = [];

  for (const rel of orderedFiles) {
    const raw = emittedDtsMap.get(rel) || '';
    const isStarExported = starExportedFiles.has(rel);
    const localNsRemap = new Map(); // localAlias -> canonicalAlias
    const keptLines = [];

    for (const line of raw.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith('//# sourceMappingURL=')) {
        continue;
      }

      // 1. Namespace import: `import * as i0 from "@angular/core";`
      const nsMatch = trimmed.match(/^import\s+\*\s+as\s+([A-Za-z_$][\w$]*)\s+from\s+['"]([^'"]+)['"]\s*;?$/);
      if (nsMatch) {
        const [, alias, spec] = nsMatch;
        if (spec.startsWith('.')) {
          // Namespace import of a local relative module cannot be flattened without module wrapper.
          return null;
        }
        let canon = canonicalNsByPkg.get(spec);
        if (!canon) {
          canon = `i${nextNsIdx++}`;
          canonicalNsByPkg.set(spec, canon);
        }
        if (alias !== canon) {
          localNsRemap.set(alias, canon);
        }
        continue;
      }

      // 2. Named import: `import [type] { A, B as C } from "...";`
      const namedImpMatch = trimmed.match(
        /^import\s+(type\s+)?\{([^}]*)\}\s+from\s+['"]([^'"]+)['"]\s*;?$/,
      );
      if (namedImpMatch) {
        const [, isTypeKw, specList, modSpec] = namedImpMatch;
        const targetLocal = resolveLocalDtsRel(rel, modSpec, emittedDtsMap);
        const items = specList
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean);
        if (targetLocal) {
          for (const item of items) {
            const cleanItem = item.replace(/^type\s+/, '').trim();
            if (/\s+as\s+/.test(cleanItem)) {
              return null;
            }
          }
          continue;
        }
        let pkgSet = externalNamedByPkg.get(modSpec);
        if (!pkgSet) {
          pkgSet = new Set();
          externalNamedByPkg.set(modSpec, pkgSet);
        }
        for (const item of items) {
          const cleanItem = item.replace(/^type\s+/, '').trim();
          const parts = cleanItem.split(/\s+as\s+/);
          const localIdent = (parts[1] || parts[0]).trim();
          const prevPkg = seenLocalImportOwner.get(localIdent);
          if (prevPkg && prevPkg !== modSpec) {
            return null;
          }
          seenLocalImportOwner.set(localIdent, modSpec);
          pkgSet.add(isTypeKw && !item.startsWith('type ') ? `type ${cleanItem}` : item);
        }
        continue;
      }

      // 3. Default import: `import Foo from "pkg";`
      const defImpMatch = trimmed.match(
        /^import\s+(?:type\s+)?([A-Za-z_$][\w$]*)\s+from\s+['"]([^'"]+)['"]\s*;?$/,
      );
      if (defImpMatch) {
        const [, ident, modSpec] = defImpMatch;
        if (modSpec.startsWith('.')) return null;
        const prevIdent = externalDefaultByPkg.get(modSpec);
        if (prevIdent && prevIdent !== ident) return null;
        const prevOwner = seenLocalImportOwner.get(ident);
        if (prevOwner && prevOwner !== modSpec) return null;
        seenLocalImportOwner.set(ident, modSpec);
        externalDefaultByPkg.set(modSpec, ident);
        continue;
      }

      // 4. Side-effect import: `import "pkg";`
      const sideImpMatch = trimmed.match(/^import\s+['"]([^'"]+)['"]\s*;?$/);
      if (sideImpMatch) {
        if (!sideImpMatch[1].startsWith('.')) {
          sideEffectImports.add(sideImpMatch[1]);
        }
        continue;
      }

      // 5. `export * from "...";`
      const expStarMatch = trimmed.match(/^export\s+\*\s+from\s+['"]([^'"]+)['"]\s*;?$/);
      if (expStarMatch) {
        const modSpec = expStarMatch[1];
        const targetLocal = resolveLocalDtsRel(rel, modSpec, emittedDtsMap);
        if (!targetLocal) {
          if (isStarExported) {
            deferredExports.add(`export * from '${modSpec}';`);
          }
        }
        continue;
      }

      // 6. `export [type] { A, B as C } from "...";`
      const expNamedFromMatch = trimmed.match(
        /^export\s+(type\s+)?\{([^}]*)\}\s+from\s+['"]([^'"]+)['"]\s*;?$/,
      );
      if (expNamedFromMatch) {
        const [, isTypeKw, specList, modSpec] = expNamedFromMatch;
        const targetLocal = resolveLocalDtsRel(rel, modSpec, emittedDtsMap);
        if (targetLocal) {
          if (isStarExported) {
            const items = specList
              .split(',')
              .map((s) => s.trim())
              .filter(Boolean);
            const targetIsAlreadyStarExported = starExportedFiles.has(targetLocal);
            const needed = targetIsAlreadyStarExported
              ? items.filter((it) => /\s+as\s+/.test(it))
              : items;
            if (needed.length > 0) {
              deferredExports.add(`export ${isTypeKw || ''}{ ${needed.join(', ')} };`);
            }
          }
        } else if (isStarExported) {
          deferredExports.add(`export ${isTypeKw || ''}{ ${specList.trim()} } from '${modSpec}';`);
        }
        continue;
      }

      // 7. Local `export { ... };` without `from`
      const expLocalBraceMatch = trimmed.match(/^export\s+(type\s+)?\{([^}]*)\}\s*;?$/);
      if (expLocalBraceMatch) {
        const [, isTypeKw, specList] = expLocalBraceMatch;
        const cleaned = specList.trim();
        if (cleaned && isStarExported) {
          deferredExports.add(`export ${isTypeKw || ''}{ ${cleaned} };`);
        }
        continue;
      }

      // Check top-level declaration names for collisions across flattened files.
      const declMatch = line.match(
        /^(?:export\s+)?(?:declare\s+)?(?:abstract\s+)?(?:class|interface|type|const|let|var|function|enum|namespace)\s+([A-Za-z_$][\w$]*)/,
      );
      if (declMatch) {
        const ident = declMatch[1];
        if (declaredTopLevelIdents.has(ident) || seenLocalImportOwner.has(ident)) {
          return null;
        }
        declaredTopLevelIdents.add(ident);
      }

      let outLine = line;
      if (!isStarExported && /^export\s+(?:declare\s+|interface\s+|type\s+|abstract\s+)/.test(outLine)) {
        outLine = outLine.replace(/^export\s+/, '');
        if (/^(?:class|const|let|var|function|enum|abstract\s+class)\b/.test(outLine)) {
          outLine = `declare ${outLine}`;
        }
      }
      keptLines.push(outLine);
    }

    if (keptLines.length > 0) {
      let chunk = keptLines.join('\n');
      if (localNsRemap.size > 0) {
        const pattern = new RegExp(
          `\\b(${[...localNsRemap.keys()].map((k) => k.replace(/\$/g, '\\$')).join('|')})(?=\\s*\\.|\\b)`,
          'g',
        );
        chunk = chunk.replace(pattern, (matched) => localNsRemap.get(matched) || matched);
      }
      bodyChunks.push(chunk);
    }
  }

  const headerLines = [];
  for (const [pkg, canon] of canonicalNsByPkg.entries()) {
    headerLines.push(`import * as ${canon} from '${pkg}';`);
  }
  for (const [pkg, ident] of externalDefaultByPkg.entries()) {
    headerLines.push(`import ${ident} from '${pkg}';`);
  }
  for (const [pkg, specSet] of externalNamedByPkg.entries()) {
    if (specSet.size > 0) {
      headerLines.push(`import { ${[...specSet].join(', ')} } from '${pkg}';`);
    }
  }
  for (const pkg of sideEffectImports) {
    headerLines.push(`import '${pkg}';`);
  }

  const sections = [];
  if (headerLines.length > 0) {
    sections.push(headerLines.join('\n'));
  }
  if (bodyChunks.length > 0) {
    sections.push(bodyChunks.join('\n\n'));
  }
  if (deferredExports.size > 0) {
    sections.push([...deferredExports].join('\n'));
  }

  return `${sections.join('\n\n')}\n`;
}

async function copyNgPackageAssets(assetsConfig, ngPkgDir, destDir) {
  if (!Array.isArray(assetsConfig) || assetsConfig.length === 0) {
    return;
  }

  async function walkFiles(dirAbs, relPrefix = '') {
    const out = [];
    let entries;
    try {
      entries = await readdir(dirAbs, { withFileTypes: true });
    } catch {
      return out;
    }
    for (const entry of entries) {
      if (IGNORE_SCAN_DIRS.has(entry.name)) continue;
      const full = path.join(dirAbs, entry.name);
      const rel = relPrefix ? `${relPrefix}/${entry.name}` : entry.name;
      if (entry.isDirectory()) {
        out.push(...(await walkFiles(full, rel)));
      } else if (entry.isFile()) {
        out.push({ full, rel });
      }
    }
    return out;
  }

  for (const rawAsset of assetsConfig) {
    if (typeof rawAsset === 'string') {
      const cleanPat = toPosixPath(rawAsset).replace(/^\.\//, '');
      const directAbs = path.resolve(ngPkgDir, cleanPat);
      if (!picomatch.scan(cleanPat).isGlob && fs.existsSync(directAbs)) {
        const st = await stat(directAbs);
        if (st.isFile()) {
          const destFile = path.join(destDir, cleanPat);
          await mkdir(path.dirname(destFile), { recursive: true });
          await copyFile(directAbs, destFile);
        } else if (st.isDirectory()) {
          const files = await walkFiles(directAbs);
          for (const f of files) {
            const destFile = path.join(destDir, cleanPat, f.rel);
            await mkdir(path.dirname(destFile), { recursive: true });
            await copyFile(f.full, destFile);
          }
        }
        continue;
      }
      const matcher = picomatch(cleanPat, { dot: false });
      const allFiles = await walkFiles(ngPkgDir);
      for (const f of allFiles) {
        if (matcher(f.rel)) {
          const destFile = path.join(destDir, f.rel);
          await mkdir(path.dirname(destFile), { recursive: true });
          await copyFile(f.full, destFile);
        }
      }
    } else if (rawAsset && typeof rawAsset === 'object' && typeof rawAsset.input === 'string') {
      const inputAbs = path.resolve(ngPkgDir, rawAsset.input);
      if (!fs.existsSync(inputAbs)) continue;
      const globPat = rawAsset.glob || '**/*';
      const outPrefix = toPosixPath(rawAsset.output || '').replace(/^\/+|^\.\//g, '');
      const matcher = picomatch(globPat, {
        dot: false,
        ignore: Array.isArray(rawAsset.ignore) ? rawAsset.ignore : undefined,
      });
      const files = await walkFiles(inputAbs);
      for (const f of files) {
        if (matcher(f.rel)) {
          const destFile = path.join(destDir, outPrefix, f.rel);
          await mkdir(path.dirname(destFile), { recursive: true });
          await copyFile(f.full, destFile);
        }
      }
    }
  }
}

function resolveEntryFileForDir(dir, ngPkgConfig) {
  const candidates = [
    ngPkgConfig?.lib?.entryFile && path.resolve(dir, ngPkgConfig.lib.entryFile),
    path.join(dir, 'src', 'public-api.ts'),
    path.join(dir, 'src', 'public_api.ts'),
    path.join(dir, 'src', 'index.ts'),
    path.join(dir, 'public-api.ts'),
    path.join(dir, 'public_api.ts'),
    path.join(dir, 'index.ts'),
  ].filter(Boolean);
  return candidates.find((p) => fs.existsSync(p)) || null;
}

/**
 * Builds an Angular library (`ng-package.json` + secondary entry points) into Angular Package
 * Format (APF) FESM2022 + `.d.ts` declarations + copied `assets` using Rust `NgrsProgram`.
 */
export async function executeNgPackagrBuild(rawOptions = {}, context = {}) {
  const startTime = performance.now();
  const workspaceRoot = context?.workspaceRoot || rawOptions?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(rawOptions?.verbose));

  let workspace = null;
  let projectName = context?.target?.project || rawOptions?.projectName;
  let projectMeta = {};
  try {
    const loaded = await loadWorkspace(workspaceRoot);
    workspace = loaded.workspace;
    projectName = resolveProjectName(workspace, projectName);
    projectMeta = workspace.projects?.[projectName] || {};
  } catch {
    projectName = projectName || path.basename(workspaceRoot);
  }

  let options = { ...(rawOptions || {}) };
  if (workspace && projectName) {
    const targetName = context?.target?.target || 'build';
    const targets = projectMeta.architect || projectMeta.targets || {};
    if (targets[targetName]) {
      const resolvedTarget = resolveTargetOptions(
        workspace,
        {
          project: projectName,
          target: targetName,
          ...(context?.target?.configuration || options.configuration
            ? { configuration: context?.target?.configuration || options.configuration }
            : {}),
        },
        'production',
      );
      options = { ...resolvedTarget, ...options };
    }
  }

  const colors = resolveColorsOption(options.colors);
  const projectRoot = path.resolve(workspaceRoot, projectMeta.root || '');

  // Resolve primary `ng-package.json` or `package.json`
  let ngPkgConfig = {};
  let ngPkgDir = projectRoot;
  if (typeof options.project === 'string') {
    const absProj = path.resolve(workspaceRoot, options.project);
    ngPkgDir =
      fs.existsSync(absProj) && fs.statSync(absProj).isDirectory()
        ? absProj
        : path.dirname(absProj);
    const candNgPkg = absProj.endsWith('.json') ? absProj : path.join(ngPkgDir, 'ng-package.json');
    if (fs.existsSync(candNgPkg)) {
      ngPkgConfig =
        parseJsonc(await readFile(candNgPkg, 'utf8'), [], { allowTrailingComma: true }) || {};
    }
  } else {
    const candNgPkg = path.join(projectRoot, 'ng-package.json');
    if (fs.existsSync(candNgPkg)) {
      ngPkgConfig =
        parseJsonc(await readFile(candNgPkg, 'utf8'), [], { allowTrailingComma: true }) || {};
    }
  }

  const libPkgPath = path.join(ngPkgDir, 'package.json');
  const fallbackPkgPath = path.join(projectRoot, 'package.json');
  const effectivePkgPath = fs.existsSync(libPkgPath) ? libPkgPath : fallbackPkgPath;
  const libPkgJson = fs.existsSync(effectivePkgPath)
    ? JSON.parse(await readFile(effectivePkgPath, 'utf8'))
    : { name: projectName, version: '0.0.1' };
  const rootPkgName = libPkgJson.name || projectName;

  const destDir = options.outputPath
    ? path.resolve(workspaceRoot, options.outputPath)
    : ngPkgConfig.dest
      ? path.resolve(ngPkgDir, ngPkgConfig.dest)
      : path.join(workspaceRoot, 'dist', projectMeta.root || projectName);

  const primaryEntryFile = resolveEntryFileForDir(ngPkgDir, ngPkgConfig);
  if (!primaryEntryFile) {
    const msg = `Could not find library entry file (e.g. src/public-api.ts or src/index.ts) in "${ngPkgDir}".`;
    logger.error(formatBuildMessage(msg, 'error', colors));
    return { success: false, error: msg };
  }

  const tsconfigCandidates = [
    options.tsConfig && path.resolve(workspaceRoot, options.tsConfig),
    path.join(ngPkgDir, 'tsconfig.lib.prod.json'),
    path.join(ngPkgDir, 'tsconfig.lib.json'),
    path.join(projectRoot, 'tsconfig.lib.prod.json'),
    path.join(projectRoot, 'tsconfig.lib.json'),
    path.join(ngPkgDir, 'tsconfig.json'),
    path.join(projectRoot, 'tsconfig.json'),
  ].filter(Boolean);
  const baseTsconfigPath = tsconfigCandidates.find((p) => fs.existsSync(p));
  if (!baseTsconfigPath) {
    const msg = `Could not find library tsconfig.json in "${ngPkgDir}".`;
    logger.error(formatBuildMessage(msg, 'error', colors));
    return { success: false, error: msg };
  }

  if (options.deleteOutputPath ?? ngPkgConfig.deleteDestPath ?? true) {
    await rm(destDir, { recursive: true, force: true });
  }
  const fesmDir = path.join(destDir, 'fesm2022');
  await mkdir(fesmDir, { recursive: true });

  const discoveredSecondaries = await discoverSecondaryNgPackages(ngPkgDir);
  const secondaryDirSet = new Set(discoveredSecondaries.map((s) => path.resolve(s.dir)));

  const rawEntryPoints = [
    {
      isPrimary: true,
      subPath: '',
      moduleName: rootPkgName,
      dir: ngPkgDir,
      ngPkgConfig,
      entryFile: primaryEntryFile,
    },
  ];

  for (const sec of discoveredSecondaries) {
    const secCfg =
      parseJsonc(await readFile(sec.ngPkgPath, 'utf8'), [], { allowTrailingComma: true }) || {};
    const secEntryFile = resolveEntryFileForDir(sec.dir, secCfg);
    if (!secEntryFile) {
      const msg = `Could not find secondary entry file for "${rootPkgName}/${sec.subPath}" in "${sec.dir}".`;
      logger.error(formatBuildMessage(msg, 'error', colors));
      return { success: false, error: msg };
    }
    rawEntryPoints.push({
      isPrimary: false,
      subPath: sec.subPath,
      moduleName: `${rootPkgName}/${sec.subPath}`,
      dir: sec.dir,
      ngPkgConfig: secCfg,
      entryFile: secEntryFile,
    });
  }

  const allModuleNames = new Set(rawEntryPoints.map((e) => e.moduleName));
  for (const ep of rawEntryPoints) {
    const excludeDirs = ep.isPrimary
      ? secondaryDirSet
      : new Set(
          [...secondaryDirSet].filter(
            (d) => d !== path.resolve(ep.dir) && d.startsWith(path.resolve(ep.dir) + path.sep),
          ),
        );
    const imps = await collectTsImportsInDir(ep.dir, excludeDirs);
    ep.deps = [...imps].filter((imp) => imp !== ep.moduleName && allModuleNames.has(imp));
  }

  const topoWaves = groupEntryPointsByTopoWave(rawEntryPoints);
  const orderedEntryPoints = topoWaves.flat();
  const compilationMode = options.compilationMode || 'partial';
  const shouldFlattenDts = options.flattenDts !== false;
  const useBunFesmBundler =
    typeof globalThis.Bun?.build === 'function' &&
    options.bundler !== 'vite';
  const pkgSlug = slugifyPackageName(rootPkgName);

  const builtEntryDtsMap = new Map();
  const tempTsconfigDir = path.join(
    destDir,
    `.ngrs-tsconfig-${process.pid}-${Date.now().toString(36)}`,
  );
  if (orderedEntryPoints.length > 1) {
    await mkdir(tempTsconfigDir, { recursive: true });
  }

  const baseInheritedAbsPaths = {};
  if (orderedEntryPoints.length > 1) {
    let curTs = baseTsconfigPath;
    const seenTs = new Set();
    while (curTs && !seenTs.has(curTs) && fs.existsSync(curTs)) {
      seenTs.add(curTs);
      try {
        const parsedTs = JSON.parse(stripJsoncForTsconfig(await readFile(curTs, 'utf8')));
        if (parsedTs?.compilerOptions?.paths) {
          const curDir = path.dirname(curTs);
          const curBase = parsedTs.compilerOptions.baseUrl
            ? path.resolve(curDir, parsedTs.compilerOptions.baseUrl)
            : curDir;
          for (const [k, arr] of Object.entries(parsedTs.compilerOptions.paths)) {
            if (!(k in baseInheritedAbsPaths) && Array.isArray(arr)) {
              baseInheritedAbsPaths[k] = arr.map((p) => path.resolve(curBase, p));
            }
          }
        }
        if (typeof parsedTs?.extends === 'string') {
          const cand = path.resolve(path.dirname(curTs), parsedTs.extends);
          curTs = fs.existsSync(cand) ? cand : fs.existsSync(`${cand}.json`) ? `${cand}.json` : null;
        } else {
          curTs = null;
        }
      } catch {
        curTs = null;
      }
    }
  }

  const toTsconfigRelPath = (fromDir, targetAbs) => {
    const rel = toPosixPath(path.relative(fromDir, targetAbs));
    return rel.startsWith('.') ? rel : `./${rel}`;
  };

  const secondaryExports = {};
  const typesOutDir = path.join(destDir, 'types');

  async function buildSingleEntryPoint(ep, builtPathsSnapshot) {
    const epIncludePaths = [
      ...(ngPkgConfig?.lib?.styleIncludePaths || []).map((p) => path.resolve(ngPkgDir, p)),
      ...(ep.ngPkgConfig?.lib?.styleIncludePaths || []).map((p) => path.resolve(ep.dir, p)),
    ];

    let activeTsconfig = baseTsconfigPath;
    if (orderedEntryPoints.length > 1) {
      const epSlug = ep.isPrimary ? 'primary' : slugifyPackageName(ep.subPath);
      activeTsconfig = path.join(tempTsconfigDir, `tsconfig.${epSlug}.json`);
      const mergedPaths = {};
      for (const [k, absArr] of Object.entries(baseInheritedAbsPaths)) {
        mergedPaths[k] = absArr.map((absTarget) => toTsconfigRelPath(tempTsconfigDir, absTarget));
      }
      for (const [modName, dtsAbs] of builtPathsSnapshot.entries()) {
        mergedPaths[modName] = [toTsconfigRelPath(tempTsconfigDir, dtsAbs)];
      }
      const excludeGlobs = [
        '**/*.spec.ts',
        '**/*.test.ts',
        ...(ep.isPrimary
          ? discoveredSecondaries.map((s) => `${toTsconfigRelPath(tempTsconfigDir, s.dir)}/**/*`)
          : []),
      ];
      const synthTsconfig = {
        extends: toTsconfigRelPath(tempTsconfigDir, baseTsconfigPath),
        compilerOptions: {
          declaration: true,
          paths: mergedPaths,
        },
        files: [toTsconfigRelPath(tempTsconfigDir, ep.entryFile)],
        include: [],
        exclude: excludeGlobs,
      };
      await writeFile(activeTsconfig, JSON.stringify(synthTsconfig, null, 2) + '\n', 'utf8');
    }

    const compilerOpts = {
      compilationMode,
      emitDts: true,
      hmr: false,
      sourceMap: Boolean(options.sourceMap ?? true),
      ...(epIncludePaths.length > 0 ? { styleIncludePaths: epIncludePaths } : {}),
    };
    const compiler =
      typeof NgrsProgram.openAsync === 'function'
        ? await NgrsProgram.openAsync(activeTsconfig, compilerOpts)
        : NgrsProgram.open(activeTsconfig, compilerOpts);

    const diags = compiler.getDiagnostics();
    const { warnings, errors } = formatDiagnostics(diags, workspaceRoot);
    if (warnings.length > 0) {
      logger.warn(warnings.map((w) => formatBuildMessage(w, 'warning', colors)).join('\n'));
    }
    if (errors.length > 0) {
      logger.error(errors.map((e) => formatBuildMessage(e, 'error', colors)).join('\n'));
      return { ok: false, errors };
    }

    const epFlatBase = ep.isPrimary
      ? pkgSlug
      : `${pkgSlug}-${slugifyPackageName(ep.subPath)}`;
    const epFesmName = `${epFlatBase}.mjs`;

    if (useBunFesmBundler) {
      await bundleLibraryFesmWithBun({
        compiler,
        entryFile: ep.entryFile,
        fesmDir,
        epFesmName,
        workspaceRoot,
        sourceMap: Boolean(options.sourceMap ?? true),
      });
    } else {
      const { vite, isRolldownVite, angular } = await loadViteLibDeps();
      const bundlerOptionsKey = isRolldownVite ? 'rolldownOptions' : 'rollupOptions';
      await vite.build({
        configFile: false,
        envDir: false,
        root: ep.dir,
        logLevel: 'silent',
        publicDir: false,
        plugins: [
          ...angular({
            tsconfig: activeTsconfig,
            workspaceRoot,
            compilationMode,
            hmr: false,
            emitDts: false,
            deferTypecheck: false,
            useRolldown: isRolldownVite,
            suppressViteDiagnosticsLog: true,
            ...(epIncludePaths.length > 0
              ? { stylePreprocessorOptions: { includePaths: epIncludePaths } }
              : {}),
          }),
        ],
        build: {
          outDir: fesmDir,
          emptyOutDir: false,
          target: 'es2022',
          minify: false,
          sourcemap: Boolean(options.sourceMap ?? true),
          lib: {
            entry: ep.entryFile,
            formats: ['es'],
            fileName: () => epFesmName,
          },
          [bundlerOptionsKey]: {
            external: (id) => !id.startsWith('.') && !path.isAbsolute(id) && !id.startsWith('\0'),
          },
        },
      });
    }

    const epOutDir = ep.isPrimary ? destDir : path.join(destDir, ep.subPath);
    await mkdir(epOutDir, { recursive: true });
    const rawSourceBaseDir = path.resolve(path.dirname(ep.entryFile));
    let realSourceBaseDir = rawSourceBaseDir;
    try {
      realSourceBaseDir = fs.realpathSync(rawSourceBaseDir);
    } catch {}

    const emittedDtsMap = new Map();
    const emittedDtsList =
      typeof compiler.getAllEmittedDtsFiles === 'function'
        ? compiler.getAllEmittedDtsFiles()
        : compiler.getAllEmittedFiles();
    for (const emitted of emittedDtsList) {
      if (!emitted.dts) continue;
      const absOut = path.resolve(workspaceRoot, emitted.path);
      const matchedBase = absOut.startsWith(rawSourceBaseDir)
        ? rawSourceBaseDir
        : absOut.startsWith(realSourceBaseDir)
          ? realSourceBaseDir
          : null;
      if (!matchedBase) continue;
      if (
        ep.isPrimary &&
        [...secondaryDirSet].some((d) => {
          let rd = d;
          try {
            rd = fs.realpathSync(d);
          } catch {}
          return absOut.startsWith(d + path.sep) || absOut.startsWith(rd + path.sep);
        })
      ) {
        continue;
      }
      if (/\.(?:spec|test)\.[cm]?[jt]sx?$/.test(absOut)) continue;
      const rel = toPosixPath(path.relative(matchedBase, absOut)).replace(
        /\.[cm]?[jt]sx?$/,
        '.d.ts',
      );
      emittedDtsMap.set(rel, emitted.dts);
      const destDts = path.join(epOutDir, rel);
      await mkdir(path.dirname(destDts), { recursive: true });
      await writeFile(destDts, emitted.dts, 'utf8');
    }

    const entryDtsRelName = toPosixPath(path.relative(rawSourceBaseDir, ep.entryFile)).replace(
      /\.tsx?$/,
      '.d.ts',
    );
    let emittedEntryDtsAbs = path.join(epOutDir, entryDtsRelName);
    let rootTypesRel = ep.isPrimary ? `./${entryDtsRelName}` : `./${ep.subPath}/${entryDtsRelName}`;
    let subTypesRel = `./${entryDtsRelName}`;

    if (shouldFlattenDts) {
      const rolledDts = bundleEntryPointDts(entryDtsRelName, emittedDtsMap);
      if (rolledDts) {
        await mkdir(typesOutDir, { recursive: true });
        const flatDtsAbs = path.join(typesOutDir, `${epFlatBase}.d.ts`);
        await writeFile(flatDtsAbs, rolledDts, 'utf8');
        emittedEntryDtsAbs = flatDtsAbs;
        rootTypesRel = `./types/${epFlatBase}.d.ts`;
        if (!ep.isPrimary) {
          const depth = ep.subPath.split('/').length;
          const upPrefix = Array(depth).fill('..').join('/');
          subTypesRel = `${upPrefix}/types/${epFlatBase}.d.ts`;
        } else {
          subTypesRel = rootTypesRel;
        }
      }
    }

    if (!ep.isPrimary) {
      const depth = ep.subPath.split('/').length;
      const upPrefix = Array(depth).fill('..').join('/');
      const relFesmFromSub = `${upPrefix}/fesm2022/${epFesmName}`;
      const subPkgJson = {
        name: ep.moduleName,
        typings: subTypesRel,
        types: subTypesRel,
        main: relFesmFromSub,
        module: relFesmFromSub,
        es2022: relFesmFromSub,
        esm2022: relFesmFromSub,
        fesm2022: relFesmFromSub,
        sideEffects: false,
      };
      await writeFile(
        path.join(epOutDir, 'package.json'),
        JSON.stringify(subPkgJson, null, 2) + '\n',
        'utf8',
      );
      const rootRelFesm = `./fesm2022/${epFesmName}`;
      return {
        ok: true,
        ep,
        emittedEntryDtsAbs,
        secondaryKey: `./${ep.subPath}`,
        secondaryExport: {
          types: rootTypesRel,
          es2022: rootRelFesm,
          esm2022: rootRelFesm,
          default: rootRelFesm,
        },
      };
    }

    ep.entryDtsRel = rootTypesRel;
    ep.fesmRel = `./fesm2022/${epFesmName}`;
    return {
      ok: true,
      ep,
      emittedEntryDtsAbs,
    };
  }

  try {
    for (const wave of topoWaves) {
      const snapshot = new Map(builtEntryDtsMap);
      const waveResults = await Promise.all(
        wave.map((ep) => buildSingleEntryPoint(ep, snapshot)),
      );
      for (const res of waveResults) {
        if (!res.ok) {
          return { success: false, errors: res.errors };
        }
      }
      for (const res of waveResults) {
        builtEntryDtsMap.set(res.ep.moduleName, res.emittedEntryDtsAbs);
        if (res.secondaryKey) {
          secondaryExports[res.secondaryKey] = res.secondaryExport;
        }
      }
    }
  } finally {
    if (orderedEntryPoints.length > 1) {
      await rm(tempTsconfigDir, { recursive: true, force: true });
    }
  }

  const keepLifecycleScripts = Boolean(
    options.keepLifecycleScripts ?? ngPkgConfig.keepLifecycleScripts ?? false,
  );
  const allowedNonPeer =
    options.allowedNonPeerDependencies ?? ngPkgConfig.allowedNonPeerDependencies ?? [];
  if (libPkgJson.dependencies && typeof libPkgJson.dependencies === 'object') {
    const allowedRegexes = ['^tslib$', ...allowedNonPeer].map((p) => {
      try {
        return new RegExp(p);
      } catch {
        return new RegExp(`^${String(p).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`);
      }
    });
    for (const depName of Object.keys(libPkgJson.dependencies)) {
      if (!allowedRegexes.some((re) => re.test(depName))) {
        logger.warn(
          formatBuildMessage(
            `Distributing npm packages with 'dependencies' is not recommended ("${depName}"). Please consider adding ${depName} to 'peerDependencies' or 'allowedNonPeerDependencies'.`,
            'warning',
            colors,
          ),
        );
      }
    }
  }

  const primaryEp = orderedEntryPoints.find((e) => e.isPrimary);
  const outPkgJson = {
    ...libPkgJson,
    sideEffects: libPkgJson.sideEffects ?? false,
    module: primaryEp.fesmRel,
    es2022: primaryEp.fesmRel,
    esm2022: primaryEp.fesmRel,
    fesm2022: primaryEp.fesmRel,
    typings: primaryEp.entryDtsRel,
    types: primaryEp.entryDtsRel,
    exports: {
      './package.json': { default: './package.json' },
      '.': {
        types: primaryEp.entryDtsRel,
        es2022: primaryEp.fesmRel,
        esm2022: primaryEp.fesmRel,
        default: primaryEp.fesmRel,
      },
      ...secondaryExports,
      ...(libPkgJson.exports || {}),
    },
  };
  if (!keepLifecycleScripts) {
    delete outPkgJson.scripts;
  }
  await writeFile(
    path.join(destDir, 'package.json'),
    JSON.stringify(outPkgJson, null, 2) + '\n',
    'utf8',
  );

  await copyNgPackageAssets(ngPkgConfig.assets, ngPkgDir, destDir);
  for (const docName of ['README.md', 'LICENSE']) {
    const srcDoc = path.join(ngPkgDir, docName);
    const destDoc = path.join(destDir, docName);
    if (fs.existsSync(srcDoc) && !fs.existsSync(destDoc)) {
      await copyFile(srcDoc, destDoc);
    }
  }

  const sec = ((performance.now() - startTime) / 1000).toFixed(3);
  logger.info(
    `Built Angular library ${rootPkgName} (${orderedEntryPoints.length} entry point${orderedEntryPoints.length > 1 ? 's' : ''}, ${compilationMode} Ivy) to ${destDir} [${sec} seconds]`,
  );

  return {
    success: true,
    outputPath: destDir,
  };
}

export async function* executeNgPackagrBuilder(options = {}, context = {}) {
  const firstRes = await executeNgPackagrBuild(options, context);
  yield firstRes;

  if (!options.watch) {
    return;
  }

  const workspaceRoot = context?.workspaceRoot || options?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));
  const rawProject = options.project || 'ng-package.json';
  const watchDir = path.dirname(path.resolve(workspaceRoot, rawProject));

  let closed = false;
  let wakeNext = null;
  const queue = [];
  let timer = null;
  let building = false;
  let pendingRebuild = false;

  const triggerRebuild = () => {
    if (closed) return;
    if (building) {
      pendingRebuild = true;
      return;
    }
    building = true;
    executeNgPackagrBuild(options, context)
      .then((res) => {
        queue.push(res);
        if (wakeNext) {
          const w = wakeNext;
          wakeNext = null;
          w();
        }
      })
      .catch((err) => {
        logger.error(err?.message || String(err));
        queue.push({ success: false, error: err?.message || String(err) });
        if (wakeNext) {
          const w = wakeNext;
          wakeNext = null;
          w();
        }
      })
      .finally(() => {
        building = false;
        if (pendingRebuild && !closed) {
          pendingRebuild = false;
          triggerRebuild();
        }
      });
  };

  let watcher = null;
  try {
    watcher = fs.watch(watchDir, { recursive: true }, (_event, filename) => {
      if (!filename) return;
      const norm = String(filename).replace(/\\/g, '/');
      if (
        norm.startsWith('dist/') ||
        norm.includes('/dist/') ||
        norm.includes('node_modules/') ||
        norm.startsWith('.git/')
      ) {
        return;
      }
      if (!/\.(?:ts|html|css|scss|sass|less|json)$/i.test(norm)) {
        return;
      }
      if (timer) clearTimeout(timer);
      timer = setTimeout(triggerRebuild, 80);
    });
  } catch (err) {
    logger.warn(`[ngrs:ng-packagr] Watch initialization warning: ${err?.message || err}`);
    return;
  }

  const stopWatch = () => {
    if (closed) return;
    closed = true;
    if (timer) clearTimeout(timer);
    try {
      watcher?.close();
    } catch {}
    if (wakeNext) {
      const w = wakeNext;
      wakeNext = null;
      w();
    }
  };
  context?.addTeardown?.(stopWatch);

  logger.info(`[ngrs:ng-packagr] Watching ${watchDir} for library changes...`);
  try {
    while (!closed) {
      if (queue.length === 0) {
        await new Promise((resolve) => {
          wakeNext = resolve;
        });
      }
      while (queue.length > 0 && !closed) {
        yield queue.shift();
      }
    }
  } finally {
    stopWatch();
  }
}

export const ngPackagrBuilder = createBuilder(executeNgPackagrBuilder);
export default ngPackagrBuilder;
