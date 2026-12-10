import {
  AfterViewInit,
  Component,
  ElementRef,
  OnDestroy,
  OnInit,
  PLATFORM_ID,
  ViewChild,
  computed,
  inject,
  signal,
} from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';

interface WorkspaceDiag {
  file?: string | null;
  line?: number | null;
  col?: number | null;
  endLine?: number | null;
  endCol?: number | null;
  start?: number | null;
  length?: number | null;
  code: number;
  category: string;
  message: string;
}

interface WorkspaceCompileResult {
  emittedFiles: Record<string, string>;
  hmrUpdates?: Record<string, string>;
  styles: Record<string, string>;
  diagnostics: WorkspaceDiag[];
}

interface ConsoleEntry {
  level: 'log' | 'info' | 'warn' | 'error';
  text: string;
  time: string;
}

interface TreeNode {
  path: string;
  name: string;
  depth: number;
  isDir: boolean;
}

interface WorkspacePreset {
  id: string;
  label: string;
  entry: string;
  files: Record<string, string>;
}

const STORAGE_KEY = 'ngrs_playground_vfs_v2';

const PRESETS: WorkspacePreset[] = [
  {
    id: 'multi-cmp',
    label: 'Multi-Component + Service',
    entry: '/src/main.ts',
    files: {
      '/package.json': `{
  "dependencies": {
    "@angular/core": "21.2.26",
    "@angular/common": "21.2.26",
    "@angular/platform-browser": "21.2.26",
    "@angular/router": "21.2.26",
    "@angular/forms": "21.2.26"
  }
}
`,
      '/tsconfig.json': `{
  "compilerOptions": {
    "target": "ES2022",
    "strict": true,
    "experimentalDecorators": true,
    "baseUrl": ".",
    "paths": {
      "@app/*": ["src/app/*"]
    }
  },
  "angularCompilerOptions": {
    "strictInjectionParameters": false,
    "strictTemplates": false
  }
}
`,
      '/src/main.ts': `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';

console.log('[ngrs] Bootstrapping multi-file Angular 21 workspace...');
bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection()],
}).catch((err) => console.error(err));
`,
      '/src/styles.scss': `$bg: #0c0e14;
$text: #f3f4f8;

body {
  margin: 0;
  padding: 16px;
  background: $bg;
  color: $text;
  font-family: Inter, system-ui, -apple-system, sans-serif;
}
`,
      '/src/app/counter.service.ts': `import { Injectable, computed, signal } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class CounterService {
  readonly count = signal(3);
  readonly doubled = computed(() => this.count() * 2);

  inc(step = 1) {
    this.count.update((n) => n + step);
    console.log('CounterService.count =', this.count());
  }

  reset() {
    this.count.set(0);
    console.info('CounterService reset');
  }
}
`,
      '/src/app/badge.component.ts': `import { Component, input } from '@angular/core';

@Component({
  selector: 'app-badge',
  standalone: true,
  templateUrl: './badge.component.html',
  styleUrl: './badge.component.scss',
})
export class BadgeComponent {
  readonly label = input('ngrs WASM');
  readonly value = input<number | string>(0);
}
`,
      '/src/app/badge.component.html': `<span class="badge">
  <span class="dot"></span>
  <strong>{{ label() }}</strong>
  <span class="val">{{ value() }}</span>
</span>
`,
      '/src/app/badge.component.scss': `$accent: #ff7a18;

.badge {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 5px 12px;
  border-radius: 999px;
  border: 1px solid rgba(255, 122, 24, 0.45);
  background: rgba(255, 122, 24, 0.12);
  font-size: 0.85rem;
}

.dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: $accent;
}

.val {
  color: $accent;
  font-weight: 700;
}
`,
      '/src/app/app.component.ts': `import { Component, inject } from '@angular/core';
import { CounterService } from '@app/counter.service';
import { BadgeComponent } from './badge.component';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [BadgeComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  readonly store = inject(CounterService);
}
`,
      '/src/app/app.component.html': `<div class="card">
  <div class="header">
    <h2>Multi-File Angular IDE</h2>
    <app-badge label="Doubled" [value]="store.doubled()" />
  </div>
  <p>
    Count: <strong>{{ store.count() }}</strong> — compiled in-browser via Rust WASM VFS.
  </p>
  <div class="actions">
    <button (click)="store.inc(1)">+1</button>
    <button (click)="store.inc(5)">+5</button>
    <button class="ghost" (click)="store.reset()">Reset</button>
  </div>
</div>
`,
      '/src/app/app.component.scss': `$accent: #ff7a18;

.card {
  padding: 20px;
  border-radius: 14px;
  border: 1px solid #2e3447;
  background: #141824;
  max-width: 460px;

  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    margin-bottom: 10px;
  }

  h2 {
    margin: 0;
    color: $accent;
    font-size: 1.15rem;
  }

  p {
    color: #c7cde0;
    margin: 0 0 14px;
    line-height: 1.5;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  button {
    padding: 8px 14px;
    border-radius: 8px;
    border: none;
    background: $accent;
    color: #111;
    font-weight: 700;
    cursor: pointer;

    &.ghost {
      background: transparent;
      color: #f3f4f8;
      border: 1px solid #2e3447;
    }
  }
}
`,
    },
  },
  {
    id: 'todo-pipe',
    label: 'Signal Todo + Custom Pipe',
    entry: '/src/main.ts',
    files: {
      '/package.json': `{
  "dependencies": {
    "@angular/core": "21.2.26",
    "@angular/common": "21.2.26",
    "@angular/platform-browser": "21.2.26",
    "@angular/router": "21.2.26",
    "@angular/forms": "21.2.26"
  }
}
`,
      '/tsconfig.json': `{
  "compilerOptions": {
    "target": "ES2022",
    "strict": true,
    "experimentalDecorators": true,
    "baseUrl": ".",
    "paths": {
      "@app/*": ["src/app/*"]
    }
  }
}
`,
      '/src/main.ts': `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';

bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection()],
});
`,
      '/src/styles.scss': `body {
  margin: 0;
  padding: 16px;
  background: #0c0e14;
  color: #f3f4f8;
  font-family: Inter, system-ui, sans-serif;
}
`,
      '/src/app/filter.pipe.ts': `import { Pipe, PipeTransform } from '@angular/core';

export interface TodoItem {
  id: number;
  text: string;
  done: boolean;
}

@Pipe({ name: 'todoFilter', standalone: true })
export class TodoFilterPipe implements PipeTransform {
  transform(items: TodoItem[], mode: 'all' | 'open'): TodoItem[] {
    return mode === 'open' ? items.filter((t) => !t.done) : items;
  }
}
`,
      '/src/app/app.component.ts': `import { Component, signal } from '@angular/core';
import { TodoFilterPipe, TodoItem } from './filter.pipe';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [TodoFilterPipe],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent {
  readonly filterMode = signal<'all' | 'open'>('all');
  readonly items = signal<TodoItem[]>([
    { id: 1, text: 'Compile multi-file VFS in Rust WASM', done: true },
    { id: 2, text: 'Run custom Pipe & Signals in browser', done: false },
  ]);

  add(input: HTMLInputElement) {
    const text = input.value.trim();
    if (!text) return;
    this.items.update((list) => [...list, { id: Date.now(), text, done: false }]);
    console.log('Added todo:', text);
    input.value = '';
  }

  toggle(id: number) {
    this.items.update((list) =>
      list.map((it) => (it.id === id ? { ...it, done: !it.done } : it)),
    );
  }
}
`,
      '/src/app/app.component.html': `<div class="todo-box">
  <div class="top">
    <h3>Signal Todo</h3>
    <button class="pill" (click)="filterMode.set(filterMode() === 'all' ? 'open' : 'all')">
      Filter: {{ filterMode() }}
    </button>
  </div>
  <div class="row">
    <input #box placeholder="New task..." (keyup.enter)="add(box)" />
    <button (click)="add(box)">Add</button>
  </div>
  <ul>
    @for (item of items() | todoFilter: filterMode(); track item.id) {
      <li [class.done]="item.done" (click)="toggle(item.id)">
        {{ item.done ? '✓' : '○' }} {{ item.text }}
      </li>
    }
  </ul>
</div>
`,
      '/src/app/app.component.scss': `.todo-box {
  padding: 18px;
  border-radius: 14px;
  border: 1px solid #2e3447;
  background: #141824;
  max-width: 460px;

  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 12px;
    h3 { margin: 0; }
  }

  .pill {
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid #2e3447;
    background: #1a2030;
    color: #c7cde0;
    cursor: pointer;
  }

  .row {
    display: flex;
    gap: 8px;
    margin-bottom: 12px;

    input {
      flex: 1;
      padding: 8px 10px;
      border-radius: 8px;
      border: 1px solid #2e3447;
      background: #0c0e14;
      color: #fff;
    }

    button {
      padding: 8px 14px;
      border-radius: 8px;
      border: none;
      background: #ff7a18;
      color: #111;
      font-weight: 700;
      cursor: pointer;
    }
  }

  ul {
    padding: 0;
    margin: 0;
  }

  li {
    list-style: none;
    padding: 6px 0;
    cursor: pointer;
    &.done {
      text-decoration: line-through;
      color: #7b849b;
    }
  }
}
`,
    },
  },
  {
    id: 'routing',
    label: 'Mini Router (2 Pages)',
    entry: '/src/main.ts',
    files: {
      '/package.json': `{
  "dependencies": {
    "@angular/core": "21.2.26",
    "@angular/common": "21.2.26",
    "@angular/platform-browser": "21.2.26",
    "@angular/router": "21.2.26",
    "@angular/forms": "21.2.26"
  }
}
`,
      '/tsconfig.json': `{
  "compilerOptions": {
    "target": "ES2022",
    "strict": true,
    "experimentalDecorators": true,
    "baseUrl": ".",
    "paths": {
      "@app/*": ["src/app/*"]
    }
  }
}
`,
      '/src/main.ts': `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { provideRouter, withHashLocation } from '@angular/router';
import { AppComponent } from './app/app.component';
import { routes } from './app/app.routes';

bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection(), provideRouter(routes, withHashLocation())],
});
`,
      '/src/styles.scss': `body {
  margin: 0;
  padding: 16px;
  background: #0c0e14;
  color: #f3f4f8;
  font-family: Inter, system-ui, sans-serif;
}
`,
      '/src/app/home.component.ts': `import { Component } from '@angular/core';

@Component({
  selector: 'app-home',
  standalone: true,
  template: \`
    <div class="panel">
      <h3>Home Route</h3>
      <p>Angular Router running inside a sandboxed Blob + ImportMap iframe.</p>
    </div>
  \`,
  styles: [\`
    .panel { padding: 16px; border-radius: 12px; border: 1px solid #2e3447; background: #141824; }
    h3 { margin-top: 0; color: #ff7a18; }
  \`],
})
export class HomeComponent {}
`,
      '/src/app/about.component.ts': `import { Component } from '@angular/core';

@Component({
  selector: 'app-about',
  standalone: true,
  template: \`
    <div class="panel">
      <h3>About ngrs WASM</h3>
      <p>Compiled 100% client-side with Rust AOT &amp; grass SCSS compiler.</p>
    </div>
  \`,
  styles: [\`
    .panel { padding: 16px; border-radius: 12px; border: 1px solid #2e3447; background: #141824; }
    h3 { margin-top: 0; color: #4ade80; }
  \`],
})
export class AboutComponent {}
`,
      '/src/app/app.routes.ts': `import { Routes } from '@angular/router';
import { HomeComponent } from './home.component';
import { AboutComponent } from './about.component';

export const routes: Routes = [
  { path: '', component: HomeComponent },
  { path: 'about', component: AboutComponent },
  { path: '**', redirectTo: '' },
];
`,
      '/src/app/app.component.ts': `import { Component } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  template: \`
    <nav class="nav">
      <a routerLink="/" routerLinkActive="active" [routerLinkActiveOptions]="{ exact: true }">Home</a>
      <a routerLink="/about" routerLinkActive="active">About</a>
    </nav>
    <router-outlet />
  \`,
  styles: [\`
    .nav { display: flex; gap: 10px; margin-bottom: 14px; }
    .nav a {
      padding: 6px 12px;
      border-radius: 8px;
      border: 1px solid #2e3447;
      color: #c7cde0;
      text-decoration: none;
    }
    .nav a.active {
      background: #ff7a18;
      color: #111;
      font-weight: 700;
      border-color: #ff7a18;
    }
  \`],
})
export class AppComponent {}
`,
    },
  },
];

@Component({
  selector: 'app-playground',
  standalone: true,
  template: `
    <div class="ide-shell">
      <header class="ide-toolbar">
        <div class="ide-title">
          <strong>ngrs WASM IDE</strong>
          <span class="status-badge" [class.ready]="wasmReady()">
            {{ wasmStatus() }}
          </span>
          <span class="cm-badge">Pure AOT (No JIT)</span>
          @if (monacoReady()) {
            <span class="cm-badge">Monaco Editor</span>
          }
          @if (compileMs() !== null) {
            <span class="timing">{{ compileMs() }} ms</span>
          }
          @if (updateMode()) {
            <span class="cm-badge">{{ updateMode() }}</span>
          }
          @if (cloudId()) {
            <span class="cm-badge">R2: {{ cloudId() }}</span>
          }
          @if (cloudStatus()) {
            <span class="timing">{{ cloudStatus() }}</span>
          }
        </div>

        <div class="ide-actions">
          <select [value]="presetId()" (change)="selectPreset($any($event.target).value)">
            @for (p of presets; track p.id) {
              <option [value]="p.id">{{ p.label }}</option>
            }
          </select>
          @if (isHtmlFile()) {
            <button type="button" class="btn-ghost" (click)="formatActiveHtml()" [disabled]="!wasmReady()">
              Format HTML
            </button>
          }
          <button type="button" class="btn-ghost" (click)="saveToCloud()" [disabled]="savingCloud()">
            {{ savingCloud() ? 'Saving...' : (cloudId() && canEditCloud() ? 'Update R2' : 'Save R2') }}
          </button>
          @if (cloudId()) {
            <button type="button" class="btn-ghost" (click)="forkInCloud()" [disabled]="savingCloud()">
              Fork
            </button>
          }
          <button type="button" class="btn-ghost" (click)="shareWorkspace()">
            {{ copiedShare() ? 'Copied URL!' : 'Share' }}
          </button>
          <button type="button" class="btn-ghost" (click)="resetWorkspace()">
            Reset
          </button>
          <button type="button" class="btn-run" (click)="compileNow()" [disabled]="!wasmReady()">
            Compile &amp; Run
          </button>
        </div>
      </header>

      <div class="ide-body">
        <!-- Left Sidebar: File Explorer -->
        <aside class="explorer">
          <div class="explorer-head">
            <span>EXPLORER</span>
            <div class="explorer-head-btns">
              <button type="button" class="icon-btn" title="Collapse/Expand all folders" (click)="toggleCollapseAll()">
                {{ collapsedDirs().size > 0 ? '⊞' : '⊟' }}
              </button>
              <button type="button" class="icon-btn" title="New file" (click)="toggleNewFile()">+</button>
            </div>
          </div>

          @if (creatingFile()) {
            <div class="new-file-box">
              <input
                type="text"
                [value]="newFilePath()"
                (input)="newFilePath.set($any($event.target).value)"
                (keyup.enter)="confirmNewFile()"
                (keyup.escape)="creatingFile.set(false)"
                placeholder="/src/app/widget.component.ts"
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
                  >
                    +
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
                  <span class="file-dot" [attr.data-ext]="fileExt(node.path)"></span>
                  <span class="file-name">{{ node.name }}</span>
                  @if (diagCountForFile(node.path) > 0) {
                    <span class="err-pill">{{ diagCountForFile(node.path) }}</span>
                  }
                  @if (node.path !== '/src/main.ts' && node.path !== '/tsconfig.json' && node.path !== '/package.json') {
                    <button
                      type="button"
                      class="file-act"
                      title="Rename file"
                      (click)="startRename(node.path, $event)"
                    >
                      ✎
                    </button>
                    <button
                      type="button"
                      class="file-del"
                      title="Delete file"
                      (click)="deleteFile(node.path, $event)"
                    >
                      ×
                    </button>
                  }
                </div>
              }
            }
          </div>

          <div class="deps-panel">
            <div class="explorer-head">
              <span>DEPENDENCIES</span>
            </div>
            <div class="new-file-box">
              <input
                type="text"
                [value]="pkgInput()"
                (input)="pkgInput.set($any($event.target).value)"
                (keyup.enter)="addPackage()"
                placeholder="dayjs, lucide-angular..."
              />
              <button type="button" (click)="addPackage()" [disabled]="addingPkg()">
                {{ addingPkg() ? '...' : '+' }}
              </button>
            </div>
            <div class="deps-list">
              @for (dep of customDeps(); track dep.name) {
                <div class="dep-row">
                  <span class="dep-name" [title]="dep.name + '@' + dep.version">{{ dep.name }}</span>
                  <span class="dep-ver">{{ dep.version }}</span>
                  <button type="button" class="file-del" (click)="removePackage(dep.name)">×</button>
                </div>
              }
            </div>
          </div>
        </aside>

        <!-- Center Pane: Multi-tab Editor -->
        <section class="editor-pane">
          <div class="tab-bar">
            @for (tab of openTabs(); track tab) {
              <div
                class="tab"
                [class.active]="activePath() === tab"
                (click)="openFile(tab)"
              >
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
                [value]="activeFileContent()"
                (input)="onFallbackInput($any($event.target).value)"
              ></textarea>
            }
          </div>
        </section>

        <!-- Right Pane: Preview / Console / Emitted JS / Diagnostics -->
        <section class="output-pane">
          <div class="tab-bar">
            <button type="button" class="out-tab" [class.active]="activeOut() === 'preview'" (click)="activeOut.set('preview')">
              Preview
            </button>
            <button type="button" class="out-tab" [class.active]="activeOut() === 'console'" (click)="activeOut.set('console')">
              Console ({{ consoleLogs().length }})
            </button>
            <button type="button" class="out-tab" [class.active]="activeOut() === 'js'" (click)="activeOut.set('js')">
              Emitted JS
            </button>
            <button type="button" class="out-tab" [class.active]="activeOut() === 'diag'" (click)="activeOut.set('diag')">
              Diagnostics ({{ diagnostics().length }})
            </button>
          </div>

          <div class="out-body">
            @if (previewHtml(); as docHtml) {
              <iframe
                #previewFrame
                class="preview-frame"
                [class.hidden]="activeOut() !== 'preview'"
                [srcdoc]="docHtml"
                sandbox="allow-scripts"
              ></iframe>
            } @else if (activeOut() === 'preview') {
              <div class="empty-msg">Waiting for compilation...</div>
            }
            @if (activeOut() === 'console') {
              <div class="console-pane">
                <div class="console-bar">
                  <span>Iframe Console</span>
                  <button type="button" class="btn-mini" (click)="consoleLogs.set([])">Clear</button>
                </div>
                @if (consoleLogs().length === 0) {
                  <div class="empty-msg">No console output yet.</div>
                } @else {
                  @for (c of consoleLogs(); track $index) {
                    <div class="console-line" [attr.data-level]="c.level">
                      <span class="c-time">{{ c.time }}</span>
                      <span class="c-lvl">[{{ c.level }}]</span>
                      <span class="c-text">{{ c.text }}</span>
                    </div>
                  }
                }
              </div>
            } @else if (activeOut() === 'js') {
              <pre class="code-out">{{ activeEmittedJs() }}</pre>
            } @else {
              <div class="diag-list">
                @if (diagnostics().length === 0) {
                  <div class="diag-ok">0 diagnostics — all files compiled cleanly.</div>
                } @else {
                  @for (d of diagnostics(); track $index) {
                    <div class="diag-item" (click)="jumpToDiagnostic(d)">
                      <span class="diag-code">[{{ d.code }}]</span>
                      @if (d.file) {
                        <span class="diag-loc">{{ d.file }}:{{ d.line || 1 }}:{{ d.col || 1 }}</span>
                      }
                      <span>{{ d.message }}</span>
                    </div>
                  }
                }
              </div>
            }
          </div>
        </section>
      </div>
    </div>
  `,
  styles: `
    .ide-shell {
      display: flex;
      flex-direction: column;
      height: calc(100vh - 76px);
      min-height: 620px;
      padding: 12px 16px 16px;
      max-width: 1600px;
      margin: 0 auto;
      gap: 10px;
    }
    .ide-toolbar {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      align-items: center;
      gap: 10px;
    }
    .ide-title {
      display: flex;
      align-items: center;
      gap: 8px;
      font-size: 1rem;
    }
    .status-badge, .cm-badge {
      font-size: 0.74rem;
      padding: 3px 9px;
      border-radius: 999px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text-muted);
    }
    .status-badge.ready {
      border-color: rgba(34, 197, 94, 0.4);
      color: #4ade80;
      background: rgba(34, 197, 94, 0.1);
    }
    .cm-badge {
      border-color: rgba(96, 165, 250, 0.35);
      color: #93c5fd;
    }
    .timing {
      font-size: 0.78rem;
      font-weight: 600;
      color: var(--accent);
    }
    .ide-actions {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
      align-items: center;
    }
    select, .btn-ghost, .btn-run {
      padding: 6px 11px;
      border-radius: 8px;
      font-size: 0.82rem;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text);
      cursor: pointer;
    }
    .btn-run {
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      color: #111;
      font-weight: 700;
      border: none;
    }
    .btn-ghost:disabled, .btn-run:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }

    .ide-body {
      flex: 1;
      min-height: 0;
      display: grid;
      grid-template-columns: 230px minmax(0, 1.15fr) minmax(0, 1fr);
      gap: 10px;
    }
    @media (max-width: 1060px) {
      .ide-shell { height: auto; }
      .ide-body { grid-template-columns: 1fr; }
      .editor-pane, .output-pane { min-height: 460px; }
    }

    .explorer, .editor-pane, .output-pane {
      display: flex;
      flex-direction: column;
      min-height: 0;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--bg-card);
      overflow: hidden;
    }

    .explorer-head {
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding: 8px 12px;
      font-size: 0.72rem;
      font-weight: 700;
      letter-spacing: 0.06em;
      color: var(--text-muted);
      border-bottom: 1px solid var(--border);
      background: var(--bg-soft);
    }
    .explorer-head-btns {
      display: flex;
      gap: 4px;
    }
    .icon-btn {
      width: 22px;
      height: 22px;
      border-radius: 6px;
      border: 1px solid var(--border);
      background: transparent;
      color: var(--text);
      cursor: pointer;
      line-height: 1;
    }
    .new-file-box {
      display: flex;
      gap: 4px;
      padding: 6px 8px;
      border-bottom: 1px solid var(--border);
      background: #0c0e14;
    }
    .new-file-box input {
      flex: 1;
      min-width: 0;
      padding: 4px 6px;
      border-radius: 4px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text);
      font-size: 0.76rem;
    }
    .new-file-box button {
      padding: 4px 8px;
      border-radius: 4px;
      border: none;
      background: var(--accent);
      color: #111;
      font-weight: 700;
      font-size: 0.74rem;
      cursor: pointer;
    }

    .tree-list {
      flex: 1;
      overflow: auto;
      padding: 6px 0;
      font-size: 0.8rem;
    }
    .deps-panel {
      border-top: 1px solid var(--border);
      display: flex;
      flex-direction: column;
      max-height: 180px;
    }
    .deps-list {
      overflow: auto;
      padding: 4px 8px;
      font-size: 0.76rem;
    }
    .dep-row {
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 3px 2px;
      color: #c7cde0;
    }
    .dep-row:hover .file-del { opacity: 1; }
    .dep-name {
      flex: 1;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .dep-ver {
      color: var(--text-muted);
      font-size: 0.7rem;
      font-family: ui-monospace, monospace;
    }
    .tree-dir {
      display: flex;
      align-items: center;
      gap: 5px;
      padding-top: 5px;
      padding-bottom: 5px;
      padding-right: 8px;
      color: var(--text-muted);
      font-weight: 600;
      font-size: 0.76rem;
      user-select: none;
      cursor: pointer;
    }
    .tree-dir:hover {
      background: rgba(255, 255, 255, 0.04);
      color: var(--text);
    }
    .dir-chevron {
      width: 10px;
      font-size: 0.7rem;
      display: inline-block;
    }
    .dir-name {
      flex: 1;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .dir-add, .file-act {
      opacity: 0;
      background: none;
      border: none;
      color: var(--text-muted);
      cursor: pointer;
      font-size: 0.8rem;
      padding: 0 3px;
    }
    .tree-dir:hover .dir-add, .tree-file:hover .file-act { opacity: 1; }
    .dir-add:hover, .file-act:hover { color: var(--accent); }
    .tree-file {
      display: flex;
      align-items: center;
      gap: 6px;
      padding-top: 5px;
      padding-bottom: 5px;
      padding-right: 8px;
      cursor: pointer;
      color: #c7cde0;
    }
    .tree-file:hover {
      background: rgba(255, 255, 255, 0.04);
    }
    .tree-file.active {
      background: rgba(255, 122, 24, 0.14);
      color: #fff;
      font-weight: 600;
    }
    .file-dot {
      width: 7px;
      height: 7px;
      border-radius: 50%;
      flex-shrink: 0;
      background: #94a3b8;
    }
    .file-dot[data-ext='ts'] { background: #3b82f6; }
    .file-dot[data-ext='html'] { background: #f97316; }
    .file-dot[data-ext='scss'], .file-dot[data-ext='css'] { background: #ec4899; }
    .file-dot[data-ext='json'] { background: #eab308; }
    .file-name {
      flex: 1;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .err-pill {
      font-size: 0.68rem;
      padding: 0 5px;
      border-radius: 999px;
      background: rgba(248, 113, 113, 0.2);
      color: #f87171;
    }
    .file-del {
      opacity: 0;
      background: none;
      border: none;
      color: var(--text-muted);
      cursor: pointer;
      font-size: 0.9rem;
      padding: 0 2px;
    }
    .tree-file:hover .file-del { opacity: 1; }
    .file-del:hover { color: #f87171; }

    .tab-bar {
      display: flex;
      overflow-x: auto;
      background: var(--bg-soft);
      border-bottom: 1px solid var(--border);
    }
    .tab, .out-tab {
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 8px 12px;
      font-size: 0.78rem;
      border: none;
      border-right: 1px solid var(--border);
      background: transparent;
      color: var(--text-muted);
      cursor: pointer;
      white-space: nowrap;
    }
    .tab.active, .out-tab.active {
      color: var(--text);
      background: var(--bg-card);
      box-shadow: inset 0 -2px 0 var(--accent);
    }
    .tab-close {
      border: none;
      background: transparent;
      color: var(--text-muted);
      cursor: pointer;
      padding: 0 2px;
      font-size: 0.85rem;
    }
    .tab-close:hover { color: #f87171; }
    .breadcrumb {
      padding: 4px 12px;
      font-size: 0.72rem;
      color: var(--text-muted);
      border-bottom: 1px solid var(--border);
      background: #0f121b;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    }
    .editor-host {
      flex: 1;
      min-height: 0;
      position: relative;
      display: flex;
    }
    .cm-container {
      flex: 1;
      min-width: 0;
      min-height: 0;
      height: 100%;
      overflow: hidden;
    }
    .fallback-editor {
      position: absolute;
      inset: 0;
      z-index: 2;
      flex: 1;
      width: 100%;
      border: none;
      outline: none;
      resize: none;
      padding: 12px;
      background: #0c0e14;
      color: #e6e9f2;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 13px;
      line-height: 1.5;
      tab-size: 2;
    }

    .out-body {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
      overflow: auto;
    }
    .preview-frame {
      flex: 1;
      width: 100%;
      height: 100%;
      border: none;
      background: #0c0e14;
    }
    .preview-frame.hidden { display: none; }
    .console-pane {
      flex: 1;
      display: flex;
      flex-direction: column;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 0.78rem;
    }
    .console-bar {
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding: 6px 12px;
      border-bottom: 1px solid var(--border);
      color: var(--text-muted);
    }
    .btn-mini {
      padding: 2px 8px;
      border-radius: 4px;
      border: 1px solid var(--border);
      background: transparent;
      color: var(--text-muted);
      cursor: pointer;
      font-size: 0.72rem;
    }
    .console-line {
      padding: 5px 12px;
      border-bottom: 1px solid rgba(255, 255, 255, 0.04);
      white-space: pre-wrap;
      word-break: break-word;
    }
    .console-line[data-level='error'] { color: #f87171; background: rgba(248, 113, 113, 0.06); }
    .console-line[data-level='warn'] { color: #fbbf24; }
    .console-line[data-level='info'] { color: #60a5fa; }
    .c-time { color: var(--text-muted); margin-right: 6px; }
    .c-lvl { font-weight: 700; margin-right: 6px; }

    .code-out {
      flex: 1;
      margin: 0;
      padding: 12px;
      background: #0c0e14;
      color: #d7deef;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 12.5px;
      line-height: 1.5;
      overflow: auto;
      white-space: pre-wrap;
      word-break: break-word;
    }
    .diag-list { padding: 12px; font-size: 0.84rem; }
    .diag-ok { color: #4ade80; }
    .diag-item {
      padding: 8px 10px;
      border-radius: 8px;
      border: 1px solid rgba(248, 113, 113, 0.35);
      background: rgba(248, 113, 113, 0.08);
      color: #fca5a5;
      margin-bottom: 8px;
      font-family: ui-monospace, SFMono-Regular, monospace;
      cursor: pointer;
    }
    .diag-code { font-weight: 700; margin-right: 8px; }
    .diag-loc { color: #93c5fd; margin-right: 8px; }
    .empty-msg { padding: 14px; color: var(--text-muted); font-size: 0.84rem; }
  `,
})
export class PlaygroundComponent implements OnInit, AfterViewInit, OnDestroy {
  @ViewChild('monacoHost') monacoHostRef?: ElementRef<HTMLDivElement>;
  @ViewChild('previewFrame') previewFrameRef?: ElementRef<HTMLIFrameElement>;

  private readonly platformId = inject(PLATFORM_ID);
  private readonly sanitizer = inject(DomSanitizer);

  readonly presets = PRESETS;
  readonly presetId = signal(PRESETS[0].id);
  readonly files = signal<Record<string, string>>({ ...PRESETS[0].files });
  readonly openTabs = signal<string[]>(['/src/app/app.component.ts', '/src/app/app.component.html', '/src/app/badge.component.ts']);
  readonly activePath = signal('/src/app/app.component.ts');
  readonly activeOut = signal<'preview' | 'console' | 'js' | 'diag'>('preview');

  readonly wasmReady = signal(false);
  readonly wasmStatus = signal('Loading WASM...');
  readonly monacoReady = signal(false);
  readonly compileMs = signal<number | null>(null);
  readonly updateMode = signal<string>('');
  readonly emittedFiles = signal<Record<string, string>>({});
  readonly compiledStyles = signal<Record<string, string>>({});
  readonly diagnostics = signal<WorkspaceDiag[]>([]);
  readonly consoleLogs = signal<ConsoleEntry[]>([]);
  readonly previewHtml = signal<SafeHtml | null>(null);

  readonly creatingFile = signal(false);
  readonly newFilePath = signal('/src/app/widget.component.ts');
  readonly renamingPath = signal<string | null>(null);
  readonly renameDraft = signal('');
  readonly collapsedDirs = signal<Set<string>>(new Set());
  readonly copiedShare = signal(false);
  readonly pkgInput = signal('');
  readonly addingPkg = signal(false);
  readonly cloudId = signal<string | null>(null);
  readonly cloudStatus = signal('');
  readonly savingCloud = signal(false);
  readonly canEditCloud = signal(false);

  private readonly linkedPkgCache = new Map<string, string>();
  private readonly vendorJsCache = new Map<string, string>();

  private wasmMod: any = null;
  private blobUrls: string[] = [];
  private debounceTimer: any = null;
  private messageListener: ((ev: MessageEvent) => void) | null = null;
  private prevNonHmrJs = new Map<string, string>();
  private prevHmrUpdates = new Map<string, string>();
  private prevGlobalCss = '';
  private hasBootedIframe = false;
  private hmrSeq = 0;

  // Monaco Editor runtime handles
  private monacoApi: any = null;
  private monacoEditor: any = null;
  private monacoModels = new Map<string, any>();
  private isApplyingDocToMonaco = false;

  readonly activeFileContent = computed(() => this.files()[this.activePath()] ?? '');
  readonly isHtmlFile = computed(() => this.activePath().endsWith('.html'));

  readonly activeEmittedJs = computed(() => {
    const p = this.activePath();
    const emitted = this.emittedFiles();
    const styles = this.compiledStyles();
    if (p.endsWith('.scss') || p.endsWith('.css')) {
      return styles[p] ?? '/* No CSS emitted for this file */';
    }
    const jsPath = p.replace(/\.(mts|ts)$/, '.js');
    return emitted[jsPath] ?? emitted['/src/app/app.component.js'] ?? '// No JS emitted for this file';
  });

  readonly customDeps = computed<Array<{ name: string; version: string }>>(() => {
    const raw = this.files()['/package.json'];
    if (!raw) return [];
    try {
      const deps = JSON.parse(raw)?.dependencies ?? {};
      const coreBuiltins = new Set([
        '@angular/core',
        '@angular/common',
        '@angular/platform-browser',
        '@angular/router',
        '@angular/forms',
        'rxjs',
        'tslib',
      ]);
      return Object.entries(deps)
        .filter(([name]) => !coreBuiltins.has(name))
        .map(([name, version]) => ({ name, version: String(version) }));
    } catch {
      return [];
    }
  });

  async addPackage() {
    const raw = this.pkgInput().trim();
    if (!raw || this.addingPkg()) return;
    this.addingPkg.set(true);
    try {
      let name = raw;
      let version = '';
      const atIdx = raw.lastIndexOf('@');
      if (atIdx > 0) {
        name = raw.slice(0, atIdx);
        version = raw.slice(atIdx + 1);
      }
      if (!version) {
        try {
          const res = await fetch(`https://registry.npmjs.org/${encodeURIComponent(name)}/latest`);
          if (res.ok) {
            const data = await res.json();
            version = data?.version || 'latest';
          } else {
            version = 'latest';
          }
        } catch {
          version = 'latest';
        }
      }
      const pkgRaw = this.files()['/package.json'] || '{"dependencies":{}}';
      const pkg = JSON.parse(pkgRaw);
      pkg.dependencies = pkg.dependencies || {};
      pkg.dependencies[name] = version;
      const nextJson = JSON.stringify(pkg, null, 2) + '\n';
      this.files.update((m) => ({ ...m, '/package.json': nextJson }));
      if (this.activePath() === '/package.json') {
        this.syncEditorDocument('/package.json');
      }
      this.pkgInput.set('');
      this.persistWorkspace();
      this.hasBootedIframe = false;
      this.compileNow();
    } finally {
      this.addingPkg.set(false);
    }
  }

  removePackage(name: string) {
    try {
      const pkgRaw = this.files()['/package.json'] || '{"dependencies":{}}';
      const pkg = JSON.parse(pkgRaw);
      if (pkg.dependencies) delete pkg.dependencies[name];
      const nextJson = JSON.stringify(pkg, null, 2) + '\n';
      this.files.update((m) => ({ ...m, '/package.json': nextJson }));
      if (this.activePath() === '/package.json') {
        this.syncEditorDocument('/package.json');
      }
      this.persistWorkspace();
      this.hasBootedIframe = false;
      this.compileNow();
    } catch {}
  }

  readonly treeNodes = computed<TreeNode[]>(() => {
    const collapsed = this.collapsedDirs();
    const allPaths = Object.keys(this.files()).sort((a, b) => {
      const aParts = a.split('/').filter(Boolean);
      const bParts = b.split('/').filter(Boolean);
      const minLen = Math.min(aParts.length, bParts.length);
      for (let i = 0; i < minLen; i++) {
        if (aParts[i] !== bParts[i]) {
          const aIsDir = i < aParts.length - 1;
          const bIsDir = i < bParts.length - 1;
          if (aIsDir !== bIsDir) return aIsDir ? -1 : 1;
          return aParts[i].localeCompare(bParts[i]);
        }
      }
      return aParts.length - bParts.length;
    });

    const isHiddenByAncestor = (path: string, depthLimit?: number): boolean => {
      const parts = path.split('/').filter(Boolean);
      const limit = depthLimit ?? parts.length - 1;
      for (let i = 0; i < limit; i++) {
        const anc = '/' + parts.slice(0, i + 1).join('/');
        if (collapsed.has(anc)) return true;
      }
      return false;
    };

    const seenDirs = new Set<string>();
    const nodes: TreeNode[] = [];
    for (const fullPath of allPaths) {
      const parts = fullPath.split('/').filter(Boolean);
      for (let i = 0; i < parts.length - 1; i++) {
        const dirPath = '/' + parts.slice(0, i + 1).join('/');
        if (!seenDirs.has(dirPath)) {
          seenDirs.add(dirPath);
          if (!isHiddenByAncestor(dirPath, i)) {
            nodes.push({ path: dirPath, name: parts[i], depth: i, isDir: true });
          }
        }
      }
      if (!isHiddenByAncestor(fullPath)) {
        nodes.push({
          path: fullPath,
          name: parts[parts.length - 1] || fullPath,
          depth: Math.max(0, parts.length - 1),
          isDir: false,
        });
      }
    }
    return nodes;
  });

  isDirCollapsed(dirPath: string): boolean {
    return this.collapsedDirs().has(dirPath);
  }

  toggleDir(dirPath: string) {
    this.collapsedDirs.update((prev) => {
      const next = new Set(prev);
      if (next.has(dirPath)) next.delete(dirPath);
      else next.add(dirPath);
      return next;
    });
  }

  toggleCollapseAll() {
    if (this.collapsedDirs().size > 0) {
      this.collapsedDirs.set(new Set());
      return;
    }
    const allDirs = new Set<string>();
    for (const fullPath of Object.keys(this.files())) {
      const parts = fullPath.split('/').filter(Boolean);
      for (let i = 0; i < parts.length - 1; i++) {
        allDirs.add('/' + parts.slice(0, i + 1).join('/'));
      }
    }
    this.collapsedDirs.set(allDirs);
  }

  startNewFileInDir(dirPath: string, ev: Event) {
    ev.stopPropagation();
    this.collapsedDirs.update((prev) => {
      const next = new Set(prev);
      next.delete(dirPath);
      return next;
    });
    this.newFilePath.set(`${dirPath}/new-file.ts`);
    this.creatingFile.set(true);
  }

  startRename(path: string, ev: Event) {
    ev.stopPropagation();
    if (path === '/src/main.ts' || path === '/tsconfig.json') return;
    this.renamingPath.set(path);
    this.renameDraft.set(path);
  }

  confirmRename() {
    const oldPath = this.renamingPath();
    if (!oldPath) return;
    let nextPath = this.renameDraft().trim().replace(/\\/g, '/');
    if (!nextPath) {
      this.renamingPath.set(null);
      return;
    }
    if (!nextPath.startsWith('/')) nextPath = '/' + nextPath;
    if (nextPath === oldPath || nextPath in this.files()) {
      this.renamingPath.set(null);
      return;
    }
    const content = this.files()[oldPath] ?? '';
    this.files.update((map) => {
      const copy = { ...map };
      delete copy[oldPath];
      copy[nextPath] = content;
      return copy;
    });
    this.monacoModels.get(oldPath)?.dispose?.();
    this.monacoModels.delete(oldPath);
    this.openTabs.update((tabs) => tabs.map((t) => (t === oldPath ? nextPath : t)));
    if (this.activePath() === oldPath) {
      this.activePath.set(nextPath);
      this.syncEditorDocument(nextPath);
    }
    this.renamingPath.set(null);
    this.persistWorkspace();
    this.compileNow();
  }

  async ngOnInit() {
    if (!isPlatformBrowser(this.platformId)) return;

    await this.restoreFromUrlOrStorage();
    if (this.monacoEditor) {
      this.syncEditorDocument(this.activePath());
    }

    this.messageListener = (ev: MessageEvent) => {
      if (ev.data && ev.data.source === 'ngrs-pg-console') {
        const time = new Date().toLocaleTimeString('en-US', { hour12: false });
        this.consoleLogs.update((prev) => [
          ...prev.slice(-199),
          { level: ev.data.level || 'log', text: String(ev.data.text ?? ''), time },
        ]);
      }
    };
    window.addEventListener('message', this.messageListener);

    try {
      const modUrl = (globalThis.location?.origin ?? '') + '/wasm/ngrs_wasm.js';
      const mod = await import(/* @vite-ignore */ modUrl);
      await mod.default('/wasm/ngrs_wasm_bg.wasm');
      this.wasmMod = mod;
      this.wasmReady.set(true);
      this.wasmStatus.set('Rust WASM Ready');
      this.compileNow();
    } catch (err: any) {
      this.wasmStatus.set('WASM Load Error');
      this.diagnostics.set([
        { code: -1, category: 'error', message: err?.message || String(err) },
      ]);
    }
  }

  ngAfterViewInit() {
    if (!isPlatformBrowser(this.platformId)) return;
    this.initMonaco().catch((err) => {
      console.warn('[ngrs playground] Monaco load failed, using fallback editor:', err);
    });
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
        const script = document.createElement('script');
        script.src = `${vsBase}/loader.js`;
        script.async = true;
        script.onload = () => resolve();
        script.onerror = (e) => reject(e);
        document.head.appendChild(script);
      });
    }

    const monaco = await new Promise<any>((resolve, reject) => {
      try {
        win.require.config({ paths: { vs: vsBase } });
        win.require(['vs/editor/editor.main'], (m: any) => resolve(m), reject);
      } catch (e) {
        reject(e);
      }
    });

    this.monacoApi = monaco;

    monaco.languages.typescript.typescriptDefaults.setDiagnosticsOptions({
      noSemanticValidation: true,
      noSyntaxValidation: true,
    });

    monaco.editor.defineTheme('ngrs-dark', {
      base: 'vs-dark',
      inherit: true,
      rules: [
        { token: 'keyword', foreground: 'FF7A18' },
        { token: 'type.identifier', foreground: '60A5FA' },
        { token: 'string', foreground: '4ADE80' },
        { token: 'comment', foreground: '64748B', fontStyle: 'italic' },
      ],
      colors: {
        'editor.background': '#0c0e14',
        'editor.lineHighlightBackground': '#141926',
        'editorCursor.foreground': '#ff7a18',
        'editorLineNumber.foreground': '#475569',
        'editorLineNumber.activeForeground': '#e2e8f0',
        'editor.selectionBackground': '#ff7a1833',
      },
    });

    const initialModel = this.getOrCreateModel(this.activePath());
    this.monacoEditor = monaco.editor.create(hostEl, {
      model: initialModel,
      theme: 'ngrs-dark',
      automaticLayout: true,
      fontSize: 13,
      lineHeight: 20,
      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
      minimap: { enabled: false },
      tabSize: 2,
      insertSpaces: true,
      scrollBeyondLastLine: false,
      bracketPairColorization: { enabled: true },
      padding: { top: 10, bottom: 10 },
    });

    this.monacoEditor.onDidChangeModelContent(() => {
      if (this.isApplyingDocToMonaco) return;
      const model = this.monacoEditor.getModel();
      const val = model?.getValue() ?? '';
      this.updateFileContent(this.activePath(), val);
    });

    this.monacoReady.set(true);
    this.monacoEditor.layout();
    this.syncEditorDiagnostics();
  }

  private languageForPath(path: string): string {
    if (path.endsWith('.html')) return 'html';
    if (path.endsWith('.scss')) return 'scss';
    if (path.endsWith('.css')) return 'css';
    if (path.endsWith('.json')) return 'json';
    if (path.endsWith('.js') || path.endsWith('.mjs')) return 'javascript';
    return 'typescript';
  }

  private getOrCreateModel(path: string) {
    if (!this.monacoApi) return null;
    const existing = this.monacoModels.get(path);
    const content = this.files()[path] ?? '';
    const lang = this.languageForPath(path);
    if (existing) {
      if (existing.getValue() !== content) {
        this.isApplyingDocToMonaco = true;
        try {
          existing.setValue(content);
        } finally {
          this.isApplyingDocToMonaco = false;
        }
      }
      this.monacoApi.editor.setModelLanguage(existing, lang);
      return existing;
    }
    const uri = this.monacoApi.Uri.parse(`file://${path}`);
    const model =
      this.monacoApi.editor.getModel(uri) ||
      this.monacoApi.editor.createModel(content, lang, uri);
    this.monacoModels.set(path, model);
    return model;
  }

  private syncEditorDocument(path: string) {
    if (!this.monacoEditor || !this.monacoApi) return;
    const model = this.getOrCreateModel(path);
    if (model && this.monacoEditor.getModel() !== model) {
      this.monacoEditor.setModel(model);
    }
    this.syncEditorDiagnostics();
  }

  private syncEditorDiagnostics() {
    if (!this.monacoApi) return;
    const allDiags = this.diagnostics();
    const byFile = new Map<string, any[]>();
    for (const d of allDiags) {
      if (!d.file) continue;
      const line = Math.max(1, d.line ?? 1);
      const col = Math.max(1, d.col ?? 1);
      const endLine = Math.max(line, d.endLine ?? line);
      const endCol = Math.max(col + 1, d.endCol ?? col + 1);
      const list = byFile.get(d.file) ?? [];
      list.push({
        startLineNumber: line,
        startColumn: col,
        endLineNumber: endLine,
        endColumn: endCol,
        severity:
          d.category === 'warning'
            ? this.monacoApi.MarkerSeverity.Warning
            : this.monacoApi.MarkerSeverity.Error,
        message: `[${d.code}] ${d.message}`,
      });
      byFile.set(d.file, list);
    }

    for (const path of Object.keys(this.files())) {
      const model = this.monacoModels.get(path);
      if (model) {
        this.monacoApi.editor.setModelMarkers(
          model,
          'ngrs-wasm',
          byFile.get(path) ?? [],
        );
      }
    }
  }

  jumpToDiagnostic(d: WorkspaceDiag) {
    if (!d.file) return;
    this.openFile(d.file);
    if (this.monacoEditor && d.line) {
      this.monacoEditor.revealLineInCenter(d.line);
      this.monacoEditor.setPosition({
        lineNumber: d.line,
        column: Math.max(1, d.col ?? 1),
      });
      this.monacoEditor.focus();
    }
  }

  selectPreset(id: string) {
    const found = PRESETS.find((p) => p.id === id);
    if (!found) return;
    this.hasBootedIframe = false;
    this.presetId.set(found.id);
    this.files.set({ ...found.files });
    const firstTabs = Object.keys(found.files).filter((f) => f.includes('app.component') || f === '/src/main.ts').slice(0, 3);
    this.openTabs.set(firstTabs.length > 0 ? firstTabs : [Object.keys(found.files)[0]]);
    const nextActive = found.files['/src/app/app.component.ts']
      ? '/src/app/app.component.ts'
      : Object.keys(found.files)[0];
    this.activePath.set(nextActive);
    this.syncEditorDocument(nextActive);
    this.persistWorkspace();
    this.compileNow();
  }

  openFile(path: string) {
    if (!(path in this.files())) return;
    if (!this.openTabs().includes(path)) {
      this.openTabs.update((tabs) => [...tabs, path]);
    }
    this.activePath.set(path);
    this.syncEditorDocument(path);
  }

  closeTab(path: string, ev: Event) {
    ev.stopPropagation();
    const remaining = this.openTabs().filter((t) => t !== path);
    if (remaining.length === 0) return;
    this.openTabs.set(remaining);
    if (this.activePath() === path) {
      const next = remaining[remaining.length - 1];
      this.activePath.set(next);
      this.syncEditorDocument(next);
    }
  }

  toggleNewFile() {
    this.creatingFile.update((v) => !v);
  }

  confirmNewFile() {
    let raw = this.newFilePath().trim().replace(/\\/g, '/');
    if (!raw) return;
    if (!raw.startsWith('/')) raw = '/' + raw;
    if (raw in this.files()) {
      this.creatingFile.set(false);
      this.openFile(raw);
      return;
    }
    const stub = raw.endsWith('.ts')
      ? `export const value = 'hello from ${this.baseName(raw)}';\n`
      : raw.endsWith('.html')
        ? `<div>New template</div>\n`
        : '';
    this.files.update((map) => ({ ...map, [raw]: stub }));
    this.creatingFile.set(false);
    this.openFile(raw);
    this.persistWorkspace();
  }

  deleteFile(path: string, ev: Event) {
    ev.stopPropagation();
    if (path === '/src/main.ts') return;
    this.files.update((map) => {
      const copy = { ...map };
      delete copy[path];
      return copy;
    });
    const remainingTabs = this.openTabs().filter((t) => t !== path);
    const fallback = remainingTabs[0] || Object.keys(this.files())[0];
    this.openTabs.set(remainingTabs.length ? remainingTabs : [fallback]);
    if (this.activePath() === path) {
      this.activePath.set(fallback);
      this.syncEditorDocument(fallback);
    }
    this.persistWorkspace();
    this.compileNow();
  }

  onFallbackInput(val: string) {
    this.updateFileContent(this.activePath(), val);
  }

  private updateFileContent(path: string, val: string) {
    this.files.update((map) => ({ ...map, [path]: val }));
    this.persistWorkspace();
    if (this.debounceTimer) clearTimeout(this.debounceTimer);
    this.debounceTimer = setTimeout(() => this.compileNow(), 320);
  }

  formatActiveHtml() {
    if (!this.wasmMod || !this.isHtmlFile()) return;
    const formatted = this.wasmMod.format_angular_html(this.activeFileContent());
    this.files.update((map) => ({ ...map, [this.activePath()]: formatted }));
    this.syncEditorDocument(this.activePath());
    this.persistWorkspace();
    this.compileNow();
  }

  compileNow() {
    if (!this.wasmMod) return;
    const t0 = performance.now();
    const raw = this.wasmMod.compile_workspace(
      JSON.stringify({ files: this.files(), hmr: true }),
    );
    const elapsed = Math.round((performance.now() - t0) * 10) / 10;
    this.compileMs.set(elapsed);

    const parsed: WorkspaceCompileResult = JSON.parse(raw);
    this.emittedFiles.set(parsed.emittedFiles || {});
    this.compiledStyles.set(parsed.styles || {});
    this.diagnostics.set(parsed.diagnostics || []);
    this.syncEditorDiagnostics();

    const entryJs = parsed.emittedFiles?.['/src/main.js'];
    if (entryJs) {
      this.applyCompileResult(
        parsed.emittedFiles,
        parsed.hmrUpdates || {},
        parsed.styles || {},
      );
    }
  }

  private applyCompileResult(
    emitted: Record<string, string>,
    hmrUpdates: Record<string, string>,
    styles: Record<string, string>,
  ) {
    const availableJs = new Set(Object.keys(emitted));
    const hmrJsFiles = new Set(
      Object.keys(hmrUpdates).map((k) =>
        k.split('@')[0].replace(/\.(mts|ts)$/, '.js'),
      ),
    );

    const nextNonHmr = new Map<string, string>();
    for (const [jsPath, code] of Object.entries(emitted)) {
      if (!hmrJsFiles.has(jsPath)) {
        nextNonHmr.set(jsPath, code);
      }
    }

    const globalCss = Object.entries(styles)
      .filter(([p]) => p === '/src/styles.scss' || p === '/src/styles.css')
      .map(([, css]) => css)
      .join('\n');

    const rewrittenHmr: Record<string, string> = {};
    for (const [id, code] of Object.entries(hmrUpdates)) {
      const jsPath = id.split('@')[0].replace(/\.(mts|ts)$/, '.js');
      rewrittenHmr[id] = this.rewriteForIframe(jsPath, code, availableJs);
    }

    const canHmr =
      this.hasBootedIframe &&
      Boolean(this.previewFrameRef?.nativeElement?.contentWindow) &&
      nextNonHmr.size === this.prevNonHmrJs.size &&
      [...nextNonHmr.entries()].every(([k, v]) => this.prevNonHmrJs.get(k) === v);

    if (canHmr) {
      const win = this.previewFrameRef!.nativeElement.contentWindow!;
      const changedIds: string[] = [];
      for (const [id, code] of Object.entries(rewrittenHmr)) {
        if (this.prevHmrUpdates.get(id) !== code) {
          changedIds.push(encodeURIComponent(id.replace(/^\//, '')));
        }
      }

      let didHmr = false;
      if (globalCss !== this.prevGlobalCss) {
        win.postMessage({ source: 'ngrs-hmr-css', css: globalCss }, '*');
        didHmr = true;
      }
      if (changedIds.length > 0) {
        win.postMessage(
          { source: 'ngrs-hmr-update', updates: rewrittenHmr, changedIds },
          '*',
        );
        didHmr = true;
      }

      this.prevGlobalCss = globalCss;
      this.prevHmrUpdates = new Map(Object.entries(rewrittenHmr));
      if (didHmr) {
        this.hmrSeq += 1;
        this.updateMode.set(`HMR #${this.hmrSeq}`);
      }
      return;
    }

    this.prevNonHmrJs = nextNonHmr;
    this.prevHmrUpdates = new Map(Object.entries(rewrittenHmr));
    this.prevGlobalCss = globalCss;
    this.hasBootedIframe = true;
    this.updateMode.set('Pure AOT Boot');
    void this.renderWorkspacePreview(emitted, rewrittenHmr, globalCss, availableJs);
  }

  private getPkgDependencies(): Record<string, string> {
    try {
      const parsed = JSON.parse(this.files()['/package.json'] || '{}');
      return parsed?.dependencies && typeof parsed.dependencies === 'object'
        ? parsed.dependencies
        : {};
    } catch {
      return {};
    }
  }

  private async resolveExternalImportsForAot(
    emitted: Record<string, string>,
    baseImportMap: Record<string, string>,
  ): Promise<{ urls: Record<string, string>; linkedInline: Record<string, string> }> {
    const urls: Record<string, string> = { ...baseImportMap };
    const linkedInline: Record<string, string> = {};
    const specs = new Set<string>();
    const importRe = /(?:from\s+|import\s*\(\s*|import\s+)(['"])([^'"./][^'"]*)\1/g;
    for (const code of Object.values(emitted)) {
      let m: RegExpExecArray | null;
      while ((m = importRe.exec(code)) !== null) {
        const spec = m[2];
        if (!spec.startsWith('@vfs/') && !(spec in baseImportMap)) {
          specs.add(spec);
        }
      }
    }

    if (specs.size === 0) return { urls, linkedInline };

    const deps = this.getPkgDependencies();
    const externalList = Object.keys(baseImportMap).join(',');

    const pkgRootOf = (spec: string) => {
      if (spec.startsWith('@')) {
        const parts = spec.split('/');
        return parts.length >= 2 ? `${parts[0]}/${parts[1]}` : spec;
      }
      return spec.split('/')[0];
    };

    await Promise.all(
      [...specs].map(async (spec) => {
        const rootPkg = pkgRootOf(spec);
        const ver = deps[rootPkg];
        const subpath = spec.slice(rootPkg.length);
        const target = ver && ver !== 'latest' ? `${rootPkg}@${ver}${subpath}` : spec;
        const esmUrl = `https://esm.sh/${target}?external=${encodeURIComponent(externalList)}`;

        const cached = this.linkedPkgCache.get(esmUrl);
        if (cached !== undefined) {
          if (cached.startsWith('http')) urls[spec] = cached;
          else linkedInline[spec] = cached;
          return;
        }

        try {
          const resp = await fetch(esmUrl);
          if (!resp.ok) {
            urls[spec] = esmUrl;
            return;
          }
          const finalUrl = resp.url || esmUrl;
          let code = await resp.text();
          // Follow esm.sh wrapper re-export if present so Rust Linker sees the actual Partial-Ivy code
          const wrapperMatch = code.match(/export\s+\*\s+from\s+["'](\/[^"']+)["']/);
          if (wrapperMatch && code.length < 400) {
            const innerUrl = new URL(wrapperMatch[1], finalUrl).href;
            const innerResp = await fetch(innerUrl);
            if (innerResp.ok) {
              code = await innerResp.text();
            }
          }
          if (this.wasmMod?.link_angular_js) {
            const linkRes = JSON.parse(this.wasmMod.link_angular_js(`${spec}.mjs`, code));
            if (linkRes?.linked && typeof linkRes.code === 'string') {
              // Rewrite absolute esm.sh root paths if any
              const origin = new URL(finalUrl).origin;
              const fixedCode = linkRes.code.replace(/(from\s+['"])(\/[^'"]+['"])/g, `$1${origin}$2`);
              this.linkedPkgCache.set(esmUrl, fixedCode);
              linkedInline[spec] = fixedCode;
              return;
            }
          }
          this.linkedPkgCache.set(esmUrl, finalUrl);
          urls[spec] = finalUrl;
        } catch {
          urls[spec] = esmUrl;
        }
      }),
    );

    return { urls, linkedInline };
  }

  private async renderWorkspacePreview(
    emitted: Record<string, string>,
    rewrittenHmr: Record<string, string>,
    globalCss: string,
    availableJs: Set<string>,
  ) {
    this.revokeBlobUrls();
    this.consoleLogs.set([]);

    const origin = globalThis.location?.origin ?? '';
    const vendorFiles: Record<string, string> = {
      '@angular/core': `${origin}/vendor/angular/core.mjs`,
      '@angular/common': `${origin}/vendor/angular/common.mjs`,
      '@angular/common/http': `${origin}/vendor/angular/common-http.mjs`,
      '@angular/router': `${origin}/vendor/angular/router.mjs`,
      '@angular/forms': `${origin}/vendor/angular/forms.mjs`,
      '@angular/platform-browser': `${origin}/vendor/angular/platform-browser.mjs`,
      rxjs: `${origin}/vendor/angular/rxjs.mjs`,
      'rxjs/operators': `${origin}/vendor/angular/rxjs-operators.mjs`,
      tslib: `${origin}/vendor/angular/tslib.mjs`,
    };

    const vendorInline: Record<string, string> = {};
    await Promise.all(
      Object.entries(vendorFiles).map(async ([spec, url]) => {
        let code = this.vendorJsCache.get(spec);
        if (code === undefined) {
          const resp = await fetch(url);
          code = resp.ok ? await resp.text() : '';
          if (code) this.vendorJsCache.set(spec, code);
        }
        if (code) vendorInline[spec] = code;
      }),
    );

    const rewrittenVfs: Record<string, string> = {};
    for (const [jsPath, rawCode] of Object.entries(emitted)) {
      rewrittenVfs['@vfs' + jsPath] = this.rewriteForIframe(jsPath, rawCode, availableJs);
    }

    const { urls: importMapEntries, linkedInline } =
      await this.resolveExternalImportsForAot(rewrittenVfs, vendorFiles);

    const vfsJsMap: Record<string, string> = {
      ...vendorInline,
      ...linkedInline,
      ...rewrittenVfs,
    };

    const escapeScript = (s: string) => s.replace(/<\/script>/gi, '<\\/script>');
    const safeExternalImports = escapeScript(JSON.stringify(importMapEntries));
    const safeVfsJsMap = escapeScript(JSON.stringify(vfsJsMap));
    const safeHmrMap = escapeScript(JSON.stringify(rewrittenHmr));
    const safeCss = escapeScript(JSON.stringify(globalCss));

    const htmlDoc = `<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <script>
    (function () {
      var imports = ${safeExternalImports};
      var vfs = ${safeVfsJsMap};
      for (var k in vfs) {
        if (Object.prototype.hasOwnProperty.call(vfs, k)) {
          imports[k] = URL.createObjectURL(new Blob([vfs[k]], { type: 'text/javascript' }));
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
      setHmrMap(${safeHmrMap});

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
        if (d.source === 'ngrs-hmr-css') {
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

      var origPush = history.pushState.bind(history);
      var origReplace = history.replaceState.bind(history);
      history.pushState = function (s, t, u) {
        try { return origPush(s, t, u); } catch (e) {}
      };
      history.replaceState = function (s, t, u) {
        try { return origReplace(s, t, u); } catch (e) {}
      };
    })();
  </script>
</head>
<body>
  <app-root>Bootstrapping Angular 21 workspace...</app-root>
  <script type="module">
    const sendConsole = (level, args) => {
      try {
        const text = args.map((a) => typeof a === 'string' ? a : JSON.stringify(a)).join(' ');
        window.parent.postMessage({ source: 'ngrs-pg-console', level, text }, '*');
      } catch {}
    };
    for (const lvl of ['log', 'info', 'warn', 'error']) {
      const orig = console[lvl].bind(console);
      console[lvl] = (...args) => { orig(...args); sendConsole(lvl, args); };
    }
    window.addEventListener('error', (e) => sendConsole('error', [e.message || 'Runtime error']));
    window.addEventListener('unhandledrejection', (e) => sendConsole('error', [String(e.reason?.stack || e.reason || 'Unhandled rejection')]));

    const styleEl = document.createElement('style');
    styleEl.id = 'ngrs-global-style';
    styleEl.textContent = ${safeCss};
    document.head.appendChild(styleEl);

    (async () => {
      await import('@vfs/src/main.js');
    })().catch((err) => {
      sendConsole('error', [String(err?.stack || err)]);
      document.body.innerHTML = '<pre style="color:#f87171;white-space:pre-wrap;padding:12px">' + String(err?.stack || err) + '</pre>';
    });
  </script>
</body>
</html>`;

    this.previewHtml.set(this.sanitizer.bypassSecurityTrustHtml(htmlDoc));
  }

  private rewriteForIframe(
    fromJsPath: string,
    code: string,
    availableJs: Set<string>,
  ): string {
    const withImports = this.rewriteRelativeImports(fromJsPath, code, availableJs);
    return withImports
      .replace(/\bimport\.meta\.hot\b/g, 'globalThis.__ngrsHot')
      .replace(/[A-Za-z0-9_$]+\.ɵɵgetReplaceMetadataURL\(([^)]+)\)/g, 'globalThis.__ngrsGetHmrUrl($1)');
  }

  private parseTsconfigPathAliases(): Array<{ prefix: string; suffix: string; targetPrefix: string; targetSuffix: string }> {
    const raw = this.files()['/tsconfig.json'];
    if (!raw) return [];
    try {
      const parsed = JSON.parse(raw);
      const co = parsed?.compilerOptions;
      const base = typeof co?.baseUrl === 'string' ? co.baseUrl.trim().replace(/^\.?\/?/, '') : '';
      const paths = co?.paths;
      if (!paths || typeof paths !== 'object') return [];
      const out: Array<{ prefix: string; suffix: string; targetPrefix: string; targetSuffix: string }> = [];
      for (const [pattern, targets] of Object.entries(paths)) {
        if (!Array.isArray(targets) || typeof targets[0] !== 'string') continue;
        const starIdx = pattern.indexOf('*');
        const tRaw = String(targets[0]).trim().replace(/^\.?\/?/, '');
        const tFull = '/' + (base ? `${base.replace(/\/$/, '')}/${tRaw}` : tRaw);
        const tStar = tFull.indexOf('*');
        if (starIdx >= 0 && tStar >= 0) {
          out.push({
            prefix: pattern.slice(0, starIdx),
            suffix: pattern.slice(starIdx + 1),
            targetPrefix: tFull.slice(0, tStar),
            targetSuffix: tFull.slice(tStar + 1),
          });
        } else {
          out.push({ prefix: pattern, suffix: '', targetPrefix: tFull, targetSuffix: '' });
        }
      }
      return out;
    } catch {
      return [];
    }
  }

  private rewriteRelativeImports(
    fromJsPath: string,
    code: string,
    availableJs: Set<string>,
  ): string {
    const dir = fromJsPath.slice(0, fromJsPath.lastIndexOf('/') + 1);
    const aliases = this.parseTsconfigPathAliases();

    const resolveAbsVfs = (joined: string): string => {
      if (availableJs.has(joined)) return '@vfs' + joined;
      if (availableJs.has(joined + '.js')) return '@vfs' + joined + '.js';
      if (availableJs.has(joined.replace(/\.(ts|mts)$/, '.js'))) {
        return '@vfs' + joined.replace(/\.(ts|mts)$/, '.js');
      }
      if (availableJs.has(joined + '/index.js')) return '@vfs' + joined + '/index.js';
      return '@vfs' + joined + '.js';
    };

    const resolveSpec = (spec: string): string => {
      if (spec.startsWith('./') || spec.startsWith('../')) {
        const baseParts = dir.split('/').filter(Boolean);
        for (const seg of spec.split('/')) {
          if (!seg || seg === '.') continue;
          if (seg === '..') baseParts.pop();
          else baseParts.push(seg);
        }
        return resolveAbsVfs('/' + baseParts.join('/'));
      }
      for (const a of aliases) {
        if (a.suffix === '' && a.targetSuffix === '' && spec === a.prefix) {
          return resolveAbsVfs(a.targetPrefix);
        }
        if (spec.startsWith(a.prefix) && spec.endsWith(a.suffix)) {
          const mid = spec.slice(a.prefix.length, spec.length - a.suffix.length);
          return resolveAbsVfs(a.targetPrefix + mid + a.targetSuffix);
        }
      }
      return spec;
    };

    return code
      .replace(/(from\s+)(['"])([^'"]+)\2/g, (_m, p1, q, spec) => `${p1}${q}${resolveSpec(spec)}${q}`)
      .replace(/(import\s*\(\s*)(['"])([^'"]+)\2(\s*\))/g, (_m, p1, q, spec, p4) => `${p1}${q}${resolveSpec(spec)}${q}${p4}`)
      .replace(/(import\s+)(['"])([^'"]+)\2/g, (_m, p1, q, spec) => `${p1}${q}${resolveSpec(spec)}${q}`);
  }

  diagCountForFile(path: string): number {
    return this.diagnostics().filter((d) => d.file === path).length;
  }

  baseName(path: string): string {
    const idx = path.lastIndexOf('/');
    return idx >= 0 ? path.slice(idx + 1) : path;
  }

  fileExt(path: string): string {
    const idx = path.lastIndexOf('.');
    return idx >= 0 ? path.slice(idx + 1) : '';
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
      const json = JSON.stringify({ presetId: this.presetId(), files: this.files() });
      const b64 = btoa(unescape(encodeURIComponent(json)));
      const url = `${window.location.origin}${window.location.pathname}#vfs=${b64}`;
      window.history.replaceState(null, '', '#vfs=' + b64);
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
          headers: {
            'Content-Type': 'application/json',
            'x-edit-token': token,
          },
          body: JSON.stringify({ presetId: this.presetId(), files: this.files() }),
        });
        if (resp.ok) {
          this.setTransientCloudStatus('Updated R2');
          return;
        }
      }

      const resp = await fetch('/api/playground', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ presetId: this.presetId(), files: this.files() }),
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
        const shareUrl = `${window.location.origin}${window.location.pathname}?id=${data.id}`;
        window.history.replaceState(null, '', `?id=${data.id}`);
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
          presetId: this.presetId(),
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
        const shareUrl = `${window.location.origin}${window.location.pathname}?id=${data.id}`;
        window.history.replaceState(null, '', `?id=${data.id}`);
        navigator.clipboard?.writeText(shareUrl).catch(() => {});
        this.setTransientCloudStatus(`Forked -> ${data.id}`);
      }
    } finally {
      this.savingCloud.set(false);
    }
  }

  private setTransientCloudStatus(msg: string) {
    this.cloudStatus.set(msg);
    setTimeout(() => {
      if (this.cloudStatus() === msg) this.cloudStatus.set('');
    }, 3200);
  }

  resetWorkspace() {
    if (isPlatformBrowser(this.platformId)) {
      localStorage.removeItem(STORAGE_KEY);
      void this.idbDel('draft');
      this.cloudId.set(null);
      this.canEditCloud.set(false);
      if (window.location.hash.startsWith('#vfs=') || window.location.search.includes('id=')) {
        window.history.replaceState(null, '', window.location.pathname);
      }
    }
    this.selectPreset(this.presetId());
  }

  private persistWorkspace() {
    if (!isPlatformBrowser(this.platformId)) return;
    const payload = { presetId: this.presetId(), files: this.files() };
    void this.idbSet('draft', payload);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {}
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
            this.applyRestoredWorkspace(data);
            this.cloudId.set(data.id || id);
            const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
            this.canEditCloud.set(Boolean(tokens[data.id || id]));
            return;
          }
        }
      }

      const hash = window.location.hash;
      if (hash.startsWith('#vfs=')) {
        const saved = JSON.parse(decodeURIComponent(escape(atob(hash.slice(5)))));
        this.applyRestoredWorkspace(saved);
        return;
      }

      const idbDraft = await this.idbGet<{ presetId?: string; files?: Record<string, string> }>('draft');
      if (idbDraft?.files) {
        this.applyRestoredWorkspace(idbDraft);
        return;
      }

      const rawJson = localStorage.getItem(STORAGE_KEY);
      if (rawJson) {
        this.applyRestoredWorkspace(JSON.parse(rawJson));
      }
    } catch {}
  }

  private applyRestoredWorkspace(saved: { presetId?: string; files?: Record<string, string> } | null) {
    if (!saved?.files || typeof saved.files !== 'object' || Object.keys(saved.files).length === 0) {
      return;
    }
    const merged = { ...saved.files };
    if (!merged['/tsconfig.json']) merged['/tsconfig.json'] = PRESETS[0].files['/tsconfig.json'];
    if (!merged['/package.json']) merged['/package.json'] = PRESETS[0].files['/package.json'];
    if (saved.presetId) this.presetId.set(saved.presetId);
    this.files.set(merged);
    const first = merged['/src/app/app.component.ts']
      ? '/src/app/app.component.ts'
      : Object.keys(merged)[0];
    this.openTabs.set([first]);
    this.activePath.set(first);
  }

  private openIdb(): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
      if (typeof indexedDB === 'undefined') {
        reject(new Error('IndexedDB unavailable'));
        return;
      }
      const req = indexedDB.open('ngrs_playground_db', 1);
      req.onupgradeneeded = () => {
        if (!req.result.objectStoreNames.contains('workspaces')) {
          req.result.createObjectStore('workspaces');
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  }

  private async idbGet<T = any>(key: string): Promise<T | null> {
    try {
      const db = await this.openIdb();
      return await new Promise((resolve) => {
        const tx = db.transaction('workspaces', 'readonly');
        const req = tx.objectStore('workspaces').get(key);
        req.onsuccess = () => resolve((req.result as T) ?? null);
        req.onerror = () => resolve(null);
      });
    } catch {
      return null;
    }
  }

  private async idbSet(key: string, value: any): Promise<void> {
    try {
      const db = await this.openIdb();
      await new Promise<void>((resolve) => {
        const tx = db.transaction('workspaces', 'readwrite');
        tx.objectStore('workspaces').put(value, key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      });
    } catch {}
  }

  private async idbDel(key: string): Promise<void> {
    try {
      const db = await this.openIdb();
      await new Promise<void>((resolve) => {
        const tx = db.transaction('workspaces', 'readwrite');
        tx.objectStore('workspaces').delete(key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      });
    } catch {}
  }

  private revokeBlobUrls() {
    for (const u of this.blobUrls) {
      URL.revokeObjectURL(u);
    }
    this.blobUrls = [];
  }

  ngOnDestroy() {
    if (this.debounceTimer) clearTimeout(this.debounceTimer);
    if (this.messageListener && isPlatformBrowser(this.platformId)) {
      window.removeEventListener('message', this.messageListener);
    }
    for (const m of this.monacoModels.values()) {
      m?.dispose?.();
    }
    this.monacoModels.clear();
    this.monacoEditor?.dispose?.();
    this.revokeBlobUrls();
  }
}
