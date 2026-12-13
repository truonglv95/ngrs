import fs from 'node:fs';
import { readdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { formatDiagnostics } from '@ngrs/vite';
import { angularTesting, resolveVitestScratchCacheDir } from '@ngrs/vite/testing';
import { parse as parseJsonc } from 'jsonc-parser';
import picomatch from 'picomatch';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import {
  loadWorkspace,
  parseTargetString,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from '../../workspace.mjs';

const IGNORE_TEST_SCAN_DIRS = new Set([
  'node_modules',
  'dist',
  '.angular',
  '.nx',
  '.git',
  'coverage',
  'out-tsc',
]);

function readBunfigTestPreloadsInDir(dir) {
  const bunfigPath = path.join(dir, 'bunfig.toml');
  if (!fs.existsSync(bunfigPath)) return [];
  try {
    const raw = fs.readFileSync(bunfigPath, 'utf8');
    const headerMatch = /^[ \t]*\[test\][ \t]*(?:#.*)?$/m.exec(raw);
    if (!headerMatch) return [];
    const after = raw.slice(headerMatch.index + headerMatch[0].length);
    const nextSec = /^[ \t]*\[[^\]]+\][ \t]*(?:#.*)?$/m.exec(after);
    const body = nextSec ? after.slice(0, nextSec.index) : after;
    const arrMatch = /^[ \t]*preload[ \t]*=[ \t]*\[([\s\S]*?)\]/m.exec(body);
    if (arrMatch) {
      const items = [];
      for (const m of arrMatch[1].matchAll(/(['"])([^'"\r\n]+)\1/g)) {
        items.push(m[2]);
      }
      return items;
    }
    const strMatch = /^[ \t]*preload[ \t]*=[ \t]*(['"])([^'"\r\n]+)\1/m.exec(body);
    if (strMatch) return [strMatch[2]];
  } catch {}
  return [];
}

function resolveFromDirs(specifier, dirs) {
  for (const dir of dirs) {
    try {
      const req = createRequire(path.join(dir, 'package.json'));
      return req.resolve(specifier);
    } catch {
      // Try next directory
    }
  }
  return null;
}

async function discoverSpecFiles(searchRoot, workspaceRoot, includePatterns, excludePatterns) {
  const results = [];
  const normIncludes = (includePatterns?.length ? includePatterns : ['**/*.spec.ts']).map((p) =>
    toPosixPath(p),
  );
  const normExcludes = (excludePatterns || []).map((p) => toPosixPath(p));

  const includeMatchers = normIncludes.map((pat) => picomatch(pat, { dot: false }));
  const excludeMatchers = normExcludes.map((pat) => picomatch(pat, { dot: true }));

  async function walk(absDir) {
    let entries;
    try {
      entries = await readdir(absDir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (entry.isDirectory()) {
        if (IGNORE_TEST_SCAN_DIRS.has(entry.name)) continue;
        await walk(path.join(absDir, entry.name));
      } else if (entry.isFile()) {
        const full = path.join(absDir, entry.name);
        const relFromSearch = toPosixPath(path.relative(searchRoot, full));
        const relFromWs = toPosixPath(path.relative(workspaceRoot, full));
        const matched = includeMatchers.some((m) => m(relFromSearch) || m(relFromWs));
        if (!matched) continue;
        const excluded = excludeMatchers.some((m) => m(relFromSearch) || m(relFromWs));
        if (!excluded) {
          results.push(full);
        }
      }
    }
  }

  await walk(searchRoot);
  return results.sort();
}

export function findExternalVitestConfig(dirs) {
  const exts = ['ts', 'mts', 'cts', 'js', 'mjs', 'cjs'];
  // Match `@angular/build` (`configuration.js`): search `vitest-base.config.*` across all candidate
  // directories FIRST, then fall back to `vitest.config.*`.
  for (const prefix of ['vitest-base.config', 'vitest.config']) {
    for (const dir of dirs) {
      for (const ext of exts) {
        const full = path.join(dir, `${prefix}.${ext}`);
        if (fs.existsSync(full) && fs.statSync(full).isFile()) {
          return full;
        }
      }
    }
  }
  return false;
}

function normalizeNonEmptyReporters(reporters) {
  if (!Array.isArray(reporters) || reporters.length === 0) {
    return undefined;
  }
  const cleaned = reporters.filter(
    (entry) =>
      (typeof entry === 'string' && entry.trim().length > 0) ||
      (Array.isArray(entry) && entry.length > 0) ||
      (entry && typeof entry === 'object' && !Array.isArray(entry)),
  );
  return cleaned.length > 0 ? cleaned : undefined;
}

async function resolveUnitTestStyleOptions({
  options,
  baseBuildOpts,
  hasExplicitBuildTarget,
  projectName,
  projectRoot,
  workspaceRoot,
  context,
  loadedWorkspace,
}) {
  const seenPaths = new Set();
  const mergedIncludePaths = [];
  const appendIncludePaths = (list) => {
    if (!Array.isArray(list)) return;
    for (const item of list) {
      if (typeof item === 'string' && item.trim().length > 0) {
        const trimmed = item.trim();
        if (!seenPaths.has(trimmed)) {
          seenPaths.add(trimmed);
          mergedIncludePaths.push(trimmed);
        }
      }
    }
  };

  appendIncludePaths(options?.stylePreprocessorOptions?.includePaths);
  appendIncludePaths(baseBuildOpts?.stylePreprocessorOptions?.includePaths);

  let mergedSass =
    baseBuildOpts?.stylePreprocessorOptions?.sass || options?.stylePreprocessorOptions?.sass
      ? {
          ...(baseBuildOpts?.stylePreprocessorOptions?.sass || {}),
          ...(options?.stylePreprocessorOptions?.sass || {}),
        }
      : undefined;

  // Check `ng-package.json` (`lib.styleIncludePaths`) for buildable/publishable Angular libraries
  const ngPkgCandidates = [];
  if (typeof baseBuildOpts?.project === 'string' && baseBuildOpts.project.trim()) {
    ngPkgCandidates.push(path.resolve(workspaceRoot, baseBuildOpts.project.trim()));
  }
  ngPkgCandidates.push(path.join(projectRoot, 'ng-package.json'));
  for (const ngPkgPath of ngPkgCandidates) {
    try {
      if (!fs.existsSync(ngPkgPath) || !fs.statSync(ngPkgPath).isFile()) continue;
      const parsed = parseJsonc(fs.readFileSync(ngPkgPath, 'utf8'), [], {
        allowTrailingComma: true,
      });
      const libStylePaths = parsed?.lib?.styleIncludePaths;
      if (Array.isArray(libStylePaths)) {
        const pkgDir = path.dirname(ngPkgPath);
        appendIncludePaths(
          libStylePaths
            .filter((p) => typeof p === 'string' && p.trim())
            .map((p) => {
              const abs = path.resolve(pkgDir, p.trim());
              return toPosixPath(path.relative(workspaceRoot, abs) || '.');
            }),
        );
      }
      break;
    } catch {
      // Ignore unreadable ng-package.json
    }
  }

  // Fallback for workspace libraries without their own `build` target `stylePreprocessorOptions`:
  // inherit `stylePreprocessorOptions` (and `inlineStyleLanguage`) from workspace application `build` targets
  let fallbackInlineStyleLanguage;
  if (!hasExplicitBuildTarget && mergedIncludePaths.length === 0) {
    let ws = context?._workspace || loadedWorkspace;
    if (!ws) {
      try {
        const loaded = await loadWorkspace(workspaceRoot);
        ws = loaded.workspace;
      } catch {
        ws = null;
      }
    }
    if (ws?.projects && typeof ws.projects === 'object') {
      const allNames = Object.keys(ws.projects).filter((n) => n !== projectName);
      const orderedNames = [];
      const pushCandidate = (n) => {
        if (n && n !== projectName && ws.projects[n] && !orderedNames.includes(n)) {
          orderedNames.push(n);
        }
      };
      pushCandidate(ws.defaultProject);
      for (const n of allNames) {
        if (ws.projects[n]?.projectType === 'application') {
          pushCandidate(n);
        }
      }
      for (const n of allNames) {
        pushCandidate(n);
      }

      for (const candName of orderedNames) {
        let candBuildOpts = null;
        try {
          candBuildOpts = resolveTargetOptions(
            ws,
            { project: candName, target: 'build' },
            'development',
          );
        } catch {
          try {
            candBuildOpts = resolveTargetOptions(ws, { project: candName, target: 'build' });
          } catch {
            candBuildOpts = null;
          }
        }
        if (!candBuildOpts) continue;
        if (!fallbackInlineStyleLanguage && typeof candBuildOpts.inlineStyleLanguage === 'string') {
          fallbackInlineStyleLanguage = candBuildOpts.inlineStyleLanguage;
        }
        const candStyleOpts = candBuildOpts.stylePreprocessorOptions;
        if (candStyleOpts?.includePaths?.length) {
          appendIncludePaths(candStyleOpts.includePaths);
        }
        if (!mergedSass && candStyleOpts?.sass && typeof candStyleOpts.sass === 'object') {
          mergedSass = { ...candStyleOpts.sass };
        }
      }
    }
  }

  const inlineStyleLanguage =
    options?.inlineStyleLanguage ??
    baseBuildOpts?.inlineStyleLanguage ??
    fallbackInlineStyleLanguage ??
    'css';

  let stylePreprocessorOptions =
    options?.stylePreprocessorOptions || baseBuildOpts?.stylePreprocessorOptions
      ? {
          ...(baseBuildOpts?.stylePreprocessorOptions || {}),
          ...(options?.stylePreprocessorOptions || {}),
        }
      : undefined;

  if (mergedIncludePaths.length > 0 || mergedSass) {
    stylePreprocessorOptions = {
      ...(stylePreprocessorOptions || {}),
      ...(mergedIncludePaths.length > 0 ? { includePaths: mergedIncludePaths } : {}),
      ...(mergedSass ? { sass: mergedSass } : {}),
    };
  }

  return { inlineStyleLanguage, stylePreprocessorOptions };
}

/**
 * Architect-compatible `@ngrs/build:unit-test` async generator powered by Vitest + `@ngrs/vite/testing`.
 * 1:1 drop-in replacement for `@angular/build:unit-test` (`ng test` / `ngrs test`).
 */
export async function* executeUnitTestBuilder(options = {}, context = {}) {
  const workspaceRoot = path.resolve(
    context?.workspaceRoot || options?.workspaceRoot || process.cwd(),
  );
  const logger = context?.logger || createConsoleLogger(Boolean(options?.verbose));

  let projectName = context?.target?.project || options?.project;
  let projectMetadata = {};
  let loadedWorkspace = null;

  if (context?.getProjectMetadata && projectName) {
    try {
      projectMetadata = await context.getProjectMetadata(projectName);
    } catch {
      projectMetadata = {};
    }
  }
  if (!projectMetadata || Object.keys(projectMetadata).length === 0) {
    try {
      const loaded = await loadWorkspace(workspaceRoot);
      loadedWorkspace = loaded.workspace;
      projectName = resolveProjectName(loaded.workspace, projectName);
      projectMetadata = loaded.workspace.projects[projectName] || {};
      if (!context?.target) {
        const wsTestOpts =
          (projectMetadata.architect || projectMetadata.targets)?.test?.options || {};
        options = { ...wsTestOpts, ...options };
      }
    } catch {
      projectName = projectName || 'app';
    }
  }

  const relProjectRoot = projectMetadata?.root ?? '';
  const projectRoot = path.resolve(workspaceRoot, relProjectRoot);
  const relSourceRoot =
    projectMetadata?.sourceRoot ??
    (fs.existsSync(path.join(projectRoot, 'src'))
      ? path.posix.join(toPosixPath(relProjectRoot), 'src')
      : toPosixPath(relProjectRoot));
  const projectSourceRoot = path.resolve(workspaceRoot, relSourceRoot);

  // Merge inherited options from `buildTarget` (`::development` by default, falling back to base
  // `build` options if the project does not define a named `development` configuration)
  const hasExplicitBuildTarget = Boolean(options.buildTarget);
  const buildTargetSpec = parseTargetString(
    options.buildTarget || '::development',
    projectName || 'app',
    'build',
  );
  const fallbackBaseSpec = {
    project: buildTargetSpec.project,
    target: buildTargetSpec.target,
  };
  let baseBuildOpts = {};
  if (context?.getTargetOptions) {
    try {
      baseBuildOpts = (await context.getTargetOptions(buildTargetSpec)) || {};
    } catch {
      if (!hasExplicitBuildTarget) {
        try {
          baseBuildOpts = (await context.getTargetOptions(fallbackBaseSpec)) || {};
        } catch {
          baseBuildOpts = {};
        }
      }
    }
  } else if (loadedWorkspace) {
    try {
      baseBuildOpts =
        resolveTargetOptions(loadedWorkspace, buildTargetSpec, 'development') || {};
    } catch {
      if (!hasExplicitBuildTarget) {
        try {
          baseBuildOpts = resolveTargetOptions(loadedWorkspace, fallbackBaseSpec) || {};
        } catch {
          baseBuildOpts = {};
        }
      }
    }
  }

  const searchDirs = [projectRoot, workspaceRoot, process.cwd()];
  const includePatterns = options.include?.length ? options.include : ['**/*.spec.ts'];
  const excludePatterns = options.exclude?.length ? options.exclude : [];

  const scanRoot = fs.existsSync(projectSourceRoot) ? projectSourceRoot : projectRoot;
  const discoveredTestFiles = await discoverSpecFiles(
    scanRoot,
    workspaceRoot,
    includePatterns,
    excludePatterns,
  );

  if (options.listTests) {
    logger.info('Discovered test files:');
    for (const file of discoveredTestFiles) {
      logger.info(`  ${path.relative(workspaceRoot, file)}`);
    }
    yield { success: true, testFiles: discoveredTestFiles };
    return;
  }

  if (discoveredTestFiles.length === 0) {
    if (options.passWithNoTests) {
      logger.info(`No tests found for "${projectName || 'app'}" (passWithNoTests: true).`);
      yield { success: true, testFiles: [] };
      return;
    }
    logger.error(
      'No tests found matching the following patterns:\n' +
        `- Included: ${includePatterns.join(', ')}\n` +
        (excludePatterns.length ? `- Excluded: ${excludePatterns.join(', ')}\n` : ''),
    );
    yield { success: false };
    return;
  }

  // Native `bun test` runner path (`"runner": "bun"` or `NGRS_TEST_RUNNER=bun`)
  const requestedRunner =
    options.runner || (options.bun ? 'bun' : undefined) || process.env.NGRS_TEST_RUNNER || 'vitest';
  if (requestedRunner === 'bun') {
    const { spawnSync } = await import('node:child_process');
    const preloadCandidates = [
      resolveFromDirs('@ngrs/bun/preload', searchDirs),
      path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../../bun/src/preload.mjs'),
    ].filter(Boolean);
    const preloadPath = preloadCandidates.find((p) => fs.existsSync(p));
    if (!preloadPath) {
      logger.error(
        `[@ngrs/build:unit-test] Could not resolve '@ngrs/bun/preload'. Install '@ngrs/bun' to use "runner": "bun".`,
      );
      yield { success: false };
      return;
    }

    const bunTsCandidates = [
      options.tsConfig ? path.resolve(workspaceRoot, options.tsConfig) : null,
      path.join(projectRoot, 'tsconfig.spec.json'),
      path.join(workspaceRoot, 'tsconfig.spec.json'),
      path.join(projectRoot, 'tsconfig.json'),
      path.join(workspaceRoot, 'tsconfig.json'),
      typeof baseBuildOpts.tsConfig === 'string'
        ? path.resolve(workspaceRoot, baseBuildOpts.tsConfig)
        : null,
    ].filter(Boolean);
    const resolvedBunTsconfig = bunTsCandidates.find((p) => fs.existsSync(p)) || null;

    const { stylePreprocessorOptions: bunStyleOpts } = await resolveUnitTestStyleOptions({
      options,
      baseBuildOpts,
      hasExplicitBuildTarget,
      projectName,
      projectRoot,
      workspaceRoot,
      context,
      loadedWorkspace,
    });
    const bunStyleIncludePaths = (bunStyleOpts?.includePaths || []).map((p) =>
      path.resolve(workspaceRoot, p),
    );
    const bunReplacements = (baseBuildOpts.fileReplacements || [])
      .map((r) => ({
        replace: r.replace ? path.resolve(workspaceRoot, r.replace) : null,
        with: (r.with ?? r.replaceWith) ? path.resolve(workspaceRoot, r.with ?? r.replaceWith) : null,
      }))
      .filter((r) => r.replace && r.with);

    const hasExplicitOptPolyfills = Array.isArray(options.polyfills) && options.polyfills.length > 0;
    const isExplicitZonelessBuildTarget =
      !hasExplicitOptPolyfills &&
      Array.isArray(baseBuildOpts.polyfills) &&
      baseBuildOpts.polyfills.length === 0;
    const isExplicitZonelessOpt =
      hasExplicitOptPolyfills &&
      !options.polyfills.some((p) => typeof p === 'string' && p.includes('zone.js'));

    const bunBin =
      typeof globalThis.Bun !== 'undefined' ? process.execPath : process.env.BUN_BIN || 'bun';
    const bunfigPreloads = [
      ...readBunfigTestPreloadsInDir(projectRoot),
      ...(projectRoot !== workspaceRoot ? readBunfigTestPreloadsInDir(workspaceRoot) : []),
    ];
    const hasNgrsPreloadInBunfig = bunfigPreloads.some(
      (p) => p === '@ngrs/bun/preload' || path.resolve(projectRoot, p) === path.resolve(preloadPath),
    );
    const bunArgs = ['test'];
    if (!hasNgrsPreloadInBunfig) {
      bunArgs.push('--preload', preloadPath);
    }

    // Forward custom `setupFiles` and `preload` entries from `angular.json` / `project.json` / CLI
    // right after `@ngrs/bun/preload`, skipping any script already listed in `bunfig.toml`!
    const existingBunfigResolved = new Set(
      bunfigPreloads.map((p) =>
        p.startsWith('.') || path.isAbsolute(p) ? path.resolve(projectRoot, p) : p,
      ),
    );
    const extraCustomPreloads = [
      ...(Array.isArray(options.preload) ? options.preload : []),
      ...(Array.isArray(options.setupFiles) ? options.setupFiles : []),
    ];
    const seenExtraPreloads = new Set();
    for (const rawEntry of extraCustomPreloads) {
      if (typeof rawEntry !== 'string' || !rawEntry.trim()) continue;
      const trimmed = rawEntry.trim();
      const candProject = path.resolve(projectRoot, trimmed);
      const candWs = path.resolve(workspaceRoot, trimmed);
      const resolvedEntry = fs.existsSync(candProject)
        ? candProject
        : fs.existsSync(candWs)
          ? candWs
          : resolveFromDirs(trimmed, searchDirs) || candWs;
      if (
        resolvedEntry === path.resolve(preloadPath) ||
        existingBunfigResolved.has(resolvedEntry) ||
        existingBunfigResolved.has(trimmed) ||
        seenExtraPreloads.has(resolvedEntry)
      ) {
        continue;
      }
      seenExtraPreloads.add(resolvedEntry);
      bunArgs.push('--preload', resolvedEntry);
    }
    // Match `@angular/build:unit-test` & Vitest: default `isolate: false` unless explicitly enabled
    const shouldIsolate = Boolean(options.isolate ?? false);
    const availCpus = typeof os.availableParallelism === 'function' ? os.availableParallelism() : 4;
    let willSpawnMultipleWorkers = false;

    if (shouldIsolate && !options.watch) {
      if (discoveredTestFiles.length > 1) {
        const explicitMax = options.maxWorkers ? Number(options.maxWorkers) : 0;
        if (explicitMax > 1) {
          bunArgs.push(`--parallel=${explicitMax}`);
          willSpawnMultipleWorkers = true;
        } else if (explicitMax === 1) {
          bunArgs.push('--isolate');
        } else {
          // `--parallel` spawns CPU-core worker processes and implies `--isolate` (fresh globalThis per file!)
          bunArgs.push('--parallel');
          willSpawnMultipleWorkers = true;
        }
      } else {
        bunArgs.push('--isolate');
      }
    } else if (!shouldIsolate && !options.watch) {
      const cpuCap = Math.max(1, Math.min(8, Math.floor(availCpus * 0.75)));
      // A single Bun JSC process compiles + runs ~150-200 Angular TestBed specs in ~370ms; only shard
      // across multiple `--parallel --no-isolate` processes on very large suites (>150 spec files).
      const desiredWorkers = options.maxWorkers
        ? Math.max(1, Number(options.maxWorkers) || 1)
        : Math.max(1, Math.min(cpuCap, Math.ceil(discoveredTestFiles.length / 150)));
      if (desiredWorkers > 1 && discoveredTestFiles.length > 1) {
        bunArgs.push(`--parallel=${desiredWorkers}`, '--no-isolate');
        willSpawnMultipleWorkers = true;
      }
    }
    if (options.watch) bunArgs.push('--watch');
    if (options.coverage) bunArgs.push('--coverage');
    if (options.filter) bunArgs.push('--test-name-pattern', String(options.filter));
    for (const specAbs of discoveredTestFiles) {
      bunArgs.push(specAbs);
    }

    // Pre-compile & persist `.angular/cache/ngrs-cache.bin` ONCE in the parent process whenever
    // multiple parallel Bun workers will launch (or `typeCheck: true` is requested), so workers
    // hit warm `ngrs-cache.bin` in ~5ms instead of compiling files redundantly across processes!
    let prewarmCacheKey = '';
    let prewarmCacheRoot = '';
    const wantBunStripStyles = Boolean(options.stripStyles && !options.browsers?.length);
    if (
      !options.watch &&
      resolvedBunTsconfig &&
      (willSpawnMultipleWorkers || shouldIsolate || options.typeCheck === true)
    ) {
      try {
        const localReq = createRequire(import.meta.url);
        const { NgrsProgram, purgeMemory } = localReq('@ngrs/compiler');
        let canonWsRoot = workspaceRoot;
        let canonTsconfig = resolvedBunTsconfig;
        try {
          canonWsRoot = fs.realpathSync(workspaceRoot);
          canonTsconfig = fs.realpathSync(resolvedBunTsconfig);
        } catch {}
        const wantTc = options.typeCheck === true;
        const openOpts = {
          workspaceRoot: canonWsRoot,
          compilationMode: wantTc ? 'full' : 'experimental-local',
          hmr: false,
          sourceMap: Boolean(options.coverage),
          emitDts: false,
          supportTestBed: true,
          skipTypecheck: !wantTc,
          emitOnError: !wantTc,
          oneShot: true,
          ...(wantBunStripStyles ? { stripStyles: true } : {}),
          ...(bunReplacements.length > 0 ? { fileReplacements: bunReplacements } : {}),
          ...(bunStyleIncludePaths.length > 0 ? { styleIncludePaths: bunStyleIncludePaths } : {}),
        };
        let prog =
          typeof NgrsProgram.openAsync === 'function'
            ? await NgrsProgram.openAsync(canonTsconfig, openOpts)
            : NgrsProgram.open(canonTsconfig, openOpts);
        prewarmCacheKey = typeof prog?.getCacheKey === 'function' ? prog.getCacheKey() : '';
        prewarmCacheRoot =
          typeof prog?.getCacheRootDir === 'function' ? prog.getCacheRootDir() : '';
        if (wantTc) {
          const diags = prog.getDiagnostics?.() || [];
          const formatted =
            typeof formatDiagnostics === 'function' ? formatDiagnostics(diags) : { errors: [], warnings: [] };
          for (const w of formatted.warnings || []) logger.warn(w);
          if (formatted.errors?.length) {
            for (const e of formatted.errors) logger.error(e);
            prog = null;
            if (typeof purgeMemory === 'function') purgeMemory();
            yield { success: false };
            return;
          }
        }
        prog = null;
        if (typeof purgeMemory === 'function') purgeMemory();
      } catch {
        // Non-fatal: individual Bun workers fall back gracefully if pre-warming fails
      }
    }

    const childEnv = {
      ...process.env,
      NGRS_BUN_BUILDER_MANAGED_SETUP: '1',
      NGRS_BUN_TEST_WORKSPACE_ROOT: workspaceRoot,
      NGRS_BUN_TEST_PROJECT_ROOT: projectRoot,
      ...(resolvedBunTsconfig ? { NGRS_BUN_TEST_TSCONFIG: resolvedBunTsconfig } : {}),
      ...(!options.watch && resolvedBunTsconfig
        ? {
            NGRS_BUN_TEST_AOT: '1',
            NGRS_BUN_COMPILATION_MODE: options.typeCheck === true ? 'full' : 'experimental-local',
          }
        : {}),
      ...(prewarmCacheKey ? { NGRS_BUN_PROGRAM_CACHE_KEY: prewarmCacheKey } : {}),
      ...(prewarmCacheRoot ? { NGRS_BUN_CACHE_ROOT: prewarmCacheRoot } : {}),
      ...(wantBunStripStyles ? { NGRS_BUN_STRIP_STYLES: '1' } : {}),
      ...(options.watch ? { NGRS_BUN_WATCH: '1' } : {}),
      ...(options.coverage ? { NGRS_BUN_COVERAGE: '1' } : {}),
      ...(bunStyleIncludePaths.length > 0
        ? { NGRS_BUN_STYLE_INCLUDE_PATHS: JSON.stringify(bunStyleIncludePaths) }
        : {}),
      ...(bunReplacements.length > 0
        ? { NGRS_BUN_FILE_REPLACEMENTS: JSON.stringify(bunReplacements) }
        : {}),
      ...(isExplicitZonelessBuildTarget || isExplicitZonelessOpt ? { NGRS_ZONELESS: '1' } : {}),
    };

    const res = spawnSync(bunBin, bunArgs, {
      cwd: projectRoot,
      stdio: 'inherit',
      env: childEnv,
    });
    if (res.error) {
      logger.error(`[@ngrs/build:unit-test] Failed to launch bun test: ${res.error.message}`);
      yield { success: false, error: res.error.message };
      return;
    }
    yield { success: res.status === 0 };
    return;
  }

  // Resolve `vitest/node` from project / workspace `node_modules`
  const vitestNodeEntry = resolveFromDirs('vitest/node', searchDirs);
  let vitestNode;
  try {
    vitestNode = vitestNodeEntry
      ? await import(pathToFileURL(vitestNodeEntry).href)
      : await import('vitest/node');
  } catch (err) {
    logger.error(
      `The 'vitest' package was not found in "${workspaceRoot}". Please install 'vitest' and 'happy-dom' to run unit tests.`,
    );
    yield { success: false, error: err instanceof Error ? err.message : String(err) };
    return;
  }

  const explicitEnv =
    typeof options.environment === 'string' && options.environment.trim().length > 0
      ? options.environment.trim()
      : undefined;
  const hasHappyDom = Boolean(resolveFromDirs('happy-dom', searchDirs));
  const hasJsdom = Boolean(resolveFromDirs('jsdom', searchDirs));
  let declaredPkgDomEnv = undefined;
  for (const dir of searchDirs) {
    try {
      const pkgPath = path.join(dir, 'package.json');
      if (!fs.existsSync(pkgPath)) continue;
      const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
      const pkgHasHappy = Boolean(
        (pkg?.devDependencies && 'happy-dom' in pkg.devDependencies) ||
          (pkg?.dependencies && 'happy-dom' in pkg.dependencies),
      );
      const pkgHasJsdom = Boolean(
        (pkg?.devDependencies && 'jsdom' in pkg.devDependencies) ||
          (pkg?.dependencies && 'jsdom' in pkg.dependencies),
      );
      if (pkgHasJsdom && !pkgHasHappy && hasJsdom) {
        declaredPkgDomEnv = 'jsdom';
        break;
      }
      if (pkgHasHappy && !pkgHasJsdom && hasHappyDom) {
        declaredPkgDomEnv = 'happy-dom';
        break;
      }
    } catch {
      // Ignore unreadable package.json
    }
  }
  const detectedDomEnv =
    declaredPkgDomEnv ?? (hasHappyDom ? 'happy-dom' : hasJsdom ? 'jsdom' : undefined);
  const targetEnv = explicitEnv ?? detectedDomEnv;
  const envSource = explicitEnv
    ? 'explicit'
    : declaredPkgDomEnv
      ? 'from package.json'
      : 'auto-detected';

  if (!options.browsers?.length) {
    if (explicitEnv === 'happy-dom' && !hasHappyDom) {
      logger.error(
        `The 'happy-dom' package was not found in "${workspaceRoot}". Please install 'happy-dom' (e.g. 'npm i -D happy-dom') or switch to 'jsdom'.`,
      );
      yield { success: false, error: `Missing 'happy-dom' dependency.` };
      return;
    }
    if (explicitEnv === 'jsdom' && !hasJsdom) {
      logger.error(
        `The 'jsdom' package was not found in "${workspaceRoot}". Please install 'jsdom' (e.g. 'npm i -D jsdom') or 'happy-dom'.`,
      );
      yield { success: false, error: `Missing 'jsdom' dependency.` };
      return;
    }
    if (!explicitEnv && !detectedDomEnv) {
      logger.error(
        `Neither 'happy-dom' nor 'jsdom' was found in "${workspaceRoot}". Please install 'happy-dom' or 'jsdom' to run DOM unit tests.`,
      );
      yield { success: false, error: `Missing DOM test environment ('happy-dom' or 'jsdom').` };
      return;
    }
    if (targetEnv) {
      logger.info(`[ngrs] test environment: ${targetEnv} (${envSource})`);
    }
  }

  // Resolve tsconfig (`options.tsConfig` -> `<projectRoot>/tsconfig.spec.json` -> `baseBuildOpts.tsConfig`)
  let explicitTsconfig = options.tsConfig;
  if (!explicitTsconfig) {
    const candProjectSpec = path.join(projectRoot, 'tsconfig.spec.json');
    const candWsSpec = path.join(workspaceRoot, 'tsconfig.spec.json');
    if (fs.existsSync(candProjectSpec)) {
      explicitTsconfig = candProjectSpec;
    } else if (fs.existsSync(candWsSpec)) {
      explicitTsconfig = candWsSpec;
    } else if (typeof baseBuildOpts.tsConfig === 'string') {
      explicitTsconfig = undefined; // Let `angularTesting` synthesize a spec config extending tsconfig
    }
  }

  const explicitPolyfills =
    Array.isArray(options.polyfills) && options.polyfills.length > 0
      ? options.polyfills
      : undefined;
  const rawPolyfills =
    explicitPolyfills ??
    (Array.isArray(baseBuildOpts.polyfills)
      ? baseBuildOpts.polyfills
      : typeof baseBuildOpts.polyfills === 'string'
        ? [baseBuildOpts.polyfills]
        : []);

  const isInteractiveTty = Boolean(
    process.stdout.isTTY && process.stdin.isTTY && !process.env.CI,
  );
  let watch = Boolean(
    options.watch ?? (options.ui ? true : isInteractiveTty && context?.isCliInteractive !== false),
  );
  if (options.ui && options.watch === false) {
    logger.warn("The '--ui' option requires watch mode. The '--no-watch' flag will be ignored.");
    watch = true;
  }

  let externalConfigPath = false;
  if (typeof options.runnerConfig === 'string' && options.runnerConfig.length > 0) {
    externalConfigPath = path.resolve(workspaceRoot, options.runnerConfig);
  } else if (options.runnerConfig === true) {
    externalConfigPath = findExternalVitestConfig([projectRoot, workspaceRoot]);
  }

  const relativeDiscovered = discoveredTestFiles.map((f) =>
    toPosixPath(path.relative(projectRoot, f)),
  );

  const rawReplacements = baseBuildOpts.fileReplacements || [];
  const fileReplacements = rawReplacements
    .map((r) => ({
      replace: r.replace,
      with: r.with ?? r.replaceWith,
    }))
    .filter((r) => r.replace && r.with);

  const {
    inlineStyleLanguage: effectiveInlineStyleLanguage,
    stylePreprocessorOptions: effectiveStylePreprocessorOptions,
  } = await resolveUnitTestStyleOptions({
    options,
    baseBuildOpts,
    hasExplicitBuildTarget,
    projectName,
    projectRoot,
    workspaceRoot,
    context,
    loadedWorkspace,
  });

  const rawBrowsers = Array.isArray(options.browsers)
    ? options.browsers.filter((b) => typeof b === 'string' && b.trim())
    : [];
  const normalizeVitestBrowserName = (raw) => {
    const lower = raw.trim().toLowerCase();
    if (lower.includes('chrome') || lower.includes('chromium') || lower.includes('edge')) {
      return 'chromium';
    }
    if (lower.includes('firefox')) return 'firefox';
    if (lower.includes('safari') || lower.includes('webkit')) return 'webkit';
    return lower;
  };

  /** @type {(() => Promise<{ warnings: string[], errors: string[] }>) | null} */
  let flushDeferredTypecheck = null;

  // Inherit `conditions` from `buildTarget` options (preserving an empty array `[]` to omit default conditions)
  const buildConditions = Array.isArray(options.conditions)
    ? options.conditions.filter((c) => typeof c === 'string')
    : Array.isArray(baseBuildOpts?.conditions)
      ? baseBuildOpts.conditions.filter((c) => typeof c === 'string')
      : undefined;

  const testingPlugins = angularTesting({
    workspaceRoot,
    projectRoot: path.relative(workspaceRoot, projectRoot) || '.',
    tsconfig: explicitTsconfig,
    polyfills: rawPolyfills,
    providersFile: options.providersFile,
    setupFiles: options.setupFiles?.length ? options.setupFiles : undefined,
    inlineStyleLanguage: effectiveInlineStyleLanguage,
    stylePreprocessorOptions: effectiveStylePreprocessorOptions,
    fileReplacements,
    ...(buildConditions !== undefined ? { conditions: buildConditions } : {}),
    environment: explicitEnv ?? (externalConfigPath ? undefined : targetEnv),
    isolate: options.isolate,
    pool: options.pool,
    maxWorkers: options.maxWorkers,
    browsers: rawBrowsers.length > 0 ? rawBrowsers : undefined,
    discoveredSpecCount: discoveredTestFiles.length,
    teardown: !options.debug,
    include: relativeDiscovered,
    exclude: excludePatterns,
    ...(options.typeCheck !== undefined ? { typeCheck: options.typeCheck } : {}),
    ...(options.stripStyles && !rawBrowsers.length ? { stripStyles: true } : {}),
    deferTypecheck: !watch && options.typeCheck !== false,
    suppressViteDiagnosticsLog: !watch,
    onDeferredTypecheckReady(fn) {
      flushDeferredTypecheck = fn;
    },
  });

  const normalizedReporters = normalizeNonEmptyReporters(options.reporters);
  const normalizedCoverageReporters = normalizeNonEmptyReporters(options.coverageReporters);

  let defaultCoverageExcludes = ['**/*.spec.ts', '**/*.test.ts'];
  if (options.coverage && options.coverageExclude?.length) {
    try {
      const vitestConfigEntry = resolveFromDirs('vitest/config', searchDirs);
      const vitestConfigMod = vitestConfigEntry
        ? await import(pathToFileURL(vitestConfigEntry).href)
        : await import('vitest/config');
      if (Array.isArray(vitestConfigMod?.coverageConfigDefaults?.exclude)) {
        defaultCoverageExcludes = vitestConfigMod.coverageConfigDefaults.exclude;
      }
    } catch {
      // Keep standard spec/test coverage exclusions fallback
    }
  }

  const cliOptions = {
    config: externalConfigPath,
    root: projectRoot,
    watch,
    passWithNoTests: Boolean(options.passWithNoTests ?? false),
    ...(options.filter !== undefined ? { testNamePattern: options.filter } : {}),
    ...(options.outputFile !== undefined ? { outputFile: options.outputFile } : {}),
    ...(normalizedReporters ? { reporters: normalizedReporters } : {}),
    ...(typeof options.ui === 'boolean' ? { ui: options.ui } : {}),
    ...(rawBrowsers.length > 0
      ? {
          browser: {
            enabled: true,
            headless: options.headless !== false,
            provider: 'playwright',
            instances: [...new Set(rawBrowsers.map(normalizeVitestBrowserName))].map((browser) => ({
              browser,
            })),
          },
        }
      : {}),
    ...(options.coverage
      ? {
          coverage: {
            enabled: true,
            excludeAfterRemap: true,
            reportOnFailure: true,
            reportsDirectory: options.reportsDirectory
              ? toPosixPath(path.resolve(workspaceRoot, options.reportsDirectory))
              : toPosixPath(path.join('coverage', projectName || 'app')),
            ...(normalizedCoverageReporters ? { reporter: normalizedCoverageReporters } : {}),
            ...(options.coverageInclude?.length ? { include: options.coverageInclude } : {}),
            ...(options.coverageExclude?.length
              ? {
                  exclude: [...new Set([...options.coverageExclude, ...defaultCoverageExcludes])],
                }
              : {}),
            ...(options.coverageThresholds && Object.keys(options.coverageThresholds).length > 0
              ? { thresholds: options.coverageThresholds }
              : {}),
          },
        }
      : {}),
  };

  const viteServerOverrides = {
    cacheDir: resolveVitestScratchCacheDir(workspaceRoot, projectName || 'app'),
    plugins: testingPlugins,
  };

  process.exitCode = 0;
  const vitest = await vitestNode.startVitest('test', [], cliOptions, viteServerOverrides);
  if (!vitest) {
    yield { success: false };
    return;
  }

  context?.addTeardown?.(async () => {
    await vitest.close();
  });

  try {
    const testModules = vitest.state.getTestModules();
    let success =
      testModules.length > 0 && testModules.every((testModule) => testModule.ok());
    if (success && process.exitCode === 1) {
      success = false;
      process.exitCode = 0;
    }

    if (flushDeferredTypecheck) {
      const fn = flushDeferredTypecheck;
      flushDeferredTypecheck = null;
      const tcRes = await fn();
      if (tcRes?.warnings?.length) {
        for (const w of tcRes.warnings) logger.warn(w);
      }
      if (tcRes?.errors?.length) {
        for (const e of tcRes.errors) logger.error(e);
        success = false;
      }
    }

    if (!watch) {
      await vitest.close();
      yield { success };
      return;
    }

    yield { success };
    await new Promise((resolve) => {
      vitest.onClose(resolve);
    });
  } finally {
    if (flushDeferredTypecheck) {
      const fn = flushDeferredTypecheck;
      flushDeferredTypecheck = null;
      await fn().catch(() => {});
    }
    if (!watch) {
      await vitest.close().catch(() => {});
    }
  }
}

export const unitTestBuilder = createBuilder(executeUnitTestBuilder);
export default unitTestBuilder;
