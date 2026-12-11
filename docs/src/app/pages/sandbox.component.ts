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
import { DomSanitizer, SafeResourceUrl } from '@angular/platform-browser';

interface DockrsTree {
  [name: string]: { file: { contents: string } } | { directory: DockrsTree };
}

interface SandboxTermEntry {
  time: string;
  level: 'cmd' | 'ok' | 'info' | 'log' | 'warn' | 'error';
  text: string;
}

const DEFAULT_SANDBOX_FILES: Record<string, string> = {
  '/package.json':
    JSON.stringify(
      {
        name: 'ngrs-dockrs-sandbox',
        version: '1.0.0',
        scripts: {
          start: 'node server.js',
        },
        dependencies: {},
      },
      null,
      2,
    ) + '\n',
  '/server.js': `const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');

const server = http.createServer((req, res) => {
  if (req.url === '/api/info') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(
      JSON.stringify(
        {
          runtime: 'Dockrs Rust/WASM Micro-Kernel',
          node: process.version,
          pid: process.pid,
          uptimeMs: Math.round(performance.now()),
        },
        null,
        2,
      ),
    );
    return;
  }

  const html = fs.readFileSync(path.join(__dirname, 'public/index.html'), 'utf8');
  res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
  res.end(html);
});

server.listen(3000, () => {
  console.log('Dockrs HTTP server listening on virtual port 3000');
});
`,
  '/public/index.html': `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Dockrs + ngrs Sandbox</title>
  <style>
    body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #0c0e14; color: #e2e8f0; padding: 24px; }
    .card { max-width: 560px; margin: 0 auto; padding: 22px; border-radius: 14px; border: 1px solid #262c3d; background: #141824; }
    h1 { margin: 0 0 8px; font-size: 1.35rem; color: #ff7a18; }
    p { margin: 0 0 14px; color: #94a3b8; }
    button { padding: 8px 14px; border-radius: 8px; border: none; background: #ff7a18; color: #111; font-weight: 700; cursor: pointer; }
    pre { margin-top: 14px; padding: 12px; border-radius: 8px; background: #0c0e14; border: 1px solid #22283a; overflow: auto; font-size: 0.85rem; }
  </style>
</head>
<body>
  <div class="card">
    <h1>Hello from Dockrs WebContainer!</h1>
    <p>Served by <code>node:http</code> inside Rust/WASM + Service Worker.</p>
    <button onclick="loadInfo()">Fetch /api/info</button>
    <pre id="out">Click button to call Node API inside browser...</pre>
  </div>
  <script>
    async function loadInfo() {
      const r = await fetch('/api/info');
      document.getElementById('out').textContent = await r.text();
    }
  </script>
</body>
</html>
`,
};

function toDockrsTree(flatFiles: Record<string, string>): DockrsTree {
  const root: DockrsTree = {};
  for (const [rawPath, contents] of Object.entries(flatFiles)) {
    const parts = rawPath.replace(/^\/+/, '').split('/').filter(Boolean);
    let cur = root;
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      if (i === parts.length - 1) {
        cur[part] = { file: { contents } };
      } else {
        if (!cur[part] || !('directory' in cur[part])) {
          cur[part] = { directory: {} };
        }
        cur = (cur[part] as { directory: DockrsTree }).directory;
      }
    }
  }
  return root;
}

@Component({
  selector: 'app-sandbox',
  standalone: true,
  template: `
    <div class="ide-shell" [class.resizing]="resizingPane() !== null">
      <header class="ide-toolbar">
        <div class="ide-title">
          <span class="status-badge" [class.ready]="bootReady()">{{ statusText() }}</span>
          @if (serverUrl()) {
            <span class="cm-badge">localhost:{{ serverPort() }}</span>
          }
          @if (syncNotice()) {
            <span class="timing">{{ syncNotice() }}</span>
          }
        </div>

        <div class="ide-actions">
          <button type="button" class="btn-ghost" (click)="runQuickCmd('npm install')" [disabled]="!bootReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/></svg>
            npm install
          </button>
          <button type="button" class="btn-ghost" (click)="saveActiveFile()" [disabled]="!bootReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/></svg>
            Sync VFS
          </button>
          <button type="button" class="btn-run" (click)="startServer()" [disabled]="!bootReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>
            Run node server.js
          </button>
        </div>
      </header>

      @if (!crossOriginOk()) {
        <div class="sb-warn">
          <strong>Cross-Origin Isolation (COOP/COEP) required for SharedArrayBuffer.</strong>
          <span>
            This route requires <code>Cross-Origin-Opener-Policy: same-origin</code> and
            <code>Cross-Origin-Embedder-Policy: credentialless</code> (enabled automatically on
            <code>https://ngrs.dev/sandbox</code>). Use <a href="/playground">/playground</a> for
            zero-COOP Rust WASM Angular builds.
          </span>
        </div>
      }

      <nav class="mobile-pane-bar" aria-label="Mobile container tabs">
        <button type="button" [class.active]="mobilePane() === 'files'" (click)="mobilePane.set('files')">Files</button>
        <button type="button" [class.active]="mobilePane() === 'code'" (click)="setMobileCodePane()">Code</button>
        <button type="button" [class.active]="mobilePane() === 'preview'" (click)="mobilePane.set('preview')">Preview</button>
      </nav>

      <div #ideBody class="ide-body" [style.grid-template-columns]="ideGridColumns()">
        <aside class="explorer" [class.mobile-active]="mobilePane() === 'files'">
          <div class="explorer-head">
            <span>CONTAINER VFS</span>
            <button type="button" class="icon-btn" title="New file" (click)="creatingFile.update(v => !v)">
              <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><path d="M12 18v-6M9 15h6"/></svg>
            </button>
          </div>
          @if (creatingFile()) {
            <div class="new-file-box">
              <input
                type="text"
                [value]="newFileDraft()"
                (input)="newFileDraft.set($any($event.target).value)"
                (keyup.enter)="confirmNewFile()"
                (keyup.escape)="creatingFile.set(false)"
                placeholder="/routes/api.js"
              />
              <button type="button" (click)="confirmNewFile()">Add</button>
            </div>
          }
          <div class="tree-list">
            @for (p of filePaths(); track p) {
              <div
                class="tree-file"
                [class.active]="activePath() === p"
                (click)="openFile(p)"
              >
                <span class="file-badge" [attr.data-ext]="fileExt(p)">{{ fileBadge(p) }}</span>
                <span class="file-name">{{ p.slice(1) }}</span>
              </div>
            }
          </div>
        </aside>

        <div class="col-splitter" (pointerdown)="startResize('explorer', $event)"></div>

        <section class="editor-pane" [class.mobile-active]="mobilePane() === 'code'">
          <div class="tab-bar">
            @for (tab of openTabs(); track tab) {
              <div class="tab" [class.active]="activePath() === tab" (click)="openFile(tab)">
                <span class="file-badge" [attr.data-ext]="fileExt(tab)">{{ fileBadge(tab) }}</span>
                <span>{{ baseName(tab) }}</span>
                @if (openTabs().length > 1) {
                  <button type="button" class="tab-close" (click)="closeTab(tab, $event)">×</button>
                }
              </div>
            }
          </div>
          <div class="breadcrumb">{{ activePath() }}</div>
          <div class="editor-host">
            <div #monacoHost class="cm-container"></div>
            @if (!monacoReady()) {
              <textarea
                class="fallback-editor"
                spellcheck="false"
                [value]="activeContent()"
                (input)="onEditActive($any($event.target).value)"
              ></textarea>
            }
          </div>
        </section>

        <div class="col-splitter" (pointerdown)="startResize('editor', $event)"></div>

        <section class="output-pane" [class.mobile-active]="mobilePane() === 'preview'">
          <div class="tab-bar">
            <div class="out-tab active">
              <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect width="18" height="14" x="3" y="4" rx="2"/><path d="M8 20h8M12 18v2"/></svg>
              Virtual Localhost Preview
            </div>
            @if (serverUrl()) {
              <button type="button" class="btn-mini refresh-btn" (click)="reloadIframe()">↻ Reload</button>
            }
          </div>
          <div class="out-body">
            @if (safePreviewUrl()) {
              <iframe #previewFrame class="preview-frame" [src]="safePreviewUrl()"></iframe>
            } @else {
              <div class="sb-empty">
                Click <strong>Run node server.js</strong> or run a server command in the Terminal to preview virtual localhost via Service Worker.
              </div>
            }
          </div>
        </section>
      </div>

      <section
        class="terminal-drawer"
        [class.collapsed]="!terminalOpen()"
        [style.height.px]="terminalOpen() ? terminalHeight() : 34"
        [style.min-height.px]="terminalOpen() ? terminalHeight() : 34"
      >
        @if (terminalOpen()) {
          <div class="row-splitter" (pointerdown)="startResize('terminal', $event)"></div>
        }
        <div class="terminal-head" (click)="terminalOpen.update(v => !v)">
          <div class="terminal-title">
            <span>{{ terminalOpen() ? '▾' : '▸' }}</span>
            <strong>TERMINAL</strong>
            <span class="term-sub">dockrs-sh · Rust/WASM Kernel ({{ termLogs().length }})</span>
          </div>
          <div class="terminal-actions" (click)="$event.stopPropagation()">
            <button type="button" class="btn-mini term-filter" [class.active]="termFilter() === 'all'" (click)="termFilter.set('all')">
              All ({{ termLogs().length }})
            </button>
            <button type="button" class="btn-mini term-filter err" [class.active]="termFilter() === 'error'" (click)="termFilter.set('error')">
              Error ({{ termErrCount() }})
            </button>
            <button type="button" class="btn-mini" (click)="termLogs.set([])">Clear</button>
          </div>
        </div>
        @if (terminalOpen()) {
          <div #terminalBody class="terminal-body" (click)="focusTerminalInput()">
            @if (filteredLogs().length === 0) {
              <div class="term-empty">Waiting for dockrs-sh output...</div>
            } @else {
              @for (c of filteredLogs(); track $index) {
                <div class="console-line" [attr.data-level]="c.level">
                  <span class="c-time">{{ c.time }}</span>
                  <span class="c-text">{{ c.text }}</span>
                </div>
              }
            }
          </div>
          <div class="terminal-prompt">
            <span class="term-cwd">~/ngrs-sandbox $</span>
            <input
              #termInput
              type="text"
              class="term-input"
              spellcheck="false"
              autocomplete="off"
              [value]="cmdInput()"
              (input)="cmdInput.set($any($event.target).value)"
              (keydown)="onTermKeydown($event)"
              placeholder="ls, cat package.json, npm install dayjs, node server.js..."
            />
          </div>
        }
      </section>
    </div>
  `,
  styles: `
    :host {
      --pg-panel: var(--bg-card);
      --pg-soft: var(--bg-soft);
      --pg-subbar: #0f121b;
      --pg-code-bg: #0c0e14;
      --pg-code-text: #d7deef;
      --pg-text: #d4daf0;
      --pg-muted: var(--text-muted);
      --pg-hover: rgba(255, 255, 255, 0.05);
      display: block;
    }
    :host-context(:root[data-theme='light']) {
      --pg-panel: #f8fafc;
      --pg-soft: #eef2f7;
      --pg-subbar: #e8edf4;
      --pg-code-bg: #ffffff;
      --pg-code-text: #1e293b;
      --pg-text: #111827;
      --pg-muted: #475569;
      --pg-hover: rgba(15, 23, 42, 0.06);
    }

    .ide-shell {
      display: flex;
      flex-direction: column;
      height: calc(100vh - 64px);
      min-height: 620px;
      padding: 10px 14px;
      gap: 10px;
    }
    .ide-shell.resizing { user-select: none; }
    .ide-shell.resizing iframe { pointer-events: none; }

    .ide-toolbar {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      align-items: center;
      gap: 10px;
      padding: 10px 14px;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--pg-panel);
    }
    .ide-title, .ide-actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }
    .status-badge, .cm-badge {
      font-size: 0.74rem;
      padding: 3px 9px;
      border-radius: 999px;
      border: 1px solid var(--border);
      background: var(--pg-soft);
      color: var(--pg-muted);
    }
    .status-badge.ready {
      border-color: rgba(34, 197, 94, 0.4);
      color: #22c55e;
      background: rgba(34, 197, 94, 0.12);
    }
    .cm-badge {
      border-color: rgba(96, 165, 250, 0.35);
      color: #60a5fa;
    }
    .timing { font-size: 0.78rem; font-weight: 600; color: var(--accent); }

    .btn-ghost, .btn-run, .btn-mini {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--pg-soft);
      color: var(--pg-text);
      padding: 6px 12px;
      font-size: 0.82rem;
      cursor: pointer;
    }
    .btn-mini { padding: 3px 8px; font-size: 0.74rem; }
    .btn-run {
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      color: #111;
      font-weight: 700;
      border: none;
    }
    .btn-ghost:disabled, .btn-run:disabled { opacity: 0.5; cursor: not-allowed; }
    .ico { width: 14px; height: 14px; flex-shrink: 0; }
    .ico-sm { width: 13px; height: 13px; flex-shrink: 0; }

    .sb-warn {
      padding: 10px 14px;
      border-radius: 10px;
      border: 1px solid rgba(245, 158, 11, 0.45);
      background: rgba(245, 158, 11, 0.12);
      font-size: 0.84rem;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .ide-body {
      flex: 1;
      min-height: 0;
      display: grid;
      grid-template-columns: 230px 6px minmax(260px, 1fr) 6px minmax(260px, 1fr);
      gap: 4px;
    }
    .col-splitter { width: 6px; cursor: col-resize; border-radius: 4px; position: relative; }
    .col-splitter::after {
      content: ''; position: absolute; inset: 20% 2px; border-radius: 2px;
      background: var(--border); opacity: 0.45;
    }
    .col-splitter:hover::after { opacity: 1; background: var(--accent); }
    .row-splitter { height: 6px; cursor: row-resize; flex-shrink: 0; position: relative; }
    .row-splitter::after {
      content: ''; position: absolute; left: 42%; right: 42%; top: 2px; height: 2px;
      border-radius: 2px; background: var(--border); opacity: 0.65;
    }
    .row-splitter:hover::after { opacity: 1; background: var(--accent); }

    .explorer, .editor-pane, .output-pane {
      display: flex;
      flex-direction: column;
      min-height: 0;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--pg-panel);
      overflow: hidden;
    }
    .explorer-head {
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding: 8px 10px;
      font-size: 0.72rem;
      font-weight: 700;
      letter-spacing: 0.06em;
      color: var(--pg-muted);
      background: var(--pg-soft);
      border-bottom: 1px solid var(--border);
    }
    .icon-btn {
      width: 24px; height: 24px; display: inline-flex; align-items: center; justify-content: center;
      border-radius: 6px; border: 1px solid var(--border); background: transparent;
      color: var(--pg-text); cursor: pointer;
    }
    .new-file-box {
      display: flex; gap: 4px; padding: 6px 8px;
      border-bottom: 1px solid var(--border); background: var(--pg-subbar);
    }
    .new-file-box input {
      flex: 1; min-width: 0; font-size: 0.78rem; padding: 4px 6px; border-radius: 6px;
      border: 1px solid var(--border); background: var(--pg-code-bg); color: var(--pg-text);
    }
    .new-file-box button {
      border-radius: 6px; border: none; padding: 4px 8px;
      background: var(--accent); color: #111; font-size: 0.74rem; font-weight: 700; cursor: pointer;
    }
    .tree-list { flex: 1; overflow-y: auto; padding: 6px 0; }
    .tree-file {
      display: flex; align-items: center; gap: 7px; padding: 6px 12px;
      font-size: 0.81rem; color: var(--pg-text); cursor: pointer; user-select: none;
    }
    .tree-file:hover { background: var(--pg-hover); }
    .tree-file.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
    .file-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .file-badge {
      font-size: 0.62rem; font-weight: 800; padding: 1px 4px; border-radius: 4px;
      background: var(--pg-soft); color: var(--pg-muted); border: 1px solid var(--border);
      min-width: 24px; text-align: center;
    }
    .file-badge[data-ext='js'], .file-badge[data-ext='mjs'] { color: #eab308; border-color: rgba(234,179,8,.35); }
    .file-badge[data-ext='ts'] { color: #38bdf8; border-color: rgba(56,189,248,.35); }
    .file-badge[data-ext='html'] { color: #fb923c; border-color: rgba(251,146,60,.35); }
    .file-badge[data-ext='css'], .file-badge[data-ext='scss'] { color: #f472b6; border-color: rgba(244,114,182,.35); }
    .file-badge[data-ext='json'] { color: #a3e635; border-color: rgba(163,230,53,.35); }

    .tab-bar {
      display: flex; align-items: center; overflow-x: auto;
      border-bottom: 1px solid var(--border); background: var(--pg-soft);
    }
    .tab, .out-tab {
      display: inline-flex; align-items: center; gap: 6px; padding: 8px 12px;
      font-size: 0.8rem; color: var(--pg-muted); cursor: pointer; border: none;
      border-right: 1px solid var(--border); background: transparent; white-space: nowrap;
    }
    .tab.active, .out-tab.active {
      color: var(--pg-text); background: var(--pg-code-bg);
      box-shadow: inset 0 -2px 0 var(--accent);
    }
    .refresh-btn { margin-left: auto; margin-right: 8px; }
    .tab-close {
      border: none; background: transparent; color: var(--pg-muted); cursor: pointer;
      padding: 0 2px; font-size: 0.95rem;
    }
    .breadcrumb {
      padding: 4px 12px; font-size: 0.74rem; color: var(--pg-muted);
      background: var(--pg-subbar); border-bottom: 1px solid var(--border);
      font-family: ui-monospace, monospace;
    }
    .editor-host { position: relative; flex: 1; min-height: 0; background: var(--pg-code-bg); }
    .cm-container, .fallback-editor { width: 100%; height: 100%; }
    .fallback-editor {
      position: absolute; inset: 0; border: none; outline: none; resize: none; padding: 14px;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 13px; line-height: 1.55; background: var(--pg-code-bg); color: var(--pg-code-text);
    }

    .out-body { flex: 1; min-height: 0; display: flex; flex-direction: column; overflow: auto; }
    .preview-frame { flex: 1; width: 100%; height: 100%; border: none; background: #fff; }
    .sb-empty { padding: 24px; color: var(--pg-muted); font-size: 0.88rem; }

    .terminal-drawer {
      display: flex; flex-direction: column;
      border: 1px solid var(--border); border-radius: 12px;
      background: var(--pg-code-bg); overflow: hidden;
    }
    .terminal-drawer.collapsed { height: 34px !important; min-height: 34px !important; }
    .terminal-head {
      display: flex; justify-content: space-between; align-items: center;
      padding: 6px 12px; background: var(--pg-soft); border-bottom: 1px solid var(--border);
      font-size: 0.74rem; color: var(--pg-text); cursor: pointer; user-select: none;
    }
    .terminal-title { display: flex; align-items: center; gap: 8px; }
    .term-sub { color: var(--pg-muted); font-family: ui-monospace, monospace; font-size: 0.72rem; }
    .terminal-actions { display: flex; align-items: center; gap: 6px; }
    .term-filter.active { border-color: var(--accent); color: var(--accent); background: var(--accent-soft); }
    .term-filter.err.active { border-color: #ef4444; color: #ef4444; background: color-mix(in srgb, #ef4444 14%, transparent); }
    .terminal-body {
      flex: 1; overflow: auto; padding: 4px 0;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.76rem; line-height: 1.45; color: var(--pg-code-text);
    }
    .term-empty { padding: 10px 12px; color: var(--pg-muted); }
    .console-line { padding: 3px 12px; border-bottom: 1px solid rgba(128, 128, 128, 0.08); }
    .console-line[data-level='cmd'] { color: var(--accent); font-weight: 700; }
    .console-line[data-level='ok'] { color: #22c55e; font-weight: 600; }
    .console-line[data-level='warn'] { color: #f59e0b; }
    .console-line[data-level='error'] { color: #f87171; }
    .console-line[data-level='info'] { color: #60a5fa; }
    .c-time { color: var(--pg-muted); margin-right: 8px; }
    .c-text { white-space: pre-wrap; }
    .terminal-prompt {
      display: flex; align-items: center; gap: 8px; padding: 6px 12px;
      border-top: 1px solid var(--border); background: var(--pg-subbar);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.78rem;
    }
    .term-cwd { color: var(--accent); font-weight: 700; white-space: nowrap; }
    .term-input {
      flex: 1; min-width: 0; border: 0; outline: none; background: transparent;
      color: var(--pg-code-text); font-family: inherit; font-size: inherit;
    }

    .mobile-pane-bar { display: none; }
    @media (max-width: 1060px) {
      .ide-shell { height: auto; min-height: calc(100vh - 110px); width: 100%; max-width: 100vw; overflow-x: hidden; box-sizing: border-box; padding: 8px; gap: 8px; }
      .ide-toolbar, .ide-title, .ide-actions, .ide-body, .explorer, .editor-pane, .output-pane, .terminal-drawer { min-width: 0; max-width: 100%; }
      .ide-toolbar { flex-direction: column; align-items: stretch; gap: 8px; padding: 8px 10px; }
      .ide-actions { width: 100%; flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; }
      .ide-actions > * { flex-shrink: 0; white-space: nowrap; }
      .mobile-pane-bar { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
      .mobile-pane-bar button {
        padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border);
        background: var(--pg-panel); color: var(--pg-muted); font-size: 0.82rem; font-weight: 600; cursor: pointer;
      }
      .mobile-pane-bar button.active { border-color: var(--accent); color: var(--accent); background: var(--accent-soft); }
      .ide-body { grid-template-columns: 1fr !important; gap: 8px; }
      .col-splitter, .row-splitter { display: none; }
      .explorer:not(.mobile-active), .editor-pane:not(.mobile-active), .output-pane:not(.mobile-active) { display: none; }
      .explorer, .editor-pane, .output-pane { min-height: 420px; max-height: 66vh; }
      .terminal-head { flex-wrap: wrap; gap: 6px; }
    }
  `,
})
export class SandboxComponent implements OnInit, AfterViewInit, AfterViewChecked, OnDestroy {
  private readonly platformId = inject(PLATFORM_ID);
  private readonly sanitizer = inject(DomSanitizer);

  @ViewChild('ideBody') ideBodyRef?: ElementRef<HTMLDivElement>;
  @ViewChild('monacoHost') monacoHostRef?: ElementRef<HTMLDivElement>;
  @ViewChild('previewFrame') previewFrameRef?: ElementRef<HTMLIFrameElement>;
  @ViewChild('terminalBody') terminalBodyRef?: ElementRef<HTMLDivElement>;
  @ViewChild('termInput') termInputRef?: ElementRef<HTMLInputElement>;

  readonly crossOriginOk = signal(true);
  readonly bootReady = signal(false);
  readonly monacoReady = signal(false);
  readonly statusText = signal('Booting Dockrs...');
  readonly syncNotice = signal('');
  readonly files = signal<Record<string, string>>({ ...DEFAULT_SANDBOX_FILES });
  readonly filePaths = computed(() => Object.keys(this.files()).sort());
  readonly openTabs = signal<string[]>(['/server.js', '/public/index.html', '/package.json']);
  readonly activePath = signal('/server.js');
  readonly activeContent = computed(() => this.files()[this.activePath()] ?? '');

  readonly creatingFile = signal(false);
  readonly newFileDraft = signal('/routes/api.js');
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
  readonly mobilePane = signal<'files' | 'code' | 'preview'>('code');
  readonly serverPort = signal<number | null>(null);
  readonly serverUrl = signal<string | null>(null);
  readonly safePreviewUrl = computed<SafeResourceUrl | null>(() => {
    const u = this.serverUrl();
    return u ? this.sanitizer.bypassSecurityTrustResourceUrl(u) : null;
  });

  readonly explorerWidth = signal(225);
  readonly editorRatio = signal(52);
  readonly terminalHeight = signal(180);
  readonly resizingPane = signal<'explorer' | 'editor' | 'terminal' | null>(null);
  readonly ideGridColumns = computed(
    () =>
      `${this.explorerWidth()}px 6px minmax(260px, ${this.editorRatio()}fr) 6px minmax(260px, ${100 - this.editorRatio()}fr)`,
  );

  private container: any = null;
  private activeServerProc: any = null;
  private monacoApi: any = null;
  private monacoEditor: any = null;
  private monacoModels = new Map<string, any>();
  private isApplyingDoc = false;
  private themeObserver: MutationObserver | null = null;
  private cmdHistory: string[] = [];
  private histIdx = -1;

  @HostListener('window:keydown', ['$event'])
  onWindowKeydown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 's') {
      ev.preventDefault();
      void this.saveActiveFile();
    }
  }

  async ngOnInit() {
    if (!isPlatformBrowser(this.platformId)) return;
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
      const sdkUrl = (globalThis.location?.origin ?? '') + '/vendor/dockrs/sdk.js';
      const mod = await import(/* @vite-ignore */ sdkUrl);
      const container = await mod.DockrsContainer.boot({
        workdirName: 'ngrs-sandbox',
        serviceWorkerUrl: '/dockrs-sw.js',
      });
      this.container = container;
      await container.mount(toDockrsTree(this.files()));
      container.on('server-ready', (port: number, url: string) => {
        this.serverPort.set(port);
        this.serverUrl.set(url);
        this.appendLog('ok', `➜  Virtual Localhost ready: ${url} (port ${port})`);
      });
      this.bootReady.set(true);
      this.statusText.set('Dockrs Ready');
      this.appendLog('info', 'Dockrs Rust/WASM Micro-Kernel + Service Worker booted.');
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
    this.monacoApi = monaco;
    monaco.editor.defineTheme('ngrs-dark', {
      base: 'vs-dark',
      inherit: true,
      rules: [],
      colors: { 'editor.background': '#0c0e14', 'editorCursor.foreground': '#ff7a18' },
    });
    monaco.editor.defineTheme('ngrs-light', {
      base: 'vs',
      inherit: true,
      rules: [],
      colors: { 'editor.background': '#ffffff', 'editorCursor.foreground': '#ea580c' },
    });
    this.mountMonaco(this.monacoHostRef?.nativeElement ?? hostEl);
    this.monacoReady.set(true);
    this.monacoEditor?.layout();
    this.themeObserver = new MutationObserver(() => {
      const next = document.documentElement.getAttribute('data-theme') === 'light' ? 'ngrs-light' : 'ngrs-dark';
      this.monacoApi?.editor?.setTheme(next);
    });
    this.themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  }

  private mountMonaco(hostEl: HTMLDivElement) {
    if (!this.monacoApi || !hostEl.isConnected) return;
    this.monacoEditor?.dispose?.();
    const isLight = document.documentElement.getAttribute('data-theme') === 'light';
    this.monacoEditor = this.monacoApi.editor.create(hostEl, {
      model: this.getOrCreateModel(this.activePath()),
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
    this.monacoEditor.onDidChangeModelContent(() => {
      if (this.isApplyingDoc) return;
      const val = this.monacoEditor.getModel()?.getValue() ?? '';
      this.onEditActive(val);
    });
    if (this.monacoApi?.KeyMod && this.monacoApi?.KeyCode) {
      this.monacoEditor.addCommand(
        this.monacoApi.KeyMod.CtrlCmd | this.monacoApi.KeyCode.KeyS,
        () => void this.saveActiveFile(),
      );
    }
  }

  private langFor(path: string): string {
    if (path.endsWith('.html')) return 'html';
    if (path.endsWith('.css')) return 'css';
    if (path.endsWith('.scss')) return 'scss';
    if (path.endsWith('.json')) return 'json';
    if (path.endsWith('.ts')) return 'typescript';
    return 'javascript';
  }

  private getOrCreateModel(path: string) {
    if (!this.monacoApi) return null;
    const content = this.files()[path] ?? '';
    const lang = this.langFor(path);
    const existing = this.monacoModels.get(path);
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
    const uri = this.monacoApi.Uri.parse(`file:///sandbox${path}`);
    const model = this.monacoApi.editor.getModel(uri) || this.monacoApi.editor.createModel(content, lang, uri);
    this.monacoModels.set(path, model);
    return model;
  }

  openFile(path: string) {
    if (!(path in this.files())) return;
    if (!this.openTabs().includes(path)) this.openTabs.update((t) => [...t, path]);
    this.activePath.set(path);
    const model = this.getOrCreateModel(path);
    if (this.monacoEditor && model) this.monacoEditor.setModel(model);
    if (isPlatformBrowser(this.platformId) && window.innerWidth <= 1060) this.setMobileCodePane();
  }

  closeTab(path: string, ev: Event) {
    ev.stopPropagation();
    const rest = this.openTabs().filter((t) => t !== path);
    if (rest.length === 0) return;
    this.openTabs.set(rest);
    if (this.activePath() === path) this.openFile(rest[rest.length - 1]);
  }

  confirmNewFile() {
    let raw = this.newFileDraft().trim().replace(/\\/g, '/');
    if (!raw) return;
    if (!raw.startsWith('/')) raw = '/' + raw;
    this.files.update((m) => ({ ...m, [raw]: '' }));
    this.creatingFile.set(false);
    this.openFile(raw);
  }

  setMobileCodePane() {
    this.mobilePane.set('code');
    setTimeout(() => this.monacoEditor?.layout(), 0);
  }

  fileExt(p: string): string {
    return (p.split('.').pop() || '').toLowerCase();
  }

  fileBadge(p: string): string {
    const ext = this.fileExt(p);
    if (ext === 'html') return 'HTML';
    if (ext === 'json') return 'JSON';
    if (ext === 'css' || ext === 'scss') return ext.toUpperCase();
    if (ext === 'ts') return 'TS';
    return 'JS';
  }

  baseName(p: string): string {
    return p.split('/').pop() || p;
  }

  onEditActive(val: string) {
    const p = this.activePath();
    this.files.update((m) => ({ ...m, [p]: val }));
  }

  async saveActiveFile() {
    if (!this.container) return;
    const p = this.activePath().replace(/^\/+/, '');
    await this.container.fs.writeFile(p, this.activeContent());
    this.appendLog('info', `Synced ${this.activePath()} -> Dockrs VFS`);
    this.syncNotice.set('Synced VFS');
    setTimeout(() => this.syncNotice.set(''), 1800);
  }

  async startServer() {
    if (!this.container) return;
    await this.saveActiveFile();
    if (this.activeServerProc) {
      try {
        this.activeServerProc.kill();
      } catch {}
    }
    await this.runQuickCmd('node server.js', true);
  }

  reloadIframe() {
    const el = this.previewFrameRef?.nativeElement;
    if (el && this.serverUrl()) el.src = this.serverUrl()!;
  }

  focusTerminalInput() {
    this.termInputRef?.nativeElement?.focus();
  }

  onTermKeydown(ev: KeyboardEvent) {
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
    if (!this.container) return;
    this.appendLog('cmd', `$ ${raw}`);
    const parts = raw.split(/\s+/).filter(Boolean);
    const proc = await this.container.spawn(parts[0], parts.slice(1));
    if (keepBackground) this.activeServerProc = proc;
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
      if (target === 'explorer') this.explorerWidth.set(Math.round(Math.min(420, Math.max(160, startExp + m.clientX - startX))));
      else if (target === 'editor') this.editorRatio.set(Math.round(Math.min(75, Math.max(25, startRatio + ((m.clientX - startX) / trackW) * 100)) * 10) / 10);
      else this.terminalHeight.set(Math.round(Math.min(460, Math.max(90, startTerm - (m.clientY - startY)))));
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
    const time = new Date().toLocaleTimeString('en-GB', { hour12: false });
    this.termLogs.update((prev) => [...prev.slice(-200), { time, level, text }]);
    setTimeout(() => {
      const el = this.terminalBodyRef?.nativeElement;
      if (el) el.scrollTop = el.scrollHeight;
    }, 0);
  }

  ngOnDestroy() {
    this.themeObserver?.disconnect();
    for (const m of this.monacoModels.values()) m?.dispose?.();
    this.monacoModels.clear();
    this.monacoEditor?.dispose?.();
    try {
      this.activeServerProc?.kill();
    } catch {}
  }
}
