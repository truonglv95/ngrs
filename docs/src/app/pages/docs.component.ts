import { Component, PLATFORM_ID, computed, effect, inject, signal } from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { DomSanitizer, Meta, Title } from '@angular/platform-browser';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { toSignal } from '@angular/core/rxjs-interop';
import { map } from 'rxjs';
import { DOC_PAGES, DocPage } from '../data/docs.generated';

interface SidebarGroup {
  section: string;
  items: DocPage[];
}

@Component({
  selector: 'app-docs',
  standalone: true,
  imports: [RouterLink],
  template: `
    <div class="container docs-shell">
      <aside class="sidebar">
        @for (group of groups; track group.section) {
          <div class="nav-group">
            <div class="group-title">{{ group.section }}</div>
            @for (item of group.items; track item.slug) {
              <a
                [routerLink]="['/docs', item.slug]"
                class="nav-link"
                [class.active]="item.slug === activePage().slug"
              >
                {{ item.title }}
              </a>
            }
          </div>
        }
      </aside>

      <main class="content">
        <div class="doc-head-bar">
          <div class="breadcrumb">{{ activePage().section }} / {{ activePage().title }}</div>
          <div class="doc-meta-actions">
            <button type="button" class="doc-act-btn" (click)="copyPageMarkdown()">
              {{ copiedMd() ? 'Copied Markdown!' : 'Copy Markdown for AI' }}
            </button>
            <a
              class="doc-act-btn"
              [href]="'https://github.com/truonglv95/ngrs/edit/main/docs/content/' + activePage().slug + '.md'"
              target="_blank"
              rel="noopener"
            >
              Edit on GitHub ↗
            </a>
          </div>
        </div>
        <article class="prose" [innerHTML]="safeHtml()" (click)="onArticleClick($event)"></article>

        <nav class="pager" aria-label="Pagination">
          @if (prevPage(); as prev) {
            <a [routerLink]="['/docs', prev.slug]" class="pager-card">
              <span class="dir">← Previous</span>
              <strong>{{ prev.title }}</strong>
            </a>
          } @else {
            <div></div>
          }
          @if (nextPage(); as next) {
            <a [routerLink]="['/docs', next.slug]" class="pager-card next">
              <span class="dir">Next →</span>
              <strong>{{ next.title }}</strong>
            </a>
          }
        </nav>
      </main>

      <aside class="toc">
        @if (activePage().toc.length > 0) {
          <div class="toc-title">On this page</div>
          @for (h of activePage().toc; track h.id) {
            <a [href]="'#' + h.id" class="toc-link" [class.sub]="h.level === 3">{{ h.text }}</a>
          }
        }
      </aside>
    </div>
  `,
  styles: [`
    .docs-shell {
      display: grid;
      grid-template-columns: 240px minmax(0, 1fr) 220px;
      gap: 36px;
      padding-top: 28px;
      padding-bottom: 64px;
      align-items: start;
    }
    .sidebar {
      position: sticky;
      top: 80px;
      display: grid;
      gap: 20px;
    }
    .group-title {
      font-size: 0.74rem;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.07em;
      color: var(--text-muted);
      margin-bottom: 8px;
    }
    .nav-link {
      display: block;
      padding: 6px 12px;
      border-radius: 8px;
      font-size: 0.92rem;
      color: var(--text-muted);
      margin-bottom: 2px;
    }
    .nav-link:hover {
      color: var(--text);
      background: var(--bg-soft);
    }
    .nav-link.active {
      color: var(--accent);
      background: var(--accent-soft);
      font-weight: 600;
    }
    .doc-head-bar {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      margin-bottom: 12px;
    }
    .breadcrumb {
      font-size: 0.82rem;
      color: var(--accent);
      font-weight: 600;
    }
    .doc-meta-actions {
      display: inline-flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }
    .doc-act-btn {
      font-size: 0.77rem;
      padding: 4px 10px;
      border-radius: 7px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      color: var(--text-muted);
      cursor: pointer;
    }
    .doc-act-btn:hover {
      border-color: var(--accent);
      color: var(--accent);
    }
    .pager {
      margin-top: 44px;
      padding-top: 22px;
      border-top: 1px solid var(--border);
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 14px;
    }
    .pager-card {
      padding: 14px 16px;
      border-radius: 12px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      display: grid;
      gap: 4px;
    }
    .pager-card.next { text-align: right; }
    .pager-card:hover { border-color: var(--accent); }
    .pager-card .dir { font-size: 0.78rem; color: var(--text-muted); }
    .toc {
      position: sticky;
      top: 80px;
      border-left: 1px solid var(--border);
      padding-left: 16px;
      display: grid;
      gap: 6px;
    }
    .toc-title {
      font-size: 0.76rem;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.06em;
      margin-bottom: 6px;
    }
    .toc-link {
      font-size: 0.85rem;
      color: var(--text-muted);
    }
    .toc-link:hover { color: var(--accent); }
    .toc-link.sub { padding-left: 12px; font-size: 0.81rem; }

    @media (max-width: 1100px) {
      .docs-shell { grid-template-columns: 220px minmax(0, 1fr); }
      .toc { display: none; }
    }
    @media (max-width: 780px) {
      .docs-shell { grid-template-columns: 1fr; }
      .sidebar { position: static; }
    }
  `],
})
export class DocsComponent {
  private readonly route = inject(ActivatedRoute);
  private readonly platformId = inject(PLATFORM_ID);
  private readonly sanitizer = inject(DomSanitizer);
  private readonly titleSvc = inject(Title);
  private readonly metaSvc = inject(Meta);

  constructor() {
    effect(() => {
      const page = this.activePage();
      const fullTitle = `${page.title} — ngrs Docs`;
      this.titleSvc.setTitle(fullTitle);
      if (page.description) {
        this.metaSvc.updateTag({ name: 'description', content: page.description });
        this.metaSvc.updateTag({ property: 'og:title', content: fullTitle });
        this.metaSvc.updateTag({ property: 'og:description', content: page.description });
      }
    });
  }

  private readonly slug = toSignal(
    this.route.paramMap.pipe(map((p) => p.get('slug') || DOC_PAGES[0].slug)),
    { initialValue: DOC_PAGES[0].slug },
  );

  readonly groups: SidebarGroup[] = (() => {
    const map = new Map<string, DocPage[]>();
    for (const page of DOC_PAGES) {
      const list = map.get(page.section) ?? [];
      list.push(page);
      map.set(page.section, list);
    }
    return Array.from(map.entries()).map(([section, items]) => ({ section, items }));
  })();

  readonly activePage = computed(
    () => DOC_PAGES.find((p) => p.slug === this.slug()) ?? DOC_PAGES[0],
  );

  readonly safeHtml = computed(() =>
    this.sanitizer.bypassSecurityTrustHtml(this.activePage().html),
  );

  readonly prevPage = computed(() => {
    const idx = DOC_PAGES.findIndex((p) => p.slug === this.activePage().slug);
    return idx > 0 ? DOC_PAGES[idx - 1] : null;
  });

  readonly nextPage = computed(() => {
    const idx = DOC_PAGES.findIndex((p) => p.slug === this.activePage().slug);
    return idx >= 0 && idx < DOC_PAGES.length - 1 ? DOC_PAGES[idx + 1] : null;
  });

  readonly copiedMd = signal(false);

  copyPageMarkdown() {
    if (!isPlatformBrowser(this.platformId)) return;
    const page = this.activePage();
    const md = `# ${page.title}\n\nSource: https://ngrs.dev/docs/${page.slug}\n\n${page.rawMarkdown || page.plainText}`;
    navigator.clipboard?.writeText(md).catch(() => {});
    this.copiedMd.set(true);
    setTimeout(() => this.copiedMd.set(false), 1800);
  }

  onArticleClick(event: Event) {
    if (!isPlatformBrowser(this.platformId)) return;
    const btn = (event.target as HTMLElement | null)?.closest('.copy-btn') as HTMLButtonElement | null;
    if (!btn) return;
    const code = btn.closest('.code-block')?.querySelector('pre code')?.textContent ?? '';
    navigator.clipboard?.writeText(code).catch(() => {});
    btn.textContent = 'Copied!';
    setTimeout(() => (btn.textContent = 'Copy'), 1600);
  }
}
