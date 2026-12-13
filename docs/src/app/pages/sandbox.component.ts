import {
  AfterViewChecked,
  AfterViewInit,
  Component,
  ElementRef,
  HostListener,
  OnDestroy,
  OnInit,
  PLATFORM_ID,
  ViewChild,
  computed,
  inject,
  signal,
} from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { DomSanitizer, Meta, SafeResourceUrl, Title } from '@angular/platform-browser';
import {
  DEFAULT_ANGULAR_SANDBOX_FILES,
  SandboxTermEntry,
  toDockrsTree,
} from './sandbox/sandbox.defaults';
import { SandboxNpmService } from './sandbox/sandbox-npm.service';
import { SandboxCloudService } from './sandbox/sandbox-cloud.service';
import { SANDBOX_PRESETS, SandboxPreset } from './sandbox/sandbox-presets';
import { downloadWorkspaceZip, extractWorkspaceZip } from './sandbox/sandbox-zip.util';
import {
  WorkspaceCompilerDiagnostic,
  collectTemplateSemanticDiagnostics,
  projectDiagnosticsToMonaco,
} from './sandbox/sandbox-diagnostics.util';
import {
  registerSandboxHtmlLanguageProviders,
  syncSandboxMonacoExtraLibs,
} from './sandbox/sandbox-monaco.util';
import {
  SandboxTreeNode,
  buildExplorerTreeNodes,
  claimServiceWorkerBridge,
  ensureServiceWorkerBridge,
} from './sandbox/sandbox-bundler.util';
import {
  createMountedMonacoEditor,
  goToSandboxDefinitionAtCursor,
  langForSandboxPath,
  loadMonacoRuntime,
  resolveHtmlTargetViaWasm,
} from './sandbox/sandbox-editor.util';
import {
  SandboxHmrSnapshot,
  buildPublishedSandboxDocument,
  buildSandboxDistIntoContainer,
  filterAppSourceFiles,
  tryApplySandboxHmr,
} from './sandbox/sandbox-runtime.util';
import { dispatchSandboxTerminalCommand } from './sandbox/sandbox-terminal.util';

@Component({
  selector: 'app-sandbox',
  standalone: true,
  templateUrl: './sandbox.component.html',
  styleUrl: './sandbox.component.css',
})
export class SandboxComponent implements OnInit, AfterViewInit, AfterViewChecked, OnDestroy {
  private readonly platformId = inject(PLATFORM_ID);
  private readonly sanitizer = inject(DomSanitizer);
  private readonly titleSvc = inject(Title);
  private readonly metaSvc = inject(Meta);
  private readonly npmSvc = inject(SandboxNpmService);
  private readonly cloudSvc = inject(SandboxCloudService);

  @ViewChild('ideBody') ideBodyRef?: ElementRef<HTMLDivElement>;
  @ViewChild('monacoHost') monacoHostRef?: ElementRef<HTMLDivElement>;
  @ViewChild('previewFrame') previewFrameRef?: ElementRef<HTMLIFrameElement>;
  @ViewChild('terminalBody') terminalBodyRef?: ElementRef<HTMLDivElement>;
  @ViewChild('termInput') termInputRef?: ElementRef<HTMLInputElement>;
  @ViewChild('quickOpenInput') quickOpenInputRef?: ElementRef<HTMLInputElement>;

  readonly presets: SandboxPreset[] = SANDBOX_PRESETS;
  readonly selectedPreset = signal<SandboxPreset['id']>('minimal');
  readonly diagCount = signal(0);
  readonly activeDiagnostics = signal<WorkspaceCompilerDiagnostic[]>([]);
  readonly bottomTab = signal<'terminal' | 'problems' | 'console'>('terminal');
  readonly runtimeLogs = signal<SandboxTermEntry[]>([]);
  readonly runtimeErrCount = computed(() =>
    this.runtimeLogs().filter((l) => l.level === 'error').length,
  );
  readonly embedMode = signal(false);
  readonly embedModalOpen = signal(false);
  readonly copiedEmbed = signal(false);
  readonly quickOpenVisible = signal(false);
  readonly quickOpenQuery = signal('');
  readonly quickOpenIndex = signal(0);
  readonly quickOpenHits = computed(() => {
    const q = this.quickOpenQuery().trim().toLowerCase();
    const all = this.filePaths();
    return (q ? all.filter((p) => p.toLowerCase().includes(q)) : all).slice(0, 40);
  });
  readonly crossOriginOk = signal(true);
  readonly bootReady = signal(false);
  readonly wasmReady = signal(false);
  readonly monacoReady = signal(false);
  readonly statusText = signal('Booting Dockrs...');
  readonly syncNotice = signal('');
  readonly files = signal<Record<string, string>>({ ...DEFAULT_ANGULAR_SANDBOX_FILES });
  readonly filePaths = computed(() => Object.keys(this.files()).sort());
  readonly openTabs = signal<string[]>([
    '/src/app/app.component.ts',
    '/src/app/app.component.html',
    '/src/styles.scss',
  ]);
  readonly activePath = signal('/src/app/app.component.ts');
  readonly activeContent = computed(() => this.files()[this.activePath()] ?? '');
  readonly dirtyFiles = signal<Set<string>>(new Set());
  readonly cloudId = signal<string | null>(null);
  readonly canEditCloud = signal(false);
  readonly savingCloud = signal(false);
  readonly cloudStatus = signal('');
  readonly publishingPreview = signal(false);
  readonly publishedId = signal<string | null>(null);
  readonly publishedUrl = signal<string | null>(null);
  readonly publishModalOpen = signal(false);
  readonly copiedPublishUrl = signal(false);
  readonly copiedShare = signal(false);

  readonly creatingFile = signal(false);
  readonly newFileDraft = signal('/src/app/widget.component.ts');
  readonly creatingFolder = signal(false);
  readonly newFolderDraft = signal('/src/shared');
  readonly folders = signal<string[]>(['/src/app']);
  readonly collapsedDirs = signal<Set<string>>(new Set());
  readonly expandedNmDirs = signal<Set<string>>(new Set());
  readonly nodeModulesFiles = signal<Record<string, string>>({});
  readonly renamingPath = signal<string | null>(null);
  readonly renameDraft = signal('');
  readonly treeNodes = computed<SandboxTreeNode[]>(() =>
    buildExplorerTreeNodes(
      this.files(),
      this.nodeModulesFiles(),
      this.folders(),
      this.collapsedDirs(),
      this.expandedNmDirs(),
    ),
  );
  readonly termLogs = signal<SandboxTermEntry[]>([]);
  readonly termFilter = signal<'all' | 'error'>('all');
  readonly termErrCount = computed(() => this.termLogs().filter((l) => l.level === 'error').length);
  readonly filteredLogs = computed(() =>
    this.termFilter() === 'error'
      ? this.termLogs().filter((l) => l.level === 'error')
      : this.termLogs(),
  );
  readonly cmdInput = signal('');
  readonly terminalOpen = signal(true);
  readonly serverRunning = signal(false);
  readonly mobilePane = signal<'files' | 'code' | 'preview'>('code');
  readonly serverPort = signal<number | null>(null);
  readonly serverUrl = signal<string | null>(null);
  readonly safePreviewUrl = computed<SafeResourceUrl | null>(() => {
    const u = this.serverUrl();
    return u ? this.sanitizer.bypassSecurityTrustResourceUrl(u) : null;
  });

  readonly explorerWidth = signal(225);
  readonly editorRatio = signal(52);
  readonly terminalHeight = signal(190);
  readonly resizingPane = signal<'explorer' | 'editor' | 'terminal' | null>(null);
  readonly ideGridColumns = computed(
    () =>
      `${this.explorerWidth()}px 6px minmax(260px, ${this.editorRatio()}fr) 6px minmax(260px, ${100 - this.editorRatio()}fr)`,
  );

  private container: any = null;
  private wasmMod: any = null;
  private activeServerProc: any = null;
  private monacoApi: any = null;
  private monacoEditor: any = null;
  private monacoModels = new Map<string, any>();
  private isApplyingDoc = false;
  private htmlLangServiceRegistered = false;
  private themeObserver: MutationObserver | null = null;
  private cmdHistory: string[] = [];
  private histIdx = -1;
  private vendorCache = new Map<string, string>();
  private linkedPkgCache = new Map<string, string>();
  private hydratePromise: Promise<void> | null = null;
  private hmrSnapshot: SandboxHmrSnapshot = {
    prevIndexHtml: '',
    prevNonHmrJs: new Map(),
    prevHmrUpdates: new Map(),
    prevGlobalCss: '',
  };
  private hmrSeq = 0;
  private diagTimer: any = null;
  private runtimeMsgHandler: ((ev: MessageEvent) => void) | null = null;

  @HostListener('window:keydown', ['$event'])
  onWindowKeydown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 's') {
      ev.preventDefault();
      void this.saveActiveFile();
    } else if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'p' && !ev.shiftKey) {
      ev.preventDefault();
      this.openQuickOpen();
    } else if (ev.shiftKey && ev.altKey && ev.key.toLowerCase() === 'f') {
      ev.preventDefault();
      this.formatActiveFile();
    } else if (ev.key === 'Escape' && this.quickOpenVisible()) {
      this.quickOpenVisible.set(false);
    }
  }

  async ngOnInit() {
    this.titleSvc.setTitle('ngrs Sandbox — Browser-Native Angular 21 + Rust/WASM IDE');
    this.metaSvc.updateTag({
      name: 'description',
      content:
        'Compile, link, and serve Angular 21 + Angular Material apps 100% in your browser via ngrs_wasm and Dockrs Micro-Kernel.',
    });
    if (!isPlatformBrowser(this.platformId)) return;
    const params = new URLSearchParams(window.location.search);
    if (params.get('embed') === '1' || params.get('embed') === 'true') {
      this.embedMode.set(true);
      this.terminalOpen.set(false);
    }
    this.runtimeMsgHandler = (ev: MessageEvent) => {
      const d = ev.data;
      if (!d || typeof d !== 'object' || d.source !== 'ngrs-runtime-console') return;
      const lvl: SandboxTermEntry['level'] =
        d.level === 'error' ? 'error' : d.level === 'warn' ? 'warn' : d.level === 'info' ? 'info' : 'log';
      this.runtimeLogs.update((prev) => [...prev.slice(-200), { level: lvl, text: String(d.text ?? '') }]);
    };
    window.addEventListener('message', this.runtimeMsgHandler);
    await this.restoreFromUrlOrStorage();

    try {
      const modUrl = (globalThis.location?.origin ?? '') + '/wasm/ngrs_wasm.js';
      const mod = await import(/* @vite-ignore */ modUrl);
      await mod.default('/wasm/ngrs_wasm_bg.wasm');
      this.wasmMod = mod;
      this.wasmReady.set(true);
      if (mod.get_builtin_angular_dts) {
        try {
          const map: Record<string, string> = JSON.parse(mod.get_builtin_angular_dts());
          this.nodeModulesFiles.update((prev) => ({ ...map, ...prev }));
        } catch {}
      }
      this.syncMonacoLibs();
      this.scheduleDiagnosticsCheck(60);
      this.hydratePromise = this.hydrateNodeModulesFromPackageJson();
    } catch (err: any) {
      this.appendLog('warn', `ngrs_wasm load warning: ${err?.message || String(err)}`);
    }

    const isolated =
      Boolean((globalThis as any).crossOriginIsolated) && typeof SharedArrayBuffer !== 'undefined';
    this.crossOriginOk.set(isolated);
    if (!isolated) {
      this.statusText.set('Needs COOP/COEP');
      this.appendLog(
        'warn',
        'SharedArrayBuffer unavailable (crossOriginIsolated=false). Active on https://ngrs.dev/sandbox.',
      );
      return;
    }

    try {
      await ensureServiceWorkerBridge();
      const sdkUrl = (globalThis.location?.origin ?? '') + '/vendor/dockrs/sdk.js?v=3';
      const mod = await import(/* @vite-ignore */ sdkUrl);
      const container = await mod.DockrsContainer.boot({
        workdirName: 'ngrs-angular',
        serviceWorkerUrl: '/dockrs-sw.js?v=3',
      });
      this.container = container;
      await container.mount(toDockrsTree(this.files()));
      container.on('server-ready', (port: number, url: string) => {
        this.serverPort.set(port);
        this.serverUrl.set(url);
      });
      this.bootReady.set(true);
      this.statusText.set('Dockrs + ngrs Ready');
    } catch (err: any) {
      this.statusText.set('Boot Error');
      this.appendLog('error', `Boot failed: ${err?.message || String(err)}`);
    }
  }

  ngAfterViewInit() {
    if (!isPlatformBrowser(this.platformId)) return;
    this.initMonaco().catch(() => {});
  }

  ngAfterViewChecked() {
    if (!isPlatformBrowser(this.platformId) || !this.monacoApi || !this.monacoEditor) return;
    const hostEl = this.monacoHostRef?.nativeElement;
    const dom = this.monacoEditor.getDomNode?.();
    if (hostEl && hostEl.isConnected && (!dom || !dom.isConnected || dom.parentElement !== hostEl)) {
      this.mountMonaco(hostEl);
      this.monacoEditor?.layout();
    }
  }

  private async initMonaco() {
    const hostEl = this.monacoHostRef?.nativeElement;
    if (!hostEl) return;
    this.monacoApi = await loadMonacoRuntime();
    this.mountMonaco(this.monacoHostRef?.nativeElement ?? hostEl);
    if (!this.htmlLangServiceRegistered && this.monacoApi?.languages) {
      this.htmlLangServiceRegistered = true;
      registerSandboxHtmlLanguageProviders(this.monacoApi, {
        getActivePath: () => this.activePath(),
        getFiles: () => this.files(),
        getWasmMod: () => this.wasmMod,
        resolveHtmlTarget: (htmlPath, line, col) =>
          resolveHtmlTargetViaWasm(this.wasmMod, this.files(), htmlPath, line, col),
      });
    }
    this.monacoReady.set(true);
    this.syncMonacoLibs();
    this.scheduleDiagnosticsCheck(60);
    this.monacoEditor?.layout();
    this.themeObserver = new MutationObserver(() => {
      const isLightNow = document.documentElement.getAttribute('data-theme') === 'light';
      this.monacoApi?.editor?.setTheme(isLightNow ? 'ngrs-light' : 'ngrs-dark');
      this.previewFrameRef?.nativeElement?.contentWindow?.postMessage(
        { source: 'ngrs-pg-theme', theme: isLightNow ? 'light' : 'dark' },
        '*',
      );
    });
    this.themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['data-theme'],
    });
  }

  private mountMonaco(hostEl: HTMLDivElement) {
    if (!this.monacoApi || !hostEl.isConnected) return;
    this.monacoEditor?.dispose?.();
    this.monacoEditor = createMountedMonacoEditor({
      monacoApi: this.monacoApi,
      hostEl,
      initialModel: this.getOrCreateModel(this.activePath()),
      onContentChange: (val) => {
        if (!this.isApplyingDoc) this.onEditActive(val);
      },
      onSave: () => void this.saveActiveFile(),
      onQuickOpen: () => this.openQuickOpen(),
      onFormat: () => this.formatActiveFile(),
      onGoToDefinition: () => void this.goToDefinitionAtCursor(),
    });
  }

  private async runDependencyTree(
    roots: Array<{ name: string; version: string }>,
    opts: { verbose: boolean; forceRoots?: boolean },
  ) {
    const res = await this.npmSvc.installDependencyTree(this.wasmMod, roots, {
      forceRoots: opts.forceRoots,
      hasPackage: (pkgName) => `/node_modules/${pkgName}/package.json` in this.nodeModulesFiles(),
      onPackageFiles: (pkgName, pkgFiles) => {
        const prefix = `/node_modules/${pkgName}/`;
        this.nodeModulesFiles.update((prev) => {
          const next: Record<string, string> = {};
          for (const [k, v] of Object.entries(prev)) if (!k.startsWith(prefix)) next[k] = v;
          return { ...next, ...pkgFiles };
        });
      },
      onLog: opts.verbose ? (lvl, msg) => this.appendLog(lvl, msg) : undefined,
    });
    if (res.totalFiles > 0) {
      this.syncMonacoLibs();
      if (this.container) await this.container.mount(toDockrsTree(res.mountedBatch)).catch(() => {});
    }
    return res;
  }

  private async hydrateNodeModulesFromPackageJson() {
    if (!this.wasmMod?.unpack_npm_tgz) return;
    try {
      const pkg = JSON.parse(this.files()['/package.json'] || '{}');
      const roots = Object.entries(pkg.dependencies ?? {}).map(([name, ver]) => ({
        name,
        version: String(ver),
      }));
      if (roots.length > 0) await this.runDependencyTree(roots, { verbose: false, forceRoots: true });
    } catch {}
  }

  private updateFileAndModel(filePath: string, content: string) {
    this.files.update((m) => ({ ...m, [filePath]: content }));
    const model = this.monacoModels.get(filePath);
    if (model && model.getValue() !== content) {
      this.isApplyingDoc = true;
      model.setValue(content);
      this.isApplyingDoc = false;
    }
  }

  private syncMonacoLibs() {
    syncSandboxMonacoExtraLibs(this.monacoApi, this.files(), this.nodeModulesFiles());
  }

  private scheduleDiagnosticsCheck(delayMs = 320) {
    if (!isPlatformBrowser(this.platformId)) return;
    if (this.diagTimer) clearTimeout(this.diagTimer);
    this.diagTimer = setTimeout(() => {
      this.diagTimer = null;
      this.runDiagnosticsProjection();
    }, delayMs);
  }

  private runDiagnosticsProjection(precomputedCompilerDiags?: WorkspaceCompilerDiagnostic[]) {
    if (!this.wasmMod || !this.monacoApi) return;
    try {
      const appFiles = filterAppSourceFiles(this.files());
      const compilerDiags =
        precomputedCompilerDiags ??
        (JSON.parse(this.wasmMod.compile_workspace(JSON.stringify({ hmr: false, files: appFiles })))
          ?.diagnostics ?? []);
      const merged = [
        ...compilerDiags,
        ...collectTemplateSemanticDiagnostics(appFiles, this.wasmMod),
      ];
      this.activeDiagnostics.set(merged);
      this.diagCount.set(
        projectDiagnosticsToMonaco(
          this.monacoApi,
          (p) => this.getOrCreateModel(p),
          this.files(),
          this.monacoModels,
          merged,
        ),
      );
    } catch {}
  }

  selectBottomTab(tab: 'terminal' | 'problems' | 'console') {
    this.bottomTab.set(tab);
    if (!this.terminalOpen()) this.terminalOpen.set(true);
  }

  fullSandboxUrl(): string {
    if (!isPlatformBrowser(this.platformId)) return 'https://ngrs.dev/sandbox';
    const u = new URL(window.location.href);
    u.searchParams.delete('embed');
    return u.toString();
  }

  embedIframeCode(): string {
    if (!isPlatformBrowser(this.platformId)) return '';
    const base = `${window.location.origin}${window.location.pathname}`;
    const src = this.cloudId()
      ? `${base}?id=${encodeURIComponent(this.cloudId()!)}&embed=1`
      : `${base}?embed=1${window.location.hash || ''}`;
    return `<iframe src="${src}" style="width:100%;height:560px;border:0;border-radius:12px;overflow:hidden" allow="cross-origin-isolated; clipboard-write" loading="lazy"></iframe>`;
  }

  openEmbedModal() {
    this.embedModalOpen.set(true);
  }

  copyEmbedSnippet() {
    if (!isPlatformBrowser(this.platformId)) return;
    navigator.clipboard?.writeText(this.embedIframeCode()).catch(() => {});
    this.copiedEmbed.set(true);
    setTimeout(() => this.copiedEmbed.set(false), 1800);
  }

  openProblemsPanel() {
    this.bottomTab.set('problems');
    this.terminalOpen.set(true);
  }

  openDiagnostic(d: WorkspaceCompilerDiagnostic) {
    const rawFile = d.file || this.activePath();
    const norm = rawFile.startsWith('/') ? rawFile : `/${rawFile}`;
    if (!(norm in this.files())) return;
    this.openFile(norm);
    const line = Math.max(1, Number(d.line || 1));
    const col = Math.max(1, Number(d.col || 1));
    setTimeout(() => {
      this.monacoEditor?.revealLineInCenter?.(line);
      this.monacoEditor?.setPosition?.({ lineNumber: line, column: col });
      this.monacoEditor?.focus?.();
    }, 0);
  }

  openQuickOpen() {
    this.quickOpenQuery.set('');
    this.quickOpenIndex.set(0);
    this.quickOpenVisible.set(true);
    setTimeout(() => this.quickOpenInputRef?.nativeElement?.focus(), 0);
  }

  onQuickOpenInput(val: string) {
    this.quickOpenQuery.set(val);
    this.quickOpenIndex.set(0);
  }

  onQuickOpenKeydown(ev: KeyboardEvent) {
    const list = this.quickOpenHits();
    if (ev.key === 'ArrowDown' && list.length > 0) {
      ev.preventDefault();
      this.quickOpenIndex.set((this.quickOpenIndex() + 1) % list.length);
    } else if (ev.key === 'ArrowUp' && list.length > 0) {
      ev.preventDefault();
      this.quickOpenIndex.set((this.quickOpenIndex() - 1 + list.length) % list.length);
    } else if (ev.key === 'Enter') {
      ev.preventDefault();
      const target = list[this.quickOpenIndex()];
      if (target) this.selectQuickOpenFile(target);
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      this.quickOpenVisible.set(false);
    }
  }

  selectQuickOpenFile(p: string) {
    this.quickOpenVisible.set(false);
    this.openFile(p);
    setTimeout(() => this.monacoEditor?.focus?.(), 0);
  }

  formatActiveFile() {
    const p = this.activePath();
    if (this.isReadOnlyTab(p)) return;
    const current = this.files()[p] ?? '';
    if (p.endsWith('.html') && this.wasmMod?.format_angular_html) {
      try {
        const formatted = this.wasmMod.format_angular_html(current);
        if (typeof formatted === 'string' && formatted !== current) {
          this.applyFormattedText(p, formatted);
          return;
        }
      } catch {}
    } else if (p.endsWith('.json')) {
      try {
        const formatted = JSON.stringify(JSON.parse(current), null, 2) + '\n';
        if (formatted !== current) {
          this.applyFormattedText(p, formatted);
          return;
        }
      } catch {}
    }
    this.monacoEditor?.getAction?.('editor.action.formatDocument')?.run?.();
  }

  private applyFormattedText(p: string, formatted: string) {
    this.updateFileAndModel(p, formatted);
    this.onEditActive(formatted);
    this.syncNotice.set('Formatted');
    setTimeout(() => {
      if (this.syncNotice() === 'Formatted') this.syncNotice.set('');
    }, 1500);
  }

  async onImportZipSelected(ev: Event) {
    const input = ev.target as HTMLInputElement | null;
    const file = input?.files?.[0];
    if (!file) return;
    try {
      const imported = await extractWorkspaceZip(await file.arrayBuffer());
      await this.applyWorkspaceFiles(
        imported,
        `Imported ${Object.keys(imported).length} files from ${file.name}`,
      );
      void this.persistDraft();
    } catch (err: any) {
      this.setTransientCloudStatus(err?.message || 'Failed to import .zip archive');
    } finally {
      if (input) input.value = '';
    }
  }

  async onSelectPreset(presetId: SandboxPreset['id']) {
    const preset = this.presets.find((p) => p.id === presetId);
    if (!preset || !isPlatformBrowser(this.platformId)) return;
    this.selectedPreset.set(preset.id);
    if (preset.cloudId) {
      window.location.href = `${window.location.pathname}?id=${encodeURIComponent(preset.cloudId)}`;
      return;
    }
    if (preset.files) await this.applyWorkspaceFiles({ ...preset.files }, preset.label);
  }

  async resetWorkspace() {
    if (!isPlatformBrowser(this.platformId)) return;
    await this.cloudSvc.idbDelete('draft');
    window.history.replaceState(null, '', window.location.pathname);
    const activePreset =
      this.presets.find((p) => p.id === this.selectedPreset() && p.files) ?? this.presets[0];
    this.selectedPreset.set(activePreset.id);
    await this.applyWorkspaceFiles(
      { ...(activePreset.files ?? DEFAULT_ANGULAR_SANDBOX_FILES) },
      'Reset to starter',
    );
  }

  private async applyWorkspaceFiles(nextFiles: Record<string, string>, label: string) {
    this.cloudId.set(null);
    this.canEditCloud.set(false);
    this.publishedId.set(null);
    this.publishedUrl.set(null);
    this.dirtyFiles.set(new Set());
    for (const m of this.monacoModels.values()) m?.dispose?.();
    this.monacoModels.clear();
    this.files.set(nextFiles);
    const defaultTabs = [
      '/src/app/app.component.ts',
      '/src/app/app.component.html',
      '/src/styles.scss',
    ].filter((p) => p in nextFiles);
    const firstFile = defaultTabs[0] || Object.keys(nextFiles)[0] || '/src/main.ts';
    this.openTabs.set(defaultTabs.length > 0 ? defaultTabs : [firstFile]);
    this.openFile(firstFile);
    this.syncMonacoLibs();
    this.scheduleDiagnosticsCheck(50);
    this.hydratePromise = this.hydrateNodeModulesFromPackageJson();
    if (this.container) {
      await this.container.mount(toDockrsTree(nextFiles)).catch(() => {});
      if (this.serverRunning() && (await this.runNgrsBuildIntoDist())) this.reloadIframe();
    }
    this.setTransientCloudStatus(label);
  }

  exportWorkspaceZip() {
    if (!isPlatformBrowser(this.platformId)) return;
    const suffix = this.cloudId() || this.selectedPreset();
    downloadWorkspaceZip(this.files(), `ngrs-${suffix}.zip`);
    this.setTransientCloudStatus(`Downloaded ngrs-${suffix}.zip`);
  }

  async goToDefinitionAtCursor() {
    await goToSandboxDefinitionAtCursor({
      monacoApi: this.monacoApi,
      monacoEditor: this.monacoEditor,
      wasmMod: this.wasmMod,
      activePath: this.activePath(),
      files: this.files(),
      nodeModulesFiles: this.nodeModulesFiles(),
      openFile: (p) => this.openFile(p),
      getOrCreateModel: (p) => this.getOrCreateModel(p),
    });
  }

  isReadOnlyTab(p: string): boolean {
    return !(p in this.files()) && p in this.nodeModulesFiles();
  }

  private getOrCreateModel(p: string) {
    if (!this.monacoApi) return null;
    const content = this.files()[p] ?? this.nodeModulesFiles()[p] ?? '';
    const existing = this.monacoModels.get(p);
    if (existing) {
      if (existing.getValue() !== content) {
        this.isApplyingDoc = true;
        try {
          existing.setValue(content);
        } finally {
          this.isApplyingDoc = false;
        }
      }
      return existing;
    }
    const uri = this.monacoApi.Uri.parse(`file://${p}`);
    const model =
      this.monacoApi.editor.getModel(uri) ||
      this.monacoApi.editor.createModel(content, langForSandboxPath(p), uri);
    this.monacoModels.set(p, model);
    return model;
  }

  openFile(p: string) {
    if (!(p in this.files()) && !(p in this.nodeModulesFiles())) return;
    if (!this.openTabs().includes(p)) this.openTabs.update((t) => [...t, p]);
    this.activePath.set(p);
    const model = this.getOrCreateModel(p);
    if (this.monacoEditor && model) {
      this.monacoEditor.setModel(model);
      this.monacoEditor.updateOptions({ readOnly: this.isReadOnlyTab(p) });
    }
    if (isPlatformBrowser(this.platformId) && window.innerWidth <= 1060) this.setMobileCodePane();
  }

  closeTab(p: string, ev: Event) {
    ev.stopPropagation();
    const rest = this.openTabs().filter((t) => t !== p);
    if (rest.length === 0) return;
    this.openTabs.set(rest);
    if (this.activePath() === p) this.openFile(rest[rest.length - 1]);
  }

  confirmNewFile() {
    let raw = this.newFileDraft().trim().replace(/\\/g, '/');
    if (!raw) return;
    if (!raw.startsWith('/')) raw = '/' + raw;
    this.files.update((m) => ({ ...m, [raw]: '' }));
    this.creatingFile.set(false);
    this.openFile(raw);
  }

  confirmNewFolder() {
    let raw = this.newFolderDraft().trim().replace(/\\/g, '/').replace(/\/+$/, '');
    if (!raw) return;
    if (!raw.startsWith('/')) raw = '/' + raw;
    if (!this.folders().includes(raw)) this.folders.update((f) => [...f, raw]);
    this.creatingFolder.set(false);
  }

  isDirCollapsed(dir: string): boolean {
    return dir === '/node_modules' || dir.startsWith('/node_modules/')
      ? !this.expandedNmDirs().has(dir)
      : this.collapsedDirs().has(dir);
  }

  toggleDir(dir: string) {
    const target =
      dir === '/node_modules' || dir.startsWith('/node_modules/')
        ? this.expandedNmDirs
        : this.collapsedDirs;
    target.update((prev) => {
      const next = new Set(prev);
      if (next.has(dir)) next.delete(dir);
      else next.add(dir);
      return next;
    });
  }

  toggleCollapseAll() {
    if (this.collapsedDirs().size > 0) {
      this.collapsedDirs.set(new Set());
      return;
    }
    const dirs = new Set<string>(this.folders());
    for (const p of Object.keys(this.files())) {
      const segs = p.split('/').filter(Boolean);
      let acc = '';
      for (let i = 0; i < segs.length - 1; i++) {
        acc += '/' + segs[i];
        dirs.add(acc);
      }
    }
    this.collapsedDirs.set(dirs);
  }

  startNewFileInDir(dir: string, ev: Event) {
    ev.stopPropagation();
    this.collapsedDirs.update((prev) => {
      const next = new Set(prev);
      next.delete(dir);
      return next;
    });
    this.newFileDraft.set(`${dir}/new-file.ts`);
    this.creatingFile.set(true);
  }

  startRename(p: string, ev: Event) {
    ev.stopPropagation();
    this.renamingPath.set(p);
    this.renameDraft.set(p);
  }

  confirmRename() {
    const oldPath = this.renamingPath();
    let nextPath = this.renameDraft().trim().replace(/\\/g, '/');
    if (!oldPath || !nextPath) {
      this.renamingPath.set(null);
      return;
    }
    if (!nextPath.startsWith('/')) nextPath = '/' + nextPath;
    if (nextPath !== oldPath && !(nextPath in this.files())) {
      const content = this.files()[oldPath] ?? '';
      this.files.update((m) => {
        const copy = { ...m };
        delete copy[oldPath];
        copy[nextPath] = content;
        return copy;
      });
      this.openTabs.update((tabs) => tabs.map((t) => (t === oldPath ? nextPath : t)));
      if (this.activePath() === oldPath) this.openFile(nextPath);
    }
    this.renamingPath.set(null);
  }

  deleteFile(p: string, ev: Event) {
    ev.stopPropagation();
    this.files.update((m) => {
      const copy = { ...m };
      delete copy[p];
      return copy;
    });
    this.openTabs.update((tabs) => tabs.filter((t) => t !== p));
    if (this.activePath() === p) {
      const next = this.openTabs()[0] || Object.keys(this.files())[0];
      if (next) this.openFile(next);
    }
  }

  setMobileCodePane() {
    this.mobilePane.set('code');
    setTimeout(() => this.monacoEditor?.layout(), 0);
  }

  fileExt(p: string): string {
    if (/\.(spec|test)\.(ts|mts|js|mjs)$/i.test(p)) return 'spec';
    return (p.split('.').pop() || '').toLowerCase();
  }

  baseName(p: string): string {
    return p.split('/').pop() || p;
  }

  onEditActive(val: string) {
    const p = this.activePath();
    this.files.update((m) => ({ ...m, [p]: val }));
    this.dirtyFiles.update((s) => {
      if (s.has(p)) return s;
      const next = new Set(s);
      next.add(p);
      return next;
    });
    if (p.endsWith('.ts') || p.endsWith('.mts') || p === '/tsconfig.json') this.syncMonacoLibs();
    this.scheduleDiagnosticsCheck(320);
    void this.persistDraft();
  }

  async saveActiveFile() {
    if (!this.container) return;
    const active = this.activePath();
    await this.container.fs.writeFile(active.replace(/^\/+/, ''), this.activeContent());
    this.dirtyFiles.update((s) => {
      if (!s.has(active)) return s;
      const next = new Set(s);
      next.delete(active);
      return next;
    });
    void this.persistDraft();
    this.appendLog('info', `Synced ${active} -> Dockrs VFS`);
    this.syncNotice.set('Synced VFS');
    setTimeout(() => this.syncNotice.set(''), 1800);
    if (!this.serverRunning() || !this.wasmMod) return;

    const hmrRes = await tryApplySandboxHmr({
      wasmMod: this.wasmMod,
      container: this.container,
      files: this.files(),
      nodeModulesFiles: this.nodeModulesFiles(),
      serverUrl: this.serverUrl(),
      previewWin: this.previewFrameRef?.nativeElement?.contentWindow,
      snapshot: this.hmrSnapshot,
      hmrSeq: this.hmrSeq,
      onDiagnostics: (d) => this.runDiagnosticsProjection(d),
      appendLog: (lvl, msg) => this.appendLog(lvl, msg),
    });
    this.hmrSnapshot = hmrRes.snapshot;
    this.hmrSeq = hmrRes.hmrSeq;
    if (!hmrRes.handled && (await this.runNgrsBuildIntoDist())) this.reloadIframe();
  }

  private async runNgrsBuildIntoDist(): Promise<boolean> {
    if (!this.wasmMod || !this.container) {
      this.appendLog('error', 'ngrs_wasm or Dockrs container is not ready yet.');
      return false;
    }
    const snap = await buildSandboxDistIntoContainer({
      wasmMod: this.wasmMod,
      container: this.container,
      files: this.files(),
      nodeModulesFiles: this.nodeModulesFiles(),
      serverUrl: this.serverUrl(),
      vendorCache: this.vendorCache,
      linkedPkgCache: this.linkedPkgCache,
      hydratePromise: this.hydratePromise,
      onDiagnostics: (d) => this.runDiagnosticsProjection(d),
      appendLog: (lvl, msg) => this.appendLog(lvl, msg),
    });
    if (!snap) return false;
    this.hmrSnapshot = snap;
    return true;
  }

  onPreviewLoad() {
    const isLight = document.documentElement.getAttribute('data-theme') === 'light';
    this.previewFrameRef?.nativeElement?.contentWindow?.postMessage(
      { source: 'ngrs-pg-theme', theme: isLight ? 'light' : 'dark' },
      '*',
    );
  }

  reloadIframe() {
    claimServiceWorkerBridge();
    const el = this.previewFrameRef?.nativeElement;
    if (el && this.serverUrl()) el.src = this.serverUrl()!;
  }

  focusTerminalInput() {
    this.termInputRef?.nativeElement?.focus();
  }

  onTermKeydown(ev: KeyboardEvent) {
    if (ev.ctrlKey && ev.key.toLowerCase() === 'c') {
      ev.preventDefault();
      if (this.serverRunning()) this.stopServer();
      else {
        this.cmdInput.set('');
        this.appendLog('cmd', '➜ ngrs-angular ^C');
      }
      return;
    }
    if (this.serverRunning()) return;
    if (ev.key === 'Enter') {
      ev.preventDefault();
      void this.submitCommand();
    } else if (ev.key === 'l' && (ev.ctrlKey || ev.metaKey)) {
      ev.preventDefault();
      this.termLogs.set([]);
    } else if (ev.key === 'ArrowUp' && this.cmdHistory.length > 0) {
      ev.preventDefault();
      this.histIdx = this.histIdx <= 0 ? this.cmdHistory.length - 1 : this.histIdx - 1;
      this.cmdInput.set(this.cmdHistory[this.histIdx] ?? '');
    } else if (ev.key === 'ArrowDown' && this.cmdHistory.length > 0) {
      ev.preventDefault();
      this.histIdx = this.histIdx >= this.cmdHistory.length - 1 ? -1 : this.histIdx + 1;
      this.cmdInput.set(this.histIdx === -1 ? '' : (this.cmdHistory[this.histIdx] ?? ''));
    }
  }

  async submitCommand() {
    const raw = this.cmdInput().trim();
    this.cmdInput.set('');
    if (!raw || !this.container) return;
    this.cmdHistory.push(raw);
    if (this.cmdHistory.length > 50) this.cmdHistory.shift();
    this.histIdx = -1;
    await this.runQuickCmd(raw);
  }

  async runQuickCmd(raw: string, keepBackground = false) {
    await dispatchSandboxTerminalCommand({
      raw,
      keepBackground,
      container: this.container,
      wasmMod: this.wasmMod,
      npmSvc: this.npmSvc,
      getFiles: () => this.files(),
      setFiles: (fn) => this.files.update(fn),
      getNodeModulesFiles: () => this.nodeModulesFiles(),
      setNodeModulesFiles: (fn) => this.nodeModulesFiles.update(fn),
      vendorCache: this.vendorCache,
      linkedPkgCache: this.linkedPkgCache,
      getHydratePromise: () => this.hydratePromise,
      clearLogs: () => this.termLogs.set([]),
      appendLog: (lvl, msg) => this.appendLog(lvl, msg),
      runBuild: () => this.runNgrsBuildIntoDist(),
      runDependencyTree: (r, o) => this.runDependencyTree(r, o),
      updateFileAndModel: (p, c) => this.updateFileAndModel(p, c),
      syncMonacoLibs: () => this.syncMonacoLibs(),
      openFile: (p) => this.openFile(p),
      scheduleDiagnosticsCheck: (ms) => this.scheduleDiagnosticsCheck(ms),
      persistDraft: () => this.persistDraft(),
      hasActiveServerProc: () => Boolean(this.activeServerProc),
      reloadIframe: () => this.reloadIframe(),
      setServerRunning: (v) => this.serverRunning.set(v),
      spawnContainerProc: (c, a, kb) => this.spawnContainerProc(c, a, kb),
    });
  }

  stopServer() {
    try {
      this.activeServerProc?.kill();
    } catch {}
    this.activeServerProc = null;
    this.serverRunning.set(false);
    this.appendLog('warn', '^C  Dev server stopped.');
    setTimeout(() => this.focusTerminalInput(), 0);
  }

  private async spawnContainerProc(cmd: string, args: string[], keepBackground = false) {
    const proc = await this.container.spawn(cmd, args);
    if (keepBackground) {
      this.activeServerProc = proc;
      void proc.exit.then((code: number) => {
        if (this.activeServerProc === proc) {
          this.activeServerProc = null;
          this.serverRunning.set(false);
        }
        if (code !== 0) this.appendLog('warn', `Server process exited (${code})`);
      });
    }
    const reader = proc.output.getReader();
    const pump = (async () => {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        if (value) this.appendLog('log', value.replace(/\n$/, ''));
      }
    })();
    if (!keepBackground) {
      const code = await proc.exit;
      await pump;
      if (code !== 0) this.appendLog('error', `Process exited with code ${code}`);
    }
  }

  startResize(target: 'explorer' | 'editor' | 'terminal', ev: PointerEvent) {
    if (!isPlatformBrowser(this.platformId)) return;
    ev.preventDefault();
    this.resizingPane.set(target);
    const startX = ev.clientX;
    const startY = ev.clientY;
    const startExp = this.explorerWidth();
    const startRatio = this.editorRatio();
    const startTerm = this.terminalHeight();
    const bodyRect = this.ideBodyRef?.nativeElement?.getBoundingClientRect();
    const trackW = bodyRect ? Math.max(300, bodyRect.width - startExp - 28) : 900;

    const onMove = (m: PointerEvent) => {
      if (target === 'explorer') {
        this.explorerWidth.set(Math.round(Math.min(420, Math.max(160, startExp + m.clientX - startX))));
      } else if (target === 'editor') {
        this.editorRatio.set(
          Math.round(Math.min(75, Math.max(25, startRatio + ((m.clientX - startX) / trackW) * 100)) * 10) /
            10,
        );
      } else {
        this.terminalHeight.set(Math.round(Math.min(460, Math.max(90, startTerm - (m.clientY - startY)))));
      }
      this.monacoEditor?.layout();
    };
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      this.resizingPane.set(null);
      this.monacoEditor?.layout();
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  }

  private appendLog(level: SandboxTermEntry['level'], text: string) {
    this.termLogs.update((prev) => [...prev.slice(-200), { level, text }]);
    setTimeout(() => {
      const el = this.terminalBodyRef?.nativeElement;
      if (el) el.scrollTop = el.scrollHeight;
    }, 0);
  }

  private async persistDraft() {
    if (!isPlatformBrowser(this.platformId)) return;
    await this.cloudSvc.idbSet('draft', {
      files: this.files(),
      publishedId: this.publishedId(),
      publishedUrl: this.publishedUrl(),
    });
  }

  private async restoreFromUrlOrStorage() {
    const restored = await this.cloudSvc.restoreWorkspace();
    if (!restored?.files) return;
    this.files.set(restored.files);
    if (restored.cloudId) this.cloudId.set(restored.cloudId);
    if (restored.canEditCloud !== undefined) this.canEditCloud.set(restored.canEditCloud);
    if (restored.publishedId) this.publishedId.set(restored.publishedId);
    if (restored.publishedUrl) this.publishedUrl.set(restored.publishedUrl);
    const keys = Object.keys(restored.files);
    if (keys.length > 0 && !(this.activePath() in restored.files)) {
      this.activePath.set(keys[0]);
      this.openTabs.set([keys[0]]);
    }
  }

  shareWorkspace() {
    if (!isPlatformBrowser(this.platformId)) return;
    if (this.cloudId()) {
      const url = `${window.location.origin}${window.location.pathname}?id=${this.cloudId()}`;
      navigator.clipboard?.writeText(url).catch(() => {});
      this.copiedShare.set(true);
      setTimeout(() => this.copiedShare.set(false), 1800);
      return;
    }
    try {
      const payload = btoa(unescape(encodeURIComponent(JSON.stringify({ files: this.files() }))));
      const url = `${window.location.origin}${window.location.pathname}#vfs=${payload}`;
      window.history.replaceState(null, '', `#vfs=${payload}`);
      navigator.clipboard?.writeText(url).catch(() => {});
      this.copiedShare.set(true);
      setTimeout(() => this.copiedShare.set(false), 1800);
    } catch {}
  }

  async saveToCloud() {
    if (!isPlatformBrowser(this.platformId) || this.savingCloud()) return;
    this.savingCloud.set(true);
    this.cloudStatus.set('');
    try {
      const targetId = this.cloudId() || this.publishedId();
      const hadCloudId = Boolean(this.cloudId());
      const res = await this.cloudSvc.saveToCloud(this.files(), targetId);
      if (res.fallbackShare) {
        this.shareWorkspace();
      } else if (res.id) {
        if (this.publishedId() && this.publishedId() !== res.id) {
          this.publishedId.set(null);
          this.publishedUrl.set(null);
        }
        this.cloudId.set(res.id);
        this.canEditCloud.set(true);
        this.dirtyFiles.set(new Set());
        await this.persistDraft();
        if (!res.updated || !hadCloudId) {
          const shareUrl = `${window.location.origin}${window.location.pathname}?id=${res.id}`;
          window.history.replaceState(null, '', `${window.location.pathname}?id=${res.id}`);
          navigator.clipboard?.writeText(shareUrl).catch(() => {});
        }
      }
      this.setTransientCloudStatus(res.status);
    } catch {
      this.shareWorkspace();
      this.setTransientCloudStatus('Offline/Local: copied #vfs URL');
    } finally {
      this.savingCloud.set(false);
    }
  }

  async forkInCloud() {
    if (!isPlatformBrowser(this.platformId) || this.savingCloud()) return;
    this.savingCloud.set(true);
    try {
      const res = await this.cloudSvc.forkInCloud(this.files(), this.cloudId());
      if (res.id) {
        this.cloudId.set(res.id);
        this.publishedId.set(null);
        this.publishedUrl.set(null);
        this.canEditCloud.set(true);
        this.dirtyFiles.set(new Set());
        await this.persistDraft();
        const shareUrl = `${window.location.origin}${window.location.pathname}?id=${res.id}`;
        window.history.replaceState(null, '', `${window.location.pathname}?id=${res.id}`);
        navigator.clipboard?.writeText(shareUrl).catch(() => {});
      }
      this.setTransientCloudStatus(res.status);
    } finally {
      this.savingCloud.set(false);
    }
  }

  async publishToPreview() {
    if (!isPlatformBrowser(this.platformId) || this.publishingPreview() || !this.wasmMod) return;
    this.publishingPreview.set(true);
    this.cloudStatus.set('');
    try {
      const built = await buildPublishedSandboxDocument({
        wasmMod: this.wasmMod,
        files: this.files(),
        nodeModulesFiles: this.nodeModulesFiles(),
        linkedPkgCache: this.linkedPkgCache,
        hydratePromise: this.hydratePromise,
      });
      if (built.error || !built.html) {
        this.setTransientCloudStatus(built.error || 'Compile cleanly before publishing');
        return;
      }
      const res = await this.cloudSvc.publishHtml(built.html, this.cloudId() || this.publishedId());
      if (res.id && res.previewUrl) {
        this.publishedId.set(res.id);
        this.publishedUrl.set(res.previewUrl);
        await this.persistDraft();
        this.publishModalOpen.set(true);
        this.copyPublishedUrl();
      }
      this.setTransientCloudStatus(res.status);
    } catch {
      this.setTransientCloudStatus('Publish failed (offline or R2 unavailable)');
    } finally {
      this.publishingPreview.set(false);
    }
  }

  copyPublishedUrl() {
    const url = this.publishedUrl();
    if (!url || !isPlatformBrowser(this.platformId)) return;
    navigator.clipboard?.writeText(url).catch(() => {});
    this.copiedPublishUrl.set(true);
    setTimeout(() => this.copiedPublishUrl.set(false), 1800);
  }

  private setTransientCloudStatus(msg: string) {
    this.cloudStatus.set(msg);
    setTimeout(() => {
      if (this.cloudStatus() === msg) this.cloudStatus.set('');
    }, 3200);
  }

  ngOnDestroy() {
    if (this.diagTimer) clearTimeout(this.diagTimer);
    if (this.runtimeMsgHandler) window.removeEventListener('message', this.runtimeMsgHandler);
    this.themeObserver?.disconnect();
    for (const m of this.monacoModels.values()) m?.dispose?.();
    this.monacoModels.clear();
    this.monacoEditor?.dispose?.();
    try {
      this.activeServerProc?.kill();
    } catch {}
  }
}
