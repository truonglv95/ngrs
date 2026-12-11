import { Routes } from '@angular/router';
import { HomeComponent } from './pages/home.component';
import { DocsComponent } from './pages/docs.component';
import { PlaygroundComponent } from './pages/playground.component';
import { SandboxComponent } from './pages/sandbox.component';

export const routes: Routes = [
  { path: '', component: HomeComponent },
  { path: 'docs', redirectTo: 'docs/getting-started', pathMatch: 'full' },
  { path: 'docs/:slug', component: DocsComponent },
  { path: 'playground', component: PlaygroundComponent },
  { path: 'sandbox', component: SandboxComponent },
  { path: '**', redirectTo: '' },
];
