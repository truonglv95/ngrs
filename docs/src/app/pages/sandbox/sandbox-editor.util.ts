export function langForSandboxPath(path: string): string {
  if (path.endsWith('.html')) return 'html';
  if (path.endsWith('.css')) return 'css';
  if (path.endsWith('.scss')) return 'scss';
  if (path.endsWith('.json')) return 'json';
  if (path.endsWith('.ts') || path.endsWith('.mts')) return 'typescript';
  return 'javascript';
}

export async function loadMonacoRuntime(): Promise<any> {
  const vsBase = 'https://cdn.jsdelivr.net/npm/monaco-editor@0.52.2/min/vs';
  (globalThis as any).MonacoEnvironment = {
    getWorkerUrl: () =>
      `data:text/javascript;charset=utf-8,${encodeURIComponent(
        `self.MonacoEnvironment={baseUrl:'${vsBase.replace(/\/vs$/, '/')}'};importScripts('${vsBase}/base/worker/workerMain.js');`,
      )}`,
  };
  const win = globalThis as any;
  if (!win.require) {
    await new Promise<void>((resolve, reject) => {
      const s = document.createElement('script');
      s.src = `${vsBase}/loader.js`;
      s.async = true;
      s.onload = () => resolve();
      s.onerror = reject;
      document.head.appendChild(s);
    });
  }
  const monaco = await new Promise<any>((resolve, reject) => {
    win.require.config({ paths: { vs: vsBase } });
    win.require(['vs/editor/editor.main'], resolve, reject);
  });
  monaco.languages.typescript.typescriptDefaults.setDiagnosticsOptions({
    noSemanticValidation: false,
    noSyntaxValidation: false,
    diagnosticCodesToIgnore: [2300, 2687, 2717, 2403],
  });
  monaco.editor.defineTheme('ngrs-dark', {
    base: 'vs-dark',
    inherit: true,
    rules: [],
    colors: { 'editor.background': '#090b10', 'editorCursor.foreground': '#ff7a18' },
  });
  monaco.editor.defineTheme('ngrs-light', {
    base: 'vs',
    inherit: true,
    rules: [],
    colors: { 'editor.background': '#ffffff', 'editorCursor.foreground': '#ea580c' },
  });
  return monaco;
}

export function createMountedMonacoEditor(opts: {
  monacoApi: any;
  hostEl: HTMLDivElement;
  initialModel: any;
  onContentChange: (value: string) => void;
  onSave: () => void;
  onQuickOpen: () => void;
  onFormat: () => void;
  onGoToDefinition: () => void;
}): any {
  const { monacoApi, hostEl, initialModel } = opts;
  const isLight = document.documentElement.getAttribute('data-theme') === 'light';
  const editor = monacoApi.editor.create(hostEl, {
    model: initialModel,
    theme: isLight ? 'ngrs-light' : 'ngrs-dark',
    automaticLayout: true,
    fontSize: 13,
    lineHeight: 20,
    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    minimap: { enabled: false },
    tabSize: 2,
    insertSpaces: true,
    scrollBeyondLastLine: false,
    padding: { top: 10, bottom: 10 },
  });
  editor.onDidChangeModelContent(() => {
    opts.onContentChange(editor.getModel()?.getValue() ?? '');
  });
  if (monacoApi?.KeyMod && monacoApi?.KeyCode) {
    editor.addCommand(monacoApi.KeyMod.CtrlCmd | monacoApi.KeyCode.KeyS, () => opts.onSave());
    editor.addCommand(monacoApi.KeyMod.CtrlCmd | monacoApi.KeyCode.KeyP, () => opts.onQuickOpen());
    editor.addCommand(
      monacoApi.KeyMod.Shift | monacoApi.KeyMod.Alt | monacoApi.KeyCode.KeyF,
      () => opts.onFormat(),
    );
    editor.addAction({
      id: 'ngrs.sandbox.goToDefinition',
      label: 'Go to Definition (Open Module)',
      keybindings: [monacoApi.KeyCode.F12],
      contextMenuGroupId: 'navigation',
      contextMenuOrder: 1,
      run: () => opts.onGoToDefinition(),
    });
  }
  editor.onMouseDown((ev: any) => {
    if ((ev?.event?.metaKey || ev?.event?.ctrlKey) && ev?.target?.position) {
      editor.setPosition(ev.target.position);
      opts.onGoToDefinition();
    }
  });
  return editor;
}

export function resolveHtmlTargetViaWasm(
  wasmMod: any,
  files: Record<string, string>,
  htmlPath: string,
  line: number,
  col: number,
): { path: string; line: number; col: number; lineText: string } | null {
  if (!wasmMod?.resolve_angular_template_target) return null;
  try {
    const raw = wasmMod.resolve_angular_template_target(
      JSON.stringify(files),
      htmlPath,
      line,
      col,
    );
    const parsed = JSON.parse(raw);
    return parsed && parsed.path ? parsed : null;
  } catch {
    return null;
  }
}

export async function goToSandboxDefinitionAtCursor(opts: {
  monacoApi: any;
  monacoEditor: any;
  wasmMod: any;
  activePath: string;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  openFile: (path: string) => void;
  getOrCreateModel: (path: string) => any;
}) {
  const {
    monacoApi,
    monacoEditor,
    wasmMod,
    activePath,
    files,
    nodeModulesFiles,
    openFile,
    getOrCreateModel,
  } = opts;
  if (!monacoApi || !monacoEditor) return;
  const model = monacoEditor.getModel();
  const pos = monacoEditor.getPosition();
  if (!model || !pos) return;
  try {
    if (model.getLanguageId?.() === 'html' || activePath.endsWith('.html')) {
      const hit = resolveHtmlTargetViaWasm(wasmMod, files, activePath, pos.lineNumber, pos.column);
      if (!hit) return;
      openFile(hit.path);
      setTimeout(() => {
        monacoEditor?.revealLineInCenter?.(hit.line);
        monacoEditor?.setPosition?.({ lineNumber: hit.line, column: hit.col });
        monacoEditor?.focus?.();
      }, 0);
      return;
    }

    const lineStr: string = model.getLineContent(pos.lineNumber) || '';
    const urlM = lineStr.match(/(?:templateUrl|styleUrl)\s*:\s*['"]([^'"]+)['"]/);
    if (urlM) {
      const curDir = activePath.slice(0, Math.max(0, activePath.lastIndexOf('/')));
      const rel = urlM[1].replace(/^\.\//, '');
      const resolved = rel.startsWith('/') ? rel : `${curDir}/${rel}`;
      if (resolved in files) {
        openFile(resolved);
        return;
      }
    }

    const getWorker = await monacoApi.languages?.typescript?.getTypeScriptWorker?.();
    if (!getWorker) return;
    const client = await getWorker(model.uri);
    const defs = await client.getDefinitionAtPosition(
      model.uri.toString(),
      model.getOffsetAt(pos),
    );
    const def = Array.isArray(defs) ? defs[0] : null;
    if (!def?.fileName) return;
    const raw = String(def.fileName).replace(/^file:\/\//, '');
    const targetPath = raw.startsWith('/') ? raw : `/${raw}`;
    if (!(targetPath in files) && !(targetPath in nodeModulesFiles)) return;
    openFile(targetPath);
    const targetModel = getOrCreateModel(targetPath);
    const targetPos = targetModel?.getPositionAt?.(def.textSpan?.start ?? 0) ?? {
      lineNumber: 1,
      column: 1,
    };
    setTimeout(() => {
      monacoEditor?.revealLineInCenter?.(targetPos.lineNumber);
      monacoEditor?.setPosition?.(targetPos);
      monacoEditor?.focus?.();
    }, 0);
  } catch {}
}
