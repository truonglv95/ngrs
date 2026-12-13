import { Component, OnInit, PLATFORM_ID, inject, signal } from '@angular/core';
import { isPlatformBrowser } from '@angular/common';
import { Meta, Title } from '@angular/platform-browser';
import { RouterLink } from '@angular/router';
import { NGRS_VERSION } from '../data/version.generated';

interface BenchmarkRow {
  label: string;
  ngrs: string;
  official: string;
  speedup: string;
  ngrsPct: number;
  note: string;
}

@Component({
  selector: 'app-home',
  standalone: true,
  imports: [RouterLink],
  template: `
    <section class="hero">
      <div class="hero-glow" aria-hidden="true"></div>
      <div class="container hero-inner">
        <div class="pill">
          <span class="dot"></span>
          <span>v{{ version }} · Angular 17–22 Parity · Cloudflare SSG</span>
        </div>
        <h1>
          The <span class="grad">Rust-Powered</span><br />
          Angular Toolchain
        </h1>
        <p class="subtitle">
          100% Rust Angular Ivy compiler, Babel-free linker, LSP, linter, Vite 8 (Rolldown) &amp; Bun tooling,
          Nx plugin, and Native Federation — up to <strong>28x faster AOT</strong> and <strong>347x faster HMR</strong>.
        </p>

        <div class="cta-row">
          <a routerLink="/docs/getting-started" class="btn primary">Get Started →</a>
          <a routerLink="/sandbox" class="btn sandbox-cta">Try Live Sandbox ⚡</a>
          <a routerLink="/docs/benchmarks" class="btn secondary">Benchmarks</a>
          <button type="button" class="cmd-pill" (click)="copyInstall()">
            <code>npx &#64;ngrs/build init</code>
            <span class="tag">{{ copied() ? 'Copied' : 'Copy' }}</span>
          </button>
        </div>
        <div class="demo-subrow">
          <span>Want to stress-test Pure Rust WASM in your browser?</span>
          <a href="/sandbox?id=vohkecby" class="demo-link">Open 40-File Angular Material Enterprise App ↗</a>
        </div>
      </div>
    </section>

    <section class="container bench-section">
      <div class="section-head">
        <h2>Head-to-Head Performance (Apple M2 · Angular 21.2.26)</h2>
        <p>Identical <code>strict: true</code> + <code>strictTemplates: true</code> enterprise apps vs official Angular CLI.</p>
      </div>
      <div class="bench-card">
        @for (row of benchmarks; track row.label) {
          <div class="bench-row">
            <div class="bench-meta">
              <strong>{{ row.label }}</strong>
              <span class="badge">{{ row.speedup }}</span>
            </div>
            <div class="bars">
              <div class="bar-line">
                <span class="who ngrs-txt">ngrs</span>
                <div class="track">
                  <div class="fill ngrs" [style.width.%]="row.ngrsPct"></div>
                </div>
                <span class="val">{{ row.ngrs }}</span>
              </div>
              <div class="bar-line">
                <span class="who">Official</span>
                <div class="track">
                  <div class="fill official" style="width: 100%"></div>
                </div>
                <span class="val muted">{{ row.official }}</span>
              </div>
            </div>
            <div class="bench-note">{{ row.note }}</div>
          </div>
        }
      </div>
    </section>

    <section class="container features-section">
      <div class="section-head">
        <h2>Drop-in Ecosystem, Built in Rust</h2>
        <p>Keep your existing <code>angular.json</code>, <code>vite.config.ts</code>, or <code>nx.json</code> — zero lock-in.</p>
      </div>
      <div class="grid">
        @for (f of features; track f.title) {
          <a [routerLink]="f.link" class="card">
            <div class="card-kicker">{{ f.kicker }}</div>
            <h3>{{ f.title }}</h3>
            <p>{{ f.desc }}</p>
          </a>
        }
      </div>
    </section>
  `,
  styles: [`
    .hero {
      position: relative;
      overflow: hidden;
      padding: 84px 0 56px;
      border-bottom: 1px solid var(--border);
    }
    .hero-glow {
      position: absolute;
      inset: -120px auto auto 50%;
      transform: translateX(-50%);
      width: 780px;
      height: 360px;
      background: radial-gradient(circle, rgba(255, 122, 24, 0.24), transparent 70%);
      pointer-events: none;
    }
    .hero-inner {
      position: relative;
      text-align: center;
      max-width: 860px;
    }
    .pill {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      padding: 6px 14px;
      border-radius: 999px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      font-size: 0.84rem;
      color: var(--text-muted);
      margin-bottom: 22px;
    }
    .dot {
      width: 8px;
      height: 8px;
      border-radius: 50%;
      background: var(--accent);
      box-shadow: 0 0 12px var(--accent);
    }
    h1 {
      font-size: clamp(2.4rem, 5.4vw, 4.1rem);
      line-height: 1.08;
      letter-spacing: -0.035em;
      margin: 0 0 18px;
    }
    .grad {
      background: linear-gradient(120deg, var(--accent), var(--accent-2));
      -webkit-background-clip: text;
      color: transparent;
    }
    .subtitle {
      font-size: 1.12rem;
      color: var(--text-muted);
      max-width: 700px;
      margin: 0 auto 30px;
    }
    .cta-row {
      display: flex;
      flex-wrap: wrap;
      justify-content: center;
      gap: 12px;
    }
    .btn {
      padding: 12px 22px;
      border-radius: 10px;
      font-weight: 600;
      font-size: 0.95rem;
      transition: transform 0.12s ease, opacity 0.12s ease;
    }
    .btn:hover { transform: translateY(-1px); }
    .btn.primary {
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      color: #111;
    }
    .btn.secondary {
      border: 1px solid var(--border);
      background: var(--bg-soft);
    }
    .btn.sandbox-cta {
      border: 1px solid color-mix(in srgb, var(--accent) 55%, var(--border));
      background: var(--accent-soft);
      color: var(--accent);
    }
    .demo-subrow {
      margin-top: 16px;
      font-size: 0.86rem;
      color: var(--text-muted);
      display: flex;
      flex-wrap: wrap;
      justify-content: center;
      gap: 8px;
    }
    .demo-link {
      color: var(--accent);
      font-weight: 600;
    }
    .demo-link:hover { text-decoration: underline; }
    .cmd-pill {
      display: inline-flex;
      align-items: center;
      gap: 10px;
      padding: 10px 14px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: var(--code-bg);
      color: var(--text);
      cursor: pointer;
      font-size: 0.88rem;
    }
    .cmd-pill .tag {
      font-size: 0.75rem;
      padding: 2px 8px;
      border-radius: 6px;
      background: var(--accent-soft);
      color: var(--accent);
      font-weight: 600;
    }
    .bench-section,
    .features-section {
      padding: 54px 0;
    }
    .section-head {
      margin-bottom: 24px;
    }
    .section-head h2 {
      font-size: 1.7rem;
      margin: 0 0 6px;
      letter-spacing: -0.02em;
    }
    .section-head p {
      margin: 0;
      color: var(--text-muted);
    }
    .bench-card {
      border: 1px solid var(--border);
      border-radius: 16px;
      background: var(--bg-soft);
      padding: 20px 24px;
      display: grid;
      gap: 20px;
    }
    .bench-row {
      display: grid;
      gap: 8px;
      padding-bottom: 18px;
      border-bottom: 1px solid var(--border);
    }
    .bench-row:last-child {
      padding-bottom: 0;
      border-bottom: none;
    }
    .bench-meta {
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 12px;
    }
    .badge {
      padding: 3px 10px;
      border-radius: 999px;
      font-size: 0.78rem;
      font-weight: 700;
      background: var(--accent-soft);
      color: var(--accent);
    }
    .bars { display: grid; gap: 6px; }
    .bar-line {
      display: grid;
      grid-template-columns: 64px 1fr 90px;
      align-items: center;
      gap: 12px;
      font-size: 0.85rem;
    }
    .who { color: var(--text-muted); }
    .who.ngrs-txt { color: var(--accent); font-weight: 600; }
    .track {
      height: 10px;
      border-radius: 999px;
      background: rgba(128, 138, 160, 0.16);
      overflow: hidden;
    }
    .fill {
      height: 100%;
      border-radius: 999px;
    }
    .fill.ngrs {
      background: linear-gradient(90deg, var(--accent), var(--accent-2));
      min-width: 12px;
    }
    .fill.official {
      background: rgba(148, 163, 184, 0.45);
    }
    .val { text-align: right; font-variant-numeric: tabular-nums; font-weight: 600; }
    .val.muted { color: var(--text-muted); font-weight: 400; }
    .bench-note { font-size: 0.8rem; color: var(--text-muted); }
    .grid {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
      gap: 16px;
    }
    .card {
      display: block;
      padding: 22px;
      border-radius: 14px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      transition: border-color 0.15s ease, transform 0.15s ease;
    }
    .card:hover {
      border-color: var(--accent);
      transform: translateY(-2px);
    }
    .card-kicker {
      font-size: 0.76rem;
      font-weight: 700;
      text-transform: uppercase;
      letter-spacing: 0.06em;
      color: var(--accent);
      margin-bottom: 8px;
    }
    .card h3 { margin: 0 0 8px; font-size: 1.1rem; }
    .card p { margin: 0; color: var(--text-muted); font-size: 0.92rem; }
  `],
})
export class HomeComponent implements OnInit {
  private readonly platformId = inject(PLATFORM_ID);
  private readonly titleSvc = inject(Title);
  private readonly metaSvc = inject(Meta);
  readonly version = NGRS_VERSION;
  readonly copied = signal(false);

  ngOnInit() {
    this.titleSvc.setTitle('ngrs — Rust-Powered Angular Compiler & Bundler');
    this.metaSvc.updateTag({
      name: 'description',
      content:
        'End-to-end 100% Rust Angular Ivy compiler, linker, LSP, linter, Vite 8 / Bun bundler, Nx plugin, Native Federation, and Browser WASM Sandbox.',
    });
  }

  readonly benchmarks: BenchmarkRow[] = [
    {
      label: 'NgModule Enterprise Prod Build (620 components)',
      ngrs: '0.46s',
      official: '9.42s',
      speedup: '20.63x faster',
      ngrsPct: 4.9,
      note: 'Peak RSS: 563 MiB vs 2,023 MiB (3.59x lower memory)',
    },
    {
      label: 'Standalone App Prod Build (2,000 components, 200 lazy routes)',
      ngrs: '0.86s',
      official: '16.97s',
      speedup: '19.78x faster',
      ngrsPct: 5.1,
      note: 'Peak RSS: 1,046 MiB vs 1,736 MiB',
    },
    {
      label: 'Angular Material Prod Build (600 components, 19 Material modules)',
      ngrs: '1.13s',
      official: '15.46s',
      speedup: '13.72x faster',
      ngrsPct: 7.3,
      note: 'Peak RSS: 915 MiB vs 2,690 MiB (2.94x lower memory)',
    },
    {
      label: 'Incremental .html Template Rebuild (150 components)',
      ngrs: '2.04 ms',
      official: '442.6 ms',
      speedup: '216.98x faster',
      ngrsPct: 2,
      note: 'Live Component HMR: 31 ms – 180 ms vs 6.65s – 13.55s',
    },
  ];

  readonly features = [
    {
      kicker: 'Compiler + Linker',
      title: '100% Rust Pipeline',
      desc: 'In-process tsrs TypeScript analysis, Ivy codegen, ShadowCss, grass SCSS, and Babel-free Partial-Ivy linking.',
      link: '/docs/architecture',
    },
    {
      kicker: 'Drop-in CLI',
      title: '@ngrs/build & 14 Commands',
      desc: '1:1 angular.json builders for application, dev-server, unit-test, SSR hydration, and SSG prerendering.',
      link: '/docs/cli-and-builders',
    },
    {
      kicker: 'Vite 8 + Bun',
      title: 'Modern Bundlers & TestBed',
      desc: 'First-class Vite 8 Rolldown HMR and native Bun.build / bun test --parallel with full Vitest & Material parity.',
      link: '/docs/vite-and-bun',
    },
    {
      kicker: 'Monorepo & MFE',
      title: '@ngrs/nx & Native Federation',
      desc: 'Automatic Nx target inference, parallel DAG wave builds, and zero-Webpack ESM Module Federation.',
      link: '/docs/nx-and-federation',
    },
    {
      kicker: 'IDE & Quality',
      title: 'Rust LSP, Formatter & Linter',
      desc: 'Single-binary Language Server for VS Code, Zed & Neovim, control-flow HTML formatter, and template/TS linter.',
      link: '/docs/editor-extensions',
    },
    {
      kicker: 'Browser WASM IDE',
      title: 'Zero-Backend Angular Sandbox',
      desc: 'Compile Angular 21 + Material tarballs in-browser via ngrs_wasm & Dockrs with live HMR and R2 subdomain publish.',
      link: '/sandbox',
    },
  ];

  copyInstall() {
    if (!isPlatformBrowser(this.platformId)) return;
    navigator.clipboard?.writeText('npx @ngrs/build init').catch(() => {});
    this.copied.set(true);
    setTimeout(() => this.copied.set(false), 1800);
  }
}
