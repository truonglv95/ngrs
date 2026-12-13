import { Component, HostListener, PLATFORM_ID, computed, inject, signal } from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import type { DocPage } from './data/docs.generated';
import { NGRS_VERSION } from './data/version.generated';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  template: `
    @if (!embedMode()) {
    <header class="topbar">
      <div class="container topbar-inner">
        <a routerLink="/" class="brand">
          <span class="logo">ng</span>
          <span class="brand-name">ngrs</span>
          <span class="ver">v{{ version }}</span>
        </a>

        <button type="button" class="search-trigger" (click)="openSearch()">
          <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
          <span>Search docs...</span>
          <kbd>⌘K</kbd>
        </button>

        <nav class="top-nav">
          <a routerLink="/docs/getting-started" routerLinkActive="active">
            <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5a2.5 2.5 0 0 1 0-5H20"/></svg>
            Docs
          </a>
          <a routerLink="/sandbox" routerLinkActive="active">
            <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z"/></svg>
            Sandbox
          </a>
          <a routerLink="/docs/benchmarks" routerLinkActive="active">
            <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 3v18h18"/><path d="m19 9-5 5-4-4-3 3"/></svg>
            Benchmarks
          </a>
          <a routerLink="/docs/deploy-cloudflare" routerLinkActive="active">
            <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/></svg>
            Cloudflare
          </a>
          <a href="https://github.com/truonglv95/ngrs" target="_blank" rel="noopener">
            <svg class="nav-ico" viewBox="0 0 24 24" fill="currentColor"><path d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z"/></svg>
            GitHub
          </a>
          <button type="button" class="theme-btn" (click)="toggleTheme()" [attr.aria-label]="'Toggle theme'">
            @if (theme() === 'dark') {
              <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>
            } @else {
              <svg class="nav-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>
            }
          </button>
        </nav>
      </div>
    </header>
    }

    <router-outlet />

    @if (!embedMode()) {
    <footer class="site-footer">
      <div class="container footer-inner">
        <span>Built &amp; Prerendered with <strong>&#64;ngrs/build</strong> · Deployed on Cloudflare Pages</span>
        <span>v{{ version }} · MIT License · <a href="/llms.txt" target="_blank" rel="noopener">llms.txt</a></span>
      </div>
    </footer>
    }

    @if (searchOpen()) {
      <div class="modal-backdrop" (click)="closeSearch()">
        <div class="modal" (click)="$event.stopPropagation()">
          <input
            type="search"
            class="search-input"
            placeholder="Search ngrs documentation (↑/↓ to navigate, Enter to open)..."
            [value]="query()"
            (input)="onQueryInput($any($event.target).value)"
            (keydown)="onSearchKeydown($event)"
            autofocus
          />
          <div class="results">
            @for (hit of hits(); track hit.slug; let idx = $index) {
              <button
                type="button"
                class="result-item"
                [class.selected]="idx === selectedHitIndex()"
                (mouseenter)="selectedHitIndex.set(idx)"
                (click)="goToDoc(hit.slug)"
              >
                <span class="res-sec">{{ hit.section }}</span>
                <strong>{{ hit.title }}</strong>
                <span class="res-desc">{{ hit.snippet }}</span>
              </button>
            } @empty {
              <div class="empty">No matching documentation pages.</div>
            }
          </div>
        </div>
      </div>
    }
  `,
  styles: [`
    .topbar {
      position: sticky;
      top: 0;
      z-index: 40;
      backdrop-filter: blur(12px);
      background: color-mix(in srgb, var(--bg) 86%, transparent);
      border-bottom: 1px solid var(--border);
    }
    .topbar-inner {
      height: 62px;
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 16px;
    }
    .brand {
      display: inline-flex;
      align-items: center;
      gap: 10px;
      font-weight: 800;
      font-size: 1.15rem;
    }
    .logo {
      display: grid;
      place-items: center;
      width: 30px;
      height: 30px;
      border-radius: 8px;
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      color: #111;
      font-size: 0.85rem;
      font-weight: 900;
    }
    .ver {
      font-size: 0.74rem;
      font-weight: 600;
      padding: 2px 8px;
      border-radius: 999px;
      background: var(--accent-soft);
      color: var(--accent);
    }
    .search-trigger {
      display: inline-flex;
      align-items: center;
      justify-content: space-between;
      gap: 28px;
      padding: 7px 12px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text-muted);
      font-size: 0.86rem;
      cursor: pointer;
    }
    .search-trigger kbd {
      font-size: 0.75rem;
      padding: 1px 6px;
      border-radius: 5px;
      border: 1px solid var(--border);
      background: var(--bg);
    }
    .top-nav {
      display: flex;
      align-items: center;
      gap: 18px;
      font-size: 0.92rem;
    }
    .top-nav a { display: inline-flex; align-items: center; gap: 5px; color: var(--text-muted); }
    .nav-ico { width: 14px; height: 14px; flex-shrink: 0; }
    .theme-btn { display: inline-flex; align-items: center; justify-content: center; }
    .top-nav a:hover,
    .top-nav a.active { color: var(--accent); }
    .theme-btn {
      width: 34px;
      height: 34px;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text);
      cursor: pointer;
    }
    .site-footer {
      border-top: 1px solid var(--border);
      padding: 24px 0;
      color: var(--text-muted);
      font-size: 0.85rem;
    }
    .footer-inner {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      gap: 12px;
    }
    .modal-backdrop {
      position: fixed;
      inset: 0;
      z-index: 90;
      background: rgba(0, 0, 0, 0.58);
      display: grid;
      place-items: start center;
      padding-top: 10vh;
    }
    .modal {
      width: min(620px, 92vw);
      border-radius: 16px;
      border: 1px solid var(--border);
      background: var(--bg-elev);
      box-shadow: var(--shadow);
      overflow: hidden;
    }
    .search-input {
      width: 100%;
      border: none;
      outline: none;
      padding: 16px 18px;
      font-size: 1rem;
      background: transparent;
      color: var(--text);
      border-bottom: 1px solid var(--border);
    }
    .results {
      max-height: 380px;
      overflow-y: auto;
      padding: 8px;
      display: grid;
      gap: 4px;
    }
    .result-item {
      width: 100%;
      text-align: left;
      padding: 12px 14px;
      border-radius: 10px;
      border: none;
      background: transparent;
      color: var(--text);
      cursor: pointer;
      display: grid;
      gap: 3px;
    }
    .result-item:hover,
    .result-item.selected { background: var(--accent-soft); }
    .site-footer a { color: var(--accent); }
    .res-sec { font-size: 0.74rem; color: var(--accent); font-weight: 700; text-transform: uppercase; }
    .res-desc { font-size: 0.84rem; color: var(--text-muted); }
    .empty { padding: 24px; text-align: center; color: var(--text-muted); }

    @media (max-width: 768px) {
      .topbar-inner {
        height: auto;
        min-height: 54px;
        flex-wrap: wrap;
        padding: 8px 0;
        gap: 8px;
      }
      .search-trigger {
        gap: 8px;
        padding: 6px 10px;
        margin-left: auto;
      }
      .search-trigger span,
      .search-trigger kbd { display: none; }
      .top-nav {
        width: 100%;
        overflow-x: auto;
        scrollbar-width: none;
        gap: 14px;
        font-size: 0.84rem;
        padding-bottom: 2px;
      }
      .top-nav::-webkit-scrollbar { display: none; }
      .top-nav a { white-space: nowrap; flex-shrink: 0; }
      .theme-btn { margin-left: auto; flex-shrink: 0; }
    }
    @media (max-width: 480px) {
      .ver { display: none; }
    }
  `],
})
export class AppComponent {
  private readonly router = inject(Router);
  private readonly platformId = inject(PLATFORM_ID);

  readonly version = NGRS_VERSION;
  readonly theme = signal<'dark' | 'light'>('dark');
  readonly embedMode = signal(false);

  constructor() {
    if (isPlatformBrowser(this.platformId)) {
      const cur = document.documentElement.getAttribute('data-theme');
      if (cur === 'light' || cur === 'dark') {
        this.theme.set(cur);
      }
      const params = new URLSearchParams(window.location.search);
      this.embedMode.set(params.get('embed') === '1' || params.get('embed') === 'true');
    }
  }
  readonly searchOpen = signal(false);
  readonly searchPages = signal<DocPage[]>([]);
  readonly query = signal('');
  readonly selectedHitIndex = signal(0);

  readonly hits = computed(() => {
    const pages = this.searchPages();
    const q = this.query().trim().toLowerCase();
    if (!q) {
      return pages.map((p) => ({ ...p, snippet: p.description }));
    }
    return pages.filter(
      (p) =>
        p.title.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.plainText.toLowerCase().includes(q),
    ).map((p) => {
      const lower = p.plainText.toLowerCase();
      const idx = lower.indexOf(q);
      if (idx === -1 || p.description.toLowerCase().includes(q)) {
        return { ...p, snippet: p.description };
      }
      const start = Math.max(0, idx - 42);
      const end = Math.min(p.plainText.length, idx + q.length + 74);
      const excerpt =
        (start > 0 ? '…' : '') +
        p.plainText.slice(start, end).trim() +
        (end < p.plainText.length ? '…' : '');
      return { ...p, snippet: excerpt };
    });
  });

  @HostListener('document:keydown', ['$event'])
  onKeyDown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'k') {
      ev.preventDefault();
      if (this.searchOpen()) this.closeSearch();
      else this.openSearch();
    } else if (ev.key === 'Escape' && this.searchOpen()) {
      this.closeSearch();
    }
  }

  openSearch() {
    this.query.set('');
    this.selectedHitIndex.set(0);
    this.searchOpen.set(true);
    if (this.searchPages().length === 0) {
      void import('./data/docs.generated').then((m) => this.searchPages.set(m.DOC_PAGES));
    }
  }

  onQueryInput(val: string) {
    this.query.set(val);
    this.selectedHitIndex.set(0);
  }

  onSearchKeydown(ev: KeyboardEvent) {
    const list = this.hits();
    if (ev.key === 'ArrowDown') {
      ev.preventDefault();
      if (list.length > 0) this.selectedHitIndex.set((this.selectedHitIndex() + 1) % list.length);
    } else if (ev.key === 'ArrowUp') {
      ev.preventDefault();
      if (list.length > 0) {
        this.selectedHitIndex.set((this.selectedHitIndex() - 1 + list.length) % list.length);
      }
    } else if (ev.key === 'Enter') {
      ev.preventDefault();
      const target = list[this.selectedHitIndex()];
      if (target) this.goToDoc(target.slug);
    }
  }

  closeSearch() {
    this.searchOpen.set(false);
  }

  goToDoc(slug: string) {
    this.closeSearch();
    this.router.navigate(['/docs', slug]);
  }

  toggleTheme() {
    const next = this.theme() === 'dark' ? 'light' : 'dark';
    this.theme.set(next);
    if (isPlatformBrowser(this.platformId)) {
      document.documentElement.setAttribute('data-theme', next);
      try {
        localStorage.setItem('ngrs_docs_theme', next);
      } catch {}
    }
  }
}
