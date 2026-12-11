import {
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
  level: 'cmd' | 'ok' | 'log' | 'info' | 'warn' | 'error';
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

const STORAGE_KEY = 'ngrs_playground_vfs_v5';

const DEFAULT_INDEX_HTML = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>ngrs Playground</title>
  <!-- Add Google Fonts or external <link> tags here, e.g.: -->
  <!-- <link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;600;700&display=swap" /> -->
</head>
<body>
  <app-root>Bootstrapping Angular 21 workspace...</app-root>
</body>
</html>
`;

const DEFAULT_ANGULAR_JSON = `{
  "projects": {
    "app": {
      "architect": {
        "build": {
          "options": {
            "styles": ["src/styles.scss"],
            "assets": ["src/assets", "public"]
          }
        }
      }
    }
  }
}
`;

const PRESETS: WorkspacePreset[] = [
  {
    id: 'multi-cmp',
    label: 'Multi-Component + Service',
    entry: '/src/main.ts',
    files: {
      '/angular.json': DEFAULT_ANGULAR_JSON,
      '/src/index.html': DEFAULT_INDEX_HTML,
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
      '/src/styles.scss': `body {
  margin: 0;
  padding: 16px;
  background: var(--pg-body-bg, #0c0e14);
  color: var(--pg-body-text, #f3f4f8);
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
  border: 1px solid var(--pg-card-border, #2e3447);
  background: var(--pg-card-bg, #141824);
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
    color: var(--pg-card-text, #c7cde0);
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
      color: var(--pg-body-text, #f3f4f8);
      border: 1px solid var(--pg-card-border, #2e3447);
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
      '/angular.json': DEFAULT_ANGULAR_JSON,
      '/src/index.html': DEFAULT_INDEX_HTML,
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
  background: var(--pg-body-bg, #0c0e14);
  color: var(--pg-body-text, #f3f4f8);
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
  border: 1px solid var(--pg-card-border, #2e3447);
  background: var(--pg-card-bg, #141824);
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
    border: 1px solid var(--pg-card-border, #2e3447);
    background: var(--pg-input-bg, #1a2030);
    color: var(--pg-card-text, #c7cde0);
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
      border: 1px solid var(--pg-card-border, #2e3447);
      background: var(--pg-body-bg, #0c0e14);
      color: var(--pg-body-text, #fff);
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
      '/angular.json': DEFAULT_ANGULAR_JSON,
      '/src/index.html': DEFAULT_INDEX_HTML,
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
  background: var(--pg-body-bg, #0c0e14);
  color: var(--pg-body-text, #f3f4f8);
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
    <div class="ide-shell" [class.resizing]="resizingPane() !== null">
      <header class="ide-toolbar">
        <div class="ide-title">
          <span class="status-badge" [class.ready]="wasmReady()">
            {{ wasmStatus() }}
          </span>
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
              <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 7h16M4 12h10M4 17h14"/></svg>
              Format HTML
            </button>
          }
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
          <button type="button" class="btn-ghost" (click)="downloadZip()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></svg>
            Download ZIP
          </button>
          <button type="button" class="btn-ghost" (click)="resetWorkspace()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/></svg>
            Reset
          </button>
          <button type="button" class="btn-run" (click)="compileNow()" [disabled]="!wasmReady()">
            <svg class="ico" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>
            Compile &amp; Run
          </button>
        </div>
      </header>

      <nav class="mobile-pane-bar" aria-label="Mobile workspace tabs">
        <button type="button" [class.active]="mobilePane() === 'files'" (click)="mobilePane.set('files')">
          Files
        </button>
        <button type="button" [class.active]="mobilePane() === 'code'" (click)="setMobileCodePane()">
          Code
        </button>
        <button type="button" [class.active]="mobilePane() === 'preview'" (click)="mobilePane.set('preview')">
          Preview
        </button>
      </nav>

      <div #ideBody class="ide-body" [style.grid-template-columns]="ideGridColumns()">
        <!-- Left Sidebar: File Explorer -->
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
              <button type="button" class="icon-btn" title="New folder" (click)="toggleNewFolder()">
                <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 10v6M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>
              </button>
              <button type="button" class="icon-btn" title="Upload files (fonts, images...)" (click)="triggerUpload('/src/assets', $event)">
                <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></svg>
              </button>
              <button type="button" class="icon-btn" title="New file" (click)="toggleNewFile()">
                <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><path d="M12 18v-6M9 15h6"/></svg>
              </button>
            </div>
          </div>
          <input
            #fileUpload
            type="file"
            multiple
            style="display:none"
            (change)="onFilesUploaded($event)"
          />

          @if (creatingFolder()) {
            <div class="new-file-box">
              <input
                type="text"
                [value]="newFolderPath()"
                (input)="newFolderPath.set($any($event.target).value)"
                (keyup.enter)="confirmNewFolder()"
                (keyup.escape)="creatingFolder.set(false)"
                placeholder="/src/assets/fonts"
              />
              <button type="button" (click)="confirmNewFolder()">Dir</button>
            </div>
          }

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
                    title="New subfolder"
                    (click)="startNewFolderInDir(node.path, $event)"
                  >
                    <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 10v6M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>
                  </button>
                  <button
                    type="button"
                    class="dir-add"
                    title="Upload into folder"
                    (click)="triggerUpload(node.path, $event)"
                  >
                    <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></svg>
                  </button>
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
                  @if (isFileDirty(node.path)) {
                    <span class="dirty-dot" title="Modified (not saved to R2)"></span>
                  }
                  @if (diagCountForFile(node.path) > 0) {
                    <span class="err-pill">{{ diagCountForFile(node.path) }}</span>
                  }
                  @if (node.path !== '/src/main.ts' && node.path !== '/src/index.html' && node.path !== '/tsconfig.json' && node.path !== '/package.json' && node.path !== '/angular.json') {
                    <button
                      type="button"
                      class="file-act"
                      title="Rename file"
                      (click)="startRename(node.path, $event)"
                    >
                      <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>
                    </button>
                    <button
                      type="button"
                      class="file-del"
                      title="Delete file"
                      (click)="deleteFile(node.path, $event)"
                    >
                      <svg class="ico-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6 6 18M6 6l12 12"/></svg>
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

        <div class="col-splitter" (pointerdown)="startResize('explorer', $event)" title="Drag to resize Explorer"></div>

        <!-- Center Pane: Multi-tab Editor -->
        <section class="editor-pane" [class.mobile-active]="mobilePane() === 'code'">
          <div class="tab-bar">
            @for (tab of openTabs(); track tab) {
              <div
                class="tab"
                [class.active]="activePath() === tab"
                (click)="openFile(tab)"
              >
                <span class="file-ico" [attr.data-ext]="fileExt(tab)">
                  @switch (fileExt(tab)) {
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
                @if (isReadOnlyTab(tab)) {
                  <span class="ro-pill" title="Read-only module definition">RO</span>
                }
                @if (isFileDirty(tab)) {
                  <span class="dirty-dot" title="Modified (not saved to R2)"></span>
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
                [value]="activeFileContent()"
                (input)="onFallbackInput($any($event.target).value)"
              ></textarea>
            }
          </div>
        </section>

        <div class="col-splitter" (pointerdown)="startResize('editor', $event)" title="Drag to resize Editor &amp; Preview"></div>

        <!-- Right Pane: Preview / Console / Emitted JS / Diagnostics -->
        <section class="output-pane" [class.mobile-active]="mobilePane() === 'preview'">
          <div class="tab-bar">
            <button type="button" class="out-tab" [class.active]="activeOut() === 'preview'" (click)="activeOut.set('preview')">
              <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect width="18" height="14" x="3" y="4" rx="2"/><path d="M8 20h8M12 18v2"/></svg>
              Preview
            </button>
            <button type="button" class="out-tab" [class.active]="activeOut() === 'js'" (click)="activeOut.set('js')">
              <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
              Emitted JS
            </button>
            <button type="button" class="out-tab" [class.active]="activeOut() === 'diag'" (click)="activeOut.set('diag')">
              <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/></svg>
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
            @if (activeOut() === 'js') {
              <pre class="code-out">{{ activeEmittedJs() }}</pre>
            } @else if (activeOut() === 'diag') {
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

      <!-- Bottom Terminal / Build & Console Output -->
      <section
        class="terminal-drawer"
        [class.collapsed]="!terminalOpen()"
        [style.height.px]="terminalOpen() ? terminalHeight() : 34"
        [style.min-height.px]="terminalOpen() ? terminalHeight() : 34"
      >
        @if (terminalOpen()) {
          <div class="row-splitter" (pointerdown)="startResize('terminal', $event)" title="Drag to resize Terminal"></div>
        }
        <div class="terminal-head" (click)="terminalOpen.update(v => !v)">
          <div class="terminal-title">
            <span>{{ terminalOpen() ? '▾' : '▸' }}</span>
            <strong>TERMINAL</strong>
            <span class="term-sub">ngrs serve --playground ({{ consoleLogs().length }})</span>
          </div>
          <div class="terminal-actions" (click)="$event.stopPropagation()">
            <button type="button" class="btn-mini term-filter" [class.active]="terminalFilter() === 'all'" (click)="terminalFilter.set('all')">
              All ({{ consoleLogs().length }})
            </button>
            <button type="button" class="btn-mini term-filter" [class.active]="terminalFilter() === 'log'" (click)="terminalFilter.set('log')">
              Log ({{ terminalLogCount() }})
            </button>
            <button type="button" class="btn-mini term-filter warn" [class.active]="terminalFilter() === 'warn'" (click)="terminalFilter.set('warn')">
              Warn ({{ terminalWarnCount() }})
            </button>
            <button type="button" class="btn-mini term-filter err" [class.active]="terminalFilter() === 'error'" (click)="terminalFilter.set('error')">
              Error ({{ terminalErrCount() }})
            </button>
            <button type="button" class="btn-mini" (click)="consoleLogs.set([])">Clear</button>
          </div>
        </div>
        @if (terminalOpen()) {
          <div #terminalBody class="terminal-body" (click)="focusTerminalInput()">
            @if (filteredConsoleLogs().length === 0) {
              <div class="term-empty">{{ consoleLogs().length === 0 ? 'Type "help", "ls", "npm install dayjs", or "ngrs build"...' : 'No logs matching current filter.' }}</div>
            } @else {
              @for (c of filteredConsoleLogs(); track $index) {
                <div
                  class="console-line"
                  [attr.data-level]="c.level"
                  [class.clickable]="hasFileLocation(c.text)"
                  (click)="onTerminalLogClick(c.text)"
                >
                  <span class="c-time">{{ c.time }}</span>
                  <span class="c-text">{{ c.text }}</span>
                </div>
              }
            }
            <div class="terminal-prompt">
              <span class="term-arrow">➜</span>
              <span class="term-cwd">~/ngrs{{ terminalCwd() === '/' ? '' : terminalCwd() }}</span>
              <span class="term-caret">&gt;</span>
              <input
                #termInput
                type="text"
                class="term-input"
                spellcheck="false"
                autocomplete="off"
                [value]="terminalCmd()"
                (input)="terminalCmd.set($any($event.target).value)"
                (keydown)="onTerminalKeydown($event)"
                placeholder="help, ls, cat /package.json, npm install dayjs, ngrs build..."
              />
            </div>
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
      --pg-active-bg: rgba(255, 122, 24, 0.16);
      --pg-active-text: #ffffff;
      --pg-ok: #4ade80;
      --pg-err-text: #fca5a5;
      --pg-err-loc: #93c5fd;
    }
    :host-context([data-theme='light']) {
      --pg-panel: #f8fafc;
      --pg-soft: #eef2f7;
      --pg-subbar: #e8edf4;
      --pg-code-bg: #ffffff;
      --pg-code-text: #1e293b;
      --pg-text: #1e293b;
      --pg-muted: #475569;
      --pg-hover: rgba(15, 23, 42, 0.06);
      --pg-active-bg: rgba(234, 88, 12, 0.13);
      --pg-active-text: #9a3412;
      --pg-ok: #15803d;
      --pg-err-text: #b91c1c;
      --pg-err-loc: #1d4ed8;
    }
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
    a.preview-link {
      text-decoration: none;
      background: color-mix(in srgb, #22c55e 16%, transparent);
      color: #22c55e;
      border-color: color-mix(in srgb, #22c55e 38%, transparent);
    }
    a.preview-link:hover {
      text-decoration: underline;
    }
    .pub-modal-backdrop {
      position: fixed;
      inset: 0;
      z-index: 95;
      background: rgba(0, 0, 0, 0.56);
      display: grid;
      place-items: center;
      padding: 16px;
    }
    .pub-modal {
      width: min(560px, 94vw);
      padding: 18px 20px;
      border-radius: 14px;
      border: 1px solid var(--border);
      background: var(--pg-panel);
      color: var(--pg-text);
      box-shadow: var(--shadow, 0 20px 50px rgba(0, 0, 0, 0.4));
    }
    .pub-modal-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      margin-bottom: 8px;
    }
    .pub-modal-title {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      font-size: 1rem;
    }
    .pub-dot {
      width: 9px;
      height: 9px;
      border-radius: 999px;
      background: #22c55e;
      box-shadow: 0 0 0 3px color-mix(in srgb, #22c55e 22%, transparent);
    }
    .pub-modal-desc {
      margin: 0 0 14px;
      font-size: 0.85rem;
      line-height: 1.45;
      color: var(--pg-muted);
    }
    .pub-url-bar {
      display: flex;
      align-items: center;
      gap: 8px;
    }
    .pub-url-bar input {
      flex: 1;
      min-width: 0;
      padding: 8px 10px;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--pg-code-bg);
      color: var(--pg-text);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.84rem;
    }
    .pub-open-btn {
      text-decoration: none;
      white-space: nowrap;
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
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 6px 11px;
      border-radius: 8px;
      font-size: 0.82rem;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text);
      cursor: pointer;
    }
    .ico { width: 14px; height: 14px; flex-shrink: 0; }
    .ico-sm { width: 13px; height: 13px; flex-shrink: 0; }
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

    .ide-shell.resizing {
      user-select: none;
    }
    .ide-shell.resizing iframe {
      pointer-events: none;
    }
    .ide-body {
      flex: 1;
      min-height: 0;
      display: grid;
      grid-template-columns: 230px 6px minmax(260px, 1fr) 6px minmax(260px, 1fr);
      gap: 4px;
    }
    .col-splitter {
      width: 6px;
      cursor: col-resize;
      border-radius: 4px;
      position: relative;
      transition: background 0.15s ease;
    }
    .col-splitter::after {
      content: '';
      position: absolute;
      inset: 20% 2px;
      border-radius: 2px;
      background: var(--border);
      opacity: 0.45;
      transition: opacity 0.15s ease, background 0.15s ease;
    }
    .col-splitter:hover::after,
    .ide-shell.resizing .col-splitter:hover::after {
      opacity: 1;
      background: var(--accent);
    }
    .row-splitter {
      height: 6px;
      cursor: row-resize;
      flex-shrink: 0;
      background: transparent;
      position: relative;
    }
    .row-splitter::after {
      content: '';
      position: absolute;
      left: 42%;
      right: 42%;
      top: 2px;
      height: 2px;
      border-radius: 2px;
      background: var(--border);
      opacity: 0.65;
    }
    .row-splitter:hover::after {
      opacity: 1;
      background: var(--accent);
    }
    .mobile-pane-bar {
      display: none;
    }
    @media (max-width: 1060px) {
      .ide-shell {
        height: auto;
        min-height: calc(100vh - 110px);
        width: 100%;
        max-width: 100vw;
        overflow-x: hidden;
        box-sizing: border-box;
        padding: 8px;
        gap: 8px;
      }
      .ide-toolbar,
      .ide-title,
      .ide-actions,
      .ide-body,
      .explorer,
      .editor-pane,
      .output-pane,
      .terminal-drawer {
        min-width: 0;
        max-width: 100%;
      }
      .ide-toolbar {
        flex-direction: column;
        align-items: stretch;
        gap: 8px;
        padding: 8px 10px;
      }
      .ide-actions {
        width: 100%;
        flex-wrap: nowrap;
        overflow-x: auto;
        scrollbar-width: none;
        padding-bottom: 2px;
      }
      .ide-actions::-webkit-scrollbar { display: none; }
      .ide-actions > * { flex-shrink: 0; white-space: nowrap; }
      .mobile-pane-bar {
        display: grid;
        grid-template-columns: repeat(3, 1fr);
        gap: 6px;
      }
      .mobile-pane-bar button {
        padding: 7px 10px;
        border-radius: 8px;
        border: 1px solid var(--border);
        background: var(--pg-panel);
        color: var(--pg-muted);
        font-size: 0.82rem;
        font-weight: 600;
        cursor: pointer;
      }
      .mobile-pane-bar button.active {
        border-color: var(--accent);
        color: var(--accent);
        background: var(--accent-soft);
      }
      .ide-body { grid-template-columns: 1fr !important; gap: 8px; }
      .col-splitter, .row-splitter { display: none; }
      .explorer:not(.mobile-active),
      .editor-pane:not(.mobile-active),
      .output-pane:not(.mobile-active) {
        display: none;
      }
      .explorer, .editor-pane, .output-pane {
        min-height: 430px;
        max-height: 68vh;
      }
      .terminal-head {
        flex-wrap: wrap;
        gap: 6px;
      }
      .terminal-actions {
        flex-wrap: wrap;
      }
      .pub-url-bar {
        flex-wrap: wrap;
      }
      .pub-url-bar input {
        width: 100%;
        flex: 1 1 100%;
      }
    }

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
      padding: 8px 12px;
      font-size: 0.72rem;
      font-weight: 700;
      letter-spacing: 0.06em;
      color: var(--pg-muted);
      border-bottom: 1px solid var(--border);
      background: var(--pg-soft);
    }
    .explorer-head-btns {
      display: flex;
      gap: 4px;
    }
    .icon-btn {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      width: 22px;
      height: 22px;
      border-radius: 6px;
      border: 1px solid var(--border);
      background: transparent;
      color: var(--pg-text);
      cursor: pointer;
      line-height: 1;
    }
    .new-file-box {
      display: flex;
      gap: 4px;
      padding: 6px 8px;
      border-bottom: 1px solid var(--border);
      background: var(--pg-subbar);
    }
    .new-file-box input {
      flex: 1;
      min-width: 0;
      padding: 4px 6px;
      border-radius: 4px;
      border: 1px solid var(--border);
      background: var(--pg-code-bg);
      color: var(--pg-text);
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
      background: var(--pg-panel);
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
      color: var(--pg-text);
    }
    .dep-row:hover .file-del { opacity: 1; }
    .dep-name {
      flex: 1;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .dep-ver {
      color: var(--pg-muted);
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
      color: var(--pg-muted);
      font-weight: 600;
      font-size: 0.76rem;
      user-select: none;
      cursor: pointer;
    }
    .tree-dir:hover {
      background: var(--pg-hover);
      color: var(--pg-text);
    }
    .dir-chevron {
      width: 12px;
      height: 12px;
      flex-shrink: 0;
      opacity: 0.85;
    }
    .dir-ico {
      width: 14px;
      height: 14px;
      flex-shrink: 0;
      color: #eab308;
    }
    .ico-xs {
      width: 12px;
      height: 12px;
      display: block;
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
      color: var(--pg-text);
    }
    .tree-file:hover {
      background: var(--pg-hover);
    }
    .tree-file.active {
      background: var(--pg-active-bg);
      color: var(--pg-active-text);
      font-weight: 600;
    }
    .file-ico {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      width: 14px;
      height: 14px;
      flex-shrink: 0;
      color: #94a3b8;
    }
    .file-ico svg { width: 14px; height: 14px; display: block; }
    .file-ico[data-ext='ts'], .file-ico[data-ext='mts'] { color: #38bdf8; }
    .file-ico[data-ext='js'], .file-ico[data-ext='mjs'] { color: #eab308; }
    .file-ico[data-ext='html'] { color: #fb923c; }
    .file-ico[data-ext='scss'], .file-ico[data-ext='sass'], .file-ico[data-ext='css'] { color: #f472b6; }
    .file-ico[data-ext='json'] { color: #a3e635; }
    .file-ico[data-ext='woff2'], .file-ico[data-ext='woff'], .file-ico[data-ext='ttf'], .file-ico[data-ext='png'], .file-ico[data-ext='jpg'], .file-ico[data-ext='svg'] {
      color: #a855f7;
    }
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
      background: var(--pg-soft);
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
      color: var(--pg-muted);
      cursor: pointer;
      white-space: nowrap;
    }
    .tab.active, .out-tab.active {
      color: var(--pg-text);
      background: var(--pg-panel);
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
      color: var(--pg-muted);
      border-bottom: 1px solid var(--border);
      background: var(--pg-subbar);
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
      background: var(--pg-code-bg);
      color: var(--pg-code-text);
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
      background: var(--pg-code-bg);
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
    .console-line[data-level='cmd'] { color: var(--pg-text); font-weight: 600; }
    .console-line[data-level='ok'] { color: var(--pg-ok); }
    .console-line[data-level='error'] { color: var(--pg-err-text); background: rgba(248, 113, 113, 0.06); }
    .console-line[data-level='warn'] { color: #fbbf24; }
    .console-line[data-level='info'] { color: #60a5fa; }
    .console-line.clickable { cursor: pointer; }
    .console-line.clickable:hover { background: var(--pg-hover); text-decoration: underline; }
    .c-time { color: var(--pg-muted); margin-right: 8px; }
    .c-text { white-space: pre-wrap; }

    .terminal-drawer {
      display: flex;
      flex-direction: column;
      height: 175px;
      min-height: 175px;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: var(--pg-code-bg);
      overflow: hidden;
    }
    .terminal-drawer.collapsed {
      height: 34px;
      min-height: 34px;
    }
    .terminal-head {
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding: 6px 12px;
      background: var(--pg-soft);
      border-bottom: 1px solid var(--border);
      font-size: 0.74rem;
      color: var(--pg-text);
      cursor: pointer;
      user-select: none;
    }
    .terminal-actions {
      display: flex;
      align-items: center;
      gap: 6px;
    }
    .term-filter.active {
      border-color: var(--accent);
      color: var(--accent);
      background: var(--accent-soft);
    }
    .term-filter.warn.active {
      border-color: #f59e0b;
      color: #f59e0b;
      background: color-mix(in srgb, #f59e0b 14%, transparent);
    }
    .term-filter.err.active {
      border-color: #ef4444;
      color: #ef4444;
      background: color-mix(in srgb, #ef4444 14%, transparent);
    }
    .dirty-dot {
      width: 6px;
      height: 6px;
      border-radius: 999px;
      background: var(--accent);
      flex-shrink: 0;
    }
    .ro-pill {
      font-size: 0.62rem;
      font-weight: 700;
      padding: 1px 4px;
      border-radius: 4px;
      border: 1px solid var(--border);
      color: var(--pg-muted);
      text-transform: uppercase;
    }
    .terminal-title {
      display: flex;
      align-items: center;
      gap: 8px;
    }
    .term-sub {
      color: var(--pg-muted);
      font-family: ui-monospace, monospace;
      font-size: 0.72rem;
    }
    .terminal-body {
      flex: 1;
      overflow: auto;
      padding: 4px 0;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.76rem;
      line-height: 1.45;
      color: var(--pg-code-text);
    }
    .term-empty {
      padding: 10px 12px;
      color: var(--pg-muted);
    }
    .terminal-prompt {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 4px 12px 8px;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.78rem;
    }
    .term-arrow {
      color: #22c55e;
      font-weight: 800;
    }
    .term-cwd {
      color: #38bdf8;
      font-weight: 700;
      white-space: nowrap;
    }
    .term-caret {
      color: var(--accent);
      font-weight: 800;
    }
    .term-input {
      flex: 1;
      min-width: 0;
      border: 0;
      outline: none;
      background: transparent;
      color: var(--pg-code-text);
      font-family: inherit;
      font-size: inherit;
    }

    .code-out {
      flex: 1;
      margin: 0;
      padding: 12px;
      background: var(--pg-code-bg);
      color: var(--pg-code-text);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 12.5px;
      line-height: 1.5;
      overflow: auto;
      white-space: pre-wrap;
      word-break: break-word;
    }
    .diag-list { padding: 12px; font-size: 0.84rem; }
    .diag-ok { color: var(--pg-ok); }
    .diag-item {
      padding: 8px 10px;
      border-radius: 8px;
      border: 1px solid rgba(248, 113, 113, 0.35);
      background: rgba(248, 113, 113, 0.08);
      color: var(--pg-err-text);
      margin-bottom: 8px;
      font-family: ui-monospace, SFMono-Regular, monospace;
      cursor: pointer;
    }
    .diag-code { font-weight: 700; margin-right: 8px; }
    .diag-loc { color: var(--pg-err-loc); margin-right: 8px; }
    .empty-msg { padding: 14px; color: var(--text-muted); font-size: 0.84rem; }
  `,
})
export class PlaygroundComponent implements OnInit, AfterViewInit, OnDestroy {
  @ViewChild('ideBody') ideBodyRef?: ElementRef<HTMLDivElement>;
  @ViewChild('monacoHost') monacoHostRef?: ElementRef<HTMLDivElement>;
  @ViewChild('previewFrame') previewFrameRef?: ElementRef<HTMLIFrameElement>;
  @ViewChild('fileUpload') fileUploadRef?: ElementRef<HTMLInputElement>;
  @ViewChild('terminalBody') terminalBodyRef?: ElementRef<HTMLDivElement>;
  @ViewChild('termInput') termInputRef?: ElementRef<HTMLInputElement>;

  private readonly platformId = inject(PLATFORM_ID);
  private readonly sanitizer = inject(DomSanitizer);

  readonly presets = PRESETS;
  readonly presetId = signal(PRESETS[0].id);
  readonly files = signal<Record<string, string>>({ ...PRESETS[0].files });
  readonly openTabs = signal<string[]>(['/src/app/app.component.ts', '/src/app/app.component.html', '/src/app/badge.component.ts']);
  readonly activePath = signal('/src/app/app.component.ts');
  readonly activeOut = signal<'preview' | 'js' | 'diag'>('preview');
  readonly terminalOpen = signal(true);
  readonly mobilePane = signal<'files' | 'code' | 'preview'>('code');
  readonly terminalFilter = signal<'all' | 'log' | 'warn' | 'error'>('all');
  readonly terminalCwd = signal('/');
  readonly terminalCmd = signal('');
  private terminalHistory: string[] = [];
  private terminalHistIdx = -1;
  private readonly unpackedNodeModules = new Map<string, string>();
  readonly savedBaselineFiles = signal<Record<string, string>>({ ...PRESETS[0].files });

  readonly wasmReady = signal(false);
  readonly wasmStatus = signal('Loading WASM...');
  readonly monacoReady = signal(false);
  readonly compileMs = signal<number | null>(null);
  readonly updateMode = signal<string>('');
  readonly emittedFiles = signal<Record<string, string>>({});
  readonly compiledStyles = signal<Record<string, string>>({});
  readonly diagnostics = signal<WorkspaceDiag[]>([]);
  readonly consoleLogs = signal<ConsoleEntry[]>([]);
  readonly terminalLogCount = computed(
    () => this.consoleLogs().filter((c) => c.level === 'log' || c.level === 'info').length,
  );
  readonly terminalWarnCount = computed(
    () => this.consoleLogs().filter((c) => c.level === 'warn').length,
  );
  readonly terminalErrCount = computed(
    () => this.consoleLogs().filter((c) => c.level === 'error').length,
  );
  readonly filteredConsoleLogs = computed(() => {
    const f = this.terminalFilter();
    const list = this.consoleLogs();
    if (f === 'all') return list;
    if (f === 'log') return list.filter((c) => c.level === 'log' || c.level === 'info');
    return list.filter((c) => c.level === f);
  });
  readonly previewHtml = signal<SafeHtml | null>(null);

  readonly creatingFile = signal(false);
  readonly newFilePath = signal('/src/app/widget.component.ts');
  readonly creatingFolder = signal(false);
  readonly newFolderPath = signal('/src/assets/fonts');
  readonly folders = signal<string[]>(['/src/assets', '/src/styles']);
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
  readonly publishingPreview = signal(false);
  readonly publishedId = signal<string | null>(null);
  readonly publishedUrl = signal<string | null>(null);
  readonly publishModalOpen = signal(false);
  readonly copiedPublishUrl = signal(false);
  readonly explorerWidth = signal(230);
  readonly editorRatio = signal(52);
  readonly terminalHeight = signal(175);
  readonly resizingPane = signal<'explorer' | 'editor' | 'terminal' | null>(null);
  readonly ideGridColumns = computed(
    () =>
      `${this.explorerWidth()}px 6px minmax(260px, ${this.editorRatio()}fr) 6px minmax(260px, ${100 - this.editorRatio()}fr)`,
  );
  private lastPreviewSnapshot: {
    importMapEntries: Record<string, string>;
    vendorFiles: Record<string, string>;
    linkedInline: Record<string, string>;
    rewrittenVfs: Record<string, string>;
    rewrittenHmr: Record<string, string>;
    vfsAssets: Record<string, { content: string; isBase64?: boolean; mime: string }>;
    globalCss: string;
  } | null = null;

  private readonly linkedPkgCache = new Map<string, string>();
  private readonly vendorJsCache = new Map<string, string>();
  private readonly externalCssCache = new Map<string, string>();

  private wasmMod: any = null;
  private blobUrls: string[] = [];
  private debounceTimer: any = null;
  private messageListener: ((ev: MessageEvent) => void) | null = null;
  private prevNonHmrJs = new Map<string, string>();
  private prevHmrUpdates = new Map<string, string>();
  private prevGlobalCss = '';
  private prevIndexHtml = '';
  private hasBootedIframe = false;
  private hmrSeq = 0;

  // Monaco Editor runtime handles
  private monacoApi: any = null;
  private monacoEditor: any = null;
  private monacoModels = new Map<string, any>();
  private isApplyingDocToMonaco = false;
  private monacoDtsLoaded = false;
  private themeObserver: MutationObserver | null = null;
  private uploadTargetDir = '/src/assets';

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
      await this.installPackageSpec(raw);
      this.pkgInput.set('');
    } finally {
      this.addingPkg.set(false);
    }
  }

  private async installPackageSpec(raw: string) {
    let name = raw;
    let version = '';
    const atIdx = raw.lastIndexOf('@');
    if (atIdx > 0) {
      name = raw.slice(0, atIdx);
      version = raw.slice(atIdx + 1);
    }
    let tarballUrl = '';
    try {
      const targetVer = version || 'latest';
      const res = await fetch(`https://registry.npmjs.org/${encodeURIComponent(name)}/${encodeURIComponent(targetVer)}`);
      if (res.ok) {
        const data = await res.json();
        version = data?.version || version || 'latest';
        tarballUrl = data?.dist?.tarball || '';
      } else {
        version = version || 'latest';
      }
    } catch {
      version = version || 'latest';
    }

    if (tarballUrl && this.wasmMod?.unpack_npm_tgz) {
      try {
        const tgzResp = await fetch(tarballUrl);
        if (tgzResp.ok) {
          const bytes = new Uint8Array(await tgzResp.arrayBuffer());
          const unpackedRaw = this.wasmMod.unpack_npm_tgz(name, bytes);
          const unpacked = JSON.parse(unpackedRaw);
          if (unpacked && !unpacked.error && unpacked.files) {
            for (const [vfsPath, content] of Object.entries<string>(unpacked.files)) {
              this.unpackedNodeModules.set(vfsPath, content);
            }
            this.appendTermLog(
              'info',
              `+ ${name}@${unpacked.version || version} unpacked ${unpacked.filesCount ?? 0} files via Rust flate2+tar (Partial-Ivy: ${unpacked.isPartialIvy ? 'yes' : 'no'})`,
            );
          }
        }
      } catch {
        this.appendTermLog('warn', `Tarball fetch skipped for ${name}; using esm.sh CDN fallback`);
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
    this.persistWorkspace();
    this.syncMonacoWorkspaceLibs();
    this.hasBootedIframe = false;
    this.compileNow();
  }

  focusTerminalInput() {
    this.termInputRef?.nativeElement?.focus();
  }

  onTerminalKeydown(ev: KeyboardEvent) {
    if (ev.key === 'Enter') {
      ev.preventDefault();
      void this.runTerminalCommand();
    } else if (ev.key === 'l' && (ev.ctrlKey || ev.metaKey)) {
      ev.preventDefault();
      this.consoleLogs.set([]);
    } else if (ev.key === 'ArrowUp') {
      if (this.terminalHistory.length === 0) return;
      ev.preventDefault();
      this.terminalHistIdx =
        this.terminalHistIdx <= 0 ? this.terminalHistory.length - 1 : this.terminalHistIdx - 1;
      this.terminalCmd.set(this.terminalHistory[this.terminalHistIdx] ?? '');
    } else if (ev.key === 'ArrowDown') {
      if (this.terminalHistory.length === 0) return;
      ev.preventDefault();
      if (this.terminalHistIdx >= this.terminalHistory.length - 1) {
        this.terminalHistIdx = -1;
        this.terminalCmd.set('');
      } else {
        this.terminalHistIdx += 1;
        this.terminalCmd.set(this.terminalHistory[this.terminalHistIdx] ?? '');
      }
    }
  }

  async runTerminalCommand() {
    const cmd = this.terminalCmd().trim();
    this.terminalCmd.set('');
    if (!cmd) return;

    this.terminalHistory.push(cmd);
    if (this.terminalHistory.length > 50) this.terminalHistory.shift();
    this.terminalHistIdx = -1;

    this.appendTermLog('info', `${this.terminalCwd()} $ ${cmd}`);

    if (!this.wasmMod?.exec_shell) {
      this.appendTermLog('error', 'WASM shell not ready yet.');
      return;
    }

    const raw = this.wasmMod.exec_shell(
      JSON.stringify(this.files()),
      JSON.stringify(this.folders()),
      this.terminalCwd(),
      cmd,
    );
    const res = JSON.parse(raw);
    if (typeof res.cwd === 'string') this.terminalCwd.set(res.cwd);
    if (res.stdout) {
      for (const line of String(res.stdout).split('\n')) {
        if (line !== '') this.appendTermLog('log', line);
      }
    }
    if (res.stderr) {
      for (const line of String(res.stderr).split('\n')) {
        if (line !== '') this.appendTermLog('error', line);
      }
    }
    if (res.fsChanged && res.files) {
      this.files.set(res.files);
      if (Array.isArray(res.folders)) this.folders.set(res.folders);
      const validTabs = this.openTabs().filter((t) => t in res.files);
      const allKeys = Object.keys(res.files);
      const nextTabs = validTabs.length > 0 ? validTabs : allKeys.slice(0, 1);
      this.openTabs.set(nextTabs);
      if (!(this.activePath() in res.files) && nextTabs[0]) {
        this.activePath.set(nextTabs[0]);
      }
      this.syncEditorDocument(this.activePath());
      this.persistWorkspace();
      this.compileNow();
    }

    if (res.action === 'clear') {
      this.consoleLogs.set([]);
    } else if (res.action === 'ngrs_build' || res.action === 'ngrs_serve') {
      this.hasBootedIframe = false;
      this.compileNow();
    } else if (res.action === 'npm_install' && res.actionArg) {
      await this.installPackageSpec(res.actionArg);
    } else if (res.action === 'npm_uninstall' && res.actionArg) {
      this.removePackage(res.actionArg);
      this.appendTermLog('log', `- removed ${res.actionArg}`);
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
      for (const k of [...this.unpackedNodeModules.keys()]) {
        if (k.startsWith(`/node_modules/${name}/`)) {
          this.unpackedNodeModules.delete(k);
        }
      }
      this.persistWorkspace();
      this.syncMonacoWorkspaceLibs();
      this.hasBootedIframe = false;
      this.compileNow();
    } catch {}
  }

  readonly treeNodes = computed<TreeNode[]>(() => {
    const collapsed = this.collapsedDirs();
    const fileKeys = Object.keys(this.files());
    const explicitFolders = this.folders();

    // Represent folders via a synthetic sentinel when sorting alongside files so empty folders appear too
    type Entry = { path: string; isFolderOnly: boolean };
    const entries: Entry[] = [
      ...fileKeys.map((p) => ({ path: p, isFolderOnly: false })),
      ...explicitFolders.map((d) => ({ path: `${d}/.keep`, isFolderOnly: true })),
    ];

    entries.sort((a, b) => {
      const aParts = a.path.split('/').filter(Boolean);
      const bParts = b.path.split('/').filter(Boolean);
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
    for (const entry of entries) {
      const parts = entry.path.split('/').filter(Boolean);
      for (let i = 0; i < parts.length - 1; i++) {
        const dirPath = '/' + parts.slice(0, i + 1).join('/');
        if (!seenDirs.has(dirPath)) {
          seenDirs.add(dirPath);
          if (!isHiddenByAncestor(dirPath, i)) {
            nodes.push({ path: dirPath, name: parts[i], depth: i, isDir: true });
          }
        }
      }
      if (!entry.isFolderOnly && !isHiddenByAncestor(entry.path)) {
        nodes.push({
          path: entry.path,
          name: parts[parts.length - 1] || entry.path,
          depth: Math.max(0, parts.length - 1),
          isDir: false,
        });
      }
    }
    return nodes;
  });

  toggleNewFolder() {
    this.creatingFile.set(false);
    this.creatingFolder.update((v) => !v);
  }

  startNewFolderInDir(dirPath: string, ev: Event) {
    ev.stopPropagation();
    this.collapsedDirs.update((prev) => {
      const next = new Set(prev);
      next.delete(dirPath);
      return next;
    });
    this.creatingFile.set(false);
    this.newFolderPath.set(`${dirPath}/fonts`);
    this.creatingFolder.set(true);
  }

  confirmNewFolder() {
    let raw = this.newFolderPath().trim().replace(/\\/g, '/').replace(/\/+$/, '');
    if (!raw) return;
    if (!raw.startsWith('/')) raw = '/' + raw;
    this.folders.update((prev) => (prev.includes(raw) ? prev : [...prev, raw]));
    this.creatingFolder.set(false);
    this.persistWorkspace();
  }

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

    this.restoreLayoutFromStorage();
    await this.restoreFromUrlOrStorage();
    if (this.monacoEditor) {
      this.syncEditorDocument(this.activePath());
    }

    this.messageListener = (ev: MessageEvent) => {
      if (ev.data && ev.data.source === 'ngrs-pg-console') {
        this.appendTermLog(ev.data.level || 'log', String(ev.data.text ?? ''));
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
      this.syncMonacoBuiltinDts();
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

  ngAfterViewChecked() {
    if (isPlatformBrowser(this.platformId)) {
      this.ensureMonacoAttached();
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
      noSemanticValidation: false,
      noSyntaxValidation: false,
      diagnosticCodesToIgnore: [2300, 2687, 2717, 2403],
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

    monaco.editor.defineTheme('ngrs-light', {
      base: 'vs',
      inherit: true,
      rules: [
        { token: 'keyword', foreground: 'C2410C' },
        { token: 'type.identifier', foreground: '1D4ED8' },
        { token: 'string', foreground: '15803D' },
        { token: 'comment', foreground: '64748B', fontStyle: 'italic' },
      ],
      colors: {
        'editor.background': '#ffffff',
        'editor.lineHighlightBackground': '#f1f5f9',
        'editorCursor.foreground': '#ea580c',
        'editorLineNumber.foreground': '#94a3b8',
        'editorLineNumber.activeForeground': '#0f172a',
        'editor.selectionBackground': '#ea580c24',
      },
    });

    const isLight = document.documentElement.getAttribute('data-theme') === 'light';
    const liveHostEl = this.monacoHostRef?.nativeElement ?? hostEl;
    this.mountMonacoEditor(liveHostEl, isLight ? 'ngrs-light' : 'ngrs-dark');

    this.monacoReady.set(true);
    this.monacoEditor?.layout();
    this.registerMonacoCompletionProviders();
    this.syncMonacoBuiltinDts();
    this.syncEditorDiagnostics();

    this.themeObserver = new MutationObserver(() => {
      const nextTheme = document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
      this.monacoApi?.editor?.setTheme(nextTheme === 'light' ? 'ngrs-light' : 'ngrs-dark');
      this.previewFrameRef?.nativeElement?.contentWindow?.postMessage(
        { source: 'ngrs-pg-theme', theme: nextTheme },
        '*',
      );
    });
    this.themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['data-theme'],
    });
  }

  private mountMonacoEditor(hostEl: HTMLDivElement, themeName?: string) {
    if (!this.monacoApi || !hostEl || !hostEl.isConnected) return;
    this.monacoEditor?.dispose?.();
    const isLight = document.documentElement.getAttribute('data-theme') === 'light';
    const initialModel = this.getOrCreateModel(this.activePath());
    this.monacoEditor = this.monacoApi.editor.create(hostEl, {
      model: initialModel,
      theme: themeName ?? (isLight ? 'ngrs-light' : 'ngrs-dark'),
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
      quickSuggestions: { other: true, comments: false, strings: true },
      suggestOnTriggerCharacters: true,
      acceptSuggestionOnEnter: 'on',
      tabCompletion: 'on',
      parameterHints: { enabled: true },
      snippetSuggestions: 'inline',
    });

    this.monacoEditor.onDidChangeModelContent(() => {
      if (this.isApplyingDocToMonaco) return;
      const model = this.monacoEditor.getModel();
      const val = model?.getValue() ?? '';
      this.updateFileContent(this.activePath(), val);
    });

    if (this.monacoApi?.KeyMod && this.monacoApi?.KeyCode) {
      this.monacoEditor.addCommand(
        this.monacoApi.KeyMod.CtrlCmd | this.monacoApi.KeyCode.KeyS,
        () => this.handleSaveShortcut(),
      );
      this.monacoEditor.addCommand(
        this.monacoApi.KeyMod.Shift | this.monacoApi.KeyMod.Alt | this.monacoApi.KeyCode.KeyF,
        () => this.formatActiveFile(),
      );
      this.monacoEditor.addAction({
        id: 'ngrs.goToDefinition',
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

  async goToDefinitionAtCursor() {
    if (!this.monacoApi || !this.monacoEditor) return;
    const model = this.monacoEditor.getModel();
    const pos = this.monacoEditor.getPosition();
    if (!model || !pos) return;
    try {
      const getWorker = await this.monacoApi.languages?.typescript?.getTypeScriptWorker?.();
      if (!getWorker) return;
      const client = await getWorker(model.uri);
      const offset = model.getOffsetAt(pos);
      const defs = await client.getDefinitionAtPosition(model.uri.toString(), offset);
      const def = Array.isArray(defs) ? defs[0] : null;
      if (!def?.fileName) return;

      const raw = String(def.fileName).replace(/^file:\/\//, '');
      const targetPath = raw.startsWith('/') ? raw : `/${raw}`;
      if (!(targetPath in this.files()) && this.getVirtualReadOnlyContent(targetPath) === undefined) {
        return;
      }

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

  isFileDirty(path: string): boolean {
    const cur = this.files()[path];
    const base = this.savedBaselineFiles()[path];
    return cur !== undefined && cur !== base;
  }

  @HostListener('window:keydown', ['$event'])
  onWindowKeydown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 's') {
      ev.preventDefault();
      this.handleSaveShortcut();
    }
  }

  private handleSaveShortcut() {
    this.persistWorkspace();
    this.compileNow();
    if (this.cloudId() && this.canEditCloud()) {
      void this.saveToCloud();
    } else {
      this.savedBaselineFiles.set({ ...this.files() });
      this.setTransientCloudStatus('Saved locally');
    }
  }

  private formatActiveFile() {
    const path = this.activePath();
    if (path.endsWith('.html')) {
      this.formatActiveHtml();
      return;
    }
    if (path.endsWith('.json')) {
      try {
        const formatted = JSON.stringify(JSON.parse(this.activeFileContent()), null, 2) + '\n';
        this.updateFileContent(path, formatted);
        this.syncEditorDocument(path);
        this.setTransientCloudStatus('Formatted JSON');
      } catch {}
      return;
    }
    this.monacoEditor?.getAction?.('editor.action.formatDocument')?.run?.();
  }

  private ensureMonacoAttached() {
    if (!this.monacoApi || !this.monacoEditor) return;
    const hostEl = this.monacoHostRef?.nativeElement;
    const domNode = this.monacoEditor.getDomNode?.();
    if (hostEl && hostEl.isConnected && (!domNode || !domNode.isConnected || domNode.parentElement !== hostEl)) {
      this.mountMonacoEditor(hostEl);
      this.monacoEditor?.layout();
      this.syncEditorDiagnostics();
    }
  }

  private builtinDtsCache: Record<string, string> | null = null;
  private monacoDisposables: Array<{ dispose?: () => void }> = [];
  private installedImportSpecifiers: string[] = [];

  private syncMonacoBuiltinDts() {
    if (!this.monacoApi) return;
    if (!this.builtinDtsCache && this.wasmMod?.get_builtin_angular_dts) {
      try {
        this.builtinDtsCache = JSON.parse(this.wasmMod.get_builtin_angular_dts());
        const coreDts = this.builtinDtsCache?.['/node_modules/@angular/core/index.d.ts'];
        if (coreDts && !coreDts.includes('function inject(')) {
          this.builtinDtsCache!['/node_modules/@angular/core/index.d.ts'] =
            coreDts +
            '\nexport interface Signal<T> { (): T; }\n' +
            'export interface WritableSignal<T> extends Signal<T> { set(v: T): void; update(fn: (v: T) => T): void; }\n' +
            'export declare function inject<T = any>(token: any, options?: any): T;\n' +
            'export declare function signal<T>(initialValue: T): WritableSignal<T>;\n' +
            'export declare function computed<T>(computation: () => T): Signal<T>;\n' +
            'export declare function effect(effectFn: () => void): any;\n' +
            'export declare function input<T = any>(initialValue?: T): any;\n' +
            'export declare function output<T = any>(): any;\n';
        }
        this.monacoDtsLoaded = true;
      } catch {}
    }
    this.syncMonacoWorkspaceLibs();
  }

  private syncMonacoWorkspaceLibs() {
    const tsDefaults = this.monacoApi?.languages?.typescript?.typescriptDefaults;
    if (!tsDefaults) return;
    try {
      tsDefaults.setEagerModelSync(true);

      let baseUrl = 'file:///';
      let paths: Record<string, string[]> = {};
      const tsconfigRaw = this.files()['/tsconfig.json'];
      if (tsconfigRaw) {
        try {
          const parsed = JSON.parse(tsconfigRaw);
          const co = parsed?.compilerOptions;
          if (typeof co?.baseUrl === 'string') {
            const cleaned = co.baseUrl.trim().replace(/^\.?\/?/, '').replace(/\/+$/, '');
            baseUrl = cleaned ? `file:///${cleaned}/` : 'file:///';
          }
          if (co?.paths && typeof co.paths === 'object') {
            paths = co.paths;
          }
        } catch {}
      }

      const resolvedPaths: Record<string, string[]> = { ...paths };
      const specSet = new Set<string>(Object.keys(this.getPkgDependencies()));
      if (this.builtinDtsCache) {
        for (const dtsPath of Object.keys(this.builtinDtsCache)) {
          const m = dtsPath.match(/^\/node_modules\/(@[^/]+\/[^/]+|[^/]+)(?:\/(.+?))?\/index\.d\.ts$/);
          if (m) specSet.add(m[2] ? `${m[1]}/${m[2]}` : m[1]);
        }
      }

      // Map package.json "exports" for unpacked packages (e.g. @angular/material/button -> types)
      for (const [vfsPath, content] of this.unpackedNodeModules.entries()) {
        if (!vfsPath.endsWith('/package.json')) continue;
        const pkgMatch = vfsPath.match(/^\/node_modules\/(@[^/]+\/[^/]+|[^/]+)\/package\.json$/);
        if (!pkgMatch) continue;
        const pkgName = pkgMatch[1];
        try {
          const pkgJson = JSON.parse(content);
          const exps = pkgJson?.exports;
          if (exps && typeof exps === 'object') {
            for (const [subKey, val] of Object.entries<any>(exps)) {
              if (subKey.includes('*') || subKey.endsWith('.json') || subKey.endsWith('.css')) continue;
              const importSpec = subKey === '.' ? pkgName : `${pkgName}/${subKey.replace(/^\.\//, '')}`;
              specSet.add(importSpec);
              const typesTarget =
                typeof val === 'object' && val
                  ? val.types || val.typings || val.default?.types
                  : undefined;
              if (typeof typesTarget === 'string') {
                const relDts = typesTarget.replace(/^\.\//, '');
                const fullDts = `/node_modules/${pkgName}/${relDts}`;
                if (this.unpackedNodeModules.has(fullDts)) {
                  resolvedPaths[importSpec] = [fullDts.replace(/^\/+/, '')];
                }
              } else {
                const subClean = subKey.replace(/^\.\//, '');
                const candidateDts =
                  subKey === '.'
                    ? `/node_modules/${pkgName}/index.d.ts`
                    : `/node_modules/${pkgName}/${subClean}/index.d.ts`;
                if (this.unpackedNodeModules.has(candidateDts)) {
                  resolvedPaths[importSpec] = [candidateDts.replace(/^\/+/, '')];
                }
              }
            }
          }
        } catch {}
      }
      this.installedImportSpecifiers = [...specSet].sort();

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
      if (this.builtinDtsCache) {
        for (const [dtsPath, content] of Object.entries(this.builtinDtsCache)) {
          libs.push({ content, filePath: `file://${dtsPath}` });
        }
      }
      for (const [path, content] of Object.entries(this.files())) {
        if (path.endsWith('.ts') || path.endsWith('.mts') || path.endsWith('.d.ts')) {
          libs.push({ content, filePath: `file://${path}` });
        }
      }
      for (const [path, content] of this.unpackedNodeModules.entries()) {
        if (path.endsWith('.d.ts') || path.endsWith('/package.json')) {
          libs.push({ content, filePath: `file://${path}` });
        }
      }
      tsDefaults.setExtraLibs(libs);
    } catch {}
  }

  private registerMonacoCompletionProviders() {
    if (!this.monacoApi || this.monacoDisposables.length > 0) return;
    const m = this.monacoApi;
    const Kind = m.languages.CompletionItemKind;
    const Rule = m.languages.CompletionItemInsertTextRule;

    const htmlSub = m.languages.registerCompletionItemProvider('html', {
      triggerCharacters: ['@', '<', '(', '[', '*', '#'],
      provideCompletionItems: (model: any, position: any) => {
        const word = model.getWordUntilPosition(position);
        const linePrefix = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
        const range = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: word.startColumn,
          endColumn: word.endColumn,
        };
        const atRange = linePrefix.endsWith('@')
          ? { ...range, startColumn: position.column - 1 }
          : range;

        const suggestions: any[] = [
          {
            label: '@if',
            kind: Kind.Snippet,
            insertText: '@if (${1:condition}) {\n  $0\n}',
            insertTextRules: Rule.InsertAsSnippet,
            documentation: 'Angular @if control flow block',
            range: atRange,
          },
          {
            label: '@else',
            kind: Kind.Snippet,
            insertText: '@else {\n  $0\n}',
            insertTextRules: Rule.InsertAsSnippet,
            documentation: 'Angular @else branch',
            range: atRange,
          },
          {
            label: '@for',
            kind: Kind.Snippet,
            insertText: '@for (${1:item} of ${2:items}; track ${3:$index}) {\n  $0\n}',
            insertTextRules: Rule.InsertAsSnippet,
            documentation: 'Angular @for loop with track expression',
            range: atRange,
          },
          {
            label: '@switch',
            kind: Kind.Snippet,
            insertText: '@switch (${1:value}) {\n  @case (${2:match}) {\n    $0\n  }\n  @default {\n  }\n}',
            insertTextRules: Rule.InsertAsSnippet,
            documentation: 'Angular @switch control flow block',
            range: atRange,
          },
          {
            label: '@defer',
            kind: Kind.Snippet,
            insertText: '@defer {\n  $0\n} @placeholder {\n  <span>Loading...</span>\n}',
            insertTextRules: Rule.InsertAsSnippet,
            documentation: 'Angular @defer lazy block',
            range: atRange,
          },
          {
            label: '(click)',
            kind: Kind.Event,
            insertText: '(click)="${1:handler()}"',
            insertTextRules: Rule.InsertAsSnippet,
            range,
          },
          {
            label: '(input)',
            kind: Kind.Event,
            insertText: '(input)="${1:onInput($any($event.target).value)}"',
            insertTextRules: Rule.InsertAsSnippet,
            range,
          },
          {
            label: '[ngClass]',
            kind: Kind.Property,
            insertText: '[ngClass]="{ ${1:active}: ${2:cond} }"',
            insertTextRules: Rule.InsertAsSnippet,
            range,
          },
          {
            label: '[(ngModel)]',
            kind: Kind.Property,
            insertText: '[(ngModel)]="${1:value}"',
            insertTextRules: Rule.InsertAsSnippet,
            range,
          },
        ];

        for (const [p, content] of Object.entries(this.files())) {
          if (!p.endsWith('.ts') && !p.endsWith('.mts')) continue;
          const matches = content.matchAll(/selector\s*:\s*['"`]([a-z][a-z0-9-]*)['"`]/g);
          for (const match of matches) {
            const sel = match[1];
            if (sel === 'app-root') continue;
            suggestions.push({
              label: `<${sel}>`,
              kind: Kind.Class,
              insertText: `<${sel}$1></${sel}>`,
              insertTextRules: Rule.InsertAsSnippet,
              documentation: `Component selector from ${p}`,
              range: linePrefix.endsWith('<') ? { ...range, startColumn: position.column - 1 } : range,
            });
          }
        }
        return { suggestions };
      },
    });

    const cssVars = [
      '--pg-body-bg',
      '--pg-body-text',
      '--pg-card-bg',
      '--pg-card-border',
      '--pg-card-text',
      '--pg-input-bg',
    ];
    for (const lang of ['scss', 'css']) {
      const sub = m.languages.registerCompletionItemProvider(lang, {
        triggerCharacters: ['@', '-'],
        provideCompletionItems: (model: any, position: any) => {
          const word = model.getWordUntilPosition(position);
          const range = {
            startLineNumber: position.lineNumber,
            endLineNumber: position.lineNumber,
            startColumn: word.startColumn,
            endColumn: word.endColumn,
          };
          const suggestions: any[] = cssVars.map((v) => ({
            label: v,
            kind: Kind.Variable,
            insertText: `var(${v})`,
            documentation: 'Playground theme CSS variable',
            range,
          }));
          if (lang === 'scss') {
            suggestions.push({
              label: '@use',
              kind: Kind.Snippet,
              insertText: "@use '${1:tokens}';",
              insertTextRules: Rule.InsertAsSnippet,
              range,
            });
          }
          return { suggestions };
        },
      });
      this.monacoDisposables.push(sub);
    }
    this.monacoDisposables.push(htmlSub);

    const tsImportSub = m.languages.registerCompletionItemProvider('typescript', {
      triggerCharacters: ["'", '"', '/'],
      provideCompletionItems: (model: any, position: any) => {
        const linePrefix = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
        const mImport = linePrefix.match(/(?:from\s+|import\s*\(\s*|import\s+)(['"])([^'"]*)$/);
        if (!mImport) return { suggestions: [] };

        const typed = mImport[2];
        const startCol = position.column - typed.length;
        const range = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: startCol,
          endColumn: position.column,
        };

        const lastSlash = typed.lastIndexOf('/');
        const filterPrefixLen = lastSlash >= 0 ? lastSlash + 1 : 0;
        const makeImportItem = (spec: string, kind: any, detail: string) => {
          if (typed && !spec.toLowerCase().includes(typed.toLowerCase())) return null;
          const filterText =
            lastSlash >= 0 && spec.startsWith(typed.slice(0, filterPrefixLen))
              ? spec.slice(filterPrefixLen)
              : spec;
          return {
            label: spec,
            kind,
            insertText: spec,
            filterText,
            detail,
            range,
          };
        };

        const suggestions: any[] = [];
        for (const spec of this.installedImportSpecifiers) {
          const item = makeImportItem(spec, Kind.Module, 'Installed package');
          if (item) suggestions.push(item);
        }

        const aliases = this.parseTsconfigPathAliases();
        const curDir = this.activePath().replace(/\/[^/]+$/, '');
        for (const fPath of Object.keys(this.files())) {
          if ((!fPath.endsWith('.ts') && !fPath.endsWith('.mts')) || fPath === this.activePath() || fPath.endsWith('.d.ts')) {
            continue;
          }
          const noExt = fPath.replace(/\.(mts|ts)$/, '');
          const rel = fPath.startsWith(`${curDir}/`)
            ? './' + noExt.slice(curDir.length + 1)
            : './' + noExt.replace(/^\/+/, '');
          const relItem = makeImportItem(rel, Kind.File, fPath);
          if (relItem) suggestions.push(relItem);
          for (const a of aliases) {
            if (noExt.startsWith(a.targetPrefix) && noExt.endsWith(a.targetSuffix)) {
              const mid = noExt.slice(a.targetPrefix.length, noExt.length - a.targetSuffix.length);
              const aliased = `${a.prefix}${mid}${a.suffix}`;
              const aliasItem = makeImportItem(aliased, Kind.Module, fPath);
              if (aliasItem) suggestions.push(aliasItem);
            }
          }
        }
        return { suggestions };
      },
    });
    this.monacoDisposables.push(tsImportSub);

    if (typeof m.editor?.registerEditorOpener === 'function') {
      const openerSub = m.editor.registerEditorOpener({
        openCodeEditor: (_source: any, resource: any, selectionOrPosition: any) => {
          const rawPath = resource?.path || '';
          const normPath = rawPath.startsWith('/') ? rawPath : `/${rawPath}`;
          if (!(normPath in this.files()) && this.getVirtualReadOnlyContent(normPath) === undefined) {
            return false;
          }
          this.openFile(normPath);
          if (this.monacoEditor && selectionOrPosition) {
            const line = selectionOrPosition.startLineNumber ?? selectionOrPosition.lineNumber ?? 1;
            const col = selectionOrPosition.startColumn ?? selectionOrPosition.column ?? 1;
            setTimeout(() => {
              this.monacoEditor?.revealLineInCenter?.(line);
              this.monacoEditor?.setPosition?.({ lineNumber: line, column: col });
              this.monacoEditor?.focus?.();
            }, 0);
          }
          return true;
        },
      });
      this.monacoDisposables.push(openerSub);
    }
  }

  private getVirtualReadOnlyContent(path: string): string | undefined {
    const noSlash = path.replace(/^\/+/, '');
    return (
      this.builtinDtsCache?.[path] ??
      this.builtinDtsCache?.[noSlash] ??
      this.unpackedNodeModules.get(path) ??
      this.unpackedNodeModules.get(`/${noSlash}`)
    );
  }

  isReadOnlyTab(path: string): boolean {
    return !(path in this.files()) && this.getVirtualReadOnlyContent(path) !== undefined;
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
    const content = this.files()[path] ?? this.getVirtualReadOnlyContent(path) ?? '';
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
    this.ensureMonacoAttached();
    if (!this.monacoEditor || !this.monacoApi) return;
    const model = this.getOrCreateModel(path);
    if (model && this.monacoEditor.getModel() !== model) {
      this.monacoEditor.setModel(model);
    }
    this.monacoEditor.updateOptions({ readOnly: this.isReadOnlyTab(path) });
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

  private parseFileLocation(text: string): { file: string; line?: number; col?: number } | null {
    const m = text.match(/(\/(?:src|tsconfig\.json|package\.json|angular\.json)[^\s:()]*)(?::(\d+))?(?::(\d+))?/);
    if (!m || !(m[1] in this.files())) return null;
    return {
      file: m[1],
      line: m[2] ? Number(m[2]) : undefined,
      col: m[3] ? Number(m[3]) : undefined,
    };
  }

  hasFileLocation(text: string): boolean {
    return this.parseFileLocation(text) !== null;
  }

  onTerminalLogClick(text: string) {
    const loc = this.parseFileLocation(text);
    if (!loc) return;
    this.jumpToDiagnostic({
      file: loc.file,
      line: loc.line,
      col: loc.col,
      code: 0,
      category: 'error',
      message: text,
    });
  }

  selectPreset(id: string) {
    const found = PRESETS.find((p) => p.id === id);
    if (!found) return;
    this.hasBootedIframe = false;
    this.presetId.set(found.id);
    this.files.set({ ...found.files });
    this.savedBaselineFiles.set({ ...found.files });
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

  setMobileCodePane() {
    this.mobilePane.set('code');
    setTimeout(() => this.monacoEditor?.layout(), 0);
  }

  openFile(path: string) {
    if (!(path in this.files()) && this.getVirtualReadOnlyContent(path) === undefined) return;
    if (!this.openTabs().includes(path)) {
      this.openTabs.update((tabs) => [...tabs, path]);
    }
    this.activePath.set(path);
    this.syncEditorDocument(path);
    if (isPlatformBrowser(this.platformId) && window.innerWidth <= 1060) {
      this.setMobileCodePane();
    }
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
    this.debounceTimer = setTimeout(() => this.syncMonacoWorkspaceLibs(), 400);
  }

  formatActiveHtml() {
    if (!this.wasmMod || !this.isHtmlFile()) return;
    const formatted = this.wasmMod.format_angular_html(this.activeFileContent());
    this.files.update((map) => ({ ...map, [this.activePath()]: formatted }));
    this.syncEditorDocument(this.activePath());
    this.persistWorkspace();
    this.compileNow();
  }

  async compileNow() {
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
      await this.applyCompileResult(
        parsed.emittedFiles,
        parsed.hmrUpdates || {},
        parsed.styles || {},
      );
    }
  }

  private async applyCompileResult(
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

    const ngOpts = this.readAngularJsonOptions();
    const globalCss = await this.resolveGlobalStylesCss(styles, ngOpts.styles);

    const rewrittenHmr: Record<string, string> = {};
    for (const [id, code] of Object.entries(hmrUpdates)) {
      const jsPath = id.split('@')[0].replace(/\.(mts|ts)$/, '.js');
      rewrittenHmr[id] = this.rewriteForIframe(jsPath, code, availableJs);
    }

    const indexHtml = this.files()['/src/index.html'] || DEFAULT_INDEX_HTML;
    const canHmr =
      this.hasBootedIframe &&
      Boolean(this.previewFrameRef?.nativeElement?.contentWindow) &&
      indexHtml === this.prevIndexHtml &&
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
        const ms = this.compileMs() ?? 0;
        const targets = changedIds.map((c) => decodeURIComponent(c).split('@')[0].split('/').pop()).join(', ') || 'styles';
        this.appendTermLog('info', `[hmr] Component/style update -> ${targets} (${ms} ms)`);
        this.appendTermLog('ok', `✔ ɵɵreplaceMetadata applied (Signal state preserved)`);
      }
      if (this.diagnostics().length > 0) {
        for (const d of this.diagnostics()) {
          this.appendTermLog('error', `✖ ${d.file || 'workspace'}:${d.line || 1}:${d.col || 1} [TS/NG${d.code}] ${d.message}`);
        }
      }
      return;
    }

    this.prevNonHmrJs = nextNonHmr;
    this.prevHmrUpdates = new Map(Object.entries(rewrittenHmr));
    this.prevGlobalCss = globalCss;
    this.prevIndexHtml = indexHtml;
    this.hasBootedIframe = true;
    this.updateMode.set('Pure AOT Boot');
    await this.renderWorkspacePreview(emitted, rewrittenHmr, globalCss, availableJs, ngOpts.assets);
    this.logServeBuild(emitted, globalCss);
  }

  private appendTermLog(level: ConsoleEntry['level'], text: string) {
    const time = new Date().toLocaleTimeString('en-US', { hour12: false });
    this.consoleLogs.update((prev) => [...prev.slice(-199), { level, text, time }]);
    queueMicrotask(() => {
      const el = this.terminalBodyRef?.nativeElement;
      if (el) el.scrollTop = el.scrollHeight;
    });
  }

  private logServeBuild(emitted: Record<string, string>, globalCss: string) {
    const ms = this.compileMs() ?? 0;
    this.appendTermLog('cmd', `$ ngrs serve --playground (Pure AOT WASM)`);
    this.appendTermLog('ok', `✔ Application bundle generation complete. [${ms} ms]`);
    const lines = Object.entries(emitted).map(([p, code]) => {
      const kb = (code.length / 1024).toFixed(2);
      return `  ${p.padEnd(32)} ${kb.padStart(6)} kB`;
    });
    if (globalCss.length > 0) {
      lines.push(`  ${'/styles.css'.padEnd(32)} ${(globalCss.length / 1024).toFixed(2).padStart(6)} kB`);
    }
    this.appendTermLog('log', `Initial virtual chunks | Files | Raw size\n${lines.join('\n')}`);
    for (const d of this.diagnostics()) {
      this.appendTermLog('error', `✖ ${d.file || 'workspace'}:${d.line || 1}:${d.col || 1} [${d.code}] ${d.message}`);
    }
    this.appendTermLog('info', `  ➜  Preview: about:srcdoc (Zero-JIT Pure AOT + HMR enabled)`);
  }

  private readAngularJsonOptions(): {
    styles: string[];
    assets: Array<{ input: string; output: string }>;
  } {
    const fallback = {
      styles: ['src/styles.scss', 'src/styles.css'],
      assets: [
        { input: '/src/assets', output: '/assets' },
        { input: '/public', output: '' },
      ],
    };
    const raw = this.files()['/angular.json'];
    if (!raw) return fallback;
    try {
      const parsed = JSON.parse(raw);
      const projects = parsed?.projects && typeof parsed.projects === 'object'
        ? Object.values(parsed.projects) as any[]
        : [];
      const opts = projects[0]?.architect?.build?.options;
      if (!opts || typeof opts !== 'object') return fallback;

      const stylesList: string[] = Array.isArray(opts.styles)
        ? opts.styles
            .map((s: any) => (typeof s === 'string' ? s : s?.input))
            .filter((s: any) => typeof s === 'string' && s.trim().length > 0)
        : fallback.styles;

      const assetsList: Array<{ input: string; output: string }> = Array.isArray(opts.assets)
        ? opts.assets
            .map((a: any) => {
              if (typeof a === 'string') {
                const norm = '/' + a.trim().replace(/^\.?\/?/, '');
                const out = norm === '/public' ? '' : norm === '/src/assets' ? '/assets' : norm;
                return { input: norm, output: out };
              }
              if (a && typeof a.input === 'string') {
                const inp = '/' + a.input.trim().replace(/^\.?\/?/, '');
                const out = typeof a.output === 'string'
                  ? (a.output === '/' || a.output === '.' ? '' : '/' + a.output.replace(/^\.?\/?/, '').replace(/\/$/, ''))
                  : '';
                return { input: inp, output: out };
              }
              return null;
            })
            .filter(Boolean)
        : fallback.assets;

      return { styles: stylesList, assets: assetsList };
    } catch {
      return fallback;
    }
  }

  private async resolveGlobalStylesCss(
    compiledStyles: Record<string, string>,
    styleEntries: string[],
  ): Promise<string> {
    const deps = this.getPkgDependencies();
    const chunks: string[] = [];
    for (const entry of styleEntries) {
      const norm = '/' + entry.trim().replace(/^\.?\/?/, '');
      if (norm in compiledStyles) {
        chunks.push(compiledStyles[norm]);
        continue;
      }
      if (entry.startsWith('http://') || entry.startsWith('https://')) {
        let css = this.externalCssCache.get(entry);
        if (css === undefined) {
          try {
            const r = await fetch(entry);
            css = r.ok ? await r.text() : '';
            this.externalCssCache.set(entry, css);
          } catch {
            css = '';
          }
        }
        if (css) chunks.push(css);
        continue;
      }
      // Package CSS e.g. "@angular/material/prebuilt-themes/azure-blue.css"
      const parts = entry.split('/');
      const rootPkg = entry.startsWith('@') && parts.length >= 2 ? `${parts[0]}/${parts[1]}` : parts[0];
      const ver = deps[rootPkg];
      const sub = entry.slice(rootPkg.length);
      const cdnUrl = ver && ver !== 'latest'
        ? `https://esm.sh/${rootPkg}@${ver}${sub}`
        : `https://esm.sh/${entry}`;
      let css = this.externalCssCache.get(cdnUrl);
      if (css === undefined) {
        try {
          const r = await fetch(cdnUrl);
          css = r.ok ? await r.text() : '';
          this.externalCssCache.set(cdnUrl, css);
        } catch {
          css = '';
        }
      }
      if (css) chunks.push(css);
    }
    return chunks.join('\n');
  }

  triggerUpload(dirPath: string, ev: Event) {
    ev.stopPropagation();
    this.uploadTargetDir = dirPath;
    const el = this.fileUploadRef?.nativeElement;
    if (el) {
      el.value = '';
      el.click();
    }
  }

  async onFilesUploaded(ev: Event) {
    const input = ev.target as HTMLInputElement | null;
    const list = input?.files;
    if (!list || list.length === 0) return;
    const dir = this.uploadTargetDir.replace(/\/+$/, '');
    const textExts = new Set(['ts', 'js', 'mjs', 'html', 'css', 'scss', 'sass', 'json', 'svg', 'txt', 'md']);
    const updates: Record<string, string> = {};
    for (const file of Array.from(list)) {
      const ext = file.name.split('.').pop()?.toLowerCase() || '';
      const dest = `${dir}/${file.name}`;
      if (textExts.has(ext)) {
        updates[dest] = await file.text();
      } else {
        updates[dest] = await new Promise<string>((resolve) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result || ''));
          reader.readAsDataURL(file);
        });
      }
    }
    this.folders.update((prev) => (prev.includes(dir) ? prev : [...prev, dir]));
    this.files.update((prev) => ({ ...prev, ...updates }));
    this.persistWorkspace();
    this.hasBootedIframe = false;
    void this.compileNow();
  }

  private collectVfsAssets(
    assetRules: Array<{ input: string; output: string }>,
  ): Record<string, { mime: string; content: string; isBase64?: boolean }> {
    const out: Record<string, { mime: string; content: string; isBase64?: boolean }> = {};
    const mimeFor = (p: string) => {
      if (p.endsWith('.svg')) return 'image/svg+xml';
      if (p.endsWith('.json')) return 'application/json';
      if (p.endsWith('.css')) return 'text/css';
      if (p.endsWith('.html')) return 'text/html';
      if (p.endsWith('.woff2')) return 'font/woff2';
      if (p.endsWith('.woff')) return 'font/woff';
      if (p.endsWith('.ttf')) return 'font/ttf';
      if (p.endsWith('.png')) return 'image/png';
      if (p.endsWith('.jpg') || p.endsWith('.jpeg')) return 'image/jpeg';
      if (p.endsWith('.webp')) return 'image/webp';
      return 'application/octet-stream';
    };
    const allFiles = this.files();
    for (const rule of assetRules) {
      const prefix = rule.input.endsWith('/') ? rule.input : rule.input + '/';
      for (const [filePath, content] of Object.entries(allFiles)) {
        if (filePath === rule.input || filePath.startsWith(prefix)) {
          const rel = filePath === rule.input
            ? '/' + (filePath.split('/').pop() || '')
            : filePath.slice(rule.input.length);
          const urlPath = (rule.output + rel).replace(/\/+/g, '/');
          const b64Match = content.match(/^data:([^;]+);base64,(.+)$/);
          if (b64Match) {
            out[urlPath] = { mime: b64Match[1] || mimeFor(filePath), content: b64Match[2], isBase64: true };
          } else {
            out[urlPath] = { mime: mimeFor(filePath), content, isBase64: false };
          }
        }
      }
    }
    return out;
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

        // Prefer locally unpacked ESM from Rust flate2+tar when available (and pure ESM)
        const localPkgRaw = this.unpackedNodeModules.get(`/node_modules/${rootPkg}/package.json`);
        if (localPkgRaw && !subpath) {
          try {
            const pkgJson = JSON.parse(localPkgRaw);
            const relEntry =
              pkgJson?.fesm2022 ||
              pkgJson?.module ||
              pkgJson?.esm2022 ||
              pkgJson?.exports?.['.']?.import ||
              pkgJson?.exports?.['.']?.default ||
              (pkgJson?.type === 'module' ? pkgJson?.main : undefined);
            if (typeof relEntry === 'string') {
              const normEntry = `/node_modules/${rootPkg}/${relEntry.replace(/^\.\//, '')}`;
              const rawLocalCode = this.unpackedNodeModules.get(normEntry);
              if (rawLocalCode && !/\brequire\s*\(|\bmodule\.exports\b/.test(rawLocalCode)) {
                let localCode = rawLocalCode;
                if (this.wasmMod?.link_angular_js) {
                  const linkRes = JSON.parse(this.wasmMod.link_angular_js(normEntry, localCode));
                  if (linkRes?.linked && typeof linkRes.code === 'string') {
                    localCode = linkRes.code;
                  }
                }
                const relRe = /(?:from\s+|import\s*\(\s*)(['"])(\.\.?\/[^'"]+)\1/;
                if (!relRe.test(localCode)) {
                  this.linkedPkgCache.set(esmUrl, localCode);
                  linkedInline[spec] = localCode;
                  return;
                }
              }
            }
          } catch {}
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
    assetRules: Array<{ input: string; output: string }> = [],
  ) {
    this.revokeBlobUrls();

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

    const vfsAssets = this.collectVfsAssets(assetRules);
    this.lastPreviewSnapshot = {
      importMapEntries,
      vendorFiles,
      linkedInline,
      rewrittenVfs,
      rewrittenHmr,
      vfsAssets,
      globalCss,
    };

    const htmlDoc = this.buildPreviewHtmlDoc({
      importMapEntries,
      vfsJsMap,
      rewrittenHmr,
      vfsAssets,
      globalCss,
    });
    this.previewHtml.set(this.sanitizer.bypassSecurityTrustHtml(htmlDoc));
  }

  private buildPreviewHtmlDoc(opts: {
    importMapEntries: Record<string, string>;
    vfsJsMap: Record<string, string>;
    rewrittenHmr: Record<string, string>;
    vfsAssets: Record<string, { content: string; isBase64?: boolean; mime: string }>;
    globalCss: string;
  }): string {
    const escapeScript = (s: string) => s.replace(/<\/script>/gi, '<\\/script>');
    const safeExternalImports = escapeScript(JSON.stringify(opts.importMapEntries));
    const safeVfsJsMap = escapeScript(JSON.stringify(opts.vfsJsMap));
    const safeVfsAssets = escapeScript(JSON.stringify(opts.vfsAssets));
    const safeHmrMap = escapeScript(JSON.stringify(opts.rewrittenHmr));
    const safeCss = escapeScript(JSON.stringify(opts.globalCss));

    const userIndexHtml = this.files()['/src/index.html'] || DEFAULT_INDEX_HTML;
    const userHeadMatch = userIndexHtml.match(/<head[^>]*>([\s\S]*?)<\/head>/i);
    const userBodyMatch = userIndexHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
    const userHeadHtml = userHeadMatch ? userHeadMatch[1] : '<meta charset="utf-8" />';
    const userBodyHtml = userBodyMatch ? userBodyMatch[1] : '<app-root>Bootstrapping Angular 21 workspace...</app-root>';

    const curTheme =
      (isPlatformBrowser(this.platformId) && document.documentElement.getAttribute('data-theme') === 'light')
        ? 'light'
        : 'dark';

    return `<!doctype html>
<html data-theme="${curTheme}">
<head>
  ${userHeadHtml}
  <style>
    :root {
      --pg-body-bg: #0c0e14;
      --pg-body-text: #f3f4f8;
      --pg-card-bg: #141824;
      --pg-card-border: #2e3447;
      --pg-card-text: #c7cde0;
      --pg-input-bg: #1a2030;
    }
    :root[data-theme='light'] {
      --pg-body-bg: #ffffff;
      --pg-body-text: #0f172a;
      --pg-card-bg: #f8fafc;
      --pg-card-border: #cbd5e1;
      --pg-card-text: #475569;
      --pg-input-bg: #e2e8f0;
    }
  </style>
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

      var rawAssets = ${safeVfsAssets};
      var assetBlobs = {};
      for (var ap in rawAssets) {
        if (Object.prototype.hasOwnProperty.call(rawAssets, ap)) {
          var item = rawAssets[ap];
          var blobData = item.content;
          if (item.isBase64) {
            var bin = atob(item.content);
            var bytes = new Uint8Array(bin.length);
            for (var bi = 0; bi < bin.length; bi++) bytes[bi] = bin.charCodeAt(bi);
            blobData = bytes;
          }
          assetBlobs[ap] = URL.createObjectURL(new Blob([blobData], { type: item.mime }));
        }
      }
      globalThis.__ngrsRewriteCssUrls = function (cssText) {
        return String(cssText || '').replace(/url\\(\\s*(['"]?)(\\/[^'")\\s]+)\\1\\s*\\)/g, function (m, q, p) {
          return assetBlobs[p] ? 'url(' + q + assetBlobs[p] + q + ')' : m;
        });
      };
      var origFetch = globalThis.fetch.bind(globalThis);
      globalThis.fetch = function (input, init) {
        try {
          var rawUrl = typeof input === 'string' ? input : (input && input.url) || '';
          var pathOnly = rawUrl.replace(/^https?:\\/\\/[^/]+/, '').split('?')[0];
          if (assetBlobs[pathOnly]) return origFetch(assetBlobs[pathOnly], init);
          if (assetBlobs['/' + pathOnly]) return origFetch(assetBlobs['/' + pathOnly], init);
        } catch (e) {}
        return origFetch(input, init);
      };
      var rewriteAssetEls = function () {
        var imgs = document.querySelectorAll('img[src]');
        for (var i = 0; i < imgs.length; i++) {
          var s = imgs[i].getAttribute('src') || '';
          var p = s.startsWith('/') ? s : '/' + s;
          if (assetBlobs[p] && imgs[i].src !== assetBlobs[p]) imgs[i].src = assetBlobs[p];
        }
      };
      if (typeof MutationObserver !== 'undefined') {
        new MutationObserver(rewriteAssetEls).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['src'] });
      }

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
  ${userBodyHtml}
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
    styleEl.textContent = globalThis.__ngrsRewriteCssUrls ? globalThis.__ngrsRewriteCssUrls(${safeCss}) : ${safeCss};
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

  fileBadge(path: string): string {
    const ext = this.fileExt(path).toLowerCase();
    if (ext === 'ts' || ext === 'mts') return 'TS';
    if (ext === 'html') return '<>';
    if (ext === 'scss' || ext === 'sass' || ext === 'css') return '#';
    if (ext === 'json') return '{}';
    if (ext === 'woff2' || ext === 'woff' || ext === 'ttf') return 'Aa';
    if (ext === 'svg' || ext === 'png' || ext === 'jpg' || ext === 'webp') return 'IMG';
    return '•';
  }

  downloadZip() {
    if (!isPlatformBrowser(this.platformId)) return;
    const enc = new TextEncoder();
    const crcTable = new Uint32Array(256);
    for (let i = 0; i < 256; i++) {
      let c = i;
      for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
      crcTable[i] = c >>> 0;
    }
    const crc32 = (bytes: Uint8Array) => {
      let c = 0xffffffff;
      for (let i = 0; i < bytes.length; i++) c = crcTable[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
      return (c ^ 0xffffffff) >>> 0;
    };

    const localParts: Uint8Array[] = [];
    const centralParts: Uint8Array[] = [];
    let offset = 0;

    for (const [rawPath, content] of Object.entries(this.files())) {
      const name = rawPath.replace(/^\/+/, '');
      const nameBytes = enc.encode(name);
      let dataBytes: Uint8Array;
      const b64 = content.match(/^data:[^;]+;base64,(.+)$/);
      if (b64) {
        const bin = atob(b64[1]);
        dataBytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) dataBytes[i] = bin.charCodeAt(i);
      } else {
        dataBytes = enc.encode(content);
      }
      const crc = crc32(dataBytes);
      const localHdr = new DataView(new ArrayBuffer(30));
      localHdr.setUint32(0, 0x04034b50, true);
      localHdr.setUint16(4, 20, true);
      localHdr.setUint32(14, crc, true);
      localHdr.setUint32(18, dataBytes.length, true);
      localHdr.setUint32(22, dataBytes.length, true);
      localHdr.setUint16(26, nameBytes.length, true);

      localParts.push(new Uint8Array(localHdr.buffer), nameBytes, dataBytes);

      const cenHdr = new DataView(new ArrayBuffer(46));
      cenHdr.setUint32(0, 0x02014b50, true);
      cenHdr.setUint16(4, 20, true);
      cenHdr.setUint16(6, 20, true);
      cenHdr.setUint32(16, crc, true);
      cenHdr.setUint32(20, dataBytes.length, true);
      cenHdr.setUint32(24, dataBytes.length, true);
      cenHdr.setUint16(28, nameBytes.length, true);
      cenHdr.setUint32(42, offset, true);
      centralParts.push(new Uint8Array(cenHdr.buffer), nameBytes);

      offset += 30 + nameBytes.length + dataBytes.length;
    }

    let centralSize = 0;
    for (const p of centralParts) centralSize += p.length;
    const eocd = new DataView(new ArrayBuffer(22));
    eocd.setUint32(0, 0x06054b50, true);
    const count = Object.keys(this.files()).length;
    eocd.setUint16(8, count, true);
    eocd.setUint16(10, count, true);
    eocd.setUint32(12, centralSize, true);
    eocd.setUint32(16, offset, true);

    const blobParts = [...localParts, ...centralParts, new Uint8Array(eocd.buffer)].map(
      (u) => new Uint8Array(u),
    );
    const url = URL.createObjectURL(new Blob(blobParts, { type: 'application/zip' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `ngrs-${this.presetId()}.zip`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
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
      window.history.replaceState(null, '', `${window.location.pathname}#vfs=${b64}`);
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
          this.savedBaselineFiles.set({ ...this.files() });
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
        this.savedBaselineFiles.set({ ...this.files() });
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
        this.savedBaselineFiles.set({ ...this.files() });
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
    if (!isPlatformBrowser(this.platformId) || this.publishingPreview()) return;
    if (!this.lastPreviewSnapshot) {
      this.compileNow();
      if (!this.lastPreviewSnapshot) {
        this.setTransientCloudStatus('Compile cleanly before publishing');
        return;
      }
    }
    this.publishingPreview.set(true);
    this.cloudStatus.set('');
    try {
      const snap = this.lastPreviewSnapshot;
      const origin = globalThis.location?.origin ?? '';
      const isLocal = origin.includes('localhost') || origin.includes('127.0.0.1');
      const cdnBase = isLocal ? origin : 'https://ngrs.dev';
      const externalVendor: Record<string, string> = {};
      for (const [spec, url] of Object.entries(snap.vendorFiles)) {
        externalVendor[spec] = url.startsWith('http') ? url.replace(/^https?:\/\/[^/]+/, cdnBase) : `${cdnBase}${url}`;
      }
      const publishedHtml = this.buildPreviewHtmlDoc({
        importMapEntries: { ...externalVendor, ...snap.importMapEntries },
        vfsJsMap: { ...snap.linkedInline, ...snap.rewrittenVfs },
        rewrittenHmr: snap.rewrittenHmr,
        vfsAssets: snap.vfsAssets,
        globalCss: snap.globalCss,
      });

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
        body: JSON.stringify({
          title: 'ngrs Playground Preview',
          html: publishedHtml,
        }),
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
        this.persistWorkspace();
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

  resetWorkspace() {
    if (isPlatformBrowser(this.platformId)) {
      localStorage.removeItem(STORAGE_KEY);
      void this.idbDel('draft');
      this.cloudId.set(null);
      this.canEditCloud.set(false);
      this.publishedId.set(null);
      this.publishedUrl.set(null);
      if (window.location.hash.startsWith('#vfs=') || window.location.search.includes('id=')) {
        window.history.replaceState(null, '', window.location.pathname);
      }
    }
    this.selectPreset(this.presetId());
  }

  private persistWorkspace() {
    if (!isPlatformBrowser(this.platformId)) return;
    const payload = {
      presetId: this.presetId(),
      files: this.files(),
      publishedId: this.publishedId(),
      publishedUrl: this.publishedUrl(),
    };
    void this.idbSet('draft', payload);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {}
  }

  private restoreLayoutFromStorage() {
    try {
      const raw = localStorage.getItem('ngrs_pg_layout_v1');
      if (!raw) return;
      const parsed = JSON.parse(raw);
      if (typeof parsed?.explorerWidth === 'number') {
        this.explorerWidth.set(Math.min(420, Math.max(160, parsed.explorerWidth)));
      }
      if (typeof parsed?.editorRatio === 'number') {
        this.editorRatio.set(Math.min(75, Math.max(25, parsed.editorRatio)));
      }
      if (typeof parsed?.terminalHeight === 'number') {
        this.terminalHeight.set(Math.min(460, Math.max(90, parsed.terminalHeight)));
      }
    } catch {}
  }

  private saveLayoutToStorage() {
    try {
      localStorage.setItem(
        'ngrs_pg_layout_v1',
        JSON.stringify({
          explorerWidth: this.explorerWidth(),
          editorRatio: this.editorRatio(),
          terminalHeight: this.terminalHeight(),
        }),
      );
    } catch {}
  }

  startResize(target: 'explorer' | 'editor' | 'terminal', ev: PointerEvent) {
    if (!isPlatformBrowser(this.platformId)) return;
    ev.preventDefault();
    this.resizingPane.set(target);

    const startX = ev.clientX;
    const startY = ev.clientY;
    const startExplorer = this.explorerWidth();
    const startRatio = this.editorRatio();
    const startTermHeight = this.terminalHeight();
    const bodyRect = this.ideBodyRef?.nativeElement?.getBoundingClientRect();
    const splitTrackWidth = bodyRect ? Math.max(300, bodyRect.width - startExplorer - 28) : 900;

    const onMove = (moveEv: PointerEvent) => {
      if (target === 'explorer') {
        const next = Math.round(Math.min(420, Math.max(160, startExplorer + (moveEv.clientX - startX))));
        this.explorerWidth.set(next);
      } else if (target === 'editor') {
        const deltaPct = ((moveEv.clientX - startX) / splitTrackWidth) * 100;
        const next = Math.round(Math.min(75, Math.max(25, startRatio + deltaPct)) * 10) / 10;
        this.editorRatio.set(next);
      } else if (target === 'terminal') {
        const next = Math.round(Math.min(460, Math.max(90, startTermHeight - (moveEv.clientY - startY))));
        this.terminalHeight.set(next);
      }
      this.monacoEditor?.layout();
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      this.resizingPane.set(null);
      this.saveLayoutToStorage();
      this.monacoEditor?.layout();
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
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
            this.savedBaselineFiles.set({ ...data.files });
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

  private applyRestoredWorkspace(
    saved: { presetId?: string; files?: Record<string, string>; publishedId?: string | null; publishedUrl?: string | null } | null,
  ) {
    if (!saved?.files || typeof saved.files !== 'object' || Object.keys(saved.files).length === 0) {
      return;
    }
    const merged = { ...saved.files };
    if (!merged['/tsconfig.json']) merged['/tsconfig.json'] = PRESETS[0].files['/tsconfig.json'];
    if (!merged['/package.json']) merged['/package.json'] = PRESETS[0].files['/package.json'];
    if (!merged['/angular.json']) merged['/angular.json'] = DEFAULT_ANGULAR_JSON;
    if (!merged['/src/index.html']) merged['/src/index.html'] = DEFAULT_INDEX_HTML;
    if (saved.presetId) this.presetId.set(saved.presetId);
    if (saved.publishedId) this.publishedId.set(saved.publishedId);
    if (saved.publishedUrl) this.publishedUrl.set(saved.publishedUrl);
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
    this.themeObserver?.disconnect();
    for (const d of this.monacoDisposables) {
      d?.dispose?.();
    }
    this.monacoDisposables = [];
    for (const m of this.monacoModels.values()) {
      m?.dispose?.();
    }
    this.monacoModels.clear();
    this.monacoEditor?.dispose?.();
    this.revokeBlobUrls();
  }
}
