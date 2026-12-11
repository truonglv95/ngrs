import { Component, OnDestroy, OnInit, PLATFORM_ID, computed, inject, signal } from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { DomSanitizer, SafeResourceUrl } from '@angular/platform-browser';

interface DockrsTree {
  [name: string]: { file: { contents: string } } | { directory: DockrsTree };
}

const DEFAULT_SANDBOX_FILES: Record<string, string> = {
  '/package.json': JSON.stringify(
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
    res.end(JSON.stringify({
      runtime: 'Dockrs Rust/WASM Micro-Kernel',
      node: process.version,
      pid: process.pid,
      uptimeMs: Math.round(performance.now()),
    }, null, 2));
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
    body { margin: 0; font-family: system-ui, sans-serif; background: #0c0e14; color: #e2e8f0; padding: 24px; }
    .card { max-width: 560px; margin: 0 auto; padding: 20px; border-radius: 14px; border: 1px solid #262c3d; background: #141824; }
    h1 { margin: 0 0 8px; font-size: 1.3rem; color: #ff7a18; }
    button { padding: 8px 14px; border-radius: 8px; border: none; background: #ff7a18; color: #111; font-weight: 700; cursor: pointer; }
    pre { margin-top: 12px; padding: 12px; border-radius: 8px; background: #0c0e14; overflow: auto; font-size: 0.85rem; }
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
    <div class="sb-shell">
      <header class="sb-header">
        <div class="sb-title">
          <strong>Dockrs Container</strong>
          <span class="sb-badge" [class.ok]="bootReady()">{{ statusText() }}</span>
          @if (serverUrl()) {
            <span class="sb-badge ok">Port {{ serverPort() }} ready</span>
          }
        </div>
        <div class="sb-actions">
          <button type="button" class="btn-ghost" (click)="runQuickCmd('npm install')" [disabled]="!bootReady()">
            npm install
          </button>
          <button type="button" class="btn-run" (click)="startServer()" [disabled]="!bootReady()">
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

      <div class="sb-grid">
        <aside class="sb-pane">
          <div class="sb-pane-head">CONTAINER FILES</div>
          <div class="sb-file-list">
            @for (p of filePaths(); track p) {
              <button
                type="button"
                class="sb-file-btn"
                [class.active]="activePath() === p"
                (click)="activePath.set(p)"
              >
                {{ p }}
              </button>
            }
          </div>
        </aside>

        <section class="sb-pane">
          <div class="sb-pane-head">
            <span>{{ activePath() }}</span>
            <button type="button" class="btn-mini" (click)="saveActiveFile()" [disabled]="!bootReady()">
              Sync to VFS
            </button>
          </div>
          <textarea
            class="sb-editor"
            spellcheck="false"
            [value]="activeContent()"
            (input)="onEditActive($any($event.target).value)"
          ></textarea>
        </section>

        <section class="sb-pane">
          <div class="sb-pane-head">VIRTUAL LOCALHOST PREVIEW</div>
          @if (safePreviewUrl()) {
            <iframe class="sb-iframe" [src]="safePreviewUrl()"></iframe>
          } @else {
            <div class="sb-empty">
              Start a server (e.g. <code>node server.js</code>) to preview virtual localhost via Service Worker.
            </div>
          }
        </section>
      </div>

      <section class="sb-term">
        <div class="sb-pane-head">
          <span>DOCKRS SHELL (Rust Kernel + Node Worker)</span>
          <button type="button" class="btn-mini" (click)="termLogs.set([])">Clear</button>
        </div>
        <div class="sb-term-body">
          @for (line of termLogs(); track $index) {
            <div class="sb-term-line">{{ line }}</div>
          }
        </div>
        <div class="sb-term-prompt">
          <span>$</span>
          <input
            type="text"
            [value]="cmdInput()"
            (input)="cmdInput.set($any($event.target).value)"
            (keyup.enter)="submitCommand()"
            placeholder="ls, cat package.json, npm install dayjs, node server.js..."
          />
        </div>
      </section>
    </div>
  `,
  styles: `
    .sb-shell {
      display: flex;
      flex-direction: column;
      gap: 10px;
      padding: 12px 16px;
      height: calc(100vh - 64px);
      min-height: 620px;
    }
    .sb-header {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 10px 14px;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--bg-card);
    }
    .sb-title, .sb-actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }
    .sb-badge {
      font-size: 0.74rem;
      padding: 3px 9px;
      border-radius: 999px;
      border: 1px solid var(--border);
      color: var(--text-muted);
    }
    .sb-badge.ok {
      border-color: rgba(34, 197, 94, 0.45);
      color: #22c55e;
      background: rgba(34, 197, 94, 0.12);
    }
    .sb-warn {
      padding: 10px 14px;
      border-radius: 10px;
      border: 1px solid rgba(245, 158, 11, 0.45);
      background: rgba(245, 158, 11, 0.12);
      font-size: 0.85rem;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }
    .sb-grid {
      flex: 1;
      min-height: 0;
      display: grid;
      grid-template-columns: 220px minmax(0, 1fr) minmax(0, 1fr);
      gap: 10px;
    }
    @media (max-width: 960px) {
      .sb-shell { height: auto; padding: 8px; }
      .sb-grid { grid-template-columns: 1fr; }
      .sb-pane { min-height: 300px; }
    }
    .sb-pane {
      display: flex;
      flex-direction: column;
      min-height: 0;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--bg-card);
      overflow: hidden;
    }
    .sb-pane-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 8px 12px;
      background: var(--bg-soft);
      border-bottom: 1px solid var(--border);
      font-size: 0.75rem;
      font-weight: 700;
      color: var(--text-muted);
    }
    .sb-file-list {
      padding: 6px;
      display: flex;
      flex-direction: column;
      gap: 4px;
      overflow: auto;
    }
    .sb-file-btn {
      text-align: left;
      padding: 6px 10px;
      border-radius: 8px;
      border: none;
      background: transparent;
      color: var(--text);
      font-family: ui-monospace, monospace;
      font-size: 0.8rem;
      cursor: pointer;
    }
    .sb-file-btn.active {
      background: var(--accent-soft);
      color: var(--accent);
      font-weight: 700;
    }
    .sb-editor {
      flex: 1;
      width: 100%;
      border: 0;
      outline: none;
      resize: none;
      padding: 12px;
      background: var(--bg);
      color: var(--text);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 13px;
      line-height: 1.5;
    }
    .sb-iframe {
      flex: 1;
      width: 100%;
      border: 0;
      background: #fff;
    }
    .sb-empty {
      padding: 24px;
      color: var(--text-muted);
      font-size: 0.88rem;
    }
    .sb-term {
      height: 190px;
      display: flex;
      flex-direction: column;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--bg-card);
      overflow: hidden;
    }
    .sb-term-body {
      flex: 1;
      overflow: auto;
      padding: 8px 12px;
      font-family: ui-monospace, monospace;
      font-size: 0.78rem;
      line-height: 1.45;
      white-space: pre-wrap;
    }
    .sb-term-prompt {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 6px 12px;
      border-top: 1px solid var(--border);
      background: var(--bg-soft);
      font-family: ui-monospace, monospace;
      font-size: 0.8rem;
    }
    .sb-term-prompt span { color: var(--accent); font-weight: 700; }
    .sb-term-prompt input {
      flex: 1;
      border: 0;
      outline: none;
      background: transparent;
      color: var(--text);
      font-family: inherit;
      font-size: inherit;
    }
    .btn-ghost, .btn-run, .btn-mini {
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text);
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
  `,
})
export class SandboxComponent implements OnInit, OnDestroy {
  private readonly platformId = inject(PLATFORM_ID);
  private readonly sanitizer = inject(DomSanitizer);

  readonly crossOriginOk = signal(true);
  readonly bootReady = signal(false);
  readonly statusText = signal('Booting Dockrs...');
  readonly files = signal<Record<string, string>>({ ...DEFAULT_SANDBOX_FILES });
  readonly filePaths = computed(() => Object.keys(this.files()).sort());
  readonly activePath = signal('/server.js');
  readonly activeContent = computed(() => this.files()[this.activePath()] ?? '');
  readonly termLogs = signal<string[]>([]);
  readonly cmdInput = signal('');
  readonly serverPort = signal<number | null>(null);
  readonly serverUrl = signal<string | null>(null);
  readonly safePreviewUrl = computed<SafeResourceUrl | null>(() => {
    const u = this.serverUrl();
    return u ? this.sanitizer.bypassSecurityTrustResourceUrl(u) : null;
  });

  private container: any = null;
  private activeServerProc: any = null;

  async ngOnInit() {
    if (!isPlatformBrowser(this.platformId)) return;

    const isolated = Boolean((globalThis as any).crossOriginIsolated) && typeof SharedArrayBuffer !== 'undefined';
    this.crossOriginOk.set(isolated);
    if (!isolated) {
      this.statusText.set('Needs COOP/COEP');
      this.appendLog('[dockrs] SharedArrayBuffer unavailable (crossOriginIsolated=false). Deploy on Cloudflare Pages (/sandbox) or serve with COOP/COEP.');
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
        this.appendLog(`[dockrs] Server ready on port ${port} -> ${url}`);
      });
      this.bootReady.set(true);
      this.statusText.set('Dockrs Ready');
      this.appendLog('[dockrs] Booted Rust/WASM Micro-Kernel + Service Worker.');
    } catch (err: any) {
      this.statusText.set('Boot Error');
      this.appendLog(`[dockrs] Boot failed: ${err?.message || String(err)}`);
    }
  }

  onEditActive(val: string) {
    const p = this.activePath();
    this.files.update((m) => ({ ...m, [p]: val }));
  }

  async saveActiveFile() {
    if (!this.container) return;
    const p = this.activePath().replace(/^\/+/, '');
    await this.container.fs.writeFile(p, this.activeContent());
    this.appendLog(`[vfs] synced ${this.activePath()}`);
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

  async submitCommand() {
    const raw = this.cmdInput().trim();
    this.cmdInput.set('');
    if (!raw || !this.container) return;
    await this.runQuickCmd(raw);
  }

  async runQuickCmd(raw: string, keepBackground = false) {
    if (!this.container) return;
    this.appendLog(`$ ${raw}`);
    const parts = raw.split(/\s+/).filter(Boolean);
    const cmd = parts[0];
    const args = parts.slice(1);
    const proc = await this.container.spawn(cmd, args);
    if (keepBackground) {
      this.activeServerProc = proc;
    }
    const reader = proc.output.getReader();
    const pump = (async () => {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        if (value) this.appendLog(value.replace(/\n$/, ''));
      }
    })();
    if (!keepBackground) {
      const code = await proc.exit;
      await pump;
      if (code !== 0) this.appendLog(`[exit ${code}]`);
    }
  }

  private appendLog(text: string) {
    this.termLogs.update((prev) => [...prev.slice(-200), text]);
  }

  ngOnDestroy() {
    try {
      this.activeServerProc?.kill();
    } catch {}
  }
}
