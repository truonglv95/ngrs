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
  level: 'cmd' | 'ok' | 'info' | 'log' | 'warn' | 'error';
  text: string;
}

const DEFAULT_ANGULAR_SANDBOX_FILES: Record<string, string> = {
  '/package.json':
    JSON.stringify(
      {
        name: 'ngrs-angular-container',
        version: '1.0.0',
        scripts: {
          start: 'ngrs serve',
          build: 'ngrs build',
        },
        dependencies: {
          '@angular/core': '^21.2.0',
          '@angular/common': '^21.2.0',
          '@angular/platform-browser': '^21.2.0',
        },
      },
      null,
      2,
    ) + '\n',
  '/tsconfig.json':
    JSON.stringify(
      {
        compilerOptions: {
          target: 'ES2022',
          module: 'ESNext',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
        },
      },
      null,
      2,
    ) + '\n',
  '/src/index.html': `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Angular 21 in Dockrs + ngrs</title>
</head>
<body>
  <app-root>Bootstrapping Angular 21...</app-root>
</body>
</html>
`,
  '/src/styles.scss': `$accent: #ff7a18;
body {
  margin: 0;
  font-family: system-ui, -apple-system, sans-serif;
  background: #0c0e14;
  color: #e2e8f0;
  padding: 24px;
}
.card {
  max-width: 560px;
  margin: 0 auto;
  padding: 22px;
  border-radius: 14px;
  border: 1px solid #262c3d;
  background: #141824;
}
h1 { margin: 0 0 8px; color: $accent; font-size: 1.35rem; }
`,
  '/src/main.ts': `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';

bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection()],
}).catch((err) => console.error(err));
`,
  '/src/app/app.component.ts': `import { Component, signal } from '@angular/core';

@Component({
  selector: 'app-root',
  standalone: true,
  templateUrl: './app.component.html',
})
export class AppComponent {
  readonly count = signal(1);
  readonly apiInfo = signal('');

  inc() {
    this.count.update((n) => n + 1);
  }

  async pingNode() {
    const res = await fetch('/api/health');
    this.apiInfo.set(await res.text());
  }
}
`,
  '/src/app/app.component.html': `<main class="card">
  <h1>Angular 21 + Dockrs + ngrs</h1>
  <p>Compiled by <code>ngrs_wasm</code>, served by <code>node:http</code> in Dockrs Container.</p>
  <div style="display:flex;gap:10px;margin:14px 0">
    <button (click)="inc()" style="padding:8px 14px;border-radius:8px;border:none;background:#ff7a18;color:#111;font-weight:700;cursor:pointer">
      Count: {{ count() }}
    </button>
    <button (click)="pingNode()" style="padding:8px 14px;border-radius:8px;border:1px solid #334155;background:#1e293b;color:#e2e8f0;cursor:pointer">
      Ping Node /api/health
    </button>
  </div>
  @if (apiInfo()) {
    <pre style="padding:10px;border-radius:8px;background:#0c0e14;border:1px solid #22283a;font-size:0.82rem;overflow:auto">{{ apiInfo() }}</pre>
  }
</main>
`,
  '/server.js': `const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
};

const distDir = path.join(__dirname, 'dist');

const server = http.createServer((req, res) => {
  const urlPath = (req.url || '/').split('?')[0];
  if (urlPath === '/api/health') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ ok: true, runtime: 'Dockrs + ngrs', node: process.version, pid: process.pid }, null, 2));
    return;
  }

  const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\\/+/, '');
  const target = path.join(distDir, rel);
  if (fs.existsSync(target) && fs.statSync(target).isFile()) {
    const ext = path.extname(target);
    res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
    res.end(fs.readFileSync(target));
    return;
  }

  const fallback = path.join(distDir, 'index.html');
  if (fs.existsSync(fallback)) {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    res.end(fs.readFileSync(fallback));
    return;
  }
  res.writeHead(404);
  res.end('Run "ngrs build" first');
});

server.listen(3000, () => {
  console.log('Dockrs HTTP server serving /dist on port 3000');
});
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
          <button type="button" class="btn-ghost" (click)="runQuickCmd('ngrs build')" [disabled]="!bootReady() || !wasmReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="m18 16 4-4-4-4M6 8l-4 4 4 4M14.5 4l-5 16"/></svg>
            ngrs build
          </button>
          <button type="button" class="btn-ghost" (click)="saveActiveFile()" [disabled]="!bootReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/></svg>
            Sync VFS
          </button>
          <button type="button" class="btn-run" (click)="runQuickCmd('ngrs serve')" [disabled]="!bootReady() || !wasmReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>
            ngrs serve
          </button>
        </div>
      </header>

      @if (!crossOriginOk()) {
        <div class="sb-warn">
          <strong>Cross-Origin Isolation (COOP/COEP) required for SharedArrayBuffer.</strong>
          <span>
            This route requires <code>Cross-Origin-Opener-Policy: same-origin</code> and
            <code>Cross-Origin-Embedder-Policy: credentialless</code> (active automatically on
            <code>https://ngrs.dev/sandbox</code>).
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
            <span>EXPLORER</span>
            <div class="explorer-head-btns">
              <button type="button" class="icon-btn" title="Collapse/Expand all folders" (click)="toggleCollapseAll()">
                @if (collapsedDirs().size > 0) {
                  <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M8 12h8M12 8v8"/></svg>
                } @else {
                  <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M8 12h8"/></svg>
                }
              </button>
              <button type="button" class="icon-btn" title="New folder" (click)="creatingFolder.update(v => !v)">
                <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 10v6M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>
              </button>
              <button type="button" class="icon-btn" title="New file" (click)="creatingFile.update(v => !v)">
                <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><path d="M12 18v-6M9 15h6"/></svg>
              </button>
            </div>
          </div>
          @if (creatingFolder()) {
            <div class="new-file-box">
              <input
                type="text"
                [value]="newFolderDraft()"
                (input)="newFolderDraft.set($any($event.target).value)"
                (keyup.enter)="confirmNewFolder()"
                (keyup.escape)="creatingFolder.set(false)"
                placeholder="/src/shared"
              />
              <button type="button" (click)="confirmNewFolder()">Dir</button>
            </div>
          }
          @if (creatingFile()) {
            <div class="new-file-box">
              <input
                type="text"
                [value]="newFileDraft()"
                (input)="newFileDraft.set($any($event.target).value)"
                (keyup.enter)="confirmNewFile()"
                (keyup.escape)="creatingFile.set(false)"
                placeholder="/src/app/widget.ts"
              />
              <button type="button" (click)="confirmNewFile()">Add</button>
            </div>
          }
          <div class="tree-list">
            @for (node of treeNodes(); track node.path + ':' + node.isDir) {
              @if (node.isDir) {
                <div
                  class="tree-dir"
                  [style.padding-left.px]="10 + node.depth * 12"
                  (click)="toggleDir(node.path)"
                >
                  <span class="dir-chevron">{{ isDirCollapsed(node.path) ? '▸' : '▾' }}</span>
                  <span class="dir-name">{{ node.name }}</span>
                  <button
                    type="button"
                    class="dir-add"
                    title="New file in folder"
                    (click)="startNewFileInDir(node.path, $event)"
                  >+</button>
                </div>
              } @else if (renamingPath() === node.path) {
                <div class="new-file-box" [style.padding-left.px]="10 + node.depth * 12">
                  <input
                    type="text"
                    [value]="renameDraft()"
                    (input)="renameDraft.set($any($event.target).value)"
                    (keyup.enter)="confirmRename()"
                    (keyup.escape)="renamingPath.set(null)"
                  />
                  <button type="button" (click)="confirmRename()">OK</button>
                </div>
              } @else {
                <div
                  class="tree-file"
                  [class.active]="activePath() === node.path"
                  [style.padding-left.px]="12 + node.depth * 12"
                  (click)="openFile(node.path)"
                  (dblclick)="startRename(node.path, $event)"
                >
                  <span class="file-badge" [attr.data-ext]="fileExt(node.path)">{{ fileBadge(node.path) }}</span>
                  <span class="file-name">{{ node.name }}</span>
                  @if (node.path !== '/src/main.ts' && node.path !== '/package.json') {
                    <button type="button" class="file-act" title="Rename" (click)="startRename(node.path, $event)">✎</button>
                    <button type="button" class="file-del" title="Delete" (click)="deleteFile(node.path, $event)">×</button>
                  }
                </div>
              }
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
                Click <strong>ngrs serve</strong> (or run <code>ngrs serve</code> in Terminal) to build with <code>ngrs_wasm</code> and serve via Dockrs <code>node:http</code>.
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
            <span class="term-dots"><i></i><i></i><i></i></span>
            <strong>TERMINAL</strong>
            <span class="term-sub">zsh · dockrs + ngrs</span>
          </div>
          <div class="terminal-actions" (click)="$event.stopPropagation()">
            <button type="button" class="btn-mini term-filter" [class.active]="termFilter() === 'all'" (click)="termFilter.set('all')">
              All
            </button>
            <button type="button" class="btn-mini term-filter err" [class.active]="termFilter() === 'error'" (click)="termFilter.set('error')">
              Errors ({{ termErrCount() }})
            </button>
            <button type="button" class="btn-mini" (click)="termLogs.set([])">Clear</button>
          </div>
        </div>
        @if (terminalOpen()) {
          <div #terminalBody class="terminal-body" (click)="focusTerminalInput()">
            @if (filteredLogs().length === 0) {
              <div class="term-empty">Type <code>ngrs build</code>, <code>ngrs serve</code>, <code>ls</code>, or <code>node server.js</code>...</div>
            } @else {
              @for (c of filteredLogs(); track $index) {
                <div class="console-line" [attr.data-level]="c.level">{{ c.text }}</div>
              }
            }
            <div class="terminal-prompt">
              <span class="term-arrow">➜</span>
              <span class="term-cwd">ngrs-angular</span>
              <input
                #termInput
                type="text"
                class="term-input"
                spellcheck="false"
                autocomplete="off"
                [value]="cmdInput()"
                (input)="cmdInput.set($any($event.target).value)"
                (keydown)="onTermKeydown($event)"
                placeholder="ngrs build, ngrs serve, npm install dayjs, ls -la..."
              />
            </div>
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
      --pg-code-bg: #090b10;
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
      display: flex; flex-direction: column;
      height: calc(100vh - 64px); min-height: 620px; padding: 10px 14px; gap: 10px;
    }
    .ide-shell.resizing { user-select: none; }
    .ide-shell.resizing iframe { pointer-events: none; }

    .ide-toolbar {
      display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
      gap: 10px; padding: 10px 14px; border: 1px solid var(--border);
      border-radius: 12px; background: var(--pg-panel);
    }
    .ide-title, .ide-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
    .status-badge, .cm-badge {
      font-size: 0.74rem; padding: 3px 9px; border-radius: 999px;
      border: 1px solid var(--border); background: var(--pg-soft); color: var(--pg-muted);
    }
    .status-badge.ready { border-color: rgba(34, 197, 94, 0.4); color: #22c55e; background: rgba(34, 197, 94, 0.12); }
    .cm-badge { border-color: rgba(96, 165, 250, 0.35); color: #60a5fa; }
    .timing { font-size: 0.78rem; font-weight: 600; color: var(--accent); }

    .btn-ghost, .btn-run, .btn-mini {
      display: inline-flex; align-items: center; gap: 6px; border-radius: 8px;
      border: 1px solid var(--border); background: var(--pg-soft); color: var(--pg-text);
      padding: 6px 12px; font-size: 0.82rem; cursor: pointer;
    }
    .btn-mini { padding: 3px 8px; font-size: 0.74rem; }
    .btn-run {
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      color: #111; font-weight: 700; border: none;
    }
    .btn-ghost:disabled, .btn-run:disabled { opacity: 0.5; cursor: not-allowed; }
    .ico { width: 14px; height: 14px; flex-shrink: 0; }
    .ico-sm { width: 13px; height: 13px; flex-shrink: 0; }

    .sb-warn {
      padding: 10px 14px; border-radius: 10px;
      border: 1px solid rgba(245, 158, 11, 0.45); background: rgba(245, 158, 11, 0.12);
      font-size: 0.84rem; display: flex; flex-direction: column; gap: 4px;
    }

    .ide-body {
      flex: 1; min-height: 0; display: grid;
      grid-template-columns: 230px 6px minmax(260px, 1fr) 6px minmax(260px, 1fr); gap: 4px;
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
      display: flex; flex-direction: column; min-height: 0;
      border: 1px solid var(--border); border-radius: 12px;
      background: var(--pg-panel); overflow: hidden;
    }
    .explorer-head {
      display: flex; justify-content: space-between; align-items: center; padding: 8px 10px;
      font-size: 0.72rem; font-weight: 700; letter-spacing: 0.06em;
      color: var(--pg-muted); background: var(--pg-soft); border-bottom: 1px solid var(--border);
    }
    .explorer-head-btns { display: inline-flex; align-items: center; gap: 4px; }
    .icon-btn {
      width: 24px; height: 24px; display: inline-flex; align-items: center; justify-content: center;
      border-radius: 6px; border: 1px solid var(--border); background: transparent;
      color: var(--pg-text); cursor: pointer;
    }
    .icon-btn:hover { background: var(--pg-hover); color: var(--accent); }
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
    .tree-dir {
      display: flex; align-items: center; gap: 5px; padding: 4px 10px;
      font-size: 0.8rem; color: var(--pg-muted); cursor: pointer; user-select: none;
    }
    .tree-dir:hover { background: var(--pg-hover); color: var(--pg-text); }
    .dir-chevron { font-size: 0.7rem; width: 10px; text-align: center; }
    .dir-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
    .dir-add, .file-act, .file-del {
      border: none; background: transparent; color: var(--pg-muted);
      cursor: pointer; font-size: 0.9rem; line-height: 1; padding: 0 3px; opacity: 0;
    }
    .tree-dir:hover .dir-add, .tree-file:hover .file-act, .tree-file:hover .file-del { opacity: 1; }
    .dir-add:hover, .file-act:hover { color: var(--accent); }
    .file-del:hover { color: #f87171; }
    .tree-file {
      display: flex; align-items: center; gap: 7px; padding: 5px 10px;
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
      box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.03);
    }
    .terminal-drawer.collapsed { height: 34px !important; min-height: 34px !important; }
    .terminal-head {
      display: flex; justify-content: space-between; align-items: center;
      padding: 6px 12px; background: var(--pg-soft); border-bottom: 1px solid var(--border);
      font-size: 0.74rem; color: var(--pg-text); cursor: pointer; user-select: none;
    }
    .terminal-title { display: flex; align-items: center; gap: 9px; }
    .term-dots { display: inline-flex; align-items: center; gap: 5px; }
    .term-dots i { width: 9px; height: 9px; border-radius: 999px; display: inline-block; }
    .term-dots i:nth-child(1) { background: #ef4444; }
    .term-dots i:nth-child(2) { background: #f59e0b; }
    .term-dots i:nth-child(3) { background: #22c55e; }
    .term-sub { color: var(--pg-muted); font-family: ui-monospace, monospace; font-size: 0.72rem; }
    .terminal-actions { display: flex; align-items: center; gap: 6px; }
    .term-filter.active { border-color: var(--accent); color: var(--accent); background: var(--accent-soft); }
    .term-filter.err.active { border-color: #ef4444; color: #ef4444; background: color-mix(in srgb, #ef4444 14%, transparent); }
    .terminal-body {
      flex: 1; overflow: auto; padding: 8px 0;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.78rem; line-height: 1.5; color: var(--pg-code-text);
    }
    .term-empty { padding: 8px 14px; color: var(--pg-muted); }
    .console-line { padding: 1px 14px; white-space: pre-wrap; }
    .console-line[data-level='cmd'] { color: var(--pg-text); font-weight: 700; margin-top: 4px; }
    .console-line[data-level='ok'] { color: #22c55e; font-weight: 600; }
    .console-line[data-level='warn'] { color: #f59e0b; }
    .console-line[data-level='error'] { color: #f87171; }
    .console-line[data-level='info'] { color: #60a5fa; }
    .terminal-prompt {
      display: flex; align-items: center; gap: 7px; padding: 4px 14px 8px;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.79rem;
    }
    .term-arrow { color: #22c55e; font-weight: 800; }
    .term-cwd { color: #38bdf8; font-weight: 700; white-space: nowrap; }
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
  readonly wasmReady = signal(false);
  readonly monacoReady = signal(false);
  readonly statusText = signal('Booting Dockrs...');
  readonly syncNotice = signal('');
  readonly files = signal<Record<string, string>>({ ...DEFAULT_ANGULAR_SANDBOX_FILES });
  readonly filePaths = computed(() => Object.keys(this.files()).sort());
  readonly openTabs = signal<string[]>(['/src/app/app.component.ts', '/src/app/app.component.html', '/server.js']);
  readonly activePath = signal('/src/app/app.component.ts');
  readonly activeContent = computed(() => this.files()[this.activePath()] ?? '');

  readonly creatingFile = signal(false);
  readonly newFileDraft = signal('/src/app/widget.component.ts');
  readonly creatingFolder = signal(false);
  readonly newFolderDraft = signal('/src/shared');
  readonly folders = signal<string[]>(['/src/app', '/public']);
  readonly collapsedDirs = signal<Set<string>>(new Set());
  readonly renamingPath = signal<string | null>(null);
  readonly renameDraft = signal('');
  readonly treeNodes = computed<Array<{ path: string; name: string; depth: number; isDir: boolean }>>(() => {
    const collapsed = this.collapsedDirs();
    const dirSet = new Set<string>(this.folders());
    for (const p of Object.keys(this.files())) {
      const segs = p.split('/').filter(Boolean);
      let acc = '';
      for (let i = 0; i < segs.length - 1; i++) {
        acc += '/' + segs[i];
        dirSet.add(acc);
      }
    }
    const allDirs = [...dirSet].sort();
    const allFiles = Object.keys(this.files()).sort();
    const out: Array<{ path: string; name: string; depth: number; isDir: boolean }> = [];
    const visit = (parentDir: string, depth: number) => {
      const prefix = parentDir === '' ? '/' : `${parentDir}/`;
      const childDirs = allDirs.filter(
        (d) => d.startsWith(prefix) && !d.slice(prefix.length).includes('/'),
      );
      for (const d of childDirs) {
        out.push({ path: d, name: d.slice(prefix.length), depth, isDir: true });
        if (!collapsed.has(d)) visit(d, depth + 1);
      }
      const childFiles = allFiles.filter(
        (f) => f.startsWith(prefix) && !f.slice(prefix.length).includes('/'),
      );
      for (const f of childFiles) {
        out.push({ path: f, name: f.slice(prefix.length), depth, isDir: false });
      }
    };
    visit('', 0);
    return out;
  });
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

    // Load ngrs_wasm for `ngrs build` / `ngrs serve` inside the container
    try {
      const modUrl = (globalThis.location?.origin ?? '') + '/wasm/ngrs_wasm.js';
      const mod = await import(/* @vite-ignore */ modUrl);
      await mod.default('/wasm/ngrs_wasm_bg.wasm');
      this.wasmMod = mod;
      this.wasmReady.set(true);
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
      const sdkUrl = (globalThis.location?.origin ?? '') + '/vendor/dockrs/sdk.js';
      const mod = await import(/* @vite-ignore */ sdkUrl);
      const container = await mod.DockrsContainer.boot({
        workdirName: 'ngrs-angular',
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
      this.statusText.set('Dockrs + ngrs Ready');
      this.appendLog('info', 'Booted Dockrs Rust/WASM Micro-Kernel + ngrs_wasm compiler.');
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
      colors: { 'editor.background': '#090b10', 'editorCursor.foreground': '#ff7a18' },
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

  confirmNewFolder() {
    let raw = this.newFolderDraft().trim().replace(/\\/g, '/').replace(/\/+$/, '');
    if (!raw) return;
    if (!raw.startsWith('/')) raw = '/' + raw;
    if (!this.folders().includes(raw)) {
      this.folders.update((f) => [...f, raw]);
    }
    this.creatingFolder.set(false);
  }

  isDirCollapsed(dir: string): boolean {
    return this.collapsedDirs().has(dir);
  }

  toggleDir(dir: string) {
    this.collapsedDirs.update((prev) => {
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

  startRename(path: string, ev: Event) {
    ev.stopPropagation();
    this.renamingPath.set(path);
    this.renameDraft.set(path);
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

  deleteFile(path: string, ev: Event) {
    ev.stopPropagation();
    this.files.update((m) => {
      const copy = { ...m };
      delete copy[path];
      return copy;
    });
    this.openTabs.update((tabs) => tabs.filter((t) => t !== path));
    if (this.activePath() === path) {
      const next = this.openTabs()[0] || Object.keys(this.files())[0];
      if (next) this.openFile(next);
    }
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

  private async runNgrsBuildIntoDist(): Promise<boolean> {
    if (!this.wasmMod || !this.container) {
      this.appendLog('error', 'ngrs_wasm or Dockrs container is not ready yet.');
      return false;
    }
    const t0 = performance.now();
    await this.container.mount(toDockrsTree(this.files()));
    const raw = this.wasmMod.compile_workspace(
      JSON.stringify({ hmr: false, files: this.files() }),
    );
    const parsed = JSON.parse(raw);
    const diags: Array<{ category: string; message: string; file?: string; line?: number }> =
      parsed.diagnostics ?? [];
    for (const d of diags) {
      this.appendLog(
        d.category === 'warning' ? 'warn' : 'error',
        `${d.file || ''}${d.line ? ':' + d.line : ''} ${d.message}`,
      );
    }
    if (diags.some((d) => d.category !== 'warning')) return false;

    const emitted: Record<string, string> = parsed.emittedFiles ?? {};
    const styles: Record<string, string> = parsed.styles ?? {};
    const distFiles: Record<string, string> = {};
    for (const [jsPath, code] of Object.entries(emitted)) {
      const fixed = code.replace(
        /(from\s+|import\s*\(\s*)(['"])(\.[^'"]+)\2/g,
        (_m, pfx, q, rel) => `${pfx}${q}${rel.endsWith('.js') ? rel : rel + '.js'}${q}`,
      );
      distFiles[`/dist${jsPath}`] = fixed;
    }
    const cssText = Object.values(styles).join('\n');
    distFiles['/dist/styles.css'] = cssText;

    const origin = globalThis.location?.origin ?? '';
    const importMap = {
      imports: {
        '@angular/core': `${origin}/vendor/angular/core.mjs`,
        '@angular/common': `${origin}/vendor/angular/common.mjs`,
        '@angular/common/http': `${origin}/vendor/angular/common-http.mjs`,
        '@angular/router': `${origin}/vendor/angular/router.mjs`,
        '@angular/forms': `${origin}/vendor/angular/forms.mjs`,
        '@angular/platform-browser': `${origin}/vendor/angular/platform-browser.mjs`,
        rxjs: `${origin}/vendor/angular/rxjs.mjs`,
        'rxjs/operators': `${origin}/vendor/angular/rxjs-operators.mjs`,
        tslib: `${origin}/vendor/angular/tslib.mjs`,
      },
    };
    const userHtml = this.files()['/src/index.html'] || '<app-root></app-root>';
    const bodyMatch = userHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
    const bodyHtml = bodyMatch ? bodyMatch[1] : '<app-root></app-root>';
    distFiles['/dist/index.html'] = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>ngrs + Dockrs App</title>
  <link rel="stylesheet" href="./styles.css" />
  <script type="importmap">${JSON.stringify(importMap)}</script>
</head>
<body>
  ${bodyHtml}
  <script type="module" src="./src/main.js"></script>
</body>
</html>`;

    await this.container.mount(toDockrsTree(distFiles));
    const ms = Math.round((performance.now() - t0) * 10) / 10;
    this.appendLog(
      'ok',
      `✔ ngrs build complete in ${ms} ms (${Object.keys(emitted).length} JS chunks -> /dist)`,
    );
    return true;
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
    this.appendLog('cmd', `➜ ngrs-angular ${raw}`);
    if (raw === 'clear') {
      this.termLogs.set([]);
      return;
    }
    if (raw === 'ngrs build') {
      await this.runNgrsBuildIntoDist();
      return;
    }
    if (raw === 'ngrs serve' || raw === 'npm start') {
      const ok = await this.runNgrsBuildIntoDist();
      if (!ok) return;
      if (this.activeServerProc) {
        try {
          this.activeServerProc.kill();
        } catch {}
      }
      await this.spawnContainerProc('node', ['server.js'], true);
      this.reloadIframe();
      return;
    }
    const parts = raw.split(/\s+/).filter(Boolean);
    await this.spawnContainerProc(parts[0], parts.slice(1), keepBackground);
  }

  private async spawnContainerProc(cmd: string, args: string[], keepBackground = false) {
    const proc = await this.container.spawn(cmd, args);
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
    this.termLogs.update((prev) => [...prev.slice(-200), { level, text }]);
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
