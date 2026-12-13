import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [build/styles/scss, sass, include-paths, scss-partial-resolution]: compiles global & component SCSS, indented .sass, _partials & includePaths', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  await withAngularWorkspace(
    {
      'src/theme-tokens/_palette.scss': '$brand-primary: #1a73e8;\n$brand-radius: 10px;',
      'src/styles.scss': `
        @use 'palette' as p;
        .global-shell {
          color: p.$brand-primary;
          border-radius: p.$brand-radius;
        }
      `,
      'src/extra.sass': `.indented-banner\n  font-weight: 700\n  letter-spacing: 2px\n`,
      'src/app/_local-mixins.scss': '@mixin pill { padding: 4px 12px; background: #eef; }',
      'src/app/app.component.scss': `
        @use 'palette' as p;
        @use './local-mixins' as m;
        :host {
          @include m.pill;
          border: 2px solid p.$brand-primary;
        }
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          styleUrl: './app.component.scss',
          template: '<div class="global-shell indented-banner">Sass Pipeline Ready</div>',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    {
      buildOptions: {
        styles: ['src/styles.scss', 'src/extra.sass'],
        stylePreprocessorOptions: {
          includePaths: ['src/theme-tokens'],
        },
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);

      const globalCss = await fs.readFile(path.join(browserDir, 'styles.css'), 'utf8');
      assert.match(globalCss, /#1a73e8/i);
      assert.match(globalCss, /letter-spacing:\s*2px/);

      const mainJs = await fs.readFile(path.join(browserDir, 'main.js'), 'utf8');
      assert.match(mainJs, /padding:\s*4px 12px/);

      const dom = bootBrowserBundleInHappyDom(browserDir);
      assert.deepEqual(dom.errors, []);
      assert.match(dom.text, /Sass Pipeline Ready/);
    },
  );
});

test('angular-cli/e2e [build/styles/sass-pkg-importer & material]: resolves @use "pkg:@angular/material" and node_modules prebuilt CSS', async (t) => {
  if (!hasRealAngular('@angular/material')) {
    return t.skip('benchmarks/node_modules/@angular/material not installed');
  }

  await withAngularWorkspace(
    {
      'src/styles.scss': `
        @use 'pkg:@angular/material' as mat;
        html {
          color-scheme: light;
        }
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: '<p>Material Pkg Importer</p>',
        })
        export class AppComponent {}
      `,
      'src/main.ts': `
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    {
      buildOptions: {
        styles: [
          '@angular/material/prebuilt-themes/azure-blue.css',
          'src/styles.scss',
        ],
      },
    },
    async (ws) => {
      const { result, browserDir } = await runBuild(ws);
      assert.equal(result?.success, true);
      const css = await fs.readFile(path.join(browserDir, 'styles.css'), 'utf8');
      assert.match(css, /color-scheme:\s*light/);
      assert.match(css, /--mat-sys-/);
    },
  );
});

test('angular-cli/e2e [build/css-urls & styles/symlinked-global]: fingerprints & rebases relative url(...) media assets and compiles symlinked global CSS', async (t) => {
  if (!hasRealAngular()) return t.skip('benchmarks/node_modules/@angular/* not installed');

  const extDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-ext-style-'));
  try {
    const extCss = path.join(extDir, 'shared.css');
    await fs.writeFile(extCss, '.from-symlink { border-bottom: 1px dashed #900; }\n', 'utf8');

    await withAngularWorkspace(
      {
        'src/assets/icons/badge.svg':
          '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>',
        'src/styles.css': `
          .hero-badge {
            background-image: url('./assets/icons/badge.svg');
          }
        `,
        'src/app/app.component.ts': `
          import { Component } from '@angular/core';
          @Component({
            selector: 'app-root',
            standalone: true,
            template: '<div class="hero-badge from-symlink">CSS URLs</div>',
          })
          export class AppComponent {}
        `,
        'src/main.ts': `
          import { provideZonelessChangeDetection } from '@angular/core';
          import { bootstrapApplication } from '@angular/platform-browser';
          import { AppComponent } from './app/app.component';
          bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
        `,
      },
      {
        buildOptions: {
          styles: ['src/styles.css', 'src/symlinked.css'],
          outputHashing: 'all',
        },
      },
      async (ws) => {
        await fs.symlink(extCss, ws.resolve('src/symlinked.css'));
        const { result, browserDir } = await runBuild(ws);
        assert.equal(result?.success, true);

        const files = await ws.listFiles('dist/app/browser');
        const mediaSvg = files.find((f) => /^media\/badge-[A-Za-z0-9_-]+\.svg$/i.test(f));
        assert.ok(mediaSvg, `Expected fingerprinted media SVG in ${JSON.stringify(files)}`);

        const styleFile = files.find((f) => /^styles-[A-Za-z0-9_-]+\.css$/i.test(f));
        const cssText = await fs.readFile(path.join(browserDir, styleFile), 'utf8');
        assert.ok(cssText.includes('badge-'), `Expected rewritten url() in ${cssText}`);
        assert.match(cssText, /\.from-symlink/);
      },
    );
  } finally {
    await fs.rm(extDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }).catch(() => {});
  }
});
