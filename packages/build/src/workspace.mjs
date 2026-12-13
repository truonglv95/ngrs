import fs from 'node:fs';
import { lstat, readdir, readFile, stat } from 'node:fs/promises';
import path from 'node:path';
import { parse as parseJsonc, printParseErrorCode } from 'jsonc-parser';
import picomatch from 'picomatch';

const WORKSPACE_FILENAMES = ['angular.json', 'workspace.json'];
const NX_WORKSPACE_FILENAME = 'nx.json';
const NX_SCAN_IGNORE_DIRS = new Set([
  'node_modules',
  'dist',
  '.nx',
  '.angular',
  '.git',
  'target',
  'coverage',
  'out-tsc',
  '_submodules',
]);
const DEFAULT_ASSET_IGNORE_FILES = new Set(['.gitkeep', '.DS_Store', 'Thumbs.db']);

export function isSubDirectory(parentDir, candidatePath) {
  const resolvedParent = path.resolve(parentDir);
  const resolvedCandidate = path.resolve(resolvedParent, candidatePath);
  const rel = path.relative(resolvedParent, resolvedCandidate);
  return rel === '' || (!rel.startsWith('..') && !path.isAbsolute(rel));
}

export function toPosixPath(p) {
  return p.replace(/\\/g, '/');
}

/**
 * Walks up from `startDir` to locate `angular.json`, `workspace.json`, or `nx.json`.
 *
 * @param {string} [startDir]
 * @returns {string | null}
 */
export function findWorkspaceFile(startDir = process.cwd()) {
  let current = path.resolve(startDir);
  let foundNxJson = null;
  while (true) {
    for (const name of WORKSPACE_FILENAMES) {
      const candidate = path.join(current, name);
      if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
        return candidate;
      }
    }
    if (!foundNxJson) {
      const nxCandidate = path.join(current, NX_WORKSPACE_FILENAME);
      if (fs.existsSync(nxCandidate) && fs.statSync(nxCandidate).isFile()) {
        foundNxJson = nxCandidate;
      }
    }
    const parent = path.dirname(current);
    if (parent === current) {
      return foundNxJson;
    }
    current = parent;
  }
}

async function discoverNxProjectJsonFiles(workspaceRoot) {
  const found = [];

  async function scanDir(absDir) {
    let entries;
    try {
      entries = await readdir(absDir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (entry.isDirectory()) {
        if (NX_SCAN_IGNORE_DIRS.has(entry.name) || entry.name.startsWith('.')) {
          continue;
        }
        await scanDir(path.join(absDir, entry.name));
      } else if (entry.isFile() && entry.name === 'project.json') {
        found.push(path.join(absDir, entry.name));
      }
    }
  }

  await scanDir(workspaceRoot);
  return found.sort();
}

/**
 * Reads and parses `angular.json` / `workspace.json` OR an Nx `nx.json` + `project.json`
 * monorepo workspace (supporting JSONC comments and trailing commas).
 *
 * @param {string} [startDirOrFile]
 */
export async function loadWorkspace(startDirOrFile = process.cwd()) {
  let workspaceFile = null;
  const resolvedArg = path.resolve(startDirOrFile);
  if (fs.existsSync(resolvedArg) && fs.statSync(resolvedArg).isFile()) {
    workspaceFile = resolvedArg;
  } else {
    workspaceFile = findWorkspaceFile(resolvedArg);
  }

  if (!workspaceFile) {
    throw new Error(
      `Could not find an Angular or Nx workspace file ('angular.json', 'workspace.json', or 'nx.json') starting from "${resolvedArg}".`,
    );
  }

  const workspaceRoot = path.dirname(workspaceFile);
  const raw = await readFile(workspaceFile, 'utf8');
  const errors = [];
  const parsedRoot = parseJsonc(raw, errors, { allowTrailingComma: true }) || {};
  if (errors.length > 0) {
    const first = errors[0];
    throw new Error(
      `Failed to parse workspace file "${workspaceFile}": ${printParseErrorCode(first.error)} at offset ${first.offset}.`,
    );
  }

  const isNxRootFile = path.basename(workspaceFile) === NX_WORKSPACE_FILENAME;
  const workspace = isNxRootFile
    ? {
        version: 2,
        defaultProject: parsedRoot.defaultProject,
        projects: {},
        nxJson: parsedRoot,
      }
    : parsedRoot;

  workspace._workspaceRoot = workspaceRoot;
  workspace.projects ??= {};
  if (!workspace.nxJson) {
    const candNxJson = path.join(workspaceRoot, NX_WORKSPACE_FILENAME);
    if (fs.existsSync(candNxJson)) {
      try {
        const nxRaw = await readFile(candNxJson, 'utf8');
        workspace.nxJson = parseJsonc(nxRaw, [], { allowTrailingComma: true }) || {};
      } catch {
        // Ignore unreadable nx.json
      }
    }
  }

  // Discover standalone Nx `project.json` files when running in an Nx or hybrid workspace
  if (isNxRootFile || fs.existsSync(path.join(workspaceRoot, NX_WORKSPACE_FILENAME))) {
    const projectJsonFiles = await discoverNxProjectJsonFiles(workspaceRoot);
    for (const projFile of projectJsonFiles) {
      const projRaw = await readFile(projFile, 'utf8');
      const projErrs = [];
      const projCfg = parseJsonc(projRaw, projErrs, { allowTrailingComma: true });
      if (projErrs.length > 0 || !projCfg || typeof projCfg !== 'object') {
        continue;
      }
      const relRoot = toPosixPath(path.relative(workspaceRoot, path.dirname(projFile)));
      let inferredName = projCfg.name;
      if (!inferredName) {
        if (!relRoot || relRoot === '.') {
          try {
            const rootPkg = JSON.parse(
              await readFile(path.join(workspaceRoot, 'package.json'), 'utf8'),
            );
            inferredName = rootPkg.name;
          } catch {
            inferredName = path.basename(workspaceRoot);
          }
        } else {
          inferredName = path.basename(relRoot);
        }
      }
      if (!workspace.projects[inferredName] || typeof workspace.projects[inferredName] === 'string') {
        workspace.projects[inferredName] = {
          ...projCfg,
          root: projCfg.root ?? relRoot,
        };
      }
    }
  }

  // Expand string project pointers (`"my-app": "apps/my-app"`) used in some Nx `workspace.json` files
  for (const [projName, projVal] of Object.entries(workspace.projects)) {
    if (typeof projVal === 'string') {
      const candidateProjJson = path.join(workspaceRoot, projVal, 'project.json');
      if (fs.existsSync(candidateProjJson)) {
        const projRaw = await readFile(candidateProjJson, 'utf8');
        const projCfg = parseJsonc(projRaw, [], { allowTrailingComma: true }) || {};
        workspace.projects[projName] = {
          ...projCfg,
          root: projCfg.root ?? toPosixPath(projVal),
        };
      }
    }
  }

  return {
    workspaceFile,
    workspaceRoot,
    workspace,
  };
}

/**
 * Resolves the target project name from an explicit CLI argument, `defaultProject`, or the first
 * application project in `projects`.
 */
export function resolveProjectName(workspace, requestedProject) {
  const projects = workspace?.projects || {};
  const names = Object.keys(projects);
  if (names.length === 0) {
    throw new Error('No projects are defined in angular.json.');
  }

  if (requestedProject) {
    if (!projects[requestedProject]) {
      throw new Error(
        `Project "${requestedProject}" does not exist in angular.json. Available projects: ${names.join(', ')}.`,
      );
    }
    return requestedProject;
  }

  if (workspace.defaultProject && projects[workspace.defaultProject]) {
    return workspace.defaultProject;
  }

  const firstApp = names.find((name) => {
    const p = projects[name];
    return (
      p?.projectType === 'application' ||
      Boolean((p?.architect || p?.targets)?.build)
    );
  });

  return firstApp || names[0];
}

/**
 * Parses an Angular target string (`project:target[:configuration]`, supporting abbreviated forms
 * like `::development` or `:build:production,fr`).
 */
export function parseTargetString(
  specifier,
  defaultProject = '',
  defaultTarget = 'build',
) {
  const parts = specifier.split(':');
  if (parts.length < 2 || parts.length > 3) {
    throw new Error(`Invalid Angular target specifier: "${specifier}".`);
  }
  const project = parts[0] || defaultProject;
  const target = parts[1] || defaultTarget;
  const configuration = parts.length === 3 && parts[2] !== '' ? parts[2] : undefined;
  return {
    project,
    target,
    ...(configuration !== undefined ? { configuration } : {}),
  };
}

/**
 * Recursively interpolates Nx configuration tokens (`{projectRoot}`, `{projectName}`,
 * `{workspaceRoot}`) inside strings, arrays, and plain objects.
 */
export function interpolateNxTokens(
  value,
  { projectRoot = '', projectName = '', workspaceRoot = '' } = {},
) {
  if (typeof value === 'string') {
    if (!value.includes('{')) {
      return value;
    }
    const cleanProjRoot = toPosixPath(String(projectRoot || '')).replace(/^\/+|\/+$/g, '');
    const cleanWsRoot = workspaceRoot
      ? toPosixPath(path.resolve(workspaceRoot)).replace(/\/+$/, '')
      : '';
    let out = value;
    if (out.includes('{projectRoot}')) {
      if (!cleanProjRoot || cleanProjRoot === '.') {
        out = out
          .replace(/\{projectRoot\}\/+/g, '')
          .replace(/\/+\{projectRoot\}/g, '')
          .replace(/\{projectRoot\}/g, '.');
      } else {
        out = out.replace(/\{projectRoot\}/g, cleanProjRoot);
      }
    }
    if (projectName && out.includes('{projectName}')) {
      out = out.replace(/\{projectName\}/g, projectName);
    }
    if (cleanWsRoot && out.includes('{workspaceRoot}')) {
      out = out.replace(/\{workspaceRoot\}/g, cleanWsRoot);
    }
    return out;
  }
  if (Array.isArray(value)) {
    return value.map((item) =>
      interpolateNxTokens(item, { projectRoot, projectName, workspaceRoot }),
    );
  }
  if (value && typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype) {
    const next = {};
    for (const [k, v] of Object.entries(value)) {
      next[k] = interpolateNxTokens(v, { projectRoot, projectName, workspaceRoot });
    }
    return next;
  }
  return value;
}

/**
 * Merges `nx.json` `targetDefaults` + `architect[target].options` with one or more comma-separated
 * `configurations[name]` entries, falling back to `defaultConfiguration` or `fallbackConfiguration`
 * (`'production'` for `build`, `'development'` for `serve`).
 */
export function resolveTargetOptions(
  workspace,
  targetSpec,
  fallbackConfiguration = undefined,
) {
  const project = workspace?.projects?.[targetSpec.project];
  if (!project) {
    throw new Error(`Project "${targetSpec.project}" not found in workspace.`);
  }

  const targets = project.architect || project.targets || {};
  const targetDef = targets[targetSpec.target];
  if (!targetDef) {
    throw new Error(
      `Target "${targetSpec.target}" is not configured for project "${targetSpec.project}".`,
    );
  }

  const targetDefaults = workspace?.nxJson?.targetDefaults;
  const executorName = targetDef.executor || targetDef.builder;
  const matchingDefaults = [];
  if (targetDefaults && typeof targetDefaults === 'object') {
    if (targetDefaults[targetSpec.target] && typeof targetDefaults[targetSpec.target] === 'object') {
      matchingDefaults.push(targetDefaults[targetSpec.target]);
    }
    if (
      executorName &&
      executorName !== targetSpec.target &&
      targetDefaults[executorName] &&
      typeof targetDefaults[executorName] === 'object'
    ) {
      matchingDefaults.push(targetDefaults[executorName]);
    }
  }

  let defaultBaseOpts = {};
  const defaultConfigs = {};
  let defaultFallbackConfigName;
  for (const def of matchingDefaults) {
    if (def.options && typeof def.options === 'object') {
      defaultBaseOpts = { ...defaultBaseOpts, ...structuredClone(def.options) };
    }
    if (def.configurations && typeof def.configurations === 'object') {
      for (const [cName, cObj] of Object.entries(def.configurations)) {
        if (cObj && typeof cObj === 'object') {
          defaultConfigs[cName] = { ...(defaultConfigs[cName] || {}), ...structuredClone(cObj) };
        }
      }
    }
    if (def.defaultConfiguration && !defaultFallbackConfigName) {
      defaultFallbackConfigName = def.defaultConfiguration;
    }
  }

  const baseOptions = {
    ...defaultBaseOpts,
    ...structuredClone(targetDef.options || {}),
  };
  const configurations = { ...defaultConfigs };
  for (const [cName, cObj] of Object.entries(targetDef.configurations || {})) {
    if (cObj && typeof cObj === 'object') {
      configurations[cName] = { ...(configurations[cName] || {}), ...structuredClone(cObj) };
    }
  }

  const effectiveDefaultCfg = targetDef.defaultConfiguration || defaultFallbackConfigName;
  let configNames = [];
  if (targetSpec.configuration) {
    configNames = targetSpec.configuration
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
  } else if (effectiveDefaultCfg) {
    configNames = effectiveDefaultCfg
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
  } else if (fallbackConfiguration && configurations[fallbackConfiguration]) {
    configNames = [fallbackConfiguration];
  }

  let merged = baseOptions;
  for (const configName of configNames) {
    const configObj = configurations[configName];
    if (!configObj) {
      throw new Error(
        `Configuration "${configName}" is not defined on target "${targetSpec.project}:${targetSpec.target}".`,
      );
    }
    merged = {
      ...merged,
      ...structuredClone(configObj),
    };
  }

  return interpolateNxTokens(merged, {
    projectRoot: project.root ?? '',
    projectName: targetSpec.project,
    workspaceRoot: workspace?._workspaceRoot ?? '',
  });
}

/**
 * 1:1 port of `@angular/build` `normalizeOptimization`.
 */
export function normalizeOptimization(optimization = true) {
  if (typeof optimization === 'object' && optimization !== null) {
    const styleOpt = Boolean(optimization.styles ?? true);
    return {
      scripts: Boolean(optimization.scripts ?? true),
      styles:
        typeof optimization.styles === 'object' && optimization.styles !== null
          ? {
              minify: Boolean(optimization.styles.minify ?? true),
              inlineCritical: Boolean(optimization.styles.inlineCritical ?? true),
              removeSpecialComments: Boolean(optimization.styles.removeSpecialComments ?? true),
            }
          : {
              minify: styleOpt,
              inlineCritical: styleOpt,
              removeSpecialComments: styleOpt,
            },
      fonts:
        typeof optimization.fonts === 'object' && optimization.fonts !== null
          ? { inline: Boolean(optimization.fonts.inline ?? true) }
          : { inline: Boolean(optimization.fonts ?? true) },
    };
  }

  const flag = Boolean(optimization);
  return {
    scripts: flag,
    styles: {
      minify: flag,
      inlineCritical: flag,
      removeSpecialComments: flag,
    },
    fonts: {
      inline: flag,
    },
  };
}

/**
 * 1:1 port of `@angular/build` `normalizeSourceMaps`.
 */
export function normalizeSourceMaps(sourceMap = false) {
  if (typeof sourceMap === 'object' && sourceMap !== null) {
    return {
      scripts: Boolean(sourceMap.scripts ?? true),
      styles: Boolean(sourceMap.styles ?? true),
      hidden: Boolean(sourceMap.hidden ?? false),
      vendor: Boolean(sourceMap.vendor ?? false),
      sourcesContent: Boolean(sourceMap.sourcesContent ?? true),
    };
  }
  const flag = Boolean(sourceMap);
  return {
    scripts: flag,
    styles: flag,
    hidden: false,
    vendor: false,
    sourcesContent: flag,
  };
}

/**
 * 1:1 port of `@angular/build` `normalizeGlobalEntries` (`styles` and `scripts`).
 */
export function normalizeGlobalEntries(rawEntries, defaultName) {
  if (!rawEntries?.length) {
    return [];
  }

  const bundles = new Map();
  for (const rawEntry of rawEntries) {
    const entry = typeof rawEntry === 'string' ? { input: rawEntry } : rawEntry;
    const { bundleName, input, inject = true } = entry;
    const name =
      bundleName || (inject ? defaultName : path.basename(input, path.extname(input)));

    const existing = bundles.get(name);
    if (!existing) {
      bundles.set(name, { name, files: [input], initial: Boolean(inject) });
      continue;
    }

    if (existing.initial !== Boolean(inject)) {
      throw new Error(
        `The "${name}" bundle is mixing injected and non-injected entries. Verify that the project options are correct.`,
      );
    }
    existing.files.push(input);
  }

  return [...bundles.values()];
}

/**
 * 1:1 port of `@angular/build` `normalizeAssetPatterns` supporting both string shorthand
 * (e.g. `"public"`, `"src/assets"`, `"src/favicon.ico"`) and `{ glob, input, output, ignore }`.
 */
export function normalizeAssetPatterns(
  assetPatterns,
  workspaceRoot,
  projectRoot,
  projectSourceRoot,
) {
  if (!assetPatterns?.length) {
    return [];
  }

  const resolvedWorkspaceRoot = path.resolve(workspaceRoot);
  const resolvedProjectRoot = path.resolve(resolvedWorkspaceRoot, projectRoot || '');
  const resolvedSourceRoot = projectSourceRoot
    ? path.resolve(resolvedWorkspaceRoot, projectSourceRoot)
    : path.join(resolvedProjectRoot, 'src');

  return assetPatterns.map((assetPattern) => {
    let normalized;
    if (typeof assetPattern === 'string') {
      const assetPath = path.normalize(assetPattern);
      const resolvedAssetPath = path.resolve(resolvedWorkspaceRoot, assetPath);

      let root;
      if (isSubDirectory(resolvedSourceRoot, resolvedAssetPath)) {
        root = resolvedSourceRoot;
      } else if (isSubDirectory(resolvedProjectRoot, resolvedAssetPath)) {
        root = resolvedProjectRoot;
      } else if (isSubDirectory(resolvedWorkspaceRoot, resolvedAssetPath)) {
        root = resolvedWorkspaceRoot;
      } else {
        throw new Error(`The ${assetPattern} asset path must be within the workspace root.`);
      }

      let isDirectory = true;
      try {
        isDirectory =
          fs.statSync(resolvedAssetPath, { throwIfNoEntry: false })?.isDirectory() ?? true;
      } catch {
        isDirectory = true;
      }

      const globPattern = isDirectory ? '**/*' : path.basename(assetPath);
      const input = toPosixPath(isDirectory ? assetPath : path.dirname(assetPath));
      const isProjectPublicDir =
        isDirectory && path.resolve(resolvedProjectRoot, 'public') === resolvedAssetPath;
      const output = isProjectPublicDir
        ? ''
        : toPosixPath(path.relative(root, path.resolve(resolvedWorkspaceRoot, input)));

      normalized = { glob: globPattern, input, output };
    } else {
      if (!isSubDirectory(resolvedWorkspaceRoot, assetPattern.input)) {
        throw new Error(
          `The ${assetPattern.input} asset path must be within the workspace root.`,
        );
      }
      const cleanOut = toPosixPath(assetPattern.output ?? '').replace(/^\/+/, '');
      normalized = {
        ...assetPattern,
        input: toPosixPath(assetPattern.input),
        output: cleanOut === '.' || cleanOut === '' ? '' : toPosixPath(path.posix.normalize(cleanOut)),
      };
    }

    if (
      normalized.output === '..' ||
      normalized.output.startsWith('../') ||
      normalized.output.startsWith(`..${path.sep}`)
    ) {
      throw new Error('An asset cannot be written to a location outside of the output path.');
    }
    if (normalized.output === '.') {
      normalized.output = '';
    }
    return normalized;
  });
}

async function walkDirectoryFiles(rootDir, followSymlinks = false) {
  const results = [];

  async function visit(currentAbs, relPrefix) {
    let dirEntries;
    try {
      dirEntries = await readdir(currentAbs, { withFileTypes: true });
    } catch {
      return;
    }

    for (const dirent of dirEntries) {
      if (DEFAULT_ASSET_IGNORE_FILES.has(dirent.name)) {
        continue;
      }
      const fullPath = path.join(currentAbs, dirent.name);
      const relPosix = relPrefix ? `${relPrefix}/${dirent.name}` : dirent.name;

      if (dirent.isDirectory()) {
        await visit(fullPath, relPosix);
      } else if (dirent.isFile()) {
        results.push({ fullPath, relPosix });
      } else if (dirent.isSymbolicLink() && followSymlinks) {
        try {
          const st = await stat(fullPath);
          if (st.isDirectory()) {
            await visit(fullPath, relPosix);
          } else if (st.isFile()) {
            results.push({ fullPath, relPosix });
          }
        } catch {
          // Ignore broken symlink
        }
      }
    }
  }

  await visit(rootDir, '');
  return results;
}

/**
 * Resolves normalized asset patterns on disk into `{ source, destination }[]` pairs.
 */
export async function resolveAssets(entries, workspaceRoot) {
  if (!entries?.length) {
    return [];
  }

  const out = [];
  for (const entry of entries) {
    if (!entry.glob || entry.glob.endsWith('/')) {
      continue;
    }
    const cwd = path.resolve(workspaceRoot, entry.input);
    if (!fs.existsSync(cwd)) {
      continue;
    }

    const st = await (entry.followSymlinks ? stat(cwd) : lstat(cwd)).catch(() => null);
    if (!st) {
      continue;
    }
    if (st.isFile()) {
      const base = path.basename(cwd);
      if (!DEFAULT_ASSET_IGNORE_FILES.has(base)) {
        out.push({
          source: cwd,
          destination: toPosixPath(path.join(entry.output || '', base)),
        });
      }
      continue;
    }

    const matchGlob = picomatch(toPosixPath(entry.glob), { dot: true });
    const ignoreMatchers = (entry.ignore || []).flatMap((ig) => {
      const norm = toPosixPath(ig).replace(/\/+$/, '');
      return [
        picomatch(norm, { dot: true }),
        picomatch(`${norm}/**`, { dot: true }),
      ];
    });

    const candidates = await walkDirectoryFiles(cwd, Boolean(entry.followSymlinks));
    for (const { fullPath, relPosix } of candidates) {
      if (!matchGlob(relPosix)) {
        continue;
      }
      if (ignoreMatchers.some((fn) => fn(relPosix))) {
        continue;
      }
      const destRel = entry.flatten ? path.basename(relPosix) : relPosix;
      const destination = toPosixPath(path.posix.join(toPosixPath(entry.output || ''), destRel));
      if (destination === '..' || destination.startsWith('../')) {
        throw new Error('An asset cannot be written to a location outside of the output path.');
      }
      out.push({
        source: fullPath,
        destination: destination.replace(/^\/+/, ''),
      });
    }
  }

  return out;
}

function normalizeExternals(externalDependencies) {
  if (!externalDependencies?.length) {
    return [];
  }
  return [
    ...new Set(
      externalDependencies.map((dep) =>
        dep.endsWith('/*') && !/^\.{0,2}\//.test(dep) ? dep.slice(0, -2) : dep,
      ),
    ),
  ];
}

/**
 * Normalizes both modern `@angular/build:application` options (`browser`, `server`, `polyfills`
 * array, `outputPath` string/object) and legacy `@angular-devkit/build-angular:browser` /
 * `browser-esbuild` options (`main`, `polyfills` string, `outputPath` string) into a single
 * canonical configuration object.
 */
export function normalizeApplicationOptions(
  rawOptionsInput,
  projectMetadata,
  workspaceRoot,
  projectName,
) {
  const resolvedWorkspaceRoot = path.resolve(workspaceRoot);
  const relProjectRoot = projectMetadata?.root ?? '';
  const rawOptions = interpolateNxTokens(rawOptionsInput || {}, {
    projectRoot: relProjectRoot,
    projectName: projectName || '',
    workspaceRoot: resolvedWorkspaceRoot,
  });
  const projectRoot = path.resolve(resolvedWorkspaceRoot, relProjectRoot);
  const relSourceRoot =
    projectMetadata?.sourceRoot ?? path.posix.join(toPosixPath(relProjectRoot), 'src');
  const projectSourceRoot = path.resolve(resolvedWorkspaceRoot, relSourceRoot);

  // Support both modern `browser` and legacy `main`
  const entryRel = rawOptions.browser ?? rawOptions.main;
  if (entryRel === '') {
    throw new Error('`browser` / `main` option cannot be an empty string.');
  }
  const browserEntry = entryRel
    ? path.resolve(resolvedWorkspaceRoot, entryRel)
    : path.join(projectSourceRoot, 'main.ts');

  const explicitServerBootstrap =
    typeof rawOptions.server === 'string' && rawOptions.server.trim() !== ''
      ? rawOptions.server.trim()
      : null;
  const explicitSsrEntry =
    typeof rawOptions.ssr === 'object' &&
    typeof rawOptions.ssr?.entry === 'string' &&
    rawOptions.ssr.entry.trim() !== ''
      ? rawOptions.ssr.entry.trim()
      : null;

  let rawServerEntry = explicitServerBootstrap || explicitSsrEntry;
  if (
    !rawServerEntry &&
    (rawOptions.ssr === true ||
      rawOptions.server === true ||
      rawOptions.outputMode === 'server' ||
      rawOptions.outputMode === 'static' ||
      rawOptions.appShell)
  ) {
    for (const candidateName of ['main.server.ts', 'server.ts']) {
      const candidateAbs = path.join(projectSourceRoot, candidateName);
      if (fs.existsSync(candidateAbs)) {
        rawServerEntry = toPosixPath(path.relative(resolvedWorkspaceRoot, candidateAbs));
        break;
      }
    }
  }
  const serverEntry = rawServerEntry
    ? path.resolve(resolvedWorkspaceRoot, rawServerEntry)
    : undefined;
  const ssrEntry = explicitSsrEntry
    ? path.resolve(resolvedWorkspaceRoot, explicitSsrEntry)
    : rawOptions.ssr === true && fs.existsSync(path.join(projectSourceRoot, 'server.ts'))
      ? path.join(projectSourceRoot, 'server.ts')
      : undefined;
  const serverRoutesCandidate = path.join(projectSourceRoot, 'app', 'app.routes.server.ts');
  const serverRoutesEntry = fs.existsSync(serverRoutesCandidate)
    ? serverRoutesCandidate
    : undefined;

  if (!rawOptions.tsConfig) {
    throw new Error(
      `Missing required "tsConfig" option in build configuration for project "${projectName}".`,
    );
  }
  const tsconfigPath = path.resolve(resolvedWorkspaceRoot, rawOptions.tsConfig);

  // Polyfills: array (`["zone.js"]`) or legacy string (`"src/polyfills.ts"`)
  let polyfills = [];
  if (Array.isArray(rawOptions.polyfills)) {
    polyfills = [...rawOptions.polyfills];
  } else if (typeof rawOptions.polyfills === 'string' && rawOptions.polyfills.trim() !== '') {
    polyfills = [rawOptions.polyfills.trim()];
  }

  // Output path: string (`"dist/my-app"`) or `{ base, browser, server, media }`
  const rawOutputPath =
    rawOptions.outputPath ?? path.join('dist', projectName);
  const outputBase = path.resolve(
    resolvedWorkspaceRoot,
    typeof rawOutputPath === 'string' ? rawOutputPath : rawOutputPath.base,
  );
  const browserSubdir =
    typeof rawOutputPath === 'object' && rawOutputPath !== null
      ? (rawOutputPath.browser ?? 'browser')
      : 'browser';
  const serverSubdir =
    typeof rawOutputPath === 'object' && rawOutputPath !== null
      ? (rawOutputPath.server ?? 'server')
      : 'server';
  const mediaSubdir =
    typeof rawOutputPath === 'object' && rawOutputPath !== null
      ? (rawOutputPath.media ?? 'media')
      : 'media';

  const outputOptions = {
    base: outputBase,
    browser: browserSubdir,
    server: serverSubdir,
    media: mediaSubdir,
    browserDir: browserSubdir ? path.join(outputBase, browserSubdir) : outputBase,
    serverDir: serverSubdir ? path.join(outputBase, serverSubdir) : outputBase,
    clean: rawOptions.deleteOutputPath ?? true,
  };

  // Index HTML options
  let indexHtmlOptions = null;
  if (rawOptions.index !== false) {
    if (typeof rawOptions.index === 'string') {
      indexHtmlOptions = {
        input: path.resolve(resolvedWorkspaceRoot, rawOptions.index),
        output: path.basename(rawOptions.index),
        preloadInitial: !rawOptions.serviceWorker,
      };
    } else if (typeof rawOptions.index === 'object' && rawOptions.index !== null) {
      indexHtmlOptions = {
        input: path.resolve(resolvedWorkspaceRoot, rawOptions.index.input),
        output: rawOptions.index.output || 'index.html',
        preloadInitial: rawOptions.index.preloadInitial ?? !rawOptions.serviceWorker,
      };
    } else {
      indexHtmlOptions = {
        input: path.join(projectSourceRoot, 'index.html'),
        output: 'index.html',
        preloadInitial: !rawOptions.serviceWorker,
      };
    }
  }

  // File replacements (`{ replace, with }` and legacy `{ replace, replaceWith }`)
  const fileReplacements = [];
  for (const rep of rawOptions.fileReplacements || []) {
    const targetWith = rep.with ?? rep.replaceWith;
    if (!rep.replace || !targetWith) {
      continue;
    }
    const absReplace = path.resolve(resolvedWorkspaceRoot, rep.replace);
    const absWith = path.resolve(resolvedWorkspaceRoot, targetWith);
    if (!fs.existsSync(absWith)) {
      throw new Error(`The ${absWith} path in file replacements does not exist.`);
    }
    fileReplacements.push({
      replace: absReplace,
      with: absWith,
    });
  }

  const optimization = normalizeOptimization(rawOptions.optimization ?? true);
  const sourceMap = normalizeSourceMaps(rawOptions.sourceMap ?? false);
  const globalStyles = normalizeGlobalEntries(rawOptions.styles, 'styles');
  const globalScripts = normalizeGlobalEntries(rawOptions.scripts, 'scripts');
  const assets = normalizeAssetPatterns(
    rawOptions.assets || [],
    resolvedWorkspaceRoot,
    projectRoot,
    projectSourceRoot,
  );

  const includePaths = (rawOptions.stylePreprocessorOptions?.includePaths || []).map((p) =>
    path.resolve(resolvedWorkspaceRoot, p),
  );

  const outputHashing = rawOptions.outputHashing ?? 'none';

  let loader;
  if (rawOptions.loader && typeof rawOptions.loader === 'object') {
    for (const [ext, val] of Object.entries(rawOptions.loader)) {
      if (!ext.startsWith('.') || /\.[cm]?[jt]sx?$/i.test(ext)) continue;
      if (
        val === 'text' ||
        val === 'binary' ||
        val === 'file' ||
        val === 'dataurl' ||
        val === 'base64' ||
        val === 'empty'
      ) {
        loader ??= {};
        loader[ext] = val;
      }
    }
  }

  return {
    projectName,
    workspaceRoot: resolvedWorkspaceRoot,
    projectRoot,
    projectSourceRoot,
    tsconfigPath,
    browserEntry,
    serverEntry,
    polyfills,
    outputOptions,
    outputHashing,
    loader,
    indexHtmlOptions,
    assets,
    globalStyles,
    globalScripts,
    inlineStyleLanguage: rawOptions.inlineStyleLanguage ?? 'css',
    stylePreprocessorOptions: {
      includePaths,
      sass: rawOptions.stylePreprocessorOptions?.sass,
    },
    fileReplacements,
    optimization,
    sourceMap,
    aot: rawOptions.aot ?? true,
    baseHref: rawOptions.baseHref,
    deployUrl: rawOptions.deployUrl,
    define: rawOptions.define ? { ...rawOptions.define } : undefined,
    externalDependencies: normalizeExternals(rawOptions.externalDependencies),
    conditions: Array.isArray(rawOptions.conditions)
      ? rawOptions.conditions.filter((c) => typeof c === 'string')
      : undefined,
    budgets: Array.isArray(rawOptions.budgets) ? rawOptions.budgets : [],
    namedChunks: Boolean(rawOptions.namedChunks ?? false),
    subresourceIntegrity: Boolean(rawOptions.subresourceIntegrity ?? false),
    crossOrigin: rawOptions.crossOrigin ?? 'none',
    preserveSymlinks:
      rawOptions.preserveSymlinks ?? process.execArgv.includes('--preserve-symlinks'),
    extractLicenses: Boolean(rawOptions.extractLicenses ?? true),
    bundler:
      rawOptions.bundler ??
      (rawOptions.bun ? 'bun' : undefined) ??
      process.env.NGRS_BUNDLER ??
      'auto',
    fast:
      rawOptions.fast !== undefined
        ? Boolean(rawOptions.fast)
        : process.env.NGRS_FAST === '1' || process.env.NGRS_FAST === 'true',
    checkers:
      typeof rawOptions.checkers === 'number' && rawOptions.checkers > 0
        ? Math.floor(rawOptions.checkers)
        : undefined,
    maxMemory:
      typeof rawOptions.maxMemory === 'string' && rawOptions.maxMemory.trim().length > 0
        ? rawOptions.maxMemory.trim()
        : undefined,
    statsJson: Boolean(rawOptions.statsJson ?? false),
    analyze:
      typeof rawOptions.analyze === 'string' && rawOptions.analyze.trim()
        ? rawOptions.analyze.trim()
        : Boolean(rawOptions.analyze ?? false),
    watch: Boolean(rawOptions.watch ?? false),
    poll: rawOptions.poll,
    verbose: Boolean(rawOptions.verbose ?? false),
    progress: Boolean(rawOptions.progress ?? true),
    colors: typeof rawOptions.colors === 'boolean' ? rawOptions.colors : undefined,
    clearScreen: Boolean(rawOptions.clearScreen ?? false),
    ssr: rawOptions.ssr ?? false,
    ssrEntry,
    serverRoutesEntry,
    prerender: rawOptions.prerender ?? false,
    appShell: rawOptions.appShell ?? false,
    outputMode: rawOptions.outputMode ?? undefined,
    serviceWorker: rawOptions.serviceWorker ?? false,
    localize: rawOptions.localize ?? false,
    i18nMissingTranslation: rawOptions.i18nMissingTranslation ?? 'warning',
    i18nDuplicateTranslation: rawOptions.i18nDuplicateTranslation ?? 'warning',
    security: rawOptions.security ?? {},
    i18n: projectMetadata?.i18n ?? rawOptions.i18n ?? null,
    webWorkerTsConfig:
      typeof rawOptions.webWorkerTsConfig === 'string' && rawOptions.webWorkerTsConfig.trim()
        ? path.resolve(resolvedWorkspaceRoot, rawOptions.webWorkerTsConfig.trim())
        : undefined,
  };
}

/**
 * Normalizes `serve` (`dev-server`) options and resolves its linked `buildTarget` /
 * `browserTarget` (defaulting to `<project>:build:development`).
 */
export function normalizeDevServerOptions(
  rawServeOptions,
  workspace,
  projectName,
  workspaceRoot,
) {
  const resolvedWorkspaceRoot = path.resolve(workspaceRoot);
  const projectMetadata = workspace?.projects?.[projectName] || {};
  const projectRoot = path.resolve(resolvedWorkspaceRoot, projectMetadata.root ?? '');

  // Support both modern `buildTarget` and legacy `browserTarget`
  const explicitTargetSpecifier =
    rawServeOptions.buildTarget || rawServeOptions.browserTarget;
  const parsedBuildTarget = explicitTargetSpecifier
    ? parseTargetString(explicitTargetSpecifier, projectName, 'build')
    : { project: projectName, target: 'build' };

  // Prefer `development` configuration when no explicit configuration was specified and
  // `development` exists on the build target, matching Angular CLI dev-server conventions.
  const buildTargetOptions = resolveTargetOptions(workspace, parsedBuildTarget, 'development');

  let port = rawServeOptions.port ?? 4200;
  if (process.env.PORT !== undefined && process.env.PORT !== '') {
    const envPort = Number(process.env.PORT);
    if (!Number.isNaN(envPort)) {
      port = envPort;
    }
  }

  const liveReload = rawServeOptions.liveReload ?? true;
  const hmr = rawServeOptions.hmr ?? Boolean(liveReload);

  return {
    projectName,
    workspaceRoot: resolvedWorkspaceRoot,
    projectRoot,
    bundler:
      rawServeOptions.bundler === 'vite'
        ? 'vite'
        : rawServeOptions.bundler === 'bun' || rawServeOptions.bun || buildTargetOptions?.bundler === 'bun'
          ? 'bun'
          : 'vite',
    buildTarget: parsedBuildTarget,
    buildTargetOptions,
    port,
    strictPort: port !== 0,
    host: rawServeOptions.host ?? 'localhost',
    open: Boolean(rawServeOptions.open ?? false),
    ssl: Boolean(rawServeOptions.ssl ?? false),
    sslKey: rawServeOptions.sslKey
      ? path.resolve(resolvedWorkspaceRoot, rawServeOptions.sslKey)
      : undefined,
    sslCert: rawServeOptions.sslCert
      ? path.resolve(resolvedWorkspaceRoot, rawServeOptions.sslCert)
      : undefined,
    proxyConfig: rawServeOptions.proxyConfig,
    hmr: Boolean(hmr),
    liveReload: Boolean(liveReload),
    headers: rawServeOptions.headers ? { ...rawServeOptions.headers } : undefined,
    allowedHosts: rawServeOptions.allowedHosts ?? [],
    servePath: rawServeOptions.servePath,
    define: rawServeOptions.define ? { ...rawServeOptions.define } : undefined,
    prebundle: rawServeOptions.prebundle ?? true,
    bundle: Boolean(rawServeOptions.bundle ?? true),
    typeCheck: (() => {
      const raw = rawServeOptions.typeCheck;
      if (raw === 'async') return 'async';
      if (raw !== undefined) return Boolean(raw);
      if (process.env.NG_BUILD_TYPE_CHECK === '0' || process.env.NGRS_TYPECHECK === '0') {
        return false;
      }
      if (process.env.NGRS_TYPECHECK === 'async') {
        return 'async';
      }
      return true;
    })(),
    checkers:
      typeof rawServeOptions.checkers === 'number' && rawServeOptions.checkers > 0
        ? Math.floor(rawServeOptions.checkers)
        : undefined,
    maxMemory:
      typeof rawServeOptions.maxMemory === 'string' && rawServeOptions.maxMemory.trim().length > 0
        ? rawServeOptions.maxMemory.trim()
        : undefined,
    fast:
      rawServeOptions.fast !== undefined
        ? Boolean(rawServeOptions.fast)
        : process.env.NGRS_FAST === '1' || process.env.NGRS_FAST === 'true',
    watch: rawServeOptions.watch ?? true,
    poll: rawServeOptions.poll,
    verbose: Boolean(rawServeOptions.verbose ?? false),
    progress: Boolean(rawServeOptions.progress ?? true),
    colors: typeof rawServeOptions.colors === 'boolean' ? rawServeOptions.colors : undefined,
    clearScreen: Boolean(rawServeOptions.clearScreen ?? false),
  };
}
