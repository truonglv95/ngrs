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
        version: '0.0.0',
        scripts: {
          ng: 'ngrs',
          start: 'ngrs serve',
          build: 'ngrs build',
        },
        private: true,
        dependencies: {
          '@angular/common': '^21.2.0',
          '@angular/compiler': '^21.2.0',
          '@angular/core': '^21.2.0',
          '@angular/forms': '^21.2.0',
          '@angular/platform-browser': '^21.2.0',
          '@angular/router': '^21.2.0',
          rxjs: '~7.8.1',
          tslib: '^2.8.0',
        },
        devDependencies: {
          '@ngrs/build': '^0.3.31',
          typescript: '~5.8.0',
        },
      },
      null,
      2,
    ) + '\n',
  '/tsconfig.json':
    JSON.stringify(
      {
        compileOnSave: false,
        compilerOptions: {
          outDir: './dist/out-tsc',
          strict: true,
          noImplicitOverride: true,
          noPropertyAccessFromIndexSignature: true,
          noImplicitReturns: true,
          noFallthroughCasesInSwitch: true,
          skipLibCheck: true,
          isolatedModules: true,
          experimentalDecorators: true,
          importHelpers: true,
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
        },
        angularCompilerOptions: {
          enableI18nLegacyMessageIdFormat: false,
          strictInjectionParameters: true,
          strictInputAccessModifiers: true,
          strictTemplates: true,
        },
      },
      null,
      2,
    ) + '\n',
  '/angular.json':
    JSON.stringify(
      {
        $schema: './node_modules/@angular/cli/lib/config/schema.json',
        version: 1,
        newProjectRoot: 'projects',
        projects: {
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.json',
                  inlineStyleLanguage: 'scss',
                  assets: [{ glob: '**/*', input: 'public' }],
                  styles: ['src/styles.scss'],
                },
              },
              serve: {
                builder: '@ngrs/build:dev-server',
                defaultConfiguration: 'development',
                options: {
                  buildTarget: 'app:build',
                },
              },
            },
          },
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
:root {
  --app-bg: #0c0e14;
  --app-card: #141824;
  --app-border: #262c3d;
  --app-text: #e2e8f0;
}
:root[data-theme='light'] {
  --app-bg: #f8fafc;
  --app-card: #ffffff;
  --app-border: #cbd5e1;
  --app-text: #0f172a;
}
body {
  margin: 0;
  font-family: system-ui, -apple-system, sans-serif;
  background: var(--app-bg);
  color: var(--app-text);
  padding: 24px;
}
.card {
  max-width: 560px;
  margin: 0 auto;
  padding: 22px;
  border-radius: 14px;
  border: 1px solid var(--app-border);
  background: var(--app-card);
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

  inc() {
    this.count.update((n) => n + 1);
  }

  reset() {
    this.count.set(0);
  }
}
`,
  '/src/app/app.component.html': `<main class="card">
  <h1>Angular 21 + ngrs</h1>
  <p>Compiled by <code>ngrs_wasm</code> inside Dockrs Container.</p>
  <div style="display:flex;gap:10px;margin:14px 0">
    <button (click)="inc()" style="padding:8px 14px;border-radius:8px;border:none;background:#ff7a18;color:#111;font-weight:700;cursor:pointer">
      Count: {{ count() }}
    </button>
    <button (click)="reset()" style="padding:8px 14px;border-radius:8px;border:1px solid #334155;background:#1e293b;color:#e2e8f0;cursor:pointer">
      Reset
    </button>
  </div>
  @if (count() > 5) {
    <p style="color:#22c55e;font-weight:600">Great! Signals &amp; &#64;if control flow are live.</p>
  }
</main>
`,
};

const INTERNAL_STATIC_SERVER_JS = `const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
};

const distDir = path.join(process.cwd(), 'dist');

const server = http.createServer((req, res) => {
  const urlPath = (req.url || '/').split('?')[0];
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
  console.log('ngrs dev server listening on port 3000');
});
`;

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
          @if (cloudId()) {
            <span class="cm-badge">R2: {{ cloudId() }}</span>
          }
          @if (publishedUrl()) {
            <a class="cm-badge preview-link" [href]="publishedUrl()" target="_blank" rel="noopener" title="Open published standalone preview">
              p-{{ publishedId() || cloudId() }}.ngrs.dev ↗
            </a>
          }
          @if (cloudStatus()) {
            <span class="timing">{{ cloudStatus() }}</span>
          } @else if (syncNotice()) {
            <span class="timing">{{ syncNotice() }}</span>
          }
        </div>

        <div class="ide-actions">
          <button type="button" class="btn-ghost" (click)="saveToCloud()" [disabled]="savingCloud()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/></svg>
            {{ savingCloud() ? 'Saving...' : (cloudId() && canEditCloud() ? 'Update R2' : 'Save R2') }}
          </button>
          @if (cloudId()) {
            <button type="button" class="btn-ghost" (click)="forkInCloud()" [disabled]="savingCloud()">
              <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9v2c0 .6-.4 1-1 1H7c-.6 0-1-.4-1-1V9"/><path d="M12 12v3"/></svg>
              Fork
            </button>
          }
          <button type="button" class="btn-ghost" (click)="publishToPreview()" [disabled]="publishingPreview() || !wasmReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 2v13"/><polyline points="17 7 12 2 7 7"/><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/></svg>
            {{ publishingPreview() ? 'Publishing...' : 'Publish' }}
          </button>
          <button type="button" class="btn-ghost" (click)="shareWorkspace()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>
            {{ copiedShare() ? 'Copied URL!' : 'Share' }}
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
                  <svg class="dir-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
                    @if (isDirCollapsed(node.path)) {
                      <polyline points="9 18 15 12 9 6"/>
                    } @else {
                      <polyline points="6 9 12 15 18 9"/>
                    }
                  </svg>
                  <svg class="dir-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8">
                    @if (isDirCollapsed(node.path)) {
                      <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>
                    } @else {
                      <path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>
                    }
                  </svg>
                  <span class="dir-name">{{ node.name }}</span>
                  <button
                    type="button"
                    class="dir-add"
                    title="New file in folder"
                    (click)="startNewFileInDir(node.path, $event)"
                  >
                    <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 5v14M5 12h14"/></svg>
                  </button>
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
                  <span class="file-ico" [attr.data-ext]="fileExt(node.path)">
                    @switch (fileExt(node.path)) {
                      @case ('spec') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 3h6"/><path d="M10 3v6l-5 8a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-8V3"/><path d="M7.5 14h9"/></svg>
                      }
                      @case ('ts') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7 10h6M10 10v7"/><path d="M17.5 11.2c-.6-.4-1.3-.5-2-.2-.8.3-1.2 1-1 1.7.2.8 1 1.1 1.9 1.4.9.3 1.4.7 1.3 1.5-.1.9-.9 1.4-2 1.4-.8 0-1.5-.2-2-.6"/></svg>
                      }
                      @case ('mts') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7 10h6M10 10v7"/><path d="M17.5 11.2c-.6-.4-1.3-.5-2-.2-.8.3-1.2 1-1 1.7.2.8 1 1.1 1.9 1.4.9.3 1.4.7 1.3 1.5-.1.9-.9 1.4-2 1.4-.8 0-1.5-.2-2-.6"/></svg>
                      }
                      @case ('html') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
                      }
                      @case ('scss') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" x2="20" y1="9" y2="9"/><line x1="4" x2="20" y1="15" y2="15"/><line x1="10" x2="8" y1="3" y2="21"/><line x1="16" x2="14" y1="3" y2="21"/></svg>
                      }
                      @case ('css') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" x2="20" y1="9" y2="9"/><line x1="4" x2="20" y1="15" y2="15"/><line x1="10" x2="8" y1="3" y2="21"/><line x1="16" x2="14" y1="3" y2="21"/></svg>
                      }
                      @case ('json') {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"/><path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/></svg>
                      }
                      @default {
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9"><path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z"/><polyline points="14 2 14 8 20 8"/></svg>
                      }
                    }
                  </span>
                  <span class="file-name">{{ node.name }}</span>
                  @if (dirtyFiles().has(node.path)) {
                    <span class="dirty-dot" title="Unsaved changes (Cmd/Ctrl+S)"></span>
                  }
                  @if (!isReadOnlyTab(node.path) && node.path !== '/src/main.ts' && node.path !== '/package.json') {
                    <button type="button" class="file-act" title="Rename" (click)="startRename(node.path, $event)">
                      <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>
                    </button>
                    <button type="button" class="file-del" title="Delete" (click)="deleteFile(node.path, $event)">
                      <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6 6 18M6 6l12 12"/></svg>
                    </button>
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
                <span class="file-ico" [attr.data-ext]="fileExt(tab)">
                  @switch (fileExt(tab)) {
                    @case ('spec') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 3h6"/><path d="M10 3v6l-5 8a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-8V3"/><path d="M7.5 14h9"/></svg>
                    }
                    @case ('ts') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7 10h6M10 10v7"/><path d="M17.5 11.2c-.6-.4-1.3-.5-2-.2-.8.3-1.2 1-1 1.7.2.8 1 1.1 1.9 1.4.9.3 1.4.7 1.3 1.5-.1.9-.9 1.4-2 1.4-.8 0-1.5-.2-2-.6"/></svg>
                    }
                    @case ('mts') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7 10h6M10 10v7"/><path d="M17.5 11.2c-.6-.4-1.3-.5-2-.2-.8.3-1.2 1-1 1.7.2.8 1 1.1 1.9 1.4.9.3 1.4.7 1.3 1.5-.1.9-.9 1.4-2 1.4-.8 0-1.5-.2-2-.6"/></svg>
                    }
                    @case ('html') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
                    }
                    @case ('scss') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" x2="20" y1="9" y2="9"/><line x1="4" x2="20" y1="15" y2="15"/><line x1="10" x2="8" y1="3" y2="21"/><line x1="16" x2="14" y1="3" y2="21"/></svg>
                    }
                    @case ('css') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" x2="20" y1="9" y2="9"/><line x1="4" x2="20" y1="15" y2="15"/><line x1="10" x2="8" y1="3" y2="21"/><line x1="16" x2="14" y1="3" y2="21"/></svg>
                    }
                    @case ('json') {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"/><path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/></svg>
                    }
                    @default {
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9"><path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z"/><polyline points="14 2 14 8 20 8"/></svg>
                    }
                  }
                </span>
                <span>{{ baseName(tab) }}</span>
                @if (dirtyFiles().has(tab)) {
                  <span class="dirty-dot" title="Unsaved changes (Cmd/Ctrl+S)"></span>
                }
                @if (isReadOnlyTab(tab)) {
                  <span class="ro-pill" title="Read-only module">RO</span>
                }
                @if (openTabs().length > 1) {
                  <button type="button" class="tab-close" (click)="closeTab(tab, $event)">×</button>
                }
              </div>
            }
          </div>
          <div class="breadcrumb">
            {{ activePath() }}
            @if (isReadOnlyTab(activePath())) {
              <span class="ro-pill">read-only</span>
            }
          </div>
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
        tabindex="0"
        (keydown)="onTermKeydown($event)"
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
            <span class="term-sub">{{ serverRunning() ? 'ngrs serve (watching)' : 'zsh · dockrs + ngrs' }}</span>
          </div>
          <div class="terminal-actions" (click)="$event.stopPropagation()">
            @if (serverRunning()) {
              <button type="button" class="btn-mini term-stop" (click)="stopServer()">
                Stop (Ctrl+C)
              </button>
            }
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
              <div class="term-empty">Type <code>ngrs build</code>, <code>ngrs serve</code>, <code>npm run start</code>, or <code>ls</code>...</div>
            } @else {
              @for (c of filteredLogs(); track $index) {
                <div class="console-line" [attr.data-level]="c.level">{{ c.text }}</div>
              }
            }
            @if (serverRunning()) {
              <div class="terminal-running-hint">
                <span>Watch mode active — press <code>Ctrl+C</code> (or click Stop) to cancel</span>
              </div>
            } @else {
              <div class="terminal-prompt">
                <span class="term-arrow">➜</span>
                <span class="term-cwd">ngrs-angular</span>
                <span class="term-caret">&gt;</span>
                <input
                  #termInput
                  type="text"
                  class="term-input"
                  spellcheck="false"
                  autocomplete="off"
                  [value]="cmdInput()"
                  (input)="cmdInput.set($any($event.target).value)"
                  (keydown)="onTermKeydown($event)"
                  placeholder="ngrs build, ngrs serve, npm run start, ls -la..."
                />
              </div>
            }
          </div>
        }
      </section>

      @if (publishModalOpen() && publishedUrl()) {
        <div class="pub-modal-backdrop" (click)="publishModalOpen.set(false)">
          <div class="pub-modal" (click)="$event.stopPropagation()">
            <div class="pub-modal-head">
              <div class="pub-modal-title">
                <span class="pub-dot"></span>
                <strong>Published Standalone Preview</strong>
              </div>
              <button type="button" class="icon-btn" title="Close" (click)="publishModalOpen.set(false)">×</button>
            </div>
            <p class="pub-modal-desc">
              Pre-compiled Angular app deployed to R2. Runs directly on an isolated subdomain without loading WASM or Monaco Editor.
            </p>
            <div class="pub-url-bar">
              <input
                type="text"
                readonly
                [value]="publishedUrl()"
                (click)="$any($event.target).select()"
              />
              <button type="button" class="btn-ghost" (click)="copyPublishedUrl()">
                {{ copiedPublishUrl() ? 'Copied!' : 'Copy' }}
              </button>
              <a class="btn-run pub-open-btn" [href]="publishedUrl()" target="_blank" rel="noopener">
                Open ↗
              </a>
            </div>
          </div>
        </div>
      }
    </div>

    <section class="sb-docs" aria-label="Sandbox guide and architecture">
      <div class="sb-docs-head">
        <div>
          <span class="sb-eyebrow">Browser-Native Angular 21 + Rust/WASM</span>
          <h2>Dockrs Micro-Kernel &amp; ngrs AOT Sandbox</h2>
          <p>
            Full Angular 21 workspace running directly inside your browser via <strong>Dockrs</strong>
            (Rust/WASM kernel + SharedArrayBuffer + Service Worker virtual localhost) and
            <strong>ngrs_wasm</strong> (in-browser TypeScript, Ivy AOT, SCSS &amp; HMR compiler).
          </p>
        </div>
        <a class="btn-run sb-bench-link" href="/sandbox?id=rwb55uq5">
          Load 36-File Benchmark ↗
        </a>
      </div>

      <div class="sb-cards">
        <article class="sb-card">
          <h3>1. Pure-Rust Ivy AOT &amp; HMR</h3>
          <p>
            Compiles <code>.ts</code>, <code>.html</code>, and <code>.scss</code> files in milliseconds via
            <code>ngrs_wasm</code>. Pressing <code>Cmd/Ctrl + S</code> patches components live with
            <code>ɵɵreplaceMetadata</code> while preserving Signal state.
          </p>
        </article>
        <article class="sb-card">
          <h3>2. Real npm Packages (.tgz)</h3>
          <p>
            Run <code>npm install &lt;pkg&gt;</code> or <code>ng add @angular/material</code> in the terminal.
            Original npm tarballs are unpacked in Rust (<code>flate2 + tar</code>) into <code>/node_modules</code>
            with full <code>.d.ts</code> IntelliSense and Go to Definition.
          </p>
        </article>
        <article class="sb-card">
          <h3>3. Virtual Port &amp; Service Worker</h3>
          <p>
            <code>npm run start</code> / <code>ngrs serve</code> boots a virtual HTTP server on port
            <code>3000</code> served at <code>/__dockrs_preview__/3000/</code> with zero remote backend containers.
          </p>
        </article>
        <article class="sb-card">
          <h3>4. R2 Save &amp; Subdomain Publish</h3>
          <p>
            Save workspaces to Cloudflare R2 (<code>/sandbox?id=...</code>), fork any project, or click
            <strong>Publish</strong> to deploy a self-contained pre-compiled app to <code>p-&lt;id&gt;.ngrs.dev</code>.
          </p>
        </article>
      </div>

      <div class="sb-ref-grid">
        <div class="sb-ref-box">
          <h3>Terminal CLI Commands</h3>
          <ul>
            <li><code>npm run start</code> / <code>ngrs serve</code> — Build &amp; start live preview on port 3000</li>
            <li><code>ngrs build</code> — Compile workspace into <code>/dist</code> and print chunk sizes</li>
            <li><code>npm install &lt;pkg&gt;</code> — Unpack original npm package + <code>.d.ts</code> into <code>/node_modules</code></li>
            <li><code>ng add @angular/material</code> — Install Angular Material, CDK &amp; prebuilt theme</li>
            <li><code>Ctrl + C</code> / <code>Ctrl + L</code> — Stop dev server / clear terminal</li>
          </ul>
        </div>
        <div class="sb-ref-box">
          <h3>IDE &amp; Editor Shortcuts</h3>
          <ul>
            <li><code>Cmd/Ctrl + S</code> — Sync active file to Dockrs VFS &amp; trigger instant HMR</li>
            <li><code>Cmd/Ctrl + Click</code> or <code>F12</code> — Go to Definition into real <code>node_modules/*.d.ts</code></li>
            <li><code>Double-click</code> file — Rename file in virtual workspace</li>
            <li>Drag splitters — Resize Explorer, Editor, Preview, and Terminal panes</li>
            <li>Theme toggle (top bar) — Switches Docs, Monaco Editor, Terminal &amp; Preview together</li>
          </ul>
        </div>
      </div>
    </section>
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
    :host-context(:root[data-theme='light']) .status-badge.ready { color: #15803d; border-color: rgba(21, 128, 61, 0.35); background: rgba(34, 197, 94, 0.14); }
    :host-context(:root[data-theme='light']) .cm-badge { color: #1d4ed8; border-color: rgba(29, 78, 216, 0.3); }
    :host-context(:root[data-theme='light']) .cm-badge.preview-link { color: #15803d; border-color: rgba(21, 128, 61, 0.35); background: rgba(34, 197, 94, 0.12); }
    :host-context(:root[data-theme='light']) .console-line[data-level='ok'] { color: #15803d; }
    :host-context(:root[data-theme='light']) .console-line[data-level='info'] { color: #2563eb; }
    :host-context(:root[data-theme='light']) .console-line[data-level='warn'] { color: #b45309; }
    :host-context(:root[data-theme='light']) .console-line[data-level='error'] { color: #dc2626; }
    :host-context(:root[data-theme='light']) .term-arrow { color: #15803d; }
    :host-context(:root[data-theme='light']) .term-cwd { color: #0369a1; }
    :host-context(:root[data-theme='light']) .file-ico[data-ext='ts'],
    :host-context(:root[data-theme='light']) .file-ico[data-ext='mts'] { color: #0284c7; }
    :host-context(:root[data-theme='light']) .file-ico[data-ext='spec'] { color: #0d9488; }
    :host-context(:root[data-theme='light']) .file-ico[data-ext='json'] { color: #65a30d; }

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
    .dir-chevron { width: 12px; height: 12px; flex-shrink: 0; opacity: 0.85; }
    .dir-ico { width: 14px; height: 14px; flex-shrink: 0; color: #eab308; }
    .ico-xs { width: 12px; height: 12px; display: block; }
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
    .file-ico {
      display: inline-flex; align-items: center; justify-content: center;
      width: 14px; height: 14px; flex-shrink: 0; color: #94a3b8;
    }
    .file-ico svg { width: 14px; height: 14px; display: block; }
    .file-ico[data-ext='ts'], .file-ico[data-ext='mts'] { color: #38bdf8; }
    .file-ico[data-ext='spec'] { color: #2dd4bf; }
    .file-ico[data-ext='js'], .file-ico[data-ext='mjs'] { color: #eab308; }
    .file-ico[data-ext='html'] { color: #fb923c; }
    .file-ico[data-ext='scss'], .file-ico[data-ext='css'] { color: #f472b6; }
    .file-ico[data-ext='json'] { color: #a3e635; }
    .ro-pill {
      font-size: 0.62rem; font-weight: 700; padding: 1px 4px; border-radius: 4px;
      border: 1px solid var(--border); color: var(--pg-muted); text-transform: uppercase;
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
    .term-stop { border-color: rgba(239, 68, 68, 0.5); color: #f87171; background: rgba(239, 68, 68, 0.12); }
    .terminal-running-hint { padding: 6px 14px 8px; color: var(--pg-muted); font-size: 0.74rem; }
    .terminal-drawer:focus { outline: none; }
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
    .term-caret { color: var(--accent); font-weight: 800; }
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

    .dirty-dot {
      width: 7px; height: 7px; border-radius: 999px;
      background: #facc15;
      box-shadow: 0 0 0 2px color-mix(in srgb, #facc15 24%, transparent);
      flex-shrink: 0;
    }
    .cm-badge.preview-link {
      text-decoration: none;
      color: #4ade80;
      border-color: rgba(34, 197, 94, 0.35);
      background: rgba(34, 197, 94, 0.1);
    }
    .pub-modal-backdrop {
      position: fixed; inset: 0; z-index: 95;
      background: rgba(0, 0, 0, 0.56);
      display: grid; place-items: center; padding: 16px;
    }
    .pub-modal {
      width: min(560px, 94vw); padding: 18px 20px; border-radius: 14px;
      border: 1px solid var(--border); background: var(--pg-panel); color: var(--pg-text);
      box-shadow: var(--shadow, 0 20px 50px rgba(0, 0, 0, 0.4));
    }
    .pub-modal-head {
      display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 8px;
    }
    .pub-modal-title { display: inline-flex; align-items: center; gap: 8px; font-size: 1rem; }
    .pub-dot {
      width: 9px; height: 9px; border-radius: 999px;
      background: #22c55e; box-shadow: 0 0 0 3px color-mix(in srgb, #22c55e 22%, transparent);
    }
    .pub-modal-desc { margin: 0 0 14px; font-size: 0.85rem; line-height: 1.45; color: var(--pg-muted); }
    .pub-url-bar { display: flex; align-items: center; gap: 8px; }
    .pub-url-bar input {
      flex: 1; min-width: 0; padding: 8px 10px; border-radius: 8px;
      border: 1px solid var(--border); background: var(--pg-code-bg); color: var(--pg-text);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.84rem;
    }
    .pub-open-btn { text-decoration: none; white-space: nowrap; }

    .sb-docs {
      max-width: 1380px; margin: 16px auto 40px; padding: 24px 18px 0;
      color: var(--pg-text);
    }
    .sb-docs-head {
      display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-end; gap: 16px;
      margin-bottom: 18px; padding: 20px 22px; border-radius: 14px;
      border: 1px solid var(--border); background: var(--pg-panel);
    }
    .sb-eyebrow {
      display: inline-block; font-size: 0.72rem; font-weight: 700; text-transform: uppercase;
      letter-spacing: 0.08em; color: var(--accent); margin-bottom: 6px;
    }
    .sb-docs-head h2 { margin: 0 0 8px; font-size: 1.35rem; }
    .sb-docs-head p { margin: 0; max-width: 760px; color: var(--pg-muted); font-size: 0.92rem; line-height: 1.55; }
    .sb-bench-link { text-decoration: none; white-space: nowrap; }
    .sb-cards {
      display: grid; grid-template-columns: repeat(auto-fit, minmax(250px, 1fr)); gap: 12px; margin-bottom: 14px;
    }
    .sb-card, .sb-ref-box {
      padding: 16px 18px; border-radius: 12px; border: 1px solid var(--border); background: var(--pg-panel);
    }
    .sb-card h3, .sb-ref-box h3 { margin: 0 0 8px; font-size: 0.98rem; color: var(--pg-text); }
    .sb-card p { margin: 0; color: var(--pg-muted); font-size: 0.86rem; line-height: 1.5; }
    .sb-ref-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 12px; }
    .sb-ref-box ul { margin: 0; padding-left: 18px; color: var(--pg-muted); font-size: 0.85rem; line-height: 1.65; }
    .sb-docs code {
      padding: 1px 5px; border-radius: 5px; background: var(--pg-soft);
      border: 1px solid var(--border); color: var(--pg-text); font-size: 0.8em;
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
  readonly openTabs = signal<string[]>(['/src/app/app.component.ts', '/src/app/app.component.html', '/src/styles.scss']);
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
  readonly treeNodes = computed<Array<{ path: string; name: string; depth: number; isDir: boolean }>>(() => {
    const collapsed = this.collapsedDirs();
    const expandedNm = this.expandedNmDirs();
    const allSources = { ...this.nodeModulesFiles(), ...this.files() };
    const dirSet = new Set<string>(this.folders());
    for (const p of Object.keys(allSources)) {
      const segs = p.split('/').filter(Boolean);
      let acc = '';
      for (let i = 0; i < segs.length - 1; i++) {
        acc += '/' + segs[i];
        dirSet.add(acc);
      }
    }
    const allDirs = [...dirSet].sort();
    const allFiles = Object.keys(allSources).sort();
    const out: Array<{ path: string; name: string; depth: number; isDir: boolean }> = [];
    const visit = (parentDir: string, depth: number) => {
      const prefix = parentDir === '' ? '/' : `${parentDir}/`;
      const childDirs = allDirs.filter(
        (d) => d.startsWith(prefix) && !d.slice(prefix.length).includes('/'),
      );
      for (const d of childDirs) {
        out.push({ path: d, name: d.slice(prefix.length), depth, isDir: true });
        const isNm = d === '/node_modules' || d.startsWith('/node_modules/');
        const isOpen = isNm ? expandedNm.has(d) : !collapsed.has(d);
        if (isOpen) visit(d, depth + 1);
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
  private themeObserver: MutationObserver | null = null;
  private cmdHistory: string[] = [];
  private histIdx = -1;
  private vendorCache = new Map<string, string>();
  private linkedPkgCache = new Map<string, string>();
  private prevIndexHtml = '';
  private prevNonHmrJs = new Map<string, string>();
  private prevHmrUpdates = new Map<string, string>();
  private prevGlobalCss = '';
  private hmrSeq = 0;

  @HostListener('window:keydown', ['$event'])
  onWindowKeydown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 's') {
      ev.preventDefault();
      void this.saveActiveFile();
    }
  }

  async ngOnInit() {
    if (!isPlatformBrowser(this.platformId)) return;
    await this.restoreFromUrlOrStorage();

    // Load ngrs_wasm for `ngrs build` / `ngrs serve` inside the container
    try {
      const modUrl = (globalThis.location?.origin ?? '') + '/wasm/ngrs_wasm.js';
      const mod = await import(/* @vite-ignore */ modUrl);
      await mod.default('/wasm/ngrs_wasm_bg.wasm');
      this.wasmMod = mod;
      this.wasmReady.set(true);
      this.loadBuiltinAngularDts();
      this.syncMonacoLibs();
      void this.hydrateNodeModulesFromPackageJson();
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
      await navigator.serviceWorker?.getRegistration?.('/')?.then((r) => r?.update()).catch(() => {});
      const sdkUrl = (globalThis.location?.origin ?? '') + '/vendor/dockrs/sdk.js?v=2';
      const mod = await import(/* @vite-ignore */ sdkUrl);
      const container = await mod.DockrsContainer.boot({
        workdirName: 'ngrs-angular',
        serviceWorkerUrl: '/dockrs-sw.js?v=2',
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
    this.mountMonaco(this.monacoHostRef?.nativeElement ?? hostEl);
    this.registerAngularHtmlLanguageService();
    this.monacoReady.set(true);
    this.syncMonacoLibs();
    this.monacoEditor?.layout();
    this.themeObserver = new MutationObserver(() => {
      const isLightNow = document.documentElement.getAttribute('data-theme') === 'light';
      this.monacoApi?.editor?.setTheme(isLightNow ? 'ngrs-light' : 'ngrs-dark');
      this.previewFrameRef?.nativeElement?.contentWindow?.postMessage(
        { source: 'ngrs-pg-theme', theme: isLightNow ? 'light' : 'dark' },
        '*',
      );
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
      this.monacoEditor.addAction({
        id: 'ngrs.sandbox.goToDefinition',
        label: 'Go to Definition (Open Module)',
        keybindings: [this.monacoApi.KeyCode.F12],
        contextMenuGroupId: 'navigation',
        contextMenuOrder: 1,
        run: () => void this.goToDefinitionAtCursor(),
      });
    }
    this.monacoEditor.onMouseDown((ev: any) => {
      if ((ev?.event?.metaKey || ev?.event?.ctrlKey) && ev?.target?.position) {
        this.monacoEditor.setPosition(ev.target.position);
        void this.goToDefinitionAtCursor();
      }
    });
  }

  private loadBuiltinAngularDts() {
    if (!this.wasmMod?.get_builtin_angular_dts) return;
    try {
      const map: Record<string, string> = JSON.parse(this.wasmMod.get_builtin_angular_dts());
      this.nodeModulesFiles.update((prev) => ({ ...map, ...prev }));
    } catch {}
  }

  private openNpmCacheDb(): Promise<IDBDatabase | null> {
    if (typeof indexedDB === 'undefined') return Promise.resolve(null);
    return new Promise((resolve) => {
      try {
        const req = indexedDB.open('ngrs-npm-cache-v1', 1);
        req.onupgradeneeded = () => {
          const db = req.result;
          if (!db.objectStoreNames.contains('packages')) {
            db.createObjectStore('packages');
          }
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async readNpmCache(key: string): Promise<{ version: string; files: Record<string, string> } | null> {
    const db = await this.openNpmCacheDb();
    if (!db) return null;
    return new Promise((resolve) => {
      try {
        const tx = db.transaction('packages', 'readonly');
        const req = tx.objectStore('packages').get(key);
        req.onsuccess = () => resolve(req.result ?? null);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async writeNpmCache(key: string, val: { version: string; files: Record<string, string> }) {
    const db = await this.openNpmCacheDb();
    if (!db) return;
    await new Promise<void>((resolve) => {
      try {
        const tx = db.transaction('packages', 'readwrite');
        tx.objectStore('packages').put(val, key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  private parsePackageSpec(raw: string): { name: string; version: string } {
    const clean = raw.trim();
    const atIdx = clean.lastIndexOf('@');
    if (atIdx > 0) {
      return { name: clean.slice(0, atIdx), version: clean.slice(atIdx + 1) };
    }
    return { name: clean, version: '' };
  }

  private async fetchAndUnpackNpmPackage(
    name: string,
    versionRange: string,
  ): Promise<{ version: string; files: Record<string, string>; dependencies: Record<string, string>; fromCache: boolean } | null> {
    if (!this.wasmMod?.unpack_npm_tgz) return null;
    const cleanRange = (versionRange || 'latest').replace(/^[\^~>=<\s]+/, '') || 'latest';
    const cacheKey = `${name}@${cleanRange}`;
    const cached = await this.readNpmCache(cacheKey);
    if (cached?.files && Object.keys(cached.files).length > 0) {
      let deps: Record<string, string> = {};
      try {
        const pj = JSON.parse(cached.files[`/node_modules/${name}/package.json`] || '{}');
        if (pj?.dependencies && typeof pj.dependencies === 'object') deps = pj.dependencies;
      } catch {}
      return { version: cached.version, files: cached.files, dependencies: deps, fromCache: true };
    }

    const encodedName = name.startsWith('@') ? `@${encodeURIComponent(name.slice(1))}` : encodeURIComponent(name);
    const metaRes = await fetch(`https://registry.npmjs.org/${encodedName}/${encodeURIComponent(cleanRange)}`);
    if (!metaRes.ok) {
      // Fallback to full packument when range isn't exact (e.g. `21.2.0` vs `latest`)
      const allRes = await fetch(`https://registry.npmjs.org/${encodedName}`);
      if (!allRes.ok) return null;
      const allData = await allRes.json();
      const latestTag = allData?.['dist-tags']?.latest;
      const verObj = allData?.versions?.[cleanRange] ?? (latestTag ? allData?.versions?.[latestTag] : null);
      if (!verObj?.dist?.tarball) return null;
      const tgzResp = await fetch(verObj.dist.tarball);
      if (!tgzResp.ok) return null;
      const bytes = new Uint8Array(await tgzResp.arrayBuffer());
      const unpacked = JSON.parse(this.wasmMod.unpack_npm_tgz(name, bytes));
      if (!unpacked || unpacked.error || !unpacked.files) return null;
      const ver = unpacked.version || verObj.version || cleanRange;
      await this.writeNpmCache(cacheKey, { version: ver, files: unpacked.files });
      return {
        version: ver,
        files: unpacked.files,
        dependencies: verObj.dependencies ?? {},
        fromCache: false,
      };
    }

    const meta = await metaRes.json();
    const tarballUrl: string = meta?.dist?.tarball || '';
    if (!tarballUrl) return null;
    const tgzResp = await fetch(tarballUrl);
    if (!tgzResp.ok) return null;
    const bytes = new Uint8Array(await tgzResp.arrayBuffer());
    const unpacked = JSON.parse(this.wasmMod.unpack_npm_tgz(name, bytes));
    if (!unpacked || unpacked.error || !unpacked.files) return null;
    const ver = unpacked.version || meta?.version || cleanRange;
    await this.writeNpmCache(cacheKey, { version: ver, files: unpacked.files });
    return {
      version: ver,
      files: unpacked.files,
      dependencies: meta?.dependencies ?? {},
      fromCache: false,
    };
  }

  private applyUnpackedPackageFiles(pkgName: string, pkgFiles: Record<string, string>) {
    const prefix = `/node_modules/${pkgName}/`;
    this.nodeModulesFiles.update((prev) => {
      const next: Record<string, string> = {};
      for (const [k, v] of Object.entries(prev)) {
        if (!k.startsWith(prefix)) next[k] = v;
      }
      return { ...next, ...pkgFiles };
    });
  }

  private async hydrateNodeModulesFromPackageJson() {
    if (!this.wasmMod?.unpack_npm_tgz) return;
    let deps: Record<string, string> = {};
    try {
      const pkg = JSON.parse(this.files()['/package.json'] || '{}');
      deps = { ...(pkg.dependencies ?? {}) };
    } catch {
      return;
    }
    const entries = Object.entries(deps);
    if (entries.length === 0) return;

    const allMounted: Record<string, string> = {};
    let updatedCount = 0;

    // Fetch original npm tarballs (cached in IndexedDB after first load)
    const batchSize = 4;
    for (let i = 0; i < entries.length; i += batchSize) {
      const batch = entries.slice(i, i + batchSize);
      await Promise.all(
        batch.map(async ([name, ver]) => {
          try {
            const res = await this.fetchAndUnpackNpmPackage(name, String(ver));
            if (res?.files) {
              this.applyUnpackedPackageFiles(name, res.files);
              Object.assign(allMounted, res.files);
              updatedCount++;
            }
          } catch {}
        }),
      );
    }

    if (updatedCount > 0) {
      this.syncMonacoLibs();
      if (this.container) {
        await this.container.mount(toDockrsTree(allMounted)).catch(() => {});
      }
    }
  }

  private async installNpmPackages(specs: string[], saveDev = false) {
    if (!this.wasmMod?.unpack_npm_tgz) {
      this.appendLog('error', 'ngrs_wasm unpacker is not ready yet.');
      return;
    }
    const t0 = performance.now();
    let targets = specs.map((s) => this.parsePackageSpec(s)).filter((p) => p.name);
    let updatePkgJson = targets.length > 0;

    if (targets.length === 0) {
      try {
        const pkg = JSON.parse(this.files()['/package.json'] || '{}');
        const allDeps = { ...(pkg.dependencies ?? {}), ...(pkg.devDependencies ?? {}) };
        targets = Object.entries(allDeps).map(([name, ver]) => ({ name, version: String(ver) }));
      } catch {
        this.appendLog('error', 'Failed to parse /package.json.');
        return;
      }
    }

    if (targets.length === 0) {
      this.appendLog('warn', 'No packages specified to install.');
      return;
    }

    const installed = new Set<string>();
    const queue = [...targets];
    const mountedBatch: Record<string, string> = {};
    let totalFiles = 0;
    const addedDeps: Record<string, string> = {};

    while (queue.length > 0) {
      const item = queue.shift()!;
      if (installed.has(item.name)) continue;
      installed.add(item.name);
      try {
        const res = await this.fetchAndUnpackNpmPackage(item.name, item.version);
        if (!res) {
          this.appendLog('error', `npm ERR! 404 Not Found: ${item.name}${item.version ? '@' + item.version : ''}`);
          continue;
        }
        this.applyUnpackedPackageFiles(item.name, res.files);
        Object.assign(mountedBatch, res.files);
        const fileCount = Object.keys(res.files).length;
        totalFiles += fileCount;
        if (targets.some((t) => t.name === item.name)) {
          addedDeps[item.name] = `^${res.version}`;
        }
        this.appendLog(
          'ok',
          `+ ${item.name}@${res.version} (${fileCount} files${res.fromCache ? ', cached' : ''})`,
        );

        // Install direct dependencies not yet present in node_modules (1-level transitive)
        for (const [depName, depVer] of Object.entries(res.dependencies ?? {})) {
          if (!installed.has(depName) && !(`/node_modules/${depName}/package.json` in this.nodeModulesFiles())) {
            queue.push({ name: depName, version: String(depVer) });
          }
        }
      } catch (err: any) {
        this.appendLog('error', `Failed to install ${item.name}: ${err?.message || String(err)}`);
      }
    }

    if (updatePkgJson && Object.keys(addedDeps).length > 0) {
      try {
        const pkg = JSON.parse(this.files()['/package.json'] || '{"dependencies":{}}');
        const section = saveDev ? 'devDependencies' : 'dependencies';
        pkg[section] = { ...(pkg[section] ?? {}), ...addedDeps };
        const nextJson = JSON.stringify(pkg, null, 2) + '\n';
        this.files.update((m) => ({ ...m, '/package.json': nextJson }));
        const pkgModel = this.monacoModels.get('/package.json');
        if (pkgModel && pkgModel.getValue() !== nextJson) {
          this.isApplyingDoc = true;
          pkgModel.setValue(nextJson);
          this.isApplyingDoc = false;
        }
      } catch {}
    }

    if (totalFiles > 0) {
      this.syncMonacoLibs();
      if (this.container) {
        await this.container.mount(toDockrsTree(mountedBatch)).catch(() => {});
      }
      const ms = Math.round(performance.now() - t0);
      this.appendLog('info', `added ${installed.size} package(s) (${totalFiles} files) in ${ms}ms`);
    }
  }

  private syncMonacoLibs() {
    const tsDefaults = this.monacoApi?.languages?.typescript?.typescriptDefaults;
    if (!tsDefaults) return;
    try {
      tsDefaults.setEagerModelSync(true);

      let baseUrl = 'file:///';
      let userPaths: Record<string, string[]> = {};
      const tsconfigRaw = this.files()['/tsconfig.json'];
      if (tsconfigRaw) {
        try {
          const parsed = JSON.parse(tsconfigRaw);
          const co = parsed?.compilerOptions;
          if (co?.baseUrl) {
            const cleaned = String(co.baseUrl).replace(/^\.\//, '').replace(/\/+$/, '');
            baseUrl = cleaned ? `file:///${cleaned}/` : 'file:///';
          }
          if (co?.paths && typeof co.paths === 'object') {
            userPaths = { ...co.paths };
          }
        } catch {}
      }

      const nm = this.nodeModulesFiles();
      const resolvedPaths: Record<string, string[]> = { ...userPaths };

      // Resolve package.json "types", "typings", and "exports" for every original npm package
      for (const [vfsPath, content] of Object.entries(nm)) {
        const pkgMatch = vfsPath.match(/^\/node_modules\/(@[^/]+\/[^/]+|[^/]+)\/package\.json$/);
        if (!pkgMatch) continue;
        const pkgName = pkgMatch[1];
        try {
          const pkgJson = JSON.parse(content);
          const rootTypes = pkgJson?.types || pkgJson?.typings;
          if (typeof rootTypes === 'string') {
            const full = `/node_modules/${pkgName}/${rootTypes.replace(/^\.\//, '')}`;
            if (full in nm) resolvedPaths[pkgName] = [full.replace(/^\/+/, '')];
          }
          const exps = pkgJson?.exports;
          if (exps && typeof exps === 'object') {
            for (const [subKey, val] of Object.entries<any>(exps)) {
              if (subKey.includes('*') || subKey.endsWith('.json') || subKey.endsWith('.css')) continue;
              const importSpec = subKey === '.' ? pkgName : `${pkgName}/${subKey.replace(/^\.\//, '')}`;
              const typesTarget =
                typeof val === 'object' && val
                  ? val.types || val.typings || val.default?.types || val.import?.types
                  : undefined;
              if (typeof typesTarget === 'string') {
                const full = `/node_modules/${pkgName}/${typesTarget.replace(/^\.\//, '')}`;
                if (full in nm) {
                  resolvedPaths[importSpec] = [full.replace(/^\/+/, '')];
                }
              } else {
                const subClean = subKey.replace(/^\.\//, '');
                const candidate =
                  subKey === '.'
                    ? `/node_modules/${pkgName}/index.d.ts`
                    : `/node_modules/${pkgName}/${subClean}/index.d.ts`;
                if (candidate in nm) {
                  resolvedPaths[importSpec] = [candidate.replace(/^\/+/, '')];
                }
              }
            }
          }
        } catch {}
      }

      tsDefaults.setCompilerOptions({
        target: this.monacoApi.languages.typescript.ScriptTarget.ES2022,
        module: this.monacoApi.languages.typescript.ModuleKind.ESNext,
        moduleResolution: this.monacoApi.languages.typescript.ModuleResolutionKind.NodeJs,
        experimentalDecorators: true,
        allowNonTsExtensions: true,
        skipLibCheck: true,
        baseUrl,
        paths: resolvedPaths,
      });
      const libs: Array<{ content: string; filePath: string }> = [];
      for (const [p, content] of Object.entries(nm)) {
        if (p.endsWith('.d.ts') || p.endsWith('/package.json')) {
          libs.push({ content, filePath: `file://${p}` });
        }
      }
      for (const [p, content] of Object.entries(this.files())) {
        if (p.endsWith('.ts') || p.endsWith('.mts') || p.endsWith('.d.ts')) {
          libs.push({ content, filePath: `file://${p}` });
        }
      }
      tsDefaults.setExtraLibs(libs);
    } catch {}
  }

  private htmlLangServiceRegistered = false;

  private registerAngularHtmlLanguageService() {
    if (this.htmlLangServiceRegistered || !this.monacoApi?.languages) return;
    this.htmlLangServiceRegistered = true;
    const monaco = this.monacoApi;

    monaco.languages.registerDefinitionProvider('html', {
      provideDefinition: (model: any, position: any) => {
        const htmlPath = String(model.uri?.path || this.activePath());
        const target = this.resolveHtmlTargetAtPosition(htmlPath, model, position);
        if (!target) return null;
        return {
          uri: monaco.Uri.parse(`file://${target.path}`),
          range: new monaco.Range(target.line, target.col, target.line, target.col + 1),
        };
      },
    });

    monaco.languages.registerHoverProvider('html', {
      provideHover: (model: any, position: any) => {
        const htmlPath = String(model.uri?.path || this.activePath());
        const target = this.resolveHtmlTargetAtPosition(htmlPath, model, position);
        if (!target) return null;
        const tsContent = this.files()[target.path] ?? '';
        const lineText = tsContent.split('\n')[target.line - 1]?.trim() || '';
        return {
          contents: [
            { value: `**${target.path}:${target.line}**` },
            { value: `\`\`\`ts\n${lineText}\n\`\`\`` },
          ],
        };
      },
    });

    monaco.languages.registerCompletionItemProvider('html', {
      triggerCharacters: ['.', '<', '@', '[', '('],
      provideCompletionItems: (model: any, position: any) => {
        const htmlPath = String(model.uri?.path || this.activePath());
        const compTs = this.findComponentTsForHtml(htmlPath);
        const suggestions: any[] = [];
        const word = model.getWordUntilPosition(position);
        const range = new monaco.Range(
          position.lineNumber,
          word.startColumn,
          position.lineNumber,
          word.endColumn,
        );

        if (compTs) {
          const members = this.extractTsClassMembers(this.files()[compTs] || '');
          for (const m of members) {
            suggestions.push({
              label: m.name,
              kind: m.isMethod
                ? monaco.languages.CompletionItemKind.Method
                : monaco.languages.CompletionItemKind.Property,
              detail: `${this.baseName(compTs)} · ${m.detail}`,
              insertText: m.isMethod ? `${m.name}()` : m.name,
              range,
            });
          }
        }

        for (const sel of this.extractWorkspaceSelectors()) {
          suggestions.push({
            label: sel.selector,
            kind: monaco.languages.CompletionItemKind.Class,
            detail: `${this.baseName(sel.path)} (${sel.className})`,
            insertText: sel.selector,
            range,
          });
        }

        for (const kw of ['@if', '@else', '@for', '@switch', '@case', '@defer']) {
          suggestions.push({
            label: kw,
            kind: monaco.languages.CompletionItemKind.Keyword,
            detail: 'Angular control flow',
            insertText: kw,
            range,
          });
        }
        return { suggestions };
      },
    });
  }

  private findComponentTsForHtml(htmlPath: string): string | null {
    const all = this.files();
    for (const [p, content] of Object.entries(all)) {
      if (!p.endsWith('.ts')) continue;
      const m = content.match(/templateUrl\s*:\s*['"]([^'"]+)['"]/);
      if (m) {
        const dir = p.slice(0, Math.max(0, p.lastIndexOf('/')));
        const rel = m[1].replace(/^\.\//, '');
        const resolved = rel.startsWith('/') ? rel : `${dir}/${rel}`;
        if (resolved === htmlPath) return p;
      }
    }
    const guess = htmlPath.replace(/\.html$/, '.ts');
    return guess in all ? guess : null;
  }

  private extractWorkspaceSelectors(): Array<{ selector: string; path: string; className: string }> {
    const out: Array<{ selector: string; path: string; className: string }> = [];
    for (const [p, content] of Object.entries(this.files())) {
      if (!p.endsWith('.ts')) continue;
      const selM = content.match(/selector\s*:\s*['"]([^'"]+)['"]/);
      const clsM = content.match(/export\s+class\s+([A-Za-z0-9_]+)/);
      if (selM && clsM) {
        for (const part of selM[1].split(',')) {
          const clean = part.trim().replace(/^\[|\]$/g, '');
          if (clean) out.push({ selector: clean, path: p, className: clsM[1] });
        }
      }
    }
    return out;
  }

  private extractTsClassMembers(tsCode: string): Array<{ name: string; line: number; col: number; isMethod: boolean; detail: string }> {
    const lines = tsCode.split('\n');
    const out: Array<{ name: string; line: number; col: number; isMethod: boolean; detail: string }> = [];
    const seen = new Set<string>();
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const propM = line.match(/^\s*(?:public\s+|private\s+|protected\s+)?(?:readonly\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*(?:=|:)/);
      if (propM && !['const', 'let', 'var', 'return', 'import', 'export', 'selector', 'templateUrl', 'styleUrl', 'template', 'styles', 'imports', 'standalone'].includes(propM[1])) {
        const name = propM[1];
        if (!seen.has(name)) {
          seen.add(name);
          out.push({ name, line: i + 1, col: line.indexOf(name) + 1, isMethod: false, detail: line.trim() });
        }
        continue;
      }
      const methM = line.match(/^\s*(?:public\s+|private\s+|protected\s+)?(?:async\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\([^)]*\)\s*[:{]/);
      if (methM && !['constructor', 'if', 'for', 'while', 'switch', 'catch'].includes(methM[1])) {
        const name = methM[1];
        if (!seen.has(name)) {
          seen.add(name);
          out.push({ name, line: i + 1, col: line.indexOf(name) + 1, isMethod: true, detail: line.trim() });
        }
      }
    }
    return out;
  }

  private findMemberLineInTs(tsPath: string, memberName: string): { path: string; line: number; col: number } | null {
    const code = this.files()[tsPath];
    if (!code) return null;
    const members = this.extractTsClassMembers(code);
    const found = members.find((m) => m.name === memberName);
    if (found) return { path: tsPath, line: found.line, col: found.col };
    const lines = code.split('\n');
    for (let i = 0; i < lines.length; i++) {
      const idx = lines[i].indexOf(memberName);
      if (idx >= 0) return { path: tsPath, line: i + 1, col: idx + 1 };
    }
    return null;
  }

  private resolveHtmlTargetAtPosition(
    htmlPath: string,
    model: any,
    pos: { lineNumber: number; column: number },
  ): { path: string; line: number; col: number } | null {
    const wordInfo = model.getWordAtPosition(pos);
    if (!wordInfo?.word) return null;
    const word = wordInfo.word;
    const lineContent: string = model.getLineContent(pos.lineNumber) || '';
    const before = lineContent.slice(0, Math.max(0, wordInfo.startColumn - 1));

    // 1. Check component/directive selector tag (e.g. <ui-stat-card> or </ui-stat-card>)
    const tagMatch = lineContent.slice(0, wordInfo.endColumn - 1).match(/<\/?([A-Za-z0-9-]+)$/);
    if (tagMatch) {
      const tagName = tagMatch[1];
      const sel = this.extractWorkspaceSelectors().find((s) => s.selector === tagName);
      if (sel) {
        const lines = (this.files()[sel.path] || '').split('\n');
        const clsIdx = lines.findIndex((l) => l.includes(`class ${sel.className}`));
        return { path: sel.path, line: clsIdx >= 0 ? clsIdx + 1 : 1, col: 1 };
      }
    }

    // 2. Check component/directive attribute selector (e.g. appHighlight)
    const attrSel = this.extractWorkspaceSelectors().find((s) => s.selector === word);
    if (attrSel && !before.endsWith('.')) {
      const lines = (this.files()[attrSel.path] || '').split('\n');
      const clsIdx = lines.findIndex((l) => l.includes(`class ${attrSel.className}`));
      return { path: attrSel.path, line: clsIdx >= 0 ? clsIdx + 1 : 1, col: 1 };
    }

    // 3. Expression / property / method in component .ts (including injected service chains like store.orders)
    const compTs = this.findComponentTsForHtml(htmlPath);
    if (!compTs) return null;

    const chainMatch = before.match(/([A-Za-z_][A-Za-z0-9_]*)\s*\.\s*$/);
    if (chainMatch) {
      const holder = chainMatch[1];
      const compCode = this.files()[compTs] || '';
      const injectRe = new RegExp(`${holder}\\s*=\\s*inject\\(\\s*([A-Za-z0-9_]+)`);
      const ctorRe = new RegExp(`${holder}\\s*:\\s*([A-Za-z0-9_]+)`);
      const typeName = compCode.match(injectRe)?.[1] || compCode.match(ctorRe)?.[1];
      if (typeName) {
        for (const [p, code] of Object.entries(this.files())) {
          if (p.endsWith('.ts') && code.includes(`class ${typeName}`)) {
            const hit = this.findMemberLineInTs(p, word);
            if (hit) return hit;
          }
        }
      }
    }

    const directHit = this.findMemberLineInTs(compTs, word);
    if (directHit) return directHit;

    const compLines = (this.files()[compTs] || '').split('\n');
    const clsLine = compLines.findIndex((l) => /export\s+class\s+/.test(l));
    return { path: compTs, line: clsLine >= 0 ? clsLine + 1 : 1, col: 1 };
  }

  async goToDefinitionAtCursor() {
    if (!this.monacoApi || !this.monacoEditor) return;
    const model = this.monacoEditor.getModel();
    const pos = this.monacoEditor.getPosition();
    if (!model || !pos) return;
    try {
      if (model.getLanguageId?.() === 'html' || this.activePath().endsWith('.html')) {
        const hit = this.resolveHtmlTargetAtPosition(this.activePath(), model, pos);
        if (!hit) return;
        this.openFile(hit.path);
        setTimeout(() => {
          this.monacoEditor?.revealLineInCenter?.(hit.line);
          this.monacoEditor?.setPosition?.({ lineNumber: hit.line, column: hit.col });
          this.monacoEditor?.focus?.();
        }, 0);
        return;
      }

      // Also allow jumping from templateUrl/styleUrl string in .ts -> .html/.scss
      const lineStr: string = model.getLineContent(pos.lineNumber) || '';
      const urlM = lineStr.match(/(?:templateUrl|styleUrl)\s*:\s*['"]([^'"]+)['"]/);
      if (urlM) {
        const curDir = this.activePath().slice(0, Math.max(0, this.activePath().lastIndexOf('/')));
        const rel = urlM[1].replace(/^\.\//, '');
        const resolved = rel.startsWith('/') ? rel : `${curDir}/${rel}`;
        if (resolved in this.files()) {
          this.openFile(resolved);
          return;
        }
      }
      const getWorker = await this.monacoApi.languages?.typescript?.getTypeScriptWorker?.();
      if (!getWorker) return;
      const client = await getWorker(model.uri);
      const defs = await client.getDefinitionAtPosition(model.uri.toString(), model.getOffsetAt(pos));
      const def = Array.isArray(defs) ? defs[0] : null;
      if (!def?.fileName) return;
      const raw = String(def.fileName).replace(/^file:\/\//, '');
      const targetPath = raw.startsWith('/') ? raw : `/${raw}`;
      if (!(targetPath in this.files()) && !(targetPath in this.nodeModulesFiles())) return;
      this.openFile(targetPath);
      const targetModel = this.getOrCreateModel(targetPath);
      const targetPos = targetModel?.getPositionAt?.(def.textSpan?.start ?? 0) ?? { lineNumber: 1, column: 1 };
      setTimeout(() => {
        this.monacoEditor?.revealLineInCenter?.(targetPos.lineNumber);
        this.monacoEditor?.setPosition?.(targetPos);
        this.monacoEditor?.focus?.();
      }, 0);
    } catch {}
  }

  isReadOnlyTab(path: string): boolean {
    return !(path in this.files()) && path in this.nodeModulesFiles();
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
    const content = this.files()[path] ?? this.nodeModulesFiles()[path] ?? '';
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
    const uri = this.monacoApi.Uri.parse(`file://${path}`);
    const model = this.monacoApi.editor.getModel(uri) || this.monacoApi.editor.createModel(content, lang, uri);
    this.monacoModels.set(path, model);
    return model;
  }

  openFile(path: string) {
    if (!(path in this.files()) && !(path in this.nodeModulesFiles())) return;
    if (!this.openTabs().includes(path)) this.openTabs.update((t) => [...t, path]);
    this.activePath.set(path);
    const model = this.getOrCreateModel(path);
    if (this.monacoEditor && model) {
      this.monacoEditor.setModel(model);
      this.monacoEditor.updateOptions({ readOnly: this.isReadOnlyTab(path) });
    }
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
    if (dir === '/node_modules' || dir.startsWith('/node_modules/')) {
      return !this.expandedNmDirs().has(dir);
    }
    return this.collapsedDirs().has(dir);
  }

  toggleDir(dir: string) {
    if (dir === '/node_modules' || dir.startsWith('/node_modules/')) {
      this.expandedNmDirs.update((prev) => {
        const next = new Set(prev);
        if (next.has(dir)) next.delete(dir);
        else next.add(dir);
        return next;
      });
      return;
    }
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
    if (/\.(spec|test)\.(ts|mts|js|mjs)$/i.test(p)) return 'spec';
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
    this.dirtyFiles.update((s) => {
      if (s.has(p)) return s;
      const next = new Set(s);
      next.add(p);
      return next;
    });
    void this.persistDraft();
  }

  async saveActiveFile() {
    if (!this.container) return;
    const active = this.activePath();
    const p = active.replace(/^\/+/, '');
    await this.container.fs.writeFile(p, this.activeContent());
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
    if (this.serverRunning()) {
      await this.applyHmrOrRebuild();
    }
  }

  private resolveVirtualModulePath(fromJsPath: string, rel: string): string {
    const withExt = /\.(mjs|js|cjs)$/.test(rel) ? rel : rel + '.js';
    const baseDir = fromJsPath.slice(0, Math.max(0, fromJsPath.lastIndexOf('/')));
    const stack = baseDir.split('/').filter(Boolean);
    for (const seg of withExt.split('/')) {
      if (!seg || seg === '.') continue;
      if (seg === '..') stack.pop();
      else stack.push(seg);
    }
    return '/' + stack.join('/');
  }

  private rewriteSandboxJs(jsPath: string, code: string, forBlob = false): string {
    const baseUrl = (this.serverUrl() || `${globalThis.location?.origin ?? ''}/__dockrs_preview__/3000/`).replace(/\/+$/, '');
    const withImports = code.replace(
      /(from\s+|import\s*\(\s*)(['"])(\.[^'"]+)\2/g,
      (_m, pfx, q, rel) => {
        if (forBlob) {
          const abs = this.resolveVirtualModulePath(jsPath, rel);
          return `${pfx}${q}${baseUrl}${abs}${q}`;
        }
        return `${pfx}${q}${rel.endsWith('.js') ? rel : rel + '.js'}${q}`;
      },
    );
    return withImports
      .replace(/\bimport\.meta\.hot\b/g, 'globalThis.__ngrsHot')
      .replace(/[A-Za-z0-9_$]+\.ɵɵgetReplaceMetadataURL\(([^)]+)\)/g, 'globalThis.__ngrsGetHmrUrl($1)');
  }

  private async applyHmrOrRebuild() {
    if (!this.wasmMod || !this.container) return;
    const t0 = performance.now();
    const raw = this.wasmMod.compile_workspace(
      JSON.stringify({ hmr: true, files: this.files() }),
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
    if (diags.some((d) => d.category !== 'warning')) return;

    const emitted: Record<string, string> = parsed.emittedFiles ?? {};
    const hmrUpdates: Record<string, string> = parsed.hmrUpdates ?? {};
    const styles: Record<string, string> = parsed.styles ?? {};
    const cssText = Object.values(styles).join('\n');

    const hmrJsFiles = new Set(
      Object.keys(hmrUpdates).map((k) => k.split('@')[0].replace(/\.(mts|ts)$/, '.js')),
    );
    const nextNonHmr = new Map<string, string>();
    const distUpdates: Record<string, string> = { '/dist/styles.css': cssText };
    for (const [jsPath, code] of Object.entries(emitted)) {
      const fixed = this.rewriteSandboxJs(jsPath, code, false);
      distUpdates[`/dist${jsPath}`] = fixed;
      if (!hmrJsFiles.has(jsPath)) nextNonHmr.set(jsPath, fixed);
    }

    const rewrittenHmr: Record<string, string> = {};
    for (const [id, code] of Object.entries(hmrUpdates)) {
      const jsPath = id.split('@')[0].replace(/\.(mts|ts)$/, '.js');
      rewrittenHmr[id] = this.rewriteSandboxJs(jsPath, code, true);
    }

    const userHtml = this.files()['/src/index.html'] || '<app-root></app-root>';
    const win = this.previewFrameRef?.nativeElement?.contentWindow;
    const canHmr =
      Boolean(win) &&
      userHtml === this.prevIndexHtml &&
      nextNonHmr.size === this.prevNonHmrJs.size &&
      [...nextNonHmr.entries()].every(([k, v]) => this.prevNonHmrJs.get(k) === v);

    if (canHmr && win) {
      const changedIds: string[] = [];
      for (const [id, code] of Object.entries(rewrittenHmr)) {
        if (this.prevHmrUpdates.get(id) !== code) {
          changedIds.push(encodeURIComponent(id.replace(/^\//, '')));
        }
      }
      let didHmr = false;
      if (cssText !== this.prevGlobalCss) {
        win.postMessage({ source: 'ngrs-hmr-css', css: cssText }, '*');
        didHmr = true;
      }
      if (changedIds.length > 0) {
        win.postMessage({ source: 'ngrs-hmr-update', updates: rewrittenHmr, changedIds }, '*');
        didHmr = true;
      }
      this.prevGlobalCss = cssText;
      this.prevHmrUpdates = new Map(Object.entries(rewrittenHmr));
      void this.container.mount(toDockrsTree(distUpdates)).catch(() => {});
      if (didHmr) {
        this.hmrSeq += 1;
        const ms = Math.round((performance.now() - t0) * 10) / 10;
        const targets =
          changedIds.map((c) => decodeURIComponent(c).split('@')[0].split('/').pop()).join(', ') ||
          'styles';
        this.appendLog('info', `[hmr #${this.hmrSeq}] Component/style update -> ${targets} (${ms} ms)`);
        this.appendLog('ok', '✔ ɵɵreplaceMetadata applied (Signal state preserved)');
      }
      return;
    }

    // Fallback: non-HMR file changed (e.g. main.ts or index.html) -> rebuild & reload iframe
    const ok = await this.runNgrsBuildIntoDist();
    if (ok) this.reloadIframe();
  }

  private async runNgrsBuildIntoDist(): Promise<boolean> {
    if (!this.wasmMod || !this.container) {
      this.appendLog('error', 'ngrs_wasm or Dockrs container is not ready yet.');
      return false;
    }
    const t0 = performance.now();
    await this.container.mount(toDockrsTree(this.files()));
    const raw = this.wasmMod.compile_workspace(
      JSON.stringify({ hmr: true, files: this.files() }),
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
    const hmrUpdates: Record<string, string> = parsed.hmrUpdates ?? {};
    const styles: Record<string, string> = parsed.styles ?? {};
    const hmrJsFiles = new Set(
      Object.keys(hmrUpdates).map((k) => k.split('@')[0].replace(/\.(mts|ts)$/, '.js')),
    );
    const nextNonHmr = new Map<string, string>();
    const distFiles: Record<string, string> = {};
    for (const [jsPath, code] of Object.entries(emitted)) {
      const fixed = this.rewriteSandboxJs(jsPath, code, false);
      distFiles[`/dist${jsPath}`] = fixed;
      if (!hmrJsFiles.has(jsPath)) nextNonHmr.set(jsPath, fixed);
    }
    const rewrittenHmr: Record<string, string> = {};
    for (const [id, code] of Object.entries(hmrUpdates)) {
      const jsPath = id.split('@')[0].replace(/\.(mts|ts)$/, '.js');
      rewrittenHmr[id] = this.rewriteSandboxJs(jsPath, code, true);
    }
    const cssText = Object.values(styles).join('\n');
    distFiles['/dist/styles.css'] = cssText;

    const vendorMap: Record<string, string> = {
      '@angular/core': 'core.mjs',
      '@angular/common': 'common.mjs',
      '@angular/common/http': 'common-http.mjs',
      '@angular/router': 'router.mjs',
      '@angular/forms': 'forms.mjs',
      '@angular/platform-browser': 'platform-browser.mjs',
      rxjs: 'rxjs.mjs',
      'rxjs/operators': 'rxjs-operators.mjs',
      tslib: 'tslib.mjs',
    };
    const vendorJson: Record<string, string> = {};
    await Promise.all(
      Object.entries(vendorMap).map(async ([spec, fileName]) => {
        let code = this.vendorCache.get(fileName);
        if (code === undefined) {
          const resp = await fetch(`/vendor/angular/${fileName}`);
          code = resp.ok ? await resp.text() : '';
          if (code && spec === '@angular/core') {
            if (!code.includes(' as Service')) {
              code = code.replace(/([A-Za-z0-9_$]+) as Injectable\b/, '$1 as Injectable,$1 as Service');
            }
            if (!code.includes(' as ɵɵdefineService')) {
              code = code.replace(
                /([A-Za-z0-9_$]+) as ɵɵdefineInjectable\b/,
                '$1 as ɵɵdefineInjectable,$1 as ɵɵdefineService',
              );
            }
          }
          if (code) this.vendorCache.set(fileName, code);
        }
        if (code) vendorJson[spec] = code;
      }),
    );
    const externalUrls: Record<string, string> = {};
    try {
      const pkg = JSON.parse(this.files()['/package.json'] || '{}');
      const deps: Record<string, string> = { ...(pkg.dependencies ?? {}) };
      const externals =
        'external=@angular/core,@angular/common,@angular/common/http,@angular/forms,@angular/router,@angular/platform-browser,@angular/cdk,@angular/material,rxjs,tslib';
      const toEsmUrl = (spec: string) => {
        const m = spec.match(/^(@[^/]+\/[^/]+|[^/]+)(?:\/(.*))?$/);
        if (!m) return null;
        const root = m[1];
        const sub = m[2] ? `/${m[2]}` : '';
        const ver = (deps[root] || '').replace(/^[\^~>=<\s]+/, '');
        return `https://esm.sh/${root}${ver ? '@' + ver : ''}${sub}?${externals}`;
      };

      const queue: string[] = [];
      const visited = new Set<string>();
      for (const pkgName of Object.keys(deps)) {
        if (!(pkgName in vendorMap) && !visited.has(pkgName)) {
          visited.add(pkgName);
          queue.push(pkgName);
        }
      }
      for (const [p, content] of Object.entries(this.files())) {
        if (!p.endsWith('.ts') && !p.endsWith('.mts') && !p.endsWith('.js')) continue;
        const re = /(?:from\s+|import\s*\(\s*)['"]([^'"./][^'"]*)['"]/g;
        let match: RegExpExecArray | null;
        while ((match = re.exec(content)) !== null) {
          const spec = match[1];
          if (!(spec in vendorMap) && !visited.has(spec)) {
            visited.add(spec);
            queue.push(spec);
          }
        }
      }

      const nm = this.nodeModulesFiles();
      const resolveNmVfsJs = (spec: string): string | null => {
        if (spec.startsWith('__ngrs_nm__/')) {
          const p = '/' + spec.slice('__ngrs_nm__/'.length);
          return p in nm ? p : null;
        }
        const m = spec.match(/^(@[^/]+\/[^/]+|[^/]+)(?:\/(.*))?$/);
        if (!m) return null;
        const root = m[1];
        const sub = m[2] ? `./${m[2]}` : '.';
        const pkgRaw = nm[`/node_modules/${root}/package.json`];
        if (!pkgRaw) return null;
        try {
          const pj = JSON.parse(pkgRaw);
          let rel: string | undefined;
          const exp = pj?.exports?.[sub];
          if (typeof exp === 'string') rel = exp;
          else if (exp && typeof exp === 'object') {
            rel = exp.default || exp.import || exp.module || exp.esm2022;
            if (rel && typeof rel === 'object') rel = (rel as any).default || (rel as any).import;
          }
          if (!rel && sub === '.') {
            rel = pj?.fesm2022 || pj?.module || pj?.esm2022 || (pj?.type === 'module' ? pj?.main : undefined);
          }
          if (typeof rel === 'string') {
            const full = `/node_modules/${root}/${rel.replace(/^\.\//, '')}`;
            if (full in nm) return full;
          }
        } catch {}
        return null;
      };

      const enqueueCodeDeps = (code: string) => {
        const depRe = /(?:from\s+|import\s*\(\s*|import\s+)['"]([^'"./][^'"]*)['"]/g;
        let dm: RegExpExecArray | null;
        while ((dm = depRe.exec(code)) !== null) {
          const dep = dm[1];
          if (dep.includes('$') || dep.includes(' ') || dep.includes('*')) continue;
          if (!(dep in vendorMap) && !visited.has(dep)) {
            visited.add(dep);
            queue.push(dep);
          }
        }
      };

      const resolveAndLinkSpec = async (spec: string) => {
        const localVfs = resolveNmVfsJs(spec);
        if (localVfs) {
          let code = nm[localVfs];
          if (code && !/\brequire\s*\(|\bmodule\.exports\b/.test(code)) {
            if (this.wasmMod?.link_angular_js) {
              const linkRes = JSON.parse(this.wasmMod.link_angular_js(localVfs, code));
              if (linkRes?.linked && typeof linkRes.code === 'string') code = linkRes.code;
            }
            const fixed = code.replace(
              /(from\s+|import\s*\(\s*|import\s+)(['"])(\.[^'"]+)\2/g,
              (_m, pfx, q, rel) => {
                const targetVfs = this.resolveVirtualModulePath(localVfs, rel);
                const subSpec = `__ngrs_nm__${targetVfs}`;
                if (!visited.has(subSpec)) {
                  visited.add(subSpec);
                  queue.push(subSpec);
                }
                return `${pfx}${q}${subSpec}${q}`;
              },
            );
            vendorJson[spec] = fixed;
            enqueueCodeDeps(fixed);
            return;
          }
        }

        const esmUrl = toEsmUrl(spec);
        if (!esmUrl) return;
        const cached = this.linkedPkgCache.get(esmUrl);
        if (cached !== undefined) {
          if (cached.startsWith('http')) externalUrls[spec] = cached;
          else {
            vendorJson[spec] = cached;
            enqueueCodeDeps(cached);
          }
          return;
        }
        try {
          const resp = await fetch(esmUrl);
          if (!resp.ok) {
            externalUrls[spec] = esmUrl;
            return;
          }
          const finalUrl = resp.url || esmUrl;
          let code = await resp.text();
          const wrapperMatch = code.match(/export\s+\*\s+from\s+["'](\/[^"']+)["']/);
          if (wrapperMatch && code.length < 400) {
            const innerResp = await fetch(new URL(wrapperMatch[1], finalUrl).href);
            if (innerResp.ok) code = await innerResp.text();
          }
          if (this.wasmMod?.link_angular_js) {
            const linkRes = JSON.parse(this.wasmMod.link_angular_js(`${spec}.mjs`, code));
            if (linkRes?.linked && typeof linkRes.code === 'string') {
              const esmOrigin = new URL(finalUrl).origin;
              const fixedCode = linkRes.code.replace(/(from\s+['"])(\/[^'"]+['"])/g, `$1${esmOrigin}$2`);
              this.linkedPkgCache.set(esmUrl, fixedCode);
              vendorJson[spec] = fixedCode;
              enqueueCodeDeps(fixedCode);
              return;
            }
          }
          this.linkedPkgCache.set(esmUrl, finalUrl);
          externalUrls[spec] = finalUrl;
        } catch {
          externalUrls[spec] = esmUrl;
        }
      };

      while (queue.length > 0) {
        const batch = queue.splice(0, 6);
        await Promise.all(batch.map((s) => resolveAndLinkSpec(s)));
      }
    } catch {}
    const safeVendorJson = JSON.stringify(vendorJson).replace(/<\/script>/gi, '<\\/script>');
    const safeExternalJson = JSON.stringify(externalUrls).replace(/<\/script>/gi, '<\\/script>');
    const safeHmrJson = JSON.stringify(rewrittenHmr).replace(/<\/script>/gi, '<\\/script>');
    const userHtml = this.files()['/src/index.html'] || '<app-root></app-root>';
    const bodyMatch = userHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
    const bodyHtml = bodyMatch ? bodyMatch[1] : '<app-root></app-root>';
    const initialTheme = document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
    distFiles['/dist/index.html'] = `<!doctype html>
<html lang="en" data-theme="${initialTheme}">
<head>
  <meta charset="utf-8" />
  <title>ngrs + Dockrs App</title>
  <style id="ngrs-global-style">${cssText}</style>
  <script>
    (function () {
      var v = ${safeVendorJson};
      var imports = ${safeExternalJson};
      for (var k in v) {
        if (Object.prototype.hasOwnProperty.call(v, k)) {
          imports[k] = URL.createObjectURL(new Blob([v[k]], { type: 'text/javascript' }));
        }
      }
      var im = document.createElement('script');
      im.type = 'importmap';
      im.textContent = JSON.stringify({ imports: imports });
      document.head.appendChild(im);

      var hmrBlobs = {};
      var setHmrMap = function (map) {
        for (var id in map) {
          if (Object.prototype.hasOwnProperty.call(map, id)) {
            var u = URL.createObjectURL(new Blob([map[id]], { type: 'text/javascript' }));
            var noSlash = id.replace(/^\\//, '');
            hmrBlobs[id] = u;
            hmrBlobs[noSlash] = u;
            hmrBlobs[encodeURIComponent(noSlash)] = u;
          }
        }
      };
      setHmrMap(${safeHmrJson});

      var listeners = [];
      globalThis.__ngrsHot = {
        on: function (ev, cb) {
          if (ev === 'angular:component-update' && typeof cb === 'function') {
            listeners.push(cb);
          }
        }
      };
      globalThis.__ngrsGetHmrUrl = function (id) {
        return hmrBlobs[id] || hmrBlobs['/' + id] || '';
      };

      window.addEventListener('message', function (ev) {
        var d = ev.data;
        if (!d || typeof d !== 'object') return;
        if (d.source === 'ngrs-pg-theme') {
          document.documentElement.setAttribute('data-theme', d.theme === 'light' ? 'light' : 'dark');
        } else if (d.source === 'ngrs-hmr-css') {
          var el = document.getElementById('ngrs-global-style');
          if (el) el.textContent = d.css || '';
        } else if (d.source === 'ngrs-hmr-update') {
          if (d.updates) setHmrMap(d.updates);
          var ts = Date.now();
          var ids = Array.isArray(d.changedIds) ? d.changedIds : [];
          for (var i = 0; i < ids.length; i++) {
            for (var j = 0; j < listeners.length; j++) {
              try { listeners[j]({ id: ids[i], timestamp: ts }); } catch (e) {}
            }
          }
        }
      });
    })();
  </script>
</head>
<body>
  ${bodyHtml}
  <script type="module" src="./src/main.js"></script>
</body>
</html>`;

    this.prevIndexHtml = userHtml;
    this.prevNonHmrJs = nextNonHmr;
    this.prevHmrUpdates = new Map(Object.entries(rewrittenHmr));
    this.prevGlobalCss = cssText;

    distFiles['/.ngrs/serve.cjs'] = INTERNAL_STATIC_SERVER_JS;
    await this.container.mount(toDockrsTree(distFiles));
    const ms = Math.round((performance.now() - t0) * 10) / 10;
    const chunkLines = [
      'Initial chunk files          | Names           | Raw size',
      ...Object.entries(emitted).map(([p, c]) => {
        const name = p.split('/').pop()?.replace(/\.(js|mjs)$/, '') || 'chunk';
        const kb = `${(c.length / 1024).toFixed(2)} kB`;
        return `  ${p.replace(/^\//, '').padEnd(26)} | ${name.padEnd(15)} | ${kb}`;
      }),
      `  styles.css                 | styles          | ${(cssText.length / 1024).toFixed(2)} kB`,
      '',
      `✔ Application bundle generation complete. [${ms} ms]`,
    ];
    this.appendLog('log', chunkLines.join('\n'));
    return true;
  }

  private claimServiceWorkerBridge() {
    navigator.serviceWorker?.controller?.postMessage({ type: 'dockrs-sw-init' });
    void navigator.serviceWorker?.ready?.then((reg) => {
      reg.active?.postMessage({ type: 'dockrs-sw-init' });
    });
  }

  reloadIframe() {
    this.claimServiceWorkerBridge();
    const el = this.previewFrameRef?.nativeElement;
    if (el && this.serverUrl()) el.src = this.serverUrl()!;
  }

  focusTerminalInput() {
    this.termInputRef?.nativeElement?.focus();
  }

  onTermKeydown(ev: KeyboardEvent) {
    if (ev.ctrlKey && ev.key.toLowerCase() === 'c') {
      ev.preventDefault();
      if (this.serverRunning()) {
        this.stopServer();
      } else {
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
    if (!this.container) return;
    this.appendLog('cmd', `➜ ngrs-angular ${raw}`);
    if (raw === 'clear') {
      this.termLogs.set([]);
      return;
    }
    if (raw === 'ngrs build' || raw === 'npm run build') {
      await this.runNgrsBuildIntoDist();
      return;
    }
    const parts = raw.split(/\s+/).filter(Boolean);
    if (
      (parts[0] === 'npm' || parts[0] === 'pnpm' || parts[0] === 'bun') &&
      (parts[1] === 'install' || parts[1] === 'i' || parts[1] === 'add')
    ) {
      const saveDev = parts.includes('-D') || parts.includes('--save-dev');
      const pkgs = parts.slice(2).filter((a) => !a.startsWith('-'));
      await this.installNpmPackages(pkgs, saveDev);
      return;
    }
    if ((parts[0] === 'ng' || parts[0] === 'ngrs') && parts[1] === 'add') {
      const pkgs = parts.slice(2).filter((a) => !a.startsWith('-'));
      await this.runNgAdd(pkgs);
      return;
    }
    if (raw === 'ngrs serve' || raw === 'npm start' || raw === 'npm run start') {
      this.claimServiceWorkerBridge();
      if (raw === 'npm start' || raw === 'npm run start') {
        this.appendLog('log', '> ngrs-angular-container@0.0.0 start\n> ngrs serve\n');
      }
      this.appendLog('info', '❯ Building...');
      const ok = await this.runNgrsBuildIntoDist();
      if (!ok) return;
      if (this.activeServerProc) {
        this.reloadIframe();
        return;
      }
      this.serverRunning.set(true);
      await this.spawnContainerProc('node', ['./.ngrs/serve.cjs'], true);
      this.appendLog('ok', '  ➜  Local:   http://localhost:3000/');
      this.appendLog('info', '  ➜  Press Ctrl+C to stop');
      return;
    }
    await this.spawnContainerProc(parts[0], parts.slice(1), keepBackground);
  }

  stopServer() {
    if (this.activeServerProc) {
      try {
        this.activeServerProc.kill();
      } catch {}
      this.activeServerProc = null;
    }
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

  private async runNgAdd(pkgs: string[]) {
    if (pkgs.length === 0) {
      this.appendLog('warn', 'Usage: ng add <package> (e.g. ng add @angular/material)');
      return;
    }
    this.appendLog('info', `ℹ Using package manager: npm (Dockrs VFS)`);
    const expanded = [...pkgs];
    for (const spec of pkgs) {
      const { name } = this.parsePackageSpec(spec);
      if (name === '@angular/material' && !expanded.some((p) => p.startsWith('@angular/cdk'))) {
        expanded.push('@angular/cdk');
      }
    }
    await this.installNpmPackages(expanded, false);
    for (const spec of pkgs) {
      const { name } = this.parsePackageSpec(spec);
      if (name === '@angular/material') {
        const htmlPath = '/src/index.html';
        const html = this.files()[htmlPath] || '';
        const themeTag =
          '<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/@angular/material/prebuilt-themes/azure-blue.css" />';
        if (html && !html.includes('prebuilt-themes')) {
          const updated = html.includes('</head>')
            ? html.replace('</head>', `  ${themeTag}\n</head>`)
            : `${themeTag}\n${html}`;
          this.files.update((m) => ({ ...m, [htmlPath]: updated }));
          this.appendLog('ok', `✔ Added @angular/material azure-blue theme to ${htmlPath}`);
        }
      }
    }
    this.appendLog('ok', `✔ ng add completed for ${pkgs.join(', ')}`);
  }

  private openSandboxIdb(): Promise<IDBDatabase | null> {
    if (typeof indexedDB === 'undefined') return Promise.resolve(null);
    return new Promise((resolve) => {
      try {
        const req = indexedDB.open('ngrs-sandbox-v1', 1);
        req.onupgradeneeded = () => {
          if (!req.result.objectStoreNames.contains('workspaces')) {
            req.result.createObjectStore('workspaces');
          }
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async idbGet<T>(key: string): Promise<T | null> {
    const db = await this.openSandboxIdb();
    if (!db) return null;
    return new Promise((resolve) => {
      try {
        const tx = db.transaction('workspaces', 'readonly');
        const req = tx.objectStore('workspaces').get(key);
        req.onsuccess = () => resolve((req.result as T) ?? null);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async idbSet(key: string, value: unknown): Promise<void> {
    const db = await this.openSandboxIdb();
    if (!db) return;
    await new Promise<void>((resolve) => {
      try {
        const tx = db.transaction('workspaces', 'readwrite');
        tx.objectStore('workspaces').put(value, key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  private async persistDraft() {
    if (!isPlatformBrowser(this.platformId)) return;
    await this.idbSet('draft', {
      files: this.files(),
      publishedId: this.publishedId(),
      publishedUrl: this.publishedUrl(),
    });
  }

  private async restoreFromUrlOrStorage() {
    try {
      const searchParams = new URLSearchParams(window.location.search);
      const id = searchParams.get('id');
      if (id) {
        const resp = await fetch(`/api/playground/${encodeURIComponent(id)}`);
        if (resp.ok) {
          const data = await resp.json();
          if (data?.files && typeof data.files === 'object') {
            this.files.set(data.files);
            this.cloudId.set(data.id || id);
            const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
            this.canEditCloud.set(Boolean(tokens[data.id || id]));
            const keys = Object.keys(data.files);
            if (keys.length > 0 && !(this.activePath() in data.files)) {
              this.activePath.set(keys[0]);
              this.openTabs.set([keys[0]]);
            }
            return;
          }
        }
      }

      const hash = window.location.hash;
      if (hash.startsWith('#vfs=')) {
        const saved = JSON.parse(decodeURIComponent(escape(atob(hash.slice(5)))));
        if (saved?.files && typeof saved.files === 'object') {
          this.files.set(saved.files);
          return;
        }
      }

      const draft = await this.idbGet<{
        files?: Record<string, string>;
        publishedId?: string | null;
        publishedUrl?: string | null;
      }>('draft');
      if (draft?.files && Object.keys(draft.files).length > 0) {
        this.files.set(draft.files);
        if (draft.publishedId) this.publishedId.set(draft.publishedId);
        if (draft.publishedUrl) this.publishedUrl.set(draft.publishedUrl);
      }
    } catch {}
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
      const existingId = this.cloudId();
      const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
      const token = existingId ? tokens[existingId] : undefined;

      if (existingId && token) {
        const resp = await fetch(`/api/playground/${existingId}`, {
          method: 'PUT',
          headers: { 'Content-Type': 'application/json', 'x-edit-token': token },
          body: JSON.stringify({ presetId: 'sandbox-angular', files: this.files() }),
        });
        if (resp.ok) {
          this.dirtyFiles.set(new Set());
          this.setTransientCloudStatus('Updated R2');
          return;
        }
      }

      const resp = await fetch('/api/playground', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ presetId: 'sandbox-angular', files: this.files() }),
      });
      if (!resp.ok) {
        const err = await resp.json().catch(() => ({}));
        if (resp.status === 404 || resp.status === 501 || err?.code === 'R2_NOT_CONFIGURED') {
          this.shareWorkspace();
          this.setTransientCloudStatus('Local dev: copied #vfs URL (R2 active on Cloudflare)');
          return;
        }
        this.setTransientCloudStatus(err?.error || 'R2 save failed');
        return;
      }

      const data = await resp.json();
      if (data?.id && data?.editToken) {
        tokens[data.id] = data.editToken;
        await this.idbSet('tokens', tokens);
        this.cloudId.set(data.id);
        this.canEditCloud.set(true);
        this.dirtyFiles.set(new Set());
        const shareUrl = `${window.location.origin}${window.location.pathname}?id=${data.id}`;
        window.history.replaceState(null, '', `${window.location.pathname}?id=${data.id}`);
        navigator.clipboard?.writeText(shareUrl).catch(() => {});
        this.setTransientCloudStatus(`Saved R2 (${data.id}) — URL copied`);
      }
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
      const resp = await fetch('/api/playground', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          presetId: 'sandbox-angular',
          forkedFrom: this.cloudId(),
          files: this.files(),
        }),
      });
      if (!resp.ok) {
        this.setTransientCloudStatus('Fork requires Cloudflare R2');
        return;
      }
      const data = await resp.json();
      if (data?.id && data?.editToken) {
        const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
        tokens[data.id] = data.editToken;
        await this.idbSet('tokens', tokens);
        this.cloudId.set(data.id);
        this.canEditCloud.set(true);
        this.dirtyFiles.set(new Set());
        const shareUrl = `${window.location.origin}${window.location.pathname}?id=${data.id}`;
        window.history.replaceState(null, '', `${window.location.pathname}?id=${data.id}`);
        navigator.clipboard?.writeText(shareUrl).catch(() => {});
        this.setTransientCloudStatus(`Forked -> ${data.id}`);
      }
    } finally {
      this.savingCloud.set(false);
    }
  }

  async publishToPreview() {
    if (!isPlatformBrowser(this.platformId) || this.publishingPreview() || !this.wasmMod) return;
    this.publishingPreview.set(true);
    this.cloudStatus.set('');
    try {
      const raw = this.wasmMod.compile_workspace(JSON.stringify({ hmr: false, files: this.files() }));
      const parsed = JSON.parse(raw);
      const diags: Array<{ category: string; message: string }> = parsed.diagnostics ?? [];
      if (diags.some((d) => d.category !== 'warning')) {
        this.setTransientCloudStatus('Compile cleanly before publishing');
        return;
      }
      const emitted: Record<string, string> = parsed.emittedFiles ?? {};
      const styles: Record<string, string> = parsed.styles ?? {};
      const cssText = Object.values(styles).join('\n');

      const vfsModules: Record<string, string> = {};
      for (const [jsPath, code] of Object.entries(emitted)) {
        vfsModules[`__ngrs_vfs__${jsPath}`] = code.replace(
          /(from\s+|import\s*\(\s*)(['"])(\.[^'"]+)\2/g,
          (_m, pfx, q, rel) => `${pfx}${q}__ngrs_vfs__${this.resolveVirtualModulePath(jsPath, rel)}${q}`,
        );
      }

      const origin = globalThis.location?.origin ?? '';
      const isLocal = origin.includes('localhost') || origin.includes('127.0.0.1');
      const cdnBase = isLocal ? origin : 'https://ngrs.dev';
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
      try {
        const pkg = JSON.parse(this.files()['/package.json'] || '{}');
        const deps: Record<string, string> = { ...(pkg.dependencies ?? {}) };
        const externals =
          'external=@angular/core,@angular/common,@angular/common/http,@angular/forms,@angular/router,@angular/platform-browser,rxjs,tslib';
        for (const [p, content] of Object.entries(this.files())) {
          if (!p.endsWith('.ts') && !p.endsWith('.mts') && !p.endsWith('.js')) continue;
          const re = /(?:from\s+|import\s*\(\s*)['"]([^'"./][^'"]*)['"]/g;
          let m: RegExpExecArray | null;
          while ((m = re.exec(content)) !== null) {
            const spec = m[1];
            if (!(spec in baseImports)) {
              const sm = spec.match(/^(@[^/]+\/[^/]+|[^/]+)(?:\/(.*))?$/);
              if (sm) {
                const ver = (deps[sm[1]] || '').replace(/^[\^~>=<\s]+/, '');
                baseImports[spec] = `https://esm.sh/${sm[1]}${ver ? '@' + ver : ''}${sm[2] ? '/' + sm[2] : ''}?${externals}`;
              }
            }
          }
        }
      } catch {}

      const userHtml = this.files()['/src/index.html'] || '<app-root></app-root>';
      const bodyMatch = userHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
      const bodyHtml = bodyMatch ? bodyMatch[1] : '<app-root></app-root>';
      const safeModules = JSON.stringify(vfsModules).replace(/<\/script>/gi, '<\\/script>');
      const safeImports = JSON.stringify(baseImports).replace(/<\/script>/gi, '<\\/script>');
      const publishedHtml = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>ngrs Published App</title>
  <style>${cssText}</style>
  <script>
    (function () {
      var mods = ${safeModules};
      var imports = ${safeImports};
      for (var k in mods) {
        if (Object.prototype.hasOwnProperty.call(mods, k)) {
          imports[k] = URL.createObjectURL(new Blob([mods[k]], { type: 'text/javascript' }));
        }
      }
      var im = document.createElement('script');
      im.type = 'importmap';
      im.textContent = JSON.stringify({ imports: imports });
      document.head.appendChild(im);
    })();
  </script>
</head>
<body>
  ${bodyHtml}
  <script type="module">import '__ngrs_vfs__/src/main.js';</script>
</body>
</html>`;

      const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
      const existingId = this.publishedId() || this.cloudId();
      const token = existingId ? tokens[existingId] : undefined;
      const endpoint = existingId && token ? `/api/publish/${existingId}` : '/api/publish';
      const method = existingId && token ? 'PUT' : 'POST';
      const headers: Record<string, string> = { 'Content-Type': 'application/json' };
      if (token && method === 'PUT') headers['x-edit-token'] = token;

      const resp = await fetch(endpoint, {
        method,
        headers,
        body: JSON.stringify({ title: 'ngrs Sandbox Preview', html: publishedHtml }),
      });
      if (!resp.ok) {
        const err = await resp.json().catch(() => ({}));
        if (resp.status === 404 || resp.status === 501 || err?.code === 'R2_NOT_CONFIGURED') {
          this.setTransientCloudStatus('Publish requires Cloudflare R2 deployment');
          return;
        }
        this.setTransientCloudStatus(err?.error || 'Publish failed');
        return;
      }

      const data = await resp.json();
      if (data?.id && data?.previewUrl) {
        if (data.editToken) {
          tokens[data.id] = data.editToken;
          await this.idbSet('tokens', tokens);
        }
        this.publishedId.set(data.id);
        this.publishedUrl.set(data.previewUrl);
        await this.persistDraft();
        this.publishModalOpen.set(true);
        this.copyPublishedUrl();
        this.setTransientCloudStatus(`Published p-${data.id}.ngrs.dev`);
      }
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
    this.themeObserver?.disconnect();
    for (const m of this.monacoModels.values()) m?.dispose?.();
    this.monacoModels.clear();
    this.monacoEditor?.dispose?.();
    try {
      this.activeServerProc?.kill();
    } catch {}
  }
}
