import fs from 'node:fs';
import path from 'node:path';
import { applyEdits, modify, parse as parseJsonc } from 'jsonc-parser';

function normalizeFederationType(rawType) {
  const t = String(rawType || 'host').toLowerCase().trim();
  if (t === 'remote' || t === 'mfe' || t === 'microfrontend' || t === 'micro-frontend') {
    return 'remote';
  }
  if (t === 'dynamic-host' || t === 'dynamic-shell') {
    return 'dynamic-host';
  }
  return 'host';
}

function parseRemotesArg(remotesInput) {
  if (!remotesInput) return {};
  if (typeof remotesInput === 'object' && !Array.isArray(remotesInput)) {
    return { ...remotesInput };
  }
  const map = {};
  const parts = Array.isArray(remotesInput) ? remotesInput : String(remotesInput).split(',');
  for (const raw of parts) {
    const item = String(raw || '').trim();
    if (!item) continue;
    const eqIdx = item.indexOf('=');
    if (eqIdx > 0) {
      const name = item.slice(0, eqIdx).trim();
      const url = item.slice(eqIdx + 1).trim();
      if (name && url) map[name] = url;
    } else {
      // Shorthand `--remotes mfe1` -> default localhost:4201/remoteEntry.json
      map[item] = `http://localhost:4201/remoteEntry.json`;
    }
  }
  return map;
}

function findNxProjects(workspaceRoot) {
  const found = [];
  const visit = (dir, depth) => {
    if (depth > 4) return;
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      if (
        ent.name === 'node_modules' ||
        ent.name === 'dist' ||
        ent.name === '.git' ||
        ent.name === '.nx' ||
        ent.name === '.angular'
      ) {
        continue;
      }
      const full = path.join(dir, ent.name);
      if (ent.isFile() && ent.name === 'project.json') {
        try {
          const raw = fs.readFileSync(full, 'utf8');
          const data = parseJsonc(raw);
          const name = data?.name || path.basename(dir);
          found.push({ name, projectJsonPath: full, projectRoot: dir, raw, data });
        } catch {}
      } else if (ent.isDirectory()) {
        visit(full, depth + 1);
      }
    }
  };
  visit(workspaceRoot, 0);
  return found;
}

/**
 * Scaffolds Native Federation for an Angular CLI (`angular.json`) or Nx (`project.json`)
 * Host/Shell (`host`, `shell`, `dynamic-host`) or Remote/MFE (`remote`, `mfe`).
 */
export function initNativeFederationWorkspace({
  workspaceRoot = process.cwd(),
  type = 'host',
  port = null,
  project = null,
  remotes = null,
  logger = console,
} = {}) {
  const ngJsonPath = path.join(workspaceRoot, 'angular.json');
  const nxJsonPath = path.join(workspaceRoot, 'nx.json');
  const hasTsconfigBase = fs.existsSync(path.join(workspaceRoot, 'tsconfig.base.json'));

  const normalizedType = normalizeFederationType(type);
  const isRemote = normalizedType === 'remote';
  const resolvedPort = Number(port) || (isRemote ? 4201 : 4200);
  const remotesMap = parseRemotesArg(remotes);
  const fmt = { formattingOptions: { tabSize: 2, insertSpaces: true } };

  let projectName = '';
  let projectRoot = '';
  let sourceRoot = '';
  let mode = 'angular';
  let nxProject = null;
  let rawNgJson = '';

  if (fs.existsSync(ngJsonPath)) {
    mode = 'angular';
    rawNgJson = fs.readFileSync(ngJsonPath, 'utf8');
    const workspace = parseJsonc(rawNgJson);
    const projectNames = Object.keys(workspace.projects || {});
    projectName = project || workspace.defaultProject || projectNames[0];
    const projectMeta = workspace.projects?.[projectName];
    if (!projectMeta) {
      throw new Error(`Project "${projectName}" not found in angular.json.`);
    }
    projectRoot = path.resolve(workspaceRoot, projectMeta.root || '');
    sourceRoot = path.resolve(
      workspaceRoot,
      projectMeta.sourceRoot || path.join(projectMeta.root || '', 'src'),
    );
  } else if (fs.existsSync(nxJsonPath)) {
    mode = 'nx';
    const nxProjects = findNxProjects(workspaceRoot);
    if (nxProjects.length === 0) {
      throw new Error('No project.json files found in Nx workspace.');
    }
    if (project) {
      nxProject = nxProjects.find((p) => p.name === project);
      if (!nxProject) {
        throw new Error(
          `Project "${project}" not found in Nx workspace. Available: ${nxProjects.map((p) => p.name).join(', ')}`,
        );
      }
    } else {
      nxProject = nxProjects.find((p) => p.data?.projectType === 'application') || nxProjects[0];
    }
    projectName = nxProject.name;
    projectRoot = nxProject.projectRoot;
    sourceRoot = path.resolve(
      workspaceRoot,
      nxProject.data?.sourceRoot || path.join(path.relative(workspaceRoot, projectRoot), 'src'),
    );
  } else {
    throw new Error('Could not find angular.json or nx.json in workspace root.');
  }

  const createdFiles = [];

  // 1. Write federation.config.mjs
  const fedConfigPath = path.join(projectRoot, 'federation.config.mjs');
  if (!fs.existsSync(fedConfigPath)) {
    const configContent = `import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: ${JSON.stringify(projectName)},
${
  isRemote
    ? `  exposes: {
    './Component': './src/app/app.component.ts',
  },\n`
    : ''
}  shared: {
    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),${
      mode === 'nx' || hasTsconfigBase
        ? `\n    // Share ONLY core/auth singleton Nx libs (avoid sharing all workspace libs to keep bundles small):\n    // '@myorg/auth': { singleton: true },`
        : ''
    }
  },
});
`;
    fs.writeFileSync(fedConfigPath, configContent, 'utf8');
    createdFiles.push(fedConfigPath);
    logger.log(`Created ${path.relative(workspaceRoot, fedConfigPath).replace(/\\/g, '/')}`);
  }

  // 2. For Host / Shell: create federation.manifest.json if missing
  let manifestPublicUrl = '/federation.manifest.json';
  if (!isRemote) {
    const publicDir = path.join(projectRoot, 'public');
    const srcAssetsDir = path.join(sourceRoot, 'assets');
    let manifestPath;
    if (fs.existsSync(publicDir)) {
      manifestPath = path.join(publicDir, 'federation.manifest.json');
      manifestPublicUrl = '/federation.manifest.json';
    } else if (fs.existsSync(srcAssetsDir)) {
      manifestPath = path.join(srcAssetsDir, 'federation.manifest.json');
      manifestPublicUrl = '/assets/federation.manifest.json';
    } else {
      fs.mkdirSync(publicDir, { recursive: true });
      manifestPath = path.join(publicDir, 'federation.manifest.json');
      manifestPublicUrl = '/federation.manifest.json';
    }

    if (!fs.existsSync(manifestPath)) {
      fs.writeFileSync(manifestPath, JSON.stringify(remotesMap, null, 2) + '\n', 'utf8');
      createdFiles.push(manifestPath);
      logger.log(`Created ${path.relative(workspaceRoot, manifestPath).replace(/\\/g, '/')}`);
    }
  }

  // 3. Split src/main.ts -> src/bootstrap.ts for async Import Map initialization
  const mainPath = path.join(sourceRoot, 'main.ts');
  const bootstrapPath = path.join(sourceRoot, 'bootstrap.ts');
  if (fs.existsSync(mainPath) && !fs.existsSync(bootstrapPath)) {
    const origMain = fs.readFileSync(mainPath, 'utf8');
    fs.writeFileSync(bootstrapPath, origMain, 'utf8');
    createdFiles.push(bootstrapPath);

    let initCall;
    if (isRemote) {
      initCall = 'initFederation()';
    } else if (normalizedType === 'dynamic-host' || Object.keys(remotesMap).length === 0) {
      initCall = `initFederation(${JSON.stringify(manifestPublicUrl)})`;
    } else {
      initCall = `initFederation(${JSON.stringify(remotesMap, null, 2)})`;
    }

    const newMain = `import { initFederation } from '@ngrs/module-federation/runtime';

${initCall}
  .catch((err) => console.error(err))
  .then(() => import('./bootstrap'))
  .catch((err) => console.error(err));
`;
    fs.writeFileSync(mainPath, newMain, 'utf8');
    logger.log(
      `Updated ${path.relative(workspaceRoot, mainPath).replace(/\\/g, '/')} and created ${path.relative(workspaceRoot, bootstrapPath).replace(/\\/g, '/')}`,
    );
  }

  // 4. Update angular.json or Nx project.json while preserving JSONC formatting
  if (mode === 'angular') {
    let updated = rawNgJson;
    updated = applyEdits(
      updated,
      modify(
        updated,
        ['projects', projectName, 'architect', 'build', 'builder'],
        '@ngrs/module-federation:build',
        fmt,
      ),
    );
    updated = applyEdits(
      updated,
      modify(
        updated,
        ['projects', projectName, 'architect', 'serve', 'builder'],
        '@ngrs/module-federation:dev-server',
        fmt,
      ),
    );
    updated = applyEdits(
      updated,
      modify(
        updated,
        ['projects', projectName, 'architect', 'serve', 'options', 'port'],
        resolvedPort,
        fmt,
      ),
    );
    fs.writeFileSync(ngJsonPath, updated, 'utf8');
    logger.log(`Updated angular.json for "${projectName}" (${normalizedType}, port ${resolvedPort})`);
  } else {
    let updated = nxProject.raw;
    updated = applyEdits(
      updated,
      modify(updated, ['targets', 'build', 'executor'], '@ngrs/module-federation:build', fmt),
    );
    updated = applyEdits(
      updated,
      modify(updated, ['targets', 'serve', 'executor'], '@ngrs/module-federation:dev-server', fmt),
    );
    updated = applyEdits(
      updated,
      modify(updated, ['targets', 'serve', 'options', 'port'], resolvedPort, fmt),
    );
    fs.writeFileSync(nxProject.projectJsonPath, updated, 'utf8');
    logger.log(
      `Updated ${path.relative(workspaceRoot, nxProject.projectJsonPath).replace(/\\/g, '/')} for "${projectName}" (${normalizedType}, port ${resolvedPort})`,
    );
  }

  return {
    mode,
    projectName,
    type: normalizedType,
    port: resolvedPort,
    createdFiles,
  };
}
