import { Component, HostListener, PLATFORM_ID, computed, inject, signal } from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { DOC_PAGES, NGRS_VERSION } from './data/docs.generated';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  template: `
    <header class="topbar">
      <div class="container topbar-inner">
        <a routerLink="/" class="brand">
          <span class="logo">ng</span>
          <span class="brand-name">ngrs</span>
          <span class="ver">v{{ version }}</span>
        </a>

        <button type="button" class="search-trigger" (click)="openSearch()">
          <span>Search docs...</span>
          <kbd>⌘K</kbd>
        </button>

        <nav class="top-nav">
          <a routerLink="/docs/getting-started" routerLinkActive="active">Docs</a>
          <a routerLink="/playground" routerLinkActive="active">Playground</a>
          <a routerLink="/docs/benchmarks" routerLinkActive="active">Benchmarks</a>
          <a routerLink="/docs/deploy-cloudflare" routerLinkActive="active">Cloudflare</a>
          <a href="https://github.com/truonglv95/ngrs" target="_blank" rel="noopener">GitHub</a>
          <button type="button" class="theme-btn" (click)="toggleTheme()" [attr.aria-label]="'Toggle theme'">
            {{ theme() === 'dark' ? '☀' : '☾' }}
          </button>
        </nav>
      </div>
    </header>

    <router-outlet />

    <footer class="site-footer">
      <div class="container footer-inner">
        <span>Built &amp; Prerendered with <strong>&#64;ngrs/build</strong> · Deployed on Cloudflare Pages</span>
        <span>v{{ version }} · MIT License</span>
      </div>
    </footer>

    @if (searchOpen()) {
      <div class="modal-backdrop" (click)="closeSearch()">
        <div class="modal" (click)="$event.stopPropagation()">
          <input
            type="search"
            class="search-input"
            placeholder="Search ngrs documentation..."
            [value]="query()"
            (input)="query.set($any($event.target).value)"
            autofocus
          />
          <div class="results">
            @for (hit of hits(); track hit.slug) {
              <button type="button" class="result-item" (click)="goToDoc(hit.slug)">
                <span class="res-sec">{{ hit.section }}</span>
                <strong>{{ hit.title }}</strong>
                <span class="res-desc">{{ hit.description }}</span>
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
    .top-nav a { color: var(--text-muted); }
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
    .result-item:hover { background: var(--accent-soft); }
    .res-sec { font-size: 0.74rem; color: var(--accent); font-weight: 700; text-transform: uppercase; }
    .res-desc { font-size: 0.84rem; color: var(--text-muted); }
    .empty { padding: 24px; text-align: center; color: var(--text-muted); }

    @media (max-width: 720px) {
      .search-trigger span { display: none; }
      .top-nav { gap: 10px; font-size: 0.84rem; }
    }
  `],
})
export class AppComponent {
  private readonly router = inject(Router);
  private readonly platformId = inject(PLATFORM_ID);

  readonly version = NGRS_VERSION;
  readonly theme = signal<'dark' | 'light'>('dark');
  readonly searchOpen = signal(false);
  readonly query = signal('');

  readonly hits = computed(() => {
    const q = this.query().trim().toLowerCase();
    if (!q) return DOC_PAGES;
    return DOC_PAGES.filter(
      (p) =>
        p.title.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.plainText.toLowerCase().includes(q),
    );
  });

  @HostListener('document:keydown', ['$event'])
  onKeyDown(ev: KeyboardEvent) {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'k') {
      ev.preventDefault();
      this.searchOpen.update((v) => !v);
    } else if (ev.key === 'Escape' && this.searchOpen()) {
      this.closeSearch();
    }
  }

  openSearch() {
    this.query.set('');
    this.searchOpen.set(true);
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
    }
  }
}
