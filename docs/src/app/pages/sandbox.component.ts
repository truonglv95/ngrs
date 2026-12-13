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
  INTERNAL_STATIC_SERVER_JS,
  SandboxTermEntry,
  toDockrsTree,
} from './sandbox/sandbox.defaults';
import { SandboxNpmService } from './sandbox/sandbox-npm.service';
import { SandboxCloudService } from './sandbox/sandbox-cloud.service';
import { SANDBOX_PRESETS, SandboxPreset } from './sandbox/sandbox-presets';
import { downloadWorkspaceZip, extractWorkspaceZip } from './sandbox/sandbox-zip.util';
import {
  generateAngularSchematic,
  removePackagesFromPackageJson,
} from './sandbox/sandbox-cli.util';
import {
  WorkspaceCompilerDiagnostic,
  collectTemplateSemanticDiagnostics,
  projectDiagnosticsToMonaco,
} from './sandbox/sandbox-diagnostics.util';
import {
  registerSandboxHtmlLanguageProviders,
  syncSandboxMonacoExtraLibs,
} from './sandbox/sandbox-monaco.util';
import { runSandboxUnitTests } from './sandbox/sandbox-test.util';

@Component({
  selector: 'app-sandbox',
  standalone: true,
  template: `
    <div class="ide-shell" [class.resizing]="resizingPane() !== null" [class.embed]="embedMode()">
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
          @if (diagCount() > 0) {
            <button
              type="button"
              class="cm-badge diag-badge diag-btn"
              title="Open Problems panel"
              (click)="openProblemsPanel()"
            >
              {{ diagCount() }} {{ diagCount() === 1 ? 'Problem' : 'Problems' }}
            </button>
          }
          @if (cloudStatus()) {
            <span class="timing">{{ cloudStatus() }}</span>
          } @else if (syncNotice()) {
            <span class="timing">{{ syncNotice() }}</span>
          }
        </div>

        <div class="ide-actions">
          <select
            class="preset-select"
            aria-label="Starter template preset"
            [value]="selectedPreset()"
            (change)="onSelectPreset($any($event.target).value)"
          >
            @for (preset of presets; track preset.id) {
              <option [value]="preset.id">{{ preset.label }}</option>
            }
          </select>
          <input
            #zipInput
            type="file"
            accept=".zip,application/zip"
            style="display:none"
            (change)="onImportZipSelected($event)"
          />
          <button type="button" class="btn-ghost" title="Import an Angular project .zip from disk" (click)="zipInput.click()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>
            Import
          </button>
          <button type="button" class="btn-ghost" title="Download workspace as .zip" (click)="exportWorkspaceZip()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
            ZIP
          </button>
          <button type="button" class="btn-ghost" title="Reset local draft to starter template" (click)="resetWorkspace()">
            <svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/></svg>
            Reset
          </button>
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
          <button type="button" class="btn-ghost" title="Embed sandbox in an iframe" (click)="openEmbedModal()">
            &lt;/&gt; Embed
          </button>
          @if (embedMode()) {
            <a class="btn-run pub-open-btn" [href]="fullSandboxUrl()" target="_blank" rel="noopener">
              Open in ngrs.dev ↗
            </a>
          }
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
              <button type="button" class="icon-btn" title="Quick Open file (Cmd/Ctrl+P)" (click)="openQuickOpen()">
                <svg class="ico-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
              </button>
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
            <span class="bc-path">
              {{ activePath() }}
              @if (isReadOnlyTab(activePath())) {
                <span class="ro-pill">read-only</span>
              }
            </span>
            @if (!isReadOnlyTab(activePath())) {
              <button
                type="button"
                class="bc-fmt-btn"
                title="Format active file (Shift+Alt+F)"
                (click)="formatActiveFile()"
              >
                Format
              </button>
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
              <iframe #previewFrame class="preview-frame" [src]="safePreviewUrl()" (load)="onPreviewLoad()"></iframe>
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
          <div class="terminal-title" (click)="$event.stopPropagation()">
            <span class="term-dots" (click)="terminalOpen.update(v => !v)"><i></i><i></i><i></i></span>
            <button
              type="button"
              class="drawer-tab"
              [class.active]="bottomTab() === 'terminal'"
              (click)="selectBottomTab('terminal')"
            >
              TERMINAL
            </button>
            <button
              type="button"
              class="drawer-tab"
              [class.active]="bottomTab() === 'problems'"
              [class.has-err]="diagCount() > 0"
              (click)="selectBottomTab('problems')"
            >
              PROBLEMS
              <span class="prob-pill" [class.err]="diagCount() > 0">{{ diagCount() }}</span>
            </button>
            <button
              type="button"
              class="drawer-tab"
              [class.active]="bottomTab() === 'console'"
              [class.has-err]="runtimeErrCount() > 0"
              (click)="selectBottomTab('console')"
            >
              CONSOLE
              <span class="prob-pill" [class.err]="runtimeErrCount() > 0">{{ runtimeLogs().length }}</span>
            </button>
            <span class="term-sub">{{ serverRunning() ? 'ngrs serve (watching)' : 'zsh · dockrs + ngrs' }}</span>
          </div>
          <div class="terminal-actions" (click)="$event.stopPropagation()">
            @if (serverRunning()) {
              <button type="button" class="btn-mini term-stop" (click)="stopServer()">
                Stop (Ctrl+C)
              </button>
            }
            @if (bottomTab() === 'terminal') {
              <button type="button" class="btn-mini term-filter" [class.active]="termFilter() === 'all'" (click)="termFilter.set('all')">
                All
              </button>
              <button type="button" class="btn-mini term-filter err" [class.active]="termFilter() === 'error'" (click)="termFilter.set('error')">
                Errors ({{ termErrCount() }})
              </button>
              <button type="button" class="btn-mini" (click)="termLogs.set([])">Clear</button>
            } @else if (bottomTab() === 'console') {
              <button type="button" class="btn-mini" (click)="runtimeLogs.set([])">Clear</button>
            }
          </div>
        </div>
        @if (terminalOpen()) {
          @if (bottomTab() === 'problems') {
            <div class="terminal-body problems-body">
              @if (activeDiagnostics().length === 0) {
                <div class="term-empty">✔ No problems have been detected in the workspace.</div>
              } @else {
                @for (d of activeDiagnostics(); track $index) {
                  <button type="button" class="problem-row" (click)="openDiagnostic(d)">
                    <span class="prob-sev" [class.warn]="d.category === 'warning'">
                      {{ d.category === 'warning' ? 'WARN' : 'ERR' }}
                    </span>
                    <span class="prob-msg">{{ d.message }}</span>
                    @if (d.code) {
                      <span class="prob-code">NG{{ d.code }}</span>
                    }
                    <span class="prob-loc">{{ d.file || activePath() }}:{{ d.line || 1 }}:{{ d.col || 1 }}</span>
                  </button>
                }
              }
            </div>
          } @else if (bottomTab() === 'console') {
            <div class="terminal-body">
              @if (runtimeLogs().length === 0) {
                <div class="term-empty">Runtime <code>console.log / warn / error</code> &amp; uncaught exceptions from the live Preview iframe appear here.</div>
              } @else {
                @for (r of runtimeLogs(); track $index) {
                  <div class="console-line" [attr.data-level]="r.level">{{ r.text }}</div>
                }
              }
            </div>
          } @else {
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
                    placeholder="ngrs build, ngrs serve, ng g c hero, npm i, ls..."
                  />
                </div>
              }
            </div>
          }
        }
      </section>

      @if (quickOpenVisible()) {
        <div class="pub-modal-backdrop quick-open-backdrop" (click)="quickOpenVisible.set(false)">
          <div class="quick-open-modal" (click)="$event.stopPropagation()">
            <input
              #quickOpenInput
              type="search"
              class="quick-open-input"
              placeholder="Go to file in workspace (Cmd/Ctrl+P)..."
              [value]="quickOpenQuery()"
              (input)="onQuickOpenInput($any($event.target).value)"
              (keydown)="onQuickOpenKeydown($event)"
              autofocus
            />
            <div class="quick-open-list">
              @for (p of quickOpenHits(); track p; let idx = $index) {
                <button
                  type="button"
                  class="quick-open-item"
                  [class.selected]="idx === quickOpenIndex()"
                  (mouseenter)="quickOpenIndex.set(idx)"
                  (click)="selectQuickOpenFile(p)"
                >
                  <strong>{{ baseName(p) }}</strong>
                  <span>{{ p }}</span>
                </button>
              } @empty {
                <div class="term-empty">No matching files in workspace.</div>
              }
            </div>
          </div>
        </div>
      }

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
      @if (embedModalOpen()) {
        <div class="pub-modal-backdrop" (click)="embedModalOpen.set(false)">
          <div class="pub-modal" (click)="$event.stopPropagation()">
            <div class="pub-modal-head">
              <div class="pub-modal-title">
                <span class="pub-dot"></span>
                <strong>Embed Live ngrs Sandbox</strong>
              </div>
              <button type="button" class="icon-btn" title="Close" (click)="embedModalOpen.set(false)">×</button>
            </div>
            <p class="pub-modal-desc">
              Save to R2 first for a short permanent ID, then embed this iframe into any blog post, tutorial, or internal documentation.
            </p>
            <div class="pub-url-bar">
              <input
                type="text"
                readonly
                [value]="embedIframeCode()"
                (click)="$any($event.target).select()"
              />
              <button type="button" class="btn-ghost" (click)="copyEmbedSnippet()">
                {{ copiedEmbed() ? 'Copied!' : 'Copy Embed Code' }}
              </button>
            </div>
          </div>
        </div>
      }
    </div>

    @if (!embedMode()) {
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
        <a class="btn-run sb-bench-link" href="/sandbox?id=vohkecby">
          Load 40-File Enterprise Suite ↗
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
            Run <code>npm install &lt;pkg&gt;</code>, <code>npm uninstall &lt;pkg&gt;</code>, or
            <code>ng add @angular/material</code>. Original npm tarballs are unpacked in Rust into
            <code>/node_modules</code> with full <code>.d.ts</code> IntelliSense.
          </p>
        </article>
        <article class="sb-card">
          <h3>3. Live Template Diagnostics &amp; LSP</h3>
          <p>
            <code>Cmd/Ctrl + Click</code> from <code>.html</code> templates jumps directly into <code>.ts</code>
            classes and members, while compiler &amp; template diagnostics highlight inline in Monaco.
          </p>
        </article>
        <article class="sb-card">
          <h3>4. R2 Save, Subdomain Publish &amp; ZIP</h3>
          <p>
            Save workspaces to Cloudflare R2, export a standard Angular CLI <code>.zip</code> archive, or click
            <strong>Publish</strong> to deploy a self-contained app to <code>p-&lt;id&gt;.ngrs.dev</code>.
          </p>
        </article>
      </div>

      <div class="sb-ref-grid">
        <div class="sb-ref-box">
          <h3>Terminal CLI Commands</h3>
          <ul>
            <li><code>npm run start</code> / <code>ngrs serve</code> — Build &amp; start live preview on port 3000</li>
            <li><code>ngrs build</code> — Compile workspace into <code>/dist</code> and print chunk sizes</li>
            <li><code>ngrs test</code> / <code>npm test</code> — Run Pure-AOT <code>*.spec.ts</code> unit tests in-browser</li>
            <li><code>ng g c features/hero</code> — Generate standalone component, service, pipe, directive, or guard</li>
            <li><code>npm install &lt;pkg&gt;</code> / <code>npm uninstall &lt;pkg&gt;</code> — Manage real npm packages</li>
            <li><code>ng add @angular/material</code> — Install Angular Material, CDK &amp; prebuilt theme</li>
            <li><code>Ctrl + C</code> / <code>Ctrl + L</code> — Stop dev server / clear terminal</li>
          </ul>
        </div>
        <div class="sb-ref-box">
          <h3>IDE &amp; Editor Shortcuts</h3>
          <ul>
            <li><code>Cmd/Ctrl + S</code> — Sync active file to Dockrs VFS &amp; trigger instant HMR</li>
            <li><code>Cmd/Ctrl + P</code> — Quick Open any workspace file by name</li>
            <li><code>Shift + Alt + F</code> — Format Angular HTML template via Rust <code>ngrs_ngtsc::fmt</code></li>
            <li><code>Cmd/Ctrl + Click</code> or <code>F12</code> — Go to Definition (<code>.html</code> -> <code>.ts</code> &amp; <code>node_modules/*.d.ts</code>)</li>
            <li><code>PROBLEMS</code> tab — Click any diagnostic to jump directly to <code>file:line:col</code></li>
          </ul>
        </div>
      </div>
    </section>
    }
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
    .ide-shell.embed { height: 100vh; min-height: 360px; padding: 6px; gap: 6px; }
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
    .cm-badge.diag-badge { border-color: rgba(239, 68, 68, 0.45); color: #f87171; background: rgba(239, 68, 68, 0.12); }
    .diag-btn { cursor: pointer; font-family: inherit; }
    :host-context(:root[data-theme='light']) .cm-badge.diag-badge { color: #dc2626; border-color: rgba(220, 38, 38, 0.35); background: rgba(239, 68, 68, 0.1); }
    .preset-select {
      border-radius: 8px; border: 1px solid var(--border); background: var(--pg-soft);
      color: var(--pg-text); padding: 6px 10px; font-size: 0.81rem; cursor: pointer; outline: none;
    }
    .preset-select:focus { border-color: var(--accent); }
    .breadcrumb {
      display: flex; align-items: center; justify-content: space-between; gap: 8px;
    }
    .bc-path { display: inline-flex; align-items: center; gap: 6px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .bc-fmt-btn {
      border: 1px solid var(--border); background: var(--pg-soft); color: var(--pg-muted);
      border-radius: 5px; padding: 1px 7px; font-size: 0.69rem; cursor: pointer; font-family: system-ui, sans-serif;
    }
    .bc-fmt-btn:hover { color: var(--accent); border-color: var(--accent); }
    .drawer-tab {
      display: inline-flex; align-items: center; gap: 5px; border: none; background: transparent;
      color: var(--pg-muted); font-size: 0.73rem; font-weight: 700; letter-spacing: 0.04em;
      padding: 3px 7px; border-radius: 6px; cursor: pointer;
    }
    .drawer-tab:hover { color: var(--pg-text); background: var(--pg-hover); }
    .drawer-tab.active { color: var(--accent); background: var(--accent-soft); }
    .drawer-tab.has-err:not(.active) { color: #f87171; }
    .prob-pill {
      font-size: 0.68rem; padding: 0 5px; border-radius: 999px;
      background: var(--pg-code-bg); border: 1px solid var(--border); color: var(--pg-muted);
    }
    .prob-pill.err { border-color: rgba(239, 68, 68, 0.45); color: #f87171; background: rgba(239, 68, 68, 0.14); }
    .problems-body { padding: 4px 0; }
    .problem-row {
      width: 100%; display: flex; align-items: center; gap: 8px; text-align: left;
      padding: 5px 14px; border: none; background: transparent; color: var(--pg-code-text);
      font-family: inherit; font-size: 0.78rem; cursor: pointer;
    }
    .problem-row:hover { background: var(--pg-hover); }
    .prob-sev {
      font-size: 0.65rem; font-weight: 800; padding: 1px 5px; border-radius: 4px;
      background: rgba(239, 68, 68, 0.16); color: #f87171; flex-shrink: 0;
    }
    .prob-sev.warn { background: rgba(245, 158, 11, 0.16); color: #f59e0b; }
    .prob-msg { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .prob-code { font-size: 0.71rem; color: var(--pg-muted); flex-shrink: 0; }
    .prob-loc { font-size: 0.73rem; color: #60a5fa; flex-shrink: 0; }
    .quick-open-backdrop { place-items: start center; padding-top: 9vh; }
    .quick-open-modal {
      width: min(540px, 92vw); border-radius: 12px; border: 1px solid var(--border);
      background: var(--pg-panel); box-shadow: 0 20px 50px rgba(0, 0, 0, 0.45); overflow: hidden;
    }
    .quick-open-input {
      width: 100%; border: none; outline: none; padding: 13px 15px; font-size: 0.92rem;
      background: var(--pg-code-bg); color: var(--pg-text); border-bottom: 1px solid var(--border);
    }
    .quick-open-list { max-height: 330px; overflow-y: auto; padding: 6px; display: grid; gap: 2px; }
    .quick-open-item {
      width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 12px;
      padding: 8px 11px; border: none; border-radius: 8px; background: transparent;
      color: var(--pg-text); font-size: 0.82rem; cursor: pointer; text-align: left;
    }
    .quick-open-item span { color: var(--pg-muted); font-family: ui-monospace, monospace; font-size: 0.75rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .quick-open-item:hover, .quick-open-item.selected { background: var(--accent-soft); color: var(--accent); }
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
    if (!q) return all.slice(0, 40);
    return all.filter((p) => p.toLowerCase().includes(q)).slice(0, 40);
  });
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
  private hydratePromise: Promise<void> | null = null;
  private prevIndexHtml = '';
  private prevNonHmrJs = new Map<string, string>();
  private prevHmrUpdates = new Map<string, string>();
  private prevGlobalCss = '';
  private hmrSeq = 0;
  private diagTimer: any = null;
  private runtimeMsgHandler: ((ev: MessageEvent) => void) | null = null;

  @HostListener('window:keydown', ['$event'])
  onWindowKeydown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 's') {
      ev.preventDefault();
      void this.saveActiveFile();
      return;
    }
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'p' && !ev.shiftKey) {
      ev.preventDefault();
      this.openQuickOpen();
      return;
    }
    if (ev.shiftKey && ev.altKey && ev.key.toLowerCase() === 'f') {
      ev.preventDefault();
      this.formatActiveFile();
      return;
    }
    if (ev.key === 'Escape' && this.quickOpenVisible()) {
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

    // Load ngrs_wasm for `ngrs build` / `ngrs serve` inside the container
    try {
      const modUrl = (globalThis.location?.origin ?? '') + '/wasm/ngrs_wasm.js';
      const mod = await import(/* @vite-ignore */ modUrl);
      await mod.default('/wasm/ngrs_wasm_bg.wasm');
      this.wasmMod = mod;
      this.wasmReady.set(true);
      this.loadBuiltinAngularDts();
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
      await this.ensureServiceWorkerBridge();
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
      this.monacoEditor.addCommand(
        this.monacoApi.KeyMod.CtrlCmd | this.monacoApi.KeyCode.KeyP,
        () => this.openQuickOpen(),
      );
      this.monacoEditor.addCommand(
        this.monacoApi.KeyMod.Shift | this.monacoApi.KeyMod.Alt | this.monacoApi.KeyCode.KeyF,
        () => this.formatActiveFile(),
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

  private async runDependencyTree(
    roots: Array<{ name: string; version: string }>,
    opts: { verbose: boolean; forceRoots?: boolean },
  ) {
    const res = await this.npmSvc.installDependencyTree(this.wasmMod, roots, {
      forceRoots: opts.forceRoots,
      hasPackage: (pkgName) => `/node_modules/${pkgName}/package.json` in this.nodeModulesFiles(),
      onPackageFiles: (pkgName, files) => this.applyUnpackedPackageFiles(pkgName, files),
      onLog: opts.verbose ? (lvl, msg) => this.appendLog(lvl, msg) : undefined,
    });
    if (res.totalFiles > 0) {
      this.syncMonacoLibs();
      if (this.container) {
        await this.container.mount(toDockrsTree(res.mountedBatch)).catch(() => {});
      }
    }
    return res;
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
    const roots = Object.entries(deps).map(([name, ver]) => ({ name, version: String(ver) }));
    if (roots.length === 0) return;
    await this.runDependencyTree(roots, { verbose: false, forceRoots: true });
  }

  private async installNpmPackages(specs: string[], saveDev = false) {
    if (!this.wasmMod?.unpack_npm_tgz) {
      this.appendLog('error', 'ngrs_wasm unpacker is not ready yet.');
      return;
    }
    const t0 = performance.now();
    let angularCoreVer = '';
    try {
      const pkg = JSON.parse(this.files()['/package.json'] || '{}');
      angularCoreVer = String(pkg?.dependencies?.['@angular/core'] || '');
    } catch {}
    let targets = specs
      .map((s) => this.npmSvc.parsePackageSpec(s))
      .filter((p) => p.name)
      .map((p) =>
        !p.version && p.name.startsWith('@angular/') && angularCoreVer
          ? { name: p.name, version: angularCoreVer }
          : p,
      );
    const updatePkgJson = targets.length > 0;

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

    const { installedCount, totalFiles, rootVersions } = await this.runDependencyTree(targets, {
      verbose: true,
      forceRoots: true,
    });

    if (updatePkgJson && Object.keys(rootVersions).length > 0) {
      try {
        const pkg = JSON.parse(this.files()['/package.json'] || '{"dependencies":{}}');
        const section = saveDev ? 'devDependencies' : 'dependencies';
        pkg[section] = { ...(pkg[section] ?? {}), ...rootVersions };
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
      const ms = Math.round(performance.now() - t0);
      this.appendLog('info', `added ${installedCount} package(s) (${totalFiles} files) in ${ms}ms`);
    }
  }

  private syncMonacoLibs() {
    syncSandboxMonacoExtraLibs(this.monacoApi, this.files(), this.nodeModulesFiles());
  }

  private htmlLangServiceRegistered = false;

  private registerAngularHtmlLanguageService() {
    if (this.htmlLangServiceRegistered || !this.monacoApi?.languages) return;
    this.htmlLangServiceRegistered = true;
    registerSandboxHtmlLanguageProviders(this.monacoApi, {
      getActivePath: () => this.activePath(),
      getFiles: () => this.files(),
      getWasmMod: () => this.wasmMod,
      resolveHtmlTarget: (htmlPath, line, col) => this.resolveHtmlTargetViaWasm(htmlPath, line, col),
    });
  }

  private scheduleDiagnosticsCheck(delayMs = 320) {
    if (!isPlatformBrowser(this.platformId)) return;
    if (this.diagTimer) clearTimeout(this.diagTimer);
    this.diagTimer = setTimeout(() => {
      this.diagTimer = null;
      this.runDiagnosticsProjection();
    }, delayMs);
  }

  private appSourceFiles(): Record<string, string> {
    const out: Record<string, string> = {};
    for (const [k, v] of Object.entries(this.files())) {
      if (!/\.(?:spec|test)\.(?:ts|mts)$/i.test(k)) {
        out[k] = v;
      }
    }
    return out;
  }

  private runDiagnosticsProjection(precomputedCompilerDiags?: WorkspaceCompilerDiagnostic[]) {
    if (!this.wasmMod || !this.monacoApi) return;
    try {
      const appFiles = this.appSourceFiles();
      let compilerDiags = precomputedCompilerDiags;
      if (!compilerDiags) {
        const raw = this.wasmMod.compile_workspace(
          JSON.stringify({ hmr: false, files: appFiles }),
        );
        const parsed = JSON.parse(raw);
        compilerDiags = parsed?.diagnostics ?? [];
      }
      const templateDiags = collectTemplateSemanticDiagnostics(appFiles, this.wasmMod);
      const merged = [...(compilerDiags ?? []), ...templateDiags];
      this.activeDiagnostics.set(merged);
      const count = projectDiagnosticsToMonaco(
        this.monacoApi,
        (p) => this.getOrCreateModel(p),
        this.files(),
        this.monacoModels,
        merged,
      );
      this.diagCount.set(count);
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
    if (ev.key === 'ArrowDown') {
      ev.preventDefault();
      if (list.length > 0) this.quickOpenIndex.set((this.quickOpenIndex() + 1) % list.length);
    } else if (ev.key === 'ArrowUp') {
      ev.preventDefault();
      if (list.length > 0) {
        this.quickOpenIndex.set((this.quickOpenIndex() - 1 + list.length) % list.length);
      }
    } else if (ev.key === 'Enter') {
      ev.preventDefault();
      const target = list[this.quickOpenIndex()];
      if (target) this.selectQuickOpenFile(target);
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      this.quickOpenVisible.set(false);
    }
  }

  selectQuickOpenFile(path: string) {
    this.quickOpenVisible.set(false);
    this.openFile(path);
    setTimeout(() => this.monacoEditor?.focus?.(), 0);
  }

  formatActiveFile() {
    const path = this.activePath();
    if (this.isReadOnlyTab(path)) return;
    const current = this.files()[path] ?? '';
    if (path.endsWith('.html') && this.wasmMod?.format_angular_html) {
      try {
        const formatted = this.wasmMod.format_angular_html(current);
        if (typeof formatted === 'string' && formatted !== current) {
          this.applyFormattedText(path, formatted);
          return;
        }
      } catch {}
    } else if (path.endsWith('.json')) {
      try {
        const formatted = JSON.stringify(JSON.parse(current), null, 2) + '\n';
        if (formatted !== current) {
          this.applyFormattedText(path, formatted);
          return;
        }
      } catch {}
    }
    this.monacoEditor?.getAction?.('editor.action.formatDocument')?.run?.();
  }

  private applyFormattedText(path: string, formatted: string) {
    const model = this.monacoModels.get(path);
    if (model && model.getValue() !== formatted) {
      this.isApplyingDoc = true;
      model.setValue(formatted);
      this.isApplyingDoc = false;
    }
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
      const buf = await file.arrayBuffer();
      const imported = await extractWorkspaceZip(buf);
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
    if (preset.files) {
      await this.applyWorkspaceFiles({ ...preset.files }, preset.label);
    }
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
    const defaultTabs = ['/src/app/app.component.ts', '/src/app/app.component.html', '/src/styles.scss'].filter(
      (p) => p in nextFiles,
    );
    const firstFile = defaultTabs[0] || Object.keys(nextFiles)[0] || '/src/main.ts';
    this.openTabs.set(defaultTabs.length > 0 ? defaultTabs : [firstFile]);
    this.openFile(firstFile);
    this.syncMonacoLibs();
    this.scheduleDiagnosticsCheck(50);
    this.hydratePromise = this.hydrateNodeModulesFromPackageJson();
    if (this.container) {
      await this.container.mount(toDockrsTree(nextFiles)).catch(() => {});
      if (this.serverRunning()) {
        const ok = await this.runNgrsBuildIntoDist();
        if (ok) this.reloadIframe();
      }
    }
    this.setTransientCloudStatus(label);
  }

  exportWorkspaceZip() {
    if (!isPlatformBrowser(this.platformId)) return;
    const suffix = this.cloudId() || this.selectedPreset();
    downloadWorkspaceZip(this.files(), `ngrs-${suffix}.zip`);
    this.setTransientCloudStatus(`Downloaded ngrs-${suffix}.zip`);
  }

  private async uninstallNpmPackages(specs: string[]) {
    const names = specs.map((s) => this.npmSvc.parsePackageSpec(s).name).filter(Boolean);
    if (names.length === 0) {
      this.appendLog('warn', 'Usage: npm uninstall <package>');
      return;
    }
    const { nextJson, removed } = removePackagesFromPackageJson(
      this.files()['/package.json'] || '{}',
      names,
    );
    this.files.update((m) => ({ ...m, '/package.json': nextJson }));
    const pkgModel = this.monacoModels.get('/package.json');
    if (pkgModel && pkgModel.getValue() !== nextJson) {
      this.isApplyingDoc = true;
      pkgModel.setValue(nextJson);
      this.isApplyingDoc = false;
    }
    this.nodeModulesFiles.update((prev) => {
      const next: Record<string, string> = {};
      for (const [k, v] of Object.entries(prev)) {
        if (!names.some((n) => k.startsWith(`/node_modules/${n}/`))) {
          next[k] = v;
        }
      }
      return next;
    });
    this.syncMonacoLibs();
    void this.persistDraft();
    if (this.container) {
      await this.container.fs.writeFile('package.json', nextJson).catch(() => {});
    }
    this.appendLog(
      'ok',
      `removed ${Math.max(removed.length, names.length)} package(s): ${names.join(', ')}`,
    );
  }

  private async runNgGenerate(args: string[]) {
    const positional = args.filter((a) => !a.startsWith('-'));
    const flat = args.includes('--flat');
    const res = generateAngularSchematic(positional[0] || '', positional[1] || '', this.files(), flat);
    if ('error' in res) {
      this.appendLog('error', res.error);
      return;
    }
    this.files.update((prev) => ({ ...prev, ...res.created }));
    this.syncMonacoLibs();
    this.openFile(res.primaryPath);
    this.scheduleDiagnosticsCheck(50);
    void this.persistDraft();
    if (this.container) {
      await this.container.mount(toDockrsTree(res.created)).catch(() => {});
    }
    for (const line of res.summary) {
      this.appendLog('ok', line);
    }
  }

  private resolveHtmlTargetViaWasm(
    htmlPath: string,
    line: number,
    col: number,
  ): { path: string; line: number; col: number; lineText: string } | null {
    if (!this.wasmMod?.resolve_angular_template_target) return null;
    try {
      const raw = this.wasmMod.resolve_angular_template_target(
        JSON.stringify(this.files()),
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

  async goToDefinitionAtCursor() {
    if (!this.monacoApi || !this.monacoEditor) return;
    const model = this.monacoEditor.getModel();
    const pos = this.monacoEditor.getPosition();
    if (!model || !pos) return;
    try {
      if (model.getLanguageId?.() === 'html' || this.activePath().endsWith('.html')) {
        const hit = this.resolveHtmlTargetViaWasm(this.activePath(), pos.lineNumber, pos.column);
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
    if (p.endsWith('.ts') || p.endsWith('.mts') || p === '/tsconfig.json') {
      this.syncMonacoLibs();
    }
    this.scheduleDiagnosticsCheck(320);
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
      JSON.stringify({ hmr: true, files: this.appSourceFiles() }),
    );
    const parsed = JSON.parse(raw);
    const diags: WorkspaceCompilerDiagnostic[] = parsed.diagnostics ?? [];
    this.runDiagnosticsProjection(diags);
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
    const cssText = this.resolveGlobalCss(styles);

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

  private resolveGlobalCss(compiledStyles: Record<string, string>): string {
    if (this.wasmMod?.resolve_global_styles) {
      try {
        return this.wasmMod.resolve_global_styles(
          JSON.stringify(this.files()),
          JSON.stringify(this.nodeModulesFiles()),
          JSON.stringify(compiledStyles),
        );
      } catch {}
    }
    return Object.values(compiledStyles).filter(Boolean).join('\n');
  }

  private async runNgrsBuildIntoDist(): Promise<boolean> {
    if (!this.wasmMod || !this.container) {
      this.appendLog('error', 'ngrs_wasm or Dockrs container is not ready yet.');
      return false;
    }
    const t0 = performance.now();
    if (this.hydratePromise) await this.hydratePromise.catch(() => {});
    await this.container.mount(toDockrsTree(this.files()));
    const raw = this.wasmMod.compile_workspace(
      JSON.stringify({ hmr: true, files: this.appSourceFiles() }),
    );
    const parsed = JSON.parse(raw);
    const diags: WorkspaceCompilerDiagnostic[] = parsed.diagnostics ?? [];
    this.runDiagnosticsProjection(diags);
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
    const cssText = this.resolveGlobalCss(styles);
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
            if (!code.includes('ɵɵdefineService')) {
              code +=
                '\nexport function ɵɵdefineService(e){return{token:e.token,providedIn:e.autoProvided===!1?null:e.providedIn||"root",factory:e.factory,value:void 0};}\n';
            }
          }
          if (code) this.vendorCache.set(fileName, code);
        }
        if (code) vendorJson[spec] = code;
      }),
    );
    const { linkedInline, externalUrls } = await this.collectLinkedExternalModules(vendorMap, emitted);
    Object.assign(vendorJson, linkedInline);
    const safeVendorJson = JSON.stringify(vendorJson).replace(/<\/script>/gi, '<\\/script>');
    const safeExternalJson = JSON.stringify(externalUrls).replace(/<\/script>/gi, '<\\/script>');
    const safeHmrJson = JSON.stringify(rewrittenHmr).replace(/<\/script>/gi, '<\\/script>');
    const userHtml = this.files()['/src/index.html'] || '<app-root></app-root>';
    const headMatch = userHtml.match(/<head[^>]*>([\s\S]*?)<\/head>/i);
    const headTags = (headMatch?.[1] || '').match(/<(?:link|style|meta)\b[^>]*>(?:[\s\S]*?<\/style>)?/gi)?.join('\n  ') || '';
    const bodyMatch = userHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
    const bodyHtml = bodyMatch ? bodyMatch[1] : '<app-root></app-root>';
    const initialTheme = document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
    distFiles['/dist/index.html'] = `<!doctype html>
<html lang="en" data-theme="${initialTheme}">
<head>
  <meta charset="utf-8" />
  <title>ngrs + Dockrs App</title>
  ${headTags}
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

      (function () {
        var fmt = function (args) {
          var parts = [];
          for (var i = 0; i < args.length; i++) {
            var a = args[i];
            if (a instanceof Error) parts.push(a.stack || a.message || String(a));
            else if (typeof a === 'object' && a !== null) {
              try { parts.push(JSON.stringify(a)); } catch (e) { parts.push(String(a)); }
            } else parts.push(String(a));
          }
          return parts.join(' ');
        };
        ['log', 'info', 'warn', 'error'].forEach(function (lvl) {
          var orig = console[lvl];
          console[lvl] = function () {
            try { parent.postMessage({ source: 'ngrs-runtime-console', level: lvl, text: fmt(arguments) }, '*'); } catch (e) {}
            if (orig) return orig.apply(console, arguments);
          };
        });
        window.addEventListener('error', function (ev) {
          try {
            var msg = ev.error && ev.error.stack ? ev.error.stack : (ev.message || 'Runtime Error');
            parent.postMessage({ source: 'ngrs-runtime-console', level: 'error', text: msg }, '*');
          } catch (e) {}
        });
        window.addEventListener('unhandledrejection', function (ev) {
          try {
            var r = ev.reason;
            var msg = 'Unhandled Promise Rejection: ' + (r && r.stack ? r.stack : String(r));
            parent.postMessage({ source: 'ngrs-runtime-console', level: 'error', text: msg }, '*');
          } catch (e) {}
        });
      })();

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

  private async ensureServiceWorkerBridge() {
    if (typeof navigator === 'undefined' || !('serviceWorker' in navigator)) return;
    const swUrl = '/dockrs-sw.js?v=3';
    try {
      let reg = await navigator.serviceWorker.getRegistration('/');
      if (reg) {
        const activeUrl = reg.active?.scriptURL || '';
        if (reg.waiting) reg.waiting.postMessage({ type: 'SKIP_WAITING' });
        if (!activeUrl.endsWith(swUrl)) {
          await reg.unregister();
          reg = undefined;
        }
      }
      if (!reg) {
        reg = await navigator.serviceWorker.register(swUrl, { scope: '/' });
      } else {
        await reg.update().catch(() => {});
      }
      reg.active?.postMessage({ type: 'dockrs-sw-init' });
      if (!navigator.serviceWorker.controller) {
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, 450);
          navigator.serviceWorker.addEventListener(
            'controllerchange',
            () => {
              clearTimeout(timer);
              resolve();
            },
            { once: true },
          );
        });
      }
      // If still uncontrolled (e.g. Shift+Reload locked controller), re-register once automatically
      if (!navigator.serviceWorker.controller && reg) {
        await reg.unregister().catch(() => {});
        const fresh = await navigator.serviceWorker.register(swUrl, { scope: '/' });
        fresh.active?.postMessage({ type: 'dockrs-sw-init' });
      }
    } catch {}
  }

  private claimServiceWorkerBridge() {
    navigator.serviceWorker?.controller?.postMessage({ type: 'dockrs-sw-init' });
    void navigator.serviceWorker?.ready?.then((reg) => {
      reg.active?.postMessage({ type: 'dockrs-sw-init' });
    });
  }

  onPreviewLoad() {
    const isLight = document.documentElement.getAttribute('data-theme') === 'light';
    this.previewFrameRef?.nativeElement?.contentWindow?.postMessage(
      { source: 'ngrs-pg-theme', theme: isLight ? 'light' : 'dark' },
      '*',
    );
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
    if (raw === 'ngrs test' || raw === 'npm test' || raw === 'npm run test' || raw === 'ng test') {
      await this.executeUnitTests();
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
    if (
      (parts[0] === 'npm' || parts[0] === 'pnpm' || parts[0] === 'bun') &&
      (parts[1] === 'uninstall' || parts[1] === 'rm' || parts[1] === 'remove' || parts[1] === 'un')
    ) {
      const pkgs = parts.slice(2).filter((a) => !a.startsWith('-'));
      await this.uninstallNpmPackages(pkgs);
      return;
    }
    if ((parts[0] === 'ng' || parts[0] === 'ngrs') && (parts[1] === 'g' || parts[1] === 'generate')) {
      await this.runNgGenerate(parts.slice(2));
      return;
    }
    if ((parts[0] === 'ng' || parts[0] === 'ngrs') && parts[1] === 'add') {
      const pkgs = parts.slice(2).filter((a) => !a.startsWith('-'));
      await this.runNgAdd(pkgs);
      return;
    }
    if (raw === 'ngrs serve' || raw === 'npm start' || raw === 'npm run start') {
      await this.ensureServiceWorkerBridge();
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

  private async collectLinkedExternalModules(
    knownVendorMap: Record<string, string>,
    emittedJs?: Record<string, string>,
  ): Promise<{ linkedInline: Record<string, string>; externalUrls: Record<string, string> }> {
    const linkedInline: Record<string, string> = {};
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
      const sourceEntries = emittedJs ? Object.entries(emittedJs) : Object.entries(this.files());
      for (const [p, content] of sourceEntries) {
        if (!p.endsWith('.ts') && !p.endsWith('.mts') && !p.endsWith('.js') && !p.endsWith('.mjs')) continue;
        const re = /(?:from\s+|import\s*\(\s*|import\s+)['"]([^'"./][^'"]*)['"]/g;
        let match: RegExpExecArray | null;
        while ((match = re.exec(content)) !== null) {
          const spec = match[1];
          if (spec.includes('$') || spec.includes(' ') || spec.includes('*')) continue;
          if (!(spec in knownVendorMap) && !visited.has(spec)) {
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
          if (!(dep in knownVendorMap) && !visited.has(dep)) {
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
            linkedInline[spec] = fixed;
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
            linkedInline[spec] = cached;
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
              linkedInline[spec] = fixedCode;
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
    return { linkedInline, externalUrls };
  }

  private async runNgAdd(pkgs: string[]) {
    if (pkgs.length === 0) {
      this.appendLog('warn', 'Usage: ng add <package> (e.g. ng add @angular/material)');
      return;
    }
    this.appendLog('info', `ℹ Using package manager: npm (Dockrs VFS)`);
    const expanded = [...pkgs];
    for (const spec of pkgs) {
      const { name } = this.npmSvc.parsePackageSpec(spec);
      if (name === '@angular/material' && !expanded.some((p) => p.startsWith('@angular/cdk'))) {
        expanded.push('@angular/cdk');
      }
    }
    await this.installNpmPackages(expanded, false);
    for (const spec of pkgs) {
      const { name } = this.npmSvc.parsePackageSpec(spec);
      if (name === '@angular/material') {
        const htmlPath = '/src/index.html';
        let html = this.files()[htmlPath] || '';
        const iconTag =
          '<link rel="stylesheet" href="https://fonts.googleapis.com/icon?family=Material+Icons" />';
        const themeTag =
          '<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/@angular/material/prebuilt-themes/azure-blue.css" />';
        let changed = false;
        if (html && !html.includes('Material+Icons')) {
          html = html.includes('</head>') ? html.replace('</head>', `  ${iconTag}\n</head>`) : `${iconTag}\n${html}`;
          changed = true;
        }
        if (html && !html.includes('prebuilt-themes')) {
          html = html.includes('</head>') ? html.replace('</head>', `  ${themeTag}\n</head>`) : `${themeTag}\n${html}`;
          changed = true;
        }
        if (changed) {
          this.files.update((m) => ({ ...m, [htmlPath]: html }));
          const htmlModel = this.monacoModels.get(htmlPath);
          if (htmlModel && htmlModel.getValue() !== html) {
            this.isApplyingDoc = true;
            htmlModel.setValue(html);
            this.isApplyingDoc = false;
          }
          this.appendLog('ok', `✔ Added Material Icons & azure-blue theme to ${htmlPath}`);
        }
      }
    }
    this.appendLog('ok', `✔ ng add completed for ${pkgs.join(', ')}`);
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

  private async loadBaseVendorMap(): Promise<{
    vendorMap: Record<string, string>;
    vendorJson: Record<string, string>;
  }> {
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
            if (!code.includes('ɵɵdefineService')) {
              code +=
                '\nexport function ɵɵdefineService(e){return{token:e.token,providedIn:e.autoProvided===!1?null:e.providedIn||"root",factory:e.factory,value:void 0};}\n';
            }
          }
          if (code) this.vendorCache.set(fileName, code);
        }
        if (code) vendorJson[spec] = code;
      }),
    );
    return { vendorMap, vendorJson };
  }

  private async executeUnitTests() {
    if (!this.wasmMod) {
      this.appendLog('error', 'ngrs_wasm is not ready yet.');
      return;
    }
    this.appendLog('info', '❯ Running Pure-AOT unit tests via ngrs_wasm...');
    if (this.hydratePromise) await this.hydratePromise.catch(() => {});
    const { vendorMap, vendorJson } = await this.loadBaseVendorMap();
    const res = await runSandboxUnitTests({
      files: this.files(),
      wasmMod: this.wasmMod,
      loadVendorModules: async () => vendorJson,
      collectExternalModules: (emitted) =>
        this.collectLinkedExternalModules({ ...vendorMap, '@angular/core/testing': 'shim' }, emitted),
    });
    if (res.compileErrors.length > 0) {
      for (const e of res.compileErrors) this.appendLog('error', e);
      return;
    }
    let passedCases = 0;
    let failedCases = 0;
    for (const fileRes of res.results) {
      if (fileRes.fileError) {
        failedCases += 1;
        this.appendLog('error', ` FAIL  ${fileRes.specFile}\n   ${fileRes.fileError}`);
        continue;
      }
      const fileFailed = fileRes.cases.some((c) => !c.passed);
      this.appendLog(
        fileFailed ? 'error' : 'ok',
        ` ${fileFailed ? 'FAIL' : 'PASS'}  ${fileRes.specFile.replace(/^\/+/, '')} (${fileRes.cases.length} test${fileRes.cases.length === 1 ? '' : 's'})`,
      );
      for (const c of fileRes.cases) {
        if (c.passed) {
          passedCases += 1;
          this.appendLog('log', `   ✔ ${c.suite} > ${c.name} (${c.durationMs}ms)`);
        } else {
          failedCases += 1;
          this.appendLog('error', `   ✘ ${c.suite} > ${c.name}\n     ${c.error || 'Assertion failed'}`);
        }
      }
    }
    this.appendLog(
      failedCases === 0 ? 'ok' : 'error',
      `\n Test Files  ${res.results.length} total\n      Tests  ${passedCases} passed${failedCases > 0 ? ', ' + failedCases + ' failed' : ''} [${res.durationMs} ms]`,
    );
  }

  async publishToPreview() {
    if (!isPlatformBrowser(this.platformId) || this.publishingPreview() || !this.wasmMod) return;
    this.publishingPreview.set(true);
    this.cloudStatus.set('');
    try {
      if (this.hydratePromise) await this.hydratePromise.catch(() => {});
      const raw = this.wasmMod.compile_workspace(JSON.stringify({ hmr: false, files: this.appSourceFiles() }));
      const parsed = JSON.parse(raw);
      const diags: Array<{ category: string; message: string }> = parsed.diagnostics ?? [];
      if (diags.some((d) => d.category !== 'warning')) {
        this.setTransientCloudStatus('Compile cleanly before publishing');
        return;
      }
      const emitted: Record<string, string> = parsed.emittedFiles ?? {};
      const styles: Record<string, string> = parsed.styles ?? {};
      const cssText = this.resolveGlobalCss(styles);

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
      const { linkedInline, externalUrls } = await this.collectLinkedExternalModules(baseImports, emitted);
      Object.assign(vfsModules, linkedInline);
      Object.assign(baseImports, externalUrls);

      const userHtml = this.files()['/src/index.html'] || '<app-root></app-root>';
      const headMatch = userHtml.match(/<head[^>]*>([\s\S]*?)<\/head>/i);
      const headTags = (headMatch?.[1] || '').match(/<(?:link|style|meta)\b[^>]*>(?:[\s\S]*?<\/style>)?/gi)?.join('\n  ') || '';
      const bodyMatch = userHtml.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
      const bodyHtml = bodyMatch ? bodyMatch[1] : '<app-root></app-root>';
      const initialTheme = document.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
      const safeModules = JSON.stringify(vfsModules).replace(/<\/script>/gi, '<\\/script>');
      const safeImports = JSON.stringify(baseImports).replace(/<\/script>/gi, '<\\/script>');
      const publishedHtml = `<!doctype html>
<html lang="en" data-theme="${initialTheme}">
<head>
  <meta charset="utf-8" />
  <title>ngrs Published App</title>
  ${headTags}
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

      const res = await this.cloudSvc.publishHtml(publishedHtml, this.cloudId() || this.publishedId());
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
