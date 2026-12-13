export interface DockrsTree {
  [name: string]: { file: { contents: string } } | { directory: DockrsTree };
}

export interface SandboxTermEntry {
  level: 'cmd' | 'ok' | 'info' | 'log' | 'warn' | 'error';
  text: string;
}

export const DEFAULT_ANGULAR_SANDBOX_FILES: Record<string, string> = {
  '/package.json':
    JSON.stringify(
      {
        name: 'ngrs-angular-container',
        version: '0.0.0',
        scripts: {
          ng: 'ngrs',
          start: 'ngrs serve',
          build: 'ngrs build',
          test: 'ngrs test',
        },
        private: true,
        dependencies: {
          '@angular/common': '^21.2.0',
          '@angular/compiler': '^21.2.0',
          '@angular/core': '^21.2.0',
          '@angular/forms': '^21.2.0',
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
  '/tsconfig.json':
    JSON.stringify(
      {
        compileOnSave: false,
        compilerOptions: {
          outDir: './dist/out-tsc',
          strict: true,
          noImplicitOverride: true,
          noPropertyAccessFromIndexSignature: true,
          noImplicitReturns: true,
          noFallthroughCasesInSwitch: true,
          skipLibCheck: true,
          isolatedModules: true,
          experimentalDecorators: true,
          importHelpers: true,
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
        },
        angularCompilerOptions: {
          enableI18nLegacyMessageIdFormat: false,
          strictInjectionParameters: true,
          strictInputAccessModifiers: true,
          strictTemplates: true,
        },
      },
      null,
      2,
    ) + '\n',
  '/angular.json':
    JSON.stringify(
      {
        $schema: './node_modules/@angular/cli/lib/config/schema.json',
        version: 1,
        newProjectRoot: 'projects',
        projects: {
          app: {
            projectType: 'application',
            root: '',
            sourceRoot: 'src',
            prefix: 'app',
            architect: {
              build: {
                builder: '@ngrs/build:application',
                options: {
                  outputPath: 'dist/app',
                  index: 'src/index.html',
                  browser: 'src/main.ts',
                  tsConfig: 'tsconfig.json',
                  inlineStyleLanguage: 'scss',
                  assets: [{ glob: '**/*', input: 'public' }],
                  styles: ['src/styles.scss'],
                },
              },
              serve: {
                builder: '@ngrs/build:dev-server',
                defaultConfiguration: 'development',
                options: {
                  buildTarget: 'app:build',
                },
              },
            },
          },
        },
      },
      null,
      2,
    ) + '\n',
  '/src/index.html': `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Angular 21 in Dockrs + ngrs</title>
</head>
<body>
  <app-root>Bootstrapping Angular 21...</app-root>
</body>
</html>
`,
  '/src/styles.scss': `$accent: #ff7a18;
:root {
  --app-bg: #0c0e14;
  --app-card: #141824;
  --app-border: #262c3d;
  --app-text: #e2e8f0;
}
:root[data-theme='light'] {
  --app-bg: #f8fafc;
  --app-card: #ffffff;
  --app-border: #cbd5e1;
  --app-text: #0f172a;
}
body {
  margin: 0;
  font-family: system-ui, -apple-system, sans-serif;
  background: var(--app-bg);
  color: var(--app-text);
  padding: 24px;
}
.card {
  max-width: 560px;
  margin: 0 auto;
  padding: 22px;
  border-radius: 14px;
  border: 1px solid var(--app-border);
  background: var(--app-card);
}
h1 { margin: 0 0 8px; color: $accent; font-size: 1.35rem; }
`,
  '/src/main.ts': `import { provideZonelessChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { AppComponent } from './app/app.component';

bootstrapApplication(AppComponent, {
  providers: [provideZonelessChangeDetection()],
}).catch((err) => console.error(err));
`,
  '/src/app/app.component.ts': `import { Component, signal } from '@angular/core';

@Component({
  selector: 'app-root',
  standalone: true,
  templateUrl: './app.component.html',
})
export class AppComponent {
  readonly count = signal(1);

  inc() {
    this.count.update((n) => n + 1);
  }

  reset() {
    this.count.set(0);
  }
}
`,
  '/src/app/app.component.html': `<main class="card">
  <h1>Angular 21 + ngrs</h1>
  <p>Compiled by <code>ngrs_wasm</code> inside Dockrs Container.</p>
  <div style="display:flex;gap:10px;margin:14px 0">
    <button (click)="inc()" style="padding:8px 14px;border-radius:8px;border:none;background:#ff7a18;color:#111;font-weight:700;cursor:pointer">
      Count: {{ count() }}
    </button>
    <button (click)="reset()" style="padding:8px 14px;border-radius:8px;border:1px solid #334155;background:#1e293b;color:#e2e8f0;cursor:pointer">
      Reset
    </button>
  </div>
  @if (count() > 5) {
    <p style="color:#22c55e;font-weight:600">Great! Signals &amp; &#64;if control flow are live.</p>
  }
</main>
`,
  '/src/app/app.component.spec.ts': `import { TestBed } from '@angular/core/testing';
import { AppComponent } from './app.component';

describe('AppComponent', () => {
  it('renders initial count signal and increments on click', async () => {
    await TestBed.configureTestingModule({ imports: [AppComponent] }).compileComponents();
    const fixture = TestBed.createComponent(AppComponent);
    expect(fixture.componentInstance.count()).toBe(1);

    fixture.componentInstance.inc();
    fixture.detectChanges();
    expect(fixture.componentInstance.count()).toBe(2);
    expect(fixture.nativeElement.textContent).toContain('Count: 2');
  });

  it('resets count signal back to 0', async () => {
    await TestBed.configureTestingModule({ imports: [AppComponent] }).compileComponents();
    const fixture = TestBed.createComponent(AppComponent);
    fixture.componentInstance.inc();
    fixture.componentInstance.reset();
    expect(fixture.componentInstance.count()).toBe(0);
  });
});
`,
};

export const INTERNAL_STATIC_SERVER_JS = `const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
};

const distDir = path.join(process.cwd(), 'dist');

const server = http.createServer((req, res) => {
  const urlPath = (req.url || '/').split('?')[0];
  const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\\/+/, '');
  const target = path.join(distDir, rel);
  if (fs.existsSync(target) && fs.statSync(target).isFile()) {
    const ext = path.extname(target);
    res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
    res.end(fs.readFileSync(target));
    return;
  }

  const fallback = path.join(distDir, 'index.html');
  if (fs.existsSync(fallback)) {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    res.end(fs.readFileSync(fallback));
    return;
  }
  res.writeHead(404);
  res.end('Run "ngrs build" first');
});

server.listen(3000, () => {
  console.log('ngrs dev server listening on port 3000');
});
`;

export function toDockrsTree(flatFiles: Record<string, string>): DockrsTree {
  const root: DockrsTree = {};
  for (const [rawPath, contents] of Object.entries(flatFiles)) {
    const parts = rawPath.replace(/^\/+/, '').split('/').filter(Boolean);
    let cur = root;
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      if (i === parts.length - 1) {
        cur[part] = { file: { contents } };
      } else {
        if (!cur[part] || !('directory' in cur[part])) {
          cur[part] = { directory: {} };
        }
        cur = (cur[part] as { directory: DockrsTree }).directory;
      }
    }
  }
  return root;
}
