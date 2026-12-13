import { Component, OnInit, inject } from '@angular/core';
import { Title } from '@angular/platform-browser';
import { RouterLink } from '@angular/router';

@Component({
  selector: 'app-not-found',
  standalone: true,
  imports: [RouterLink],
  template: `
    <section class="container nf-shell">
      <div class="nf-code">404</div>
      <h1>Page Not Found</h1>
      <p>
        The route you requested does not exist. Jump back to the documentation, explore the live
        browser WASM sandbox, or press <kbd>⌘K</kbd> to search.
      </p>
      <div class="nf-actions">
        <a routerLink="/" class="nf-btn primary">Back to Home</a>
        <a routerLink="/docs/getting-started" class="nf-btn">Read Documentation</a>
        <a routerLink="/sandbox" class="nf-btn">Open Sandbox ⚡</a>
      </div>
    </section>
  `,
  styles: [`
    .nf-shell {
      min-height: calc(100vh - 180px);
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      text-align: center;
      padding: 64px 16px;
      gap: 14px;
    }
    .nf-code {
      font-size: clamp(3.5rem, 8vw, 5.5rem);
      font-weight: 900;
      line-height: 1;
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      -webkit-background-clip: text;
      color: transparent;
    }
    h1 { margin: 0; font-size: 1.8rem; }
    p { margin: 0; max-width: 520px; color: var(--text-muted); line-height: 1.6; }
    kbd {
      padding: 2px 6px;
      border-radius: 5px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      font-size: 0.85em;
    }
    .nf-actions {
      margin-top: 10px;
      display: flex;
      flex-wrap: wrap;
      justify-content: center;
      gap: 10px;
    }
    .nf-btn {
      padding: 10px 18px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: var(--bg-soft);
      font-weight: 600;
      font-size: 0.92rem;
    }
    .nf-btn:hover { border-color: var(--accent); color: var(--accent); }
    .nf-btn.primary {
      background: linear-gradient(135deg, var(--accent), var(--accent-2));
      color: #111;
      border: none;
    }
  `],
})
export class NotFoundComponent implements OnInit {
  private readonly titleSvc = inject(Title);

  ngOnInit() {
    this.titleSvc.setTitle('404 Not Found — ngrs');
  }
}
