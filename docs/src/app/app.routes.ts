import { Routes } from '@angular/router';

export const routes: Routes = [
  {
    path: '',
    loadComponent: () =>
      import('./pages/home.component').then((m) => m.HomeComponent),
  },
  { path: 'docs', redirectTo: 'docs/getting-started', pathMatch: 'full' },
  {
    path: 'docs/:slug',
    loadComponent: () =>
      import('./pages/docs.component').then((m) => m.DocsComponent),
  },
  { path: 'playground', redirectTo: 'sandbox', pathMatch: 'full' },
  {
    path: 'sandbox',
    loadComponent: () =>
      import('./pages/sandbox.component').then((m) => m.SandboxComponent),
  },
  {
    path: '**',
    loadComponent: () =>
      import('./pages/not-found.component').then((m) => m.NotFoundComponent),
  },
];
