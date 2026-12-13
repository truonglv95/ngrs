import { SandboxTermEntry, toDockrsTree } from './sandbox.defaults';
import { SandboxNpmService } from './sandbox-npm.service';
import { generateAngularSchematic } from './sandbox-cli.util';
import { claimServiceWorkerBridge, ensureServiceWorkerBridge } from './sandbox-bundler.util';
import {
  executeSandboxTestsWithLogs,
  injectMaterialThemeHeadLinks,
  removePackagesFromPackageJson,
  runSandboxNpmInstallFlow,
} from './sandbox-runtime.util';

export async function dispatchSandboxTerminalCommand(opts: {
  raw: string;
  keepBackground: boolean;
  container: any;
  wasmMod: any;
  npmSvc: SandboxNpmService;
  getFiles: () => Record<string, string>;
  setFiles: (updater: (prev: Record<string, string>) => Record<string, string>) => void;
  getNodeModulesFiles: () => Record<string, string>;
  setNodeModulesFiles: (updater: (prev: Record<string, string>) => Record<string, string>) => void;
  vendorCache: Map<string, string>;
  linkedPkgCache: Map<string, string>;
  getHydratePromise: () => Promise<void> | null;
  clearLogs: () => void;
  appendLog: (lvl: SandboxTermEntry['level'], text: string) => void;
  runBuild: () => Promise<boolean>;
  runDependencyTree: (
    roots: Array<{ name: string; version: string }>,
    opts: { verbose: boolean; forceRoots?: boolean },
  ) => Promise<{ installedCount: number; totalFiles: number; rootVersions: Record<string, string> }>;
  updateFileAndModel: (path: string, content: string) => void;
  syncMonacoLibs: () => void;
  openFile: (path: string) => void;
  scheduleDiagnosticsCheck: (delayMs?: number) => void;
  persistDraft: () => Promise<void>;
  hasActiveServerProc: () => boolean;
  reloadIframe: () => void;
  setServerRunning: (running: boolean) => void;
  spawnContainerProc: (cmd: string, args: string[], keepBackground?: boolean) => Promise<void>;
}) {
  const { raw, keepBackground, container, wasmMod, npmSvc, appendLog } = opts;
  if (!container) return;
  appendLog('cmd', `➜ ngrs-angular ${raw}`);
  if (raw === 'clear') {
    opts.clearLogs();
    return;
  }
  if (raw === 'ngrs build' || raw === 'npm run build') {
    await opts.runBuild();
    return;
  }
  if (raw === 'ngrs test' || raw === 'npm test' || raw === 'npm run test' || raw === 'ng test') {
    if (!wasmMod) return appendLog('error', 'ngrs_wasm is not ready yet.');
    await executeSandboxTestsWithLogs({
      wasmMod,
      files: opts.getFiles(),
      nodeModulesFiles: opts.getNodeModulesFiles(),
      vendorCache: opts.vendorCache,
      linkedPkgCache: opts.linkedPkgCache,
      hydratePromise: opts.getHydratePromise(),
      appendLog,
    });
    return;
  }

  const parts = raw.split(/\s+/).filter(Boolean);
  if (
    (parts[0] === 'npm' || parts[0] === 'pnpm' || parts[0] === 'bun') &&
    (parts[1] === 'install' || parts[1] === 'i' || parts[1] === 'add')
  ) {
    const saveDev = parts.includes('-D') || parts.includes('--save-dev');
    await runSandboxNpmInstallFlow({
      specs: parts.slice(2).filter((a) => !a.startsWith('-')),
      saveDev,
      npmSvc,
      wasmMod,
      files: opts.getFiles(),
      runDependencyTree: opts.runDependencyTree,
      updateFileAndModel: opts.updateFileAndModel,
      appendLog,
    });
    return;
  }
  if (
    (parts[0] === 'npm' || parts[0] === 'pnpm' || parts[0] === 'bun') &&
    (parts[1] === 'uninstall' || parts[1] === 'rm' || parts[1] === 'remove' || parts[1] === 'un')
  ) {
    const names = parts
      .slice(2)
      .filter((a) => !a.startsWith('-'))
      .map((s) => npmSvc.parsePackageSpec(s).name)
      .filter(Boolean);
    if (names.length === 0) return appendLog('warn', 'Usage: npm uninstall <package>');
    const { nextJson, removed } = removePackagesFromPackageJson(
      opts.getFiles()['/package.json'] || '{}',
      names,
    );
    opts.updateFileAndModel('/package.json', nextJson);
    opts.setNodeModulesFiles((prev) => {
      const next: Record<string, string> = {};
      for (const [k, v] of Object.entries(prev)) {
        if (!names.some((n) => k.startsWith(`/node_modules/${n}/`))) next[k] = v;
      }
      return next;
    });
    opts.syncMonacoLibs();
    void opts.persistDraft();
    await container.fs.writeFile('package.json', nextJson).catch(() => {});
    appendLog('ok', `removed ${Math.max(removed.length, names.length)} package(s): ${names.join(', ')}`);
    return;
  }
  if ((parts[0] === 'ng' || parts[0] === 'ngrs') && (parts[1] === 'g' || parts[1] === 'generate')) {
    const positional = parts.slice(2).filter((a) => !a.startsWith('-'));
    const res = generateAngularSchematic(
      positional[0] || '',
      positional[1] || '',
      opts.getFiles(),
      parts.includes('--flat'),
    );
    if ('error' in res) return appendLog('error', res.error);
    opts.setFiles((prev) => ({ ...prev, ...res.created }));
    opts.syncMonacoLibs();
    opts.openFile(res.primaryPath);
    opts.scheduleDiagnosticsCheck(50);
    void opts.persistDraft();
    await container.mount(toDockrsTree(res.created)).catch(() => {});
    for (const line of res.summary) appendLog('ok', line);
    return;
  }
  if ((parts[0] === 'ng' || parts[0] === 'ngrs') && parts[1] === 'add') {
    const pkgs = parts.slice(2).filter((a) => !a.startsWith('-'));
    if (pkgs.length === 0) {
      return appendLog('warn', 'Usage: ng add <package> (e.g. ng add @angular/material)');
    }
    appendLog('info', 'ℹ Using package manager: npm (Dockrs VFS)');
    const expanded = [...pkgs];
    for (const spec of pkgs) {
      if (
        npmSvc.parsePackageSpec(spec).name === '@angular/material' &&
        !expanded.some((p) => p.startsWith('@angular/cdk'))
      ) {
        expanded.push('@angular/cdk');
      }
    }
    await runSandboxNpmInstallFlow({
      specs: expanded,
      saveDev: false,
      npmSvc,
      wasmMod,
      files: opts.getFiles(),
      runDependencyTree: opts.runDependencyTree,
      updateFileAndModel: opts.updateFileAndModel,
      appendLog,
    });
    for (const spec of pkgs) {
      if (npmSvc.parsePackageSpec(spec).name === '@angular/material') {
        const { html, changed } = injectMaterialThemeHeadLinks(
          opts.getFiles()['/src/index.html'] || '',
        );
        if (changed) {
          opts.updateFileAndModel('/src/index.html', html);
          appendLog('ok', '✔ Added Material Icons & azure-blue theme to /src/index.html');
        }
      }
    }
    appendLog('ok', `✔ ng add completed for ${pkgs.join(', ')}`);
    return;
  }
  if (raw === 'ngrs serve' || raw === 'npm start' || raw === 'npm run start') {
    await ensureServiceWorkerBridge();
    claimServiceWorkerBridge();
    if (raw === 'npm start' || raw === 'npm run start') {
      appendLog('log', '> ngrs-angular-container@0.0.0 start\n> ngrs serve\n');
    }
    appendLog('info', '❯ Building...');
    if (!(await opts.runBuild())) return;
    if (opts.hasActiveServerProc()) return opts.reloadIframe();
    opts.setServerRunning(true);
    await opts.spawnContainerProc('node', ['./.ngrs/serve.cjs'], true);
    appendLog('ok', '  ➜  Local:   http://localhost:3000/');
    appendLog('info', '  ➜  Press Ctrl+C to stop');
    return;
  }
  await opts.spawnContainerProc(parts[0], parts.slice(1), keepBackground);
}
