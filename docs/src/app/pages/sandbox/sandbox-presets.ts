import { DEFAULT_ANGULAR_SANDBOX_FILES } from './sandbox.defaults';

export interface SandboxPreset {
  id: 'minimal' | 'router' | 'material' | 'enterprise';
  label: string;
  description: string;
  cloudId?: string;
  files?: Record<string, string>;
}

const BASE_TSCONFIG = DEFAULT_ANGULAR_SANDBOX_FILES['/tsconfig.json'];
const BASE_ANGULAR_JSON = DEFAULT_ANGULAR_SANDBOX_FILES['/angular.json'];

export const ROUTER_GUARD_PRESET_FILES: Record<string, string> = {
  '/package.json': DEFAULT_ANGULAR_SANDBOX_FILES['/package.json'],
  '/tsconfig.json': BASE_TSCONFIG,
  '/angular.json': BASE_ANGULAR_JSON,
  '/src/index.html': DEFAULT_ANGULAR_SANDBOX_FILES['/src/index.html'],
  '/src/styles.scss': `$accent: #ff7a18;
:root {
  --app-bg: #0b0e14;
  --app-card: #131824;
  --app-border: #262e42;
  --app-text: #e2e8f0;
  --app-muted: #94a3b8;
}
:root[data-theme='light'] {
  --app-bg: #f8fafc;
  --app-card: #ffffff;
  --app-border: #cbd5e1;
  --app-text: #0f172a;
  --app-muted: #475569;
}
body {
  margin: 0;
  font-family: system-ui, -apple-system, sans-serif;
  background: var(--app-bg);
  color: var(--app-text);
  padding: 20px;
}
.shell { max-width: 720px; margin: 0 auto; display: grid; gap: 16px; }
.topbar {
  display: flex; align-items: center; justify-content: space-between; gap: 12px;
  padding: 12px 16px; border-radius: 12px; border: 1px solid var(--app-border); background: var(--app-card);
}
.nav { display: flex; gap: 8px; }
.nav a {
  text-decoration: none; color: var(--app-muted); padding: 6px 12px;
  border-radius: 8px; font-weight: 600; font-size: 0.9rem;
}
.nav a.active { background: rgba(255, 122, 24, 0.16); color: $accent; }
.panel {
  padding: 20px; border-radius: 14px; border: 1px solid var(--app-border); background: var(--app-card);
}
.btn {
  padding: 8px 14px; border-radius: 8px; border: 1px solid var(--app-border);
  background: $accent; color: #111; font-weight: 700; cursor: pointer;
}
`,
  '/src/main.ts': `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { provideRouter, withHashLocation } from '@angular/router';
import { AppComponent } from './app/app.component';
import { routes } from './app/app.routes';

bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection(), provideRouter(routes, withHashLocation())],
}).catch((err) => console.error(err));
`,
  '/src/app/auth.service.ts': `import { Injectable, signal } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class AuthService {
  readonly loggedIn = signal(false);
  readonly role = signal<'guest' | 'admin'>('guest');

  toggleAuth() {
    const next = !this.loggedIn();
    this.loggedIn.set(next);
    this.role.set(next ? 'admin' : 'guest');
  }
}
`,
  '/src/app/auth.guard.ts': `import { inject } from '@angular/core';
import { Router } from '@angular/router';
import { AuthService } from './auth.service';

export const adminGuard = () => {
  const auth = inject(AuthService);
  const router = inject(Router);
  return auth.loggedIn() ? true : router.navigate(['/']);
};
`,
  '/src/app/pages/overview.component.ts': `import { Component, inject, signal } from '@angular/core';
import { AuthService } from '../auth.service';

@Component({
  selector: 'app-overview',
  standalone: true,
  template: \`
    <section class="panel">
      <h2 style="margin-top:0">Router + Functional Guard</h2>
      <p>Current role: <strong>{{ auth.role() }}</strong></p>
      <p>Toggle Admin mode below, then visit the protected <strong>Admin Vault</strong> tab.</p>
      <div style="display:flex;gap:10px;align-items:center;margin-top:14px">
        <button class="btn" (click)="auth.toggleAuth()">
          {{ auth.loggedIn() ? 'Revoke Admin Session' : 'Sign In as Admin' }}
        </button>
        <span>Requests served: <strong>{{ hits() }}</strong></span>
        <button class="btn" style="background:transparent;color:inherit" (click)="bump()">+1 Hit</button>
      </div>
    </section>
  \`,
})
export class OverviewComponent {
  readonly auth = inject(AuthService);
  readonly hits = signal(42);

  bump() {
    this.hits.update((n) => n + 1);
  }
}
`,
  '/src/app/pages/admin.component.ts': `import { Component, inject } from '@angular/core';
import { AuthService } from '../auth.service';

@Component({
  selector: 'app-admin',
  standalone: true,
  template: \`
    <section class="panel">
      <h2 style="margin-top:0;color:#22c55e">Protected Admin Vault</h2>
      <p>Access granted by <code>adminGuard</code> for role <code>{{ auth.role() }}</code>.</p>
      <ul>
        <li>Zero-JIT Pure AOT compilation via <code>ngrs_wasm</code></li>
        <li>Hash-location client router inside Dockrs Virtual Localhost</li>
        <li>Instant Component HMR on <code>Cmd/Ctrl + S</code></li>
      </ul>
    </section>
  \`,
})
export class AdminComponent {
  readonly auth = inject(AuthService);
}
`,
  '/src/app/app.routes.ts': `import { Routes } from '@angular/router';
import { OverviewComponent } from './pages/overview.component';
import { AdminComponent } from './pages/admin.component';
import { adminGuard } from './auth.guard';

export const routes: Routes = [
  { path: '', component: OverviewComponent },
  { path: 'admin', component: AdminComponent, canActivate: [adminGuard] },
  { path: '**', redirectTo: '' },
];
`,
  '/src/app/app.component.ts': `import { Component, inject } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { AuthService } from './auth.service';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  templateUrl: './app.component.html',
})
export class AppComponent {
  readonly auth = inject(AuthService);
}
`,
  '/src/app/app.component.html': `<div class="shell">
  <header class="topbar">
    <nav class="nav">
      <a routerLink="/" routerLinkActive="active" [routerLinkActiveOptions]="{ exact: true }">Overview</a>
      <a routerLink="/admin" routerLinkActive="active">Admin Vault 🔒</a>
    </nav>
    <span style="font-size:0.82rem">
      Status: <strong>{{ auth.loggedIn() ? 'Authenticated' : 'Guest' }}</strong>
    </span>
  </header>
  <router-outlet />
</div>
`,
};

export const MATERIAL_PRESET_FILES: Record<string, string> = {
  '/package.json':
    JSON.stringify(
      {
        name: 'ngrs-material-dashboard',
        version: '0.0.0',
        scripts: {
          ng: 'ngrs',
          start: 'ngrs serve',
          build: 'ngrs build',
        },
        private: true,
        dependencies: {
          '@angular/cdk': '^21.2.0',
          '@angular/common': '^21.2.0',
          '@angular/compiler': '^21.2.0',
          '@angular/core': '^21.2.0',
          '@angular/forms': '^21.2.0',
          '@angular/material': '^21.2.0',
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
  '/tsconfig.json': BASE_TSCONFIG,
  '/angular.json': BASE_ANGULAR_JSON,
  '/src/index.html': `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Angular Material + ngrs</title>
  <link rel="stylesheet" href="https://fonts.googleapis.com/icon?family=Material+Icons" />
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/@angular/material/prebuilt-themes/azure-blue.css" />
</head>
<body>
  <app-root>Loading Material UI...</app-root>
</body>
</html>
`,
  '/src/styles.scss': `:root {
  --app-bg: #0c0f17;
  --app-surface: #151a28;
  --app-text: #e2e8f0;
}
:root[data-theme='light'] {
  --app-bg: #f1f5f9;
  --app-surface: #ffffff;
  --app-text: #0f172a;
}
body {
  margin: 0;
  font-family: Roboto, system-ui, sans-serif;
  background: var(--app-bg);
  color: var(--app-text);
}
.mat-grid {
  max-width: 820px;
  margin: 20px auto;
  padding: 0 16px;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
  gap: 16px;
}
`,
  '/src/main.ts': DEFAULT_ANGULAR_SANDBOX_FILES['/src/main.ts'],
  '/src/app/app.component.ts': `import { Component, computed, signal } from '@angular/core';
import { MatToolbarModule } from '@angular/material/toolbar';
import { MatCardModule } from '@angular/material/card';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressBarModule } from '@angular/material/progress-bar';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [
    MatToolbarModule,
    MatCardModule,
    MatButtonModule,
    MatIconModule,
    MatProgressBarModule,
  ],
  templateUrl: './app.component.html',
})
export class AppComponent {
  readonly deploys = signal(18);
  readonly cpuLoad = signal(34);
  readonly healthLabel = computed(() => (this.cpuLoad() < 75 ? 'Healthy' : 'Scaling'));

  triggerDeploy() {
    this.deploys.update((n) => n + 1);
    this.cpuLoad.update((c) => Math.min(95, c + 12));
  }

  rebalance() {
    this.cpuLoad.set(28);
  }
}
`,
  '/src/app/app.component.html': `<mat-toolbar color="primary" style="display:flex;justify-content:space-between">
  <span style="display:inline-flex;align-items:center;gap:8px">
    <mat-icon>bolt</mat-icon>
    ngrs Material Control Plane
  </span>
  <button mat-flat-button (click)="triggerDeploy()">
    <mat-icon>rocket_launch</mat-icon>
    Deploy ({{ deploys() }})
  </button>
</mat-toolbar>

<main class="mat-grid">
  <mat-card appearance="outlined">
    <mat-card-header>
      <mat-card-title>Cluster Telemetry</mat-card-title>
      <mat-card-subtitle>Status: {{ healthLabel() }}</mat-card-subtitle>
    </mat-card-header>
    <mat-card-content style="padding-top:12px">
      <p>CPU Utilization: <strong>{{ cpuLoad() }}%</strong></p>
      <mat-progress-bar mode="determinate" [value]="cpuLoad()"></mat-progress-bar>
    </mat-card-content>
    <mat-card-actions align="end">
      <button mat-button (click)="rebalance()">Rebalance</button>
    </mat-card-actions>
  </mat-card>

  <mat-card appearance="outlined">
    <mat-card-header>
      <mat-card-title>Pure-Rust Linker</mat-card-title>
      <mat-card-subtitle>Zero Babel · Zero JIT</mat-card-subtitle>
    </mat-card-header>
    <mat-card-content style="padding-top:12px">
      <p>
        Real <code>&#64;angular/material</code> &amp; <code>&#64;angular/cdk</code> tarballs unpacked and linked
        directly inside your browser.
      </p>
    </mat-card-content>
  </mat-card>
</main>
`,
};

export const SANDBOX_PRESETS: SandboxPreset[] = [
  {
    id: 'minimal',
    label: 'Starter: Minimal Signals',
    description: 'Clean Angular 21 standalone + zoneless Signals starter',
    files: DEFAULT_ANGULAR_SANDBOX_FILES,
  },
  {
    id: 'router',
    label: 'Starter: Router + Guard',
    description: 'Multi-route app with functional canActivate guard & AuthService',
    files: ROUTER_GUARD_PRESET_FILES,
  },
  {
    id: 'material',
    label: 'Starter: Angular Material',
    description: 'Angular Material & CDK dashboard linked in-browser via ngrs_wasm',
    files: MATERIAL_PRESET_FILES,
  },
  {
    id: 'enterprise',
    label: 'Benchmark: 40-File Cloud OS ↗',
    description: 'Load the 40-file Angular Material Enterprise Suite from R2 (vohkecby)',
    cloudId: 'vohkecby',
  },
];
