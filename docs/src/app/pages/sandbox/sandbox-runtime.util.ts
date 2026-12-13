import { INTERNAL_STATIC_SERVER_JS, SandboxTermEntry, toDockrsTree } from './sandbox.defaults';
import { SandboxNpmService } from './sandbox-npm.service';
import { removePackagesFromPackageJson } from './sandbox-cli.util';
import { WorkspaceCompilerDiagnostic } from './sandbox-diagnostics.util';
import { runSandboxUnitTests } from './sandbox-test.util';
import {
  assembleSandboxHtmlViaWasm,
  collectLinkedExternalModules,
  formatBundleStatsReport,
  injectMaterialThemeHeadLinks,
  loadBaseVendorMap,
  resolveGlobalCssViaWasm,
  resolveVirtualModulePath,
  rewriteSandboxJs,
} from './sandbox-bundler.util';

export interface SandboxHmrSnapshot {
  prevIndexHtml: string;
  prevNonHmrJs: Map<string, string>;
  prevHmrUpdates: Map<string, string>;
  prevGlobalCss: string;
}

export function filterAppSourceFiles(files: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(files)) {
    if (!/\.(?:spec|test)\.(?:ts|mts)$/i.test(k)) out[k] = v;
  }
  return out;
}

export function rewriteCompiledWorkspaceOutputs(opts: {
  wasmMod: any;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  serverUrl: string | null;
  parsed: any;
}) {
  const { wasmMod, files, nodeModulesFiles, serverUrl, parsed } = opts;
  const emitted: Record<string, string> = parsed.emittedFiles ?? {};
  const hmrUpdates: Record<string, string> = parsed.hmrUpdates ?? {};
  const cssText = resolveGlobalCssViaWasm(wasmMod, files, nodeModulesFiles, parsed.styles ?? {});
  const hmrJsFiles = new Set(
    Object.keys(hmrUpdates).map((k) => k.split('@')[0].replace(/\.(mts|ts)$/, '.js')),
  );
  const nextNonHmr = new Map<string, string>();
  const distFiles: Record<string, string> = { '/dist/styles.css': cssText };
  for (const [jsPath, code] of Object.entries(emitted)) {
    const fixed = rewriteSandboxJs(jsPath, code, serverUrl, false);
    distFiles[`/dist${jsPath}`] = fixed;
    if (!hmrJsFiles.has(jsPath)) nextNonHmr.set(jsPath, fixed);
  }
  const rewrittenHmr: Record<string, string> = {};
  for (const [id, code] of Object.entries(hmrUpdates)) {
    const jsPath = id.split('@')[0].replace(/\.(mts|ts)$/, '.js');
    rewrittenHmr[id] = rewriteSandboxJs(jsPath, code, serverUrl, true);
  }
  return { emitted, cssText, nextNonHmr, distFiles, rewrittenHmr };
}

export async function buildSandboxDistIntoContainer(opts: {
  wasmMod: any;
  container: any;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  serverUrl: string | null;
  vendorCache: Map<string, string>;
  linkedPkgCache: Map<string, string>;
  hydratePromise: Promise<void> | null;
  onDiagnostics: (diags: WorkspaceCompilerDiagnostic[]) => void;
  appendLog: (lvl: SandboxTermEntry['level'], text: string) => void;
}): Promise<SandboxHmrSnapshot | null> {
  const {
    wasmMod,
    container,
    files,
    nodeModulesFiles,
    serverUrl,
    vendorCache,
    linkedPkgCache,
    hydratePromise,
    onDiagnostics,
    appendLog,
  } = opts;
  const t0 = performance.now();
  if (hydratePromise) await hydratePromise.catch(() => {});
  await container.mount(toDockrsTree(files));
  const parsed = JSON.parse(
    wasmMod.compile_workspace(JSON.stringify({ hmr: true, files: filterAppSourceFiles(files) })),
  );
  const diags: WorkspaceCompilerDiagnostic[] = parsed.diagnostics ?? [];
  onDiagnostics(diags);
  for (const d of diags) {
    appendLog(
      d.category === 'warning' ? 'warn' : 'error',
      `${d.file || ''}${d.line ? ':' + d.line : ''} ${d.message}`,
    );
  }
  if (diags.some((d) => d.category !== 'warning')) return null;

  const { emitted, cssText, nextNonHmr, distFiles, rewrittenHmr } = rewriteCompiledWorkspaceOutputs({
    wasmMod,
    files,
    nodeModulesFiles,
    serverUrl,
    parsed,
  });

  const { vendorMap, vendorJson } = await loadBaseVendorMap(vendorCache);
  const { linkedInline, externalUrls } = await collectLinkedExternalModules({
    wasmMod,
    files,
    nodeModulesFiles,
    linkedPkgCache,
    knownVendorMap: vendorMap,
    emittedJs: emitted,
  });
  Object.assign(vendorJson, linkedInline);
  const userHtml = files['/src/index.html'] || '<app-root></app-root>';
  const theme = document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
  distFiles['/dist/index.html'] = assembleSandboxHtmlViaWasm(wasmMod, {
    mode: 'live',
    userHtml,
    cssText,
    theme,
    vendorModules: vendorJson,
    externalImports: externalUrls,
    hmrUpdates: rewrittenHmr,
  });
  distFiles['/.ngrs/serve.cjs'] = INTERNAL_STATIC_SERVER_JS;
  await container.mount(toDockrsTree(distFiles));

  const ms = Math.round((performance.now() - t0) * 10) / 10;
  appendLog('log', formatBundleStatsReport(emitted, cssText, ms));
  return {
    prevIndexHtml: userHtml,
    prevNonHmrJs: nextNonHmr,
    prevHmrUpdates: new Map(Object.entries(rewrittenHmr)),
    prevGlobalCss: cssText,
  };
}

export async function tryApplySandboxHmr(opts: {
  wasmMod: any;
  container: any;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  serverUrl: string | null;
  previewWin: Window | null | undefined;
  snapshot: SandboxHmrSnapshot;
  hmrSeq: number;
  onDiagnostics: (diags: WorkspaceCompilerDiagnostic[]) => void;
  appendLog: (lvl: SandboxTermEntry['level'], text: string) => void;
}): Promise<{ handled: boolean; snapshot: SandboxHmrSnapshot; hmrSeq: number }> {
  const {
    wasmMod,
    container,
    files,
    nodeModulesFiles,
    serverUrl,
    previewWin,
    snapshot,
    onDiagnostics,
    appendLog,
  } = opts;
  let { hmrSeq } = opts;
  const t0 = performance.now();
  const parsed = JSON.parse(
    wasmMod.compile_workspace(JSON.stringify({ hmr: true, files: filterAppSourceFiles(files) })),
  );
  const diags: WorkspaceCompilerDiagnostic[] = parsed.diagnostics ?? [];
  onDiagnostics(diags);
  for (const d of diags) {
    appendLog(
      d.category === 'warning' ? 'warn' : 'error',
      `${d.file || ''}${d.line ? ':' + d.line : ''} ${d.message}`,
    );
  }
  if (diags.some((d) => d.category !== 'warning')) {
    return { handled: true, snapshot, hmrSeq };
  }

  const { cssText, nextNonHmr, distFiles, rewrittenHmr } = rewriteCompiledWorkspaceOutputs({
    wasmMod,
    files,
    nodeModulesFiles,
    serverUrl,
    parsed,
  });
  const userHtml = files['/src/index.html'] || '<app-root></app-root>';
  const canHmr =
    Boolean(previewWin) &&
    userHtml === snapshot.prevIndexHtml &&
    nextNonHmr.size === snapshot.prevNonHmrJs.size &&
    [...nextNonHmr.entries()].every(([k, v]) => snapshot.prevNonHmrJs.get(k) === v);

  if (!canHmr || !previewWin) {
    return { handled: false, snapshot, hmrSeq };
  }

  const changedIds: string[] = [];
  for (const [id, code] of Object.entries(rewrittenHmr)) {
    if (snapshot.prevHmrUpdates.get(id) !== code) {
      changedIds.push(encodeURIComponent(id.replace(/^\//, '')));
    }
  }
  let didHmr = false;
  if (cssText !== snapshot.prevGlobalCss) {
    previewWin.postMessage({ source: 'ngrs-hmr-css', css: cssText }, '*');
    didHmr = true;
  }
  if (changedIds.length > 0) {
    previewWin.postMessage({ source: 'ngrs-hmr-update', updates: rewrittenHmr, changedIds }, '*');
    didHmr = true;
  }
  void container.mount(toDockrsTree(distFiles)).catch(() => {});
  if (didHmr) {
    hmrSeq += 1;
    const ms = Math.round((performance.now() - t0) * 10) / 10;
    const targets =
      changedIds.map((c) => decodeURIComponent(c).split('@')[0].split('/').pop()).join(', ') ||
      'styles';
    appendLog('info', `[hmr #${hmrSeq}] Component/style update -> ${targets} (${ms} ms)`);
    appendLog('ok', '✔ ɵɵreplaceMetadata applied (Signal state preserved)');
  }
  return {
    handled: true,
    hmrSeq,
    snapshot: {
      prevIndexHtml: userHtml,
      prevNonHmrJs: nextNonHmr,
      prevHmrUpdates: new Map(Object.entries(rewrittenHmr)),
      prevGlobalCss: cssText,
    },
  };
}

export async function buildPublishedSandboxDocument(opts: {
  wasmMod: any;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  linkedPkgCache: Map<string, string>;
  hydratePromise: Promise<void> | null;
}): Promise<{ html?: string; error?: string }> {
  const { wasmMod, files, nodeModulesFiles, linkedPkgCache, hydratePromise } = opts;
  if (hydratePromise) await hydratePromise.catch(() => {});
  const parsed = JSON.parse(
    wasmMod.compile_workspace(JSON.stringify({ hmr: false, files: filterAppSourceFiles(files) })),
  );
  const diags: Array<{ category: string; message: string }> = parsed.diagnostics ?? [];
  if (diags.some((d) => d.category !== 'warning')) {
    return { error: 'Compile cleanly before publishing' };
  }
  const emitted: Record<string, string> = parsed.emittedFiles ?? {};
  const cssText = resolveGlobalCssViaWasm(wasmMod, files, nodeModulesFiles, parsed.styles ?? {});
  const vfsModules: Record<string, string> = {};
  for (const [jsPath, code] of Object.entries(emitted)) {
    vfsModules[`__ngrs_vfs__${jsPath}`] = code.replace(
      /(from\s+|import\s*\(\s*)(['"])(\.[^'"]+)\2/g,
      (_m, pfx, q, rel) => `${pfx}${q}__ngrs_vfs__${resolveVirtualModulePath(jsPath, rel)}${q}`,
    );
  }
  const origin = globalThis.location?.origin ?? '';
  const cdnBase =
    origin.includes('localhost') || origin.includes('127.0.0.1') ? origin : 'https://ngrs.dev';
  const baseImports: Record<string, string> = {
    '@angular/core': `${cdnBase}/vendor/angular/core.mjs`,
    '@angular/common': `${cdnBase}/vendor/angular/common.mjs`,
    '@angular/common/http': `${cdnBase}/vendor/angular/common-http.mjs`,
    '@angular/router': `${cdnBase}/vendor/angular/router.mjs`,
    '@angular/forms': `${cdnBase}/vendor/angular/forms.mjs`,
    '@angular/platform-browser': `${cdnBase}/vendor/angular/platform-browser.mjs`,
    rxjs: `${cdnBase}/vendor/angular/rxjs.mjs`,
    'rxjs/operators': `${cdnBase}/vendor/angular/rxjs-operators.mjs`,
    tslib: `${cdnBase}/vendor/angular/tslib.mjs`,
  };
  const { linkedInline, externalUrls } = await collectLinkedExternalModules({
    wasmMod,
    files,
    nodeModulesFiles,
    linkedPkgCache,
    knownVendorMap: baseImports,
    emittedJs: emitted,
  });
  Object.assign(vfsModules, linkedInline);
  Object.assign(baseImports, externalUrls);

  const userHtml = files['/src/index.html'] || '<app-root></app-root>';
  const theme = document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
  return {
    html: assembleSandboxHtmlViaWasm(wasmMod, {
      mode: 'published',
      userHtml,
      cssText,
      theme,
      vendorModules: vfsModules,
      externalImports: baseImports,
    }),
  };
}

export async function executeSandboxTestsWithLogs(opts: {
  wasmMod: any;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  vendorCache: Map<string, string>;
  linkedPkgCache: Map<string, string>;
  hydratePromise: Promise<void> | null;
  appendLog: (lvl: SandboxTermEntry['level'], text: string) => void;
}) {
  const {
    wasmMod,
    files,
    nodeModulesFiles,
    vendorCache,
    linkedPkgCache,
    hydratePromise,
    appendLog,
  } = opts;
  appendLog('info', '❯ Running Pure-AOT unit tests via ngrs_wasm...');
  if (hydratePromise) await hydratePromise.catch(() => {});
  const { vendorMap, vendorJson } = await loadBaseVendorMap(vendorCache);
  const res = await runSandboxUnitTests({
    files,
    wasmMod,
    loadVendorModules: async () => vendorJson,
    collectExternalModules: (emitted) =>
      collectLinkedExternalModules({
        wasmMod,
        files,
        nodeModulesFiles,
        linkedPkgCache,
        knownVendorMap: { ...vendorMap, '@angular/core/testing': 'shim' },
        emittedJs: emitted,
      }),
  });
  if (res.compileErrors.length > 0) {
    for (const e of res.compileErrors) appendLog('error', e);
    return;
  }
  let passedCases = 0;
  let failedCases = 0;
  for (const fileRes of res.results) {
    if (fileRes.fileError) {
      failedCases += 1;
      appendLog('error', ` FAIL  ${fileRes.specFile}\n   ${fileRes.fileError}`);
      continue;
    }
    const fileFailed = fileRes.cases.some((c) => !c.passed);
    appendLog(
      fileFailed ? 'error' : 'ok',
      ` ${fileFailed ? 'FAIL' : 'PASS'}  ${fileRes.specFile.replace(/^\/+/, '')} (${fileRes.cases.length} test${fileRes.cases.length === 1 ? '' : 's'})`,
    );
    for (const c of fileRes.cases) {
      if (c.passed) {
        passedCases += 1;
        appendLog('log', `   ✔ ${c.suite} > ${c.name} (${c.durationMs}ms)`);
      } else {
        failedCases += 1;
        appendLog('error', `   ✘ ${c.suite} > ${c.name}\n     ${c.error || 'Assertion failed'}`);
      }
    }
  }
  appendLog(
    failedCases === 0 ? 'ok' : 'error',
    `\n Test Files  ${res.results.length} total\n      Tests  ${passedCases} passed${failedCases > 0 ? ', ' + failedCases + ' failed' : ''} [${res.durationMs} ms]`,
  );
}

export async function runSandboxNpmInstallFlow(opts: {
  specs: string[];
  saveDev: boolean;
  npmSvc: SandboxNpmService;
  wasmMod: any;
  files: Record<string, string>;
  runDependencyTree: (
    roots: Array<{ name: string; version: string }>,
    opts: { verbose: boolean; forceRoots?: boolean },
  ) => Promise<{ installedCount: number; totalFiles: number; rootVersions: Record<string, string> }>;
  updateFileAndModel: (path: string, content: string) => void;
  appendLog: (lvl: SandboxTermEntry['level'], text: string) => void;
}) {
  const { specs, saveDev, npmSvc, wasmMod, files, runDependencyTree, updateFileAndModel, appendLog } =
    opts;
  if (!wasmMod?.unpack_npm_tgz) {
    appendLog('error', 'ngrs_wasm unpacker is not ready yet.');
    return;
  }
  const t0 = performance.now();
  let angularCoreVer = '';
  try {
    const pkg = JSON.parse(files['/package.json'] || '{}');
    angularCoreVer = String(pkg?.dependencies?.['@angular/core'] || '');
  } catch {}
  let targets = specs
    .map((s) => npmSvc.parsePackageSpec(s))
    .filter((p) => p.name)
    .map((p) =>
      !p.version && p.name.startsWith('@angular/') && angularCoreVer
        ? { name: p.name, version: angularCoreVer }
        : p,
    );
  const updatePkgJson = targets.length > 0;
  if (targets.length === 0) {
    try {
      const pkg = JSON.parse(files['/package.json'] || '{}');
      const allDeps = { ...(pkg.dependencies ?? {}), ...(pkg.devDependencies ?? {}) };
      targets = Object.entries(allDeps).map(([name, ver]) => ({ name, version: String(ver) }));
    } catch {
      appendLog('error', 'Failed to parse /package.json.');
      return;
    }
  }
  if (targets.length === 0) {
    appendLog('warn', 'No packages specified to install.');
    return;
  }
  const { installedCount, totalFiles, rootVersions } = await runDependencyTree(targets, {
    verbose: true,
    forceRoots: true,
  });
  if (updatePkgJson && Object.keys(rootVersions).length > 0) {
    try {
      const pkg = JSON.parse(files['/package.json'] || '{"dependencies":{}}');
      const section = saveDev ? 'devDependencies' : 'dependencies';
      pkg[section] = { ...(pkg[section] ?? {}), ...rootVersions };
      updateFileAndModel('/package.json', JSON.stringify(pkg, null, 2) + '\n');
    } catch {}
  }
  if (totalFiles > 0) {
    appendLog(
      'info',
      `added ${installedCount} package(s) (${totalFiles} files) in ${Math.round(performance.now() - t0)}ms`,
    );
  }
}

export { injectMaterialThemeHeadLinks, removePackagesFromPackageJson };
