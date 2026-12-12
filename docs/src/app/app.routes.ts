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
  {
    path: 'playground',
    loadComponent: () =>
      import('./pages/playground.component').then((m) => m.PlaygroundComponent),
  },
  {
    path: 'sandbox',
    loadComponent: () =>
      import('./pages/sandbox.component').then((m) => m.SandboxComponent),
  },
  { path: '**', redirectTo: '' },
];
