import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import zlib from 'node:zlib';
import { REPO_ROOT } from './_harness.mjs';

const WASM_JS_PATH = path.join(REPO_ROOT, 'docs', 'public', 'wasm', 'ngrs_wasm.js');
const WASM_BIN_PATH = path.join(REPO_ROOT, 'docs', 'public', 'wasm', 'ngrs_wasm_bg.wasm');

let wasmModPromise = null;
async function loadNgrsWasm() {
  if (!fs.existsSync(WASM_JS_PATH) || !fs.existsSync(WASM_BIN_PATH)) {
    return null;
  }
  if (!wasmModPromise) {
    wasmModPromise = (async () => {
      const mod = await import(pathToFileURL(WASM_JS_PATH).href);
      const wasmBytes = fs.readFileSync(WASM_BIN_PATH);
      mod.initSync({ module: wasmBytes });
      return mod;
    })();
  }
  return wasmModPromise;
}

/**
 * Builds a minimal POSIX USTAR `.tgz` archive in memory so `unpack_npm_tgz` can be tested offline.
 */
function buildMinimalTgz(entries) {
  const blocks = [];
  for (const [entryName, contentStr] of Object.entries(entries)) {
    const content = Buffer.from(contentStr, 'utf8');
    const header = Buffer.alloc(512, 0);
    header.write(entryName, 0, Math.min(100, Buffer.byteLength(entryName)), 'utf8');
    header.write('0000644\0', 100, 8, 'ascii');
    header.write('0000000\0', 108, 8, 'ascii');
    header.write('0000000\0', 116, 8, 'ascii');
    header.write(content.length.toString(8).padStart(11, '0') + '\0', 124, 12, 'ascii');
    header.write('14700000000\0', 136, 12, 'ascii');
    header.fill(0x20, 148, 156); // checksum placeholder spaces
    header[156] = '0'.charCodeAt(0); // regular file
    header.write('ustar\0', 257, 6, 'ascii');
    header.write('00', 263, 2, 'ascii');

    let sum = 0;
    for (let i = 0; i < 512; i++) sum += header[i];
    header.write(sum.toString(8).padStart(6, '0') + '\0 ', 148, 8, 'ascii');

    blocks.push(header);
    blocks.push(content);
    const rem = content.length % 512;
    if (rem !== 0) {
      blocks.push(Buffer.alloc(512 - rem, 0));
    }
  }
  // Two 512-byte zero EOF blocks
  blocks.push(Buffer.alloc(1024, 0));
  return zlib.gzipSync(Buffer.concat(blocks));
}

test('ngrs_wasm E2E: compile_playground compiles Standalone component + external HTML + SCSS & reports template diagnostics', async (t) => {
  const wasm = await loadNgrsWasm();
  if (!wasm) return t.skip('docs/public/wasm/ngrs_wasm_bg.wasm not built');

  const okRaw = wasm.compile_playground(
    JSON.stringify({
      ts: `
        import { Component, signal } from '@angular/core';
        @Component({
          selector: 'app-counter',
          standalone: true,
          templateUrl: './app.component.html',
          styleUrl: './app.component.scss',
        })
        export class CounterComponent {
          count = signal(42);
        }
      `,
      html: `<button class="btn" (click)="count.set(count() + 1)">Count: {{ count() }}</button>`,
      scss: `$accent: #dd0031; .btn { color: $accent; &:hover { opacity: 0.8; } }`,
    }),
  );
  const ok = JSON.parse(okRaw);
  assert.equal(ok.diagnostics.length, 0);
  assert.match(ok.js, /ɵcmp\s*=\s*.*ɵɵdefineComponent/);
  assert.match(ok.css, /#dd0031/);
});

test('ngrs_wasm E2E: compile_workspace compiles multi-file app, emits HMR metadata, and surfaces template/SCSS diagnostic locations', async (t) => {
  const wasm = await loadNgrsWasm();
  if (!wasm) return t.skip('docs/public/wasm/ngrs_wasm_bg.wasm not built');

  const res = JSON.parse(
    wasm.compile_workspace(
      JSON.stringify({
        hmr: true,
        files: {
          'src/app/badge.component.ts': `
            import { Component, input } from '@angular/core';
            @Component({
              selector: 'app-badge',
              standalone: true,
              template: '<span class="badge">{{ label() }}</span>',
            })
            export class BadgeComponent {
              label = input('FAST');
            }
          `,
          'src/app/app.component.scss': `$brand: #112233;\n:host { color: $undefined_var; }`,
          'src/app/app.component.ts': `
            import { Component } from '@angular/core';
            import { BadgeComponent } from './badge.component';
            @Component({
              selector: 'app-root',
              standalone: true,
              imports: [BadgeComponent],
              styleUrl: './app.component.scss',
              template: '<app-badge [label]="\\'RUST\\'" />@if (true) { <div>unclosed',
            })
            export class AppComponent {}
          `,
        },
      }),
    ),
  );

  assert.ok(res.emittedFiles, 'Expected emittedFiles map');
  const moduleKeys = Object.keys(res.emittedFiles);
  assert.ok(moduleKeys.some((k) => k.endsWith('badge.component.js')));
  assert.ok(
    Object.keys(res.hmrUpdates || {}).some((k) => k.includes('BadgeComponent')),
    'Expected HMR update module for BadgeComponent when hmr: true',
  );
  assert.ok(
    res.diagnostics.some((d) => d.code === 9901 && d.file === '/src/app/app.component.scss'),
    `Expected SCSS diagnostic 9901 with file location, got: ${JSON.stringify(res.diagnostics)}`,
  );
  assert.ok(
    res.diagnostics.some((d) => d.file === '/src/app/app.component.ts' && typeof d.line === 'number'),
    `Expected template parse diagnostic on app.component.ts with line number, got: ${JSON.stringify(res.diagnostics)}`,
  );
});

test('ngrs_wasm E2E: link_angular_js links Partial-Ivy ɵɵngDeclareComponent, Injectable & NgModule into Full-AOT ɵɵdefine*', async (t) => {
  const wasm = await loadNgrsWasm();
  if (!wasm) return t.skip('docs/public/wasm/ngrs_wasm_bg.wasm not built');

  const partialEsm = `
import * as i0 from '@angular/core';

export class MediaMatcher {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.2.0", ngImport: i0, type: MediaMatcher, deps: [], target: i0.ɵɵFactoryTarget.Injectable });
  static ɵprov = i0.ɵɵngDeclareInjectable({ minVersion: "12.0.0", version: "21.2.0", ngImport: i0, type: MediaMatcher, providedIn: 'root' });
}

export class LayoutModule {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.2.0", ngImport: i0, type: LayoutModule, deps: [], target: i0.ɵɵFactoryTarget.NgModule });
  static ɵmod = i0.ɵɵngDeclareNgModule({ minVersion: "14.0.0", version: "21.2.0", ngImport: i0, type: LayoutModule });
  static ɵinj = i0.ɵɵngDeclareInjector({ minVersion: "12.0.0", version: "21.2.0", ngImport: i0, type: LayoutModule });
}
`;

  const linkRes = JSON.parse(
    wasm.link_angular_js('/node_modules/@angular/cdk/fesm2022/layout.mjs', partialEsm),
  );
  assert.equal(linkRes.linked, true);
  assert.equal(linkRes.error, null);
  assert.ok(!linkRes.code.includes('ɵɵngDeclareInjectable'), 'Expected ɵɵngDeclareInjectable to be linked');
  assert.ok(!linkRes.code.includes('ɵɵngDeclareNgModule'), 'Expected ɵɵngDeclareNgModule to be linked');
  assert.match(linkRes.code, /ɵɵdefineInjectable/);
  assert.match(linkRes.code, /ɵɵdefineNgModule/);
});

test('ngrs_wasm E2E: format_angular_html, resolve_angular_template_target & get_angular_template_completions', async (t) => {
  const wasm = await loadNgrsWasm();
  if (!wasm) return t.skip('docs/public/wasm/ngrs_wasm_bg.wasm not built');

  const formatted = wasm.format_angular_html(
    `<div>@if (ready()) {<span>Hello {{title()}}</span>}</div>`,
  );
  assert.match(formatted, /@if\s*\(ready\(\)\)/);
  // Idempotency check
  assert.equal(wasm.format_angular_html(formatted), formatted);

  const files = {
    '/src/app/hero-card.component.ts': `
      import { Component, input } from '@angular/core';
      @Component({
        selector: 'app-hero-card',
        standalone: true,
        template: '<h2>{{ name() }}</h2>',
      })
      export class HeroCardComponent {
        name = input('Ada');
      }
    `,
    '/src/app/app.component.ts': `
      import { Component, signal } from '@angular/core';
      import { HeroCardComponent } from './hero-card.component';
      @Component({
        selector: 'app-root',
        standalone: true,
        imports: [HeroCardComponent],
        templateUrl: './app.component.html',
      })
      export class AppComponent {
        heroName = signal('Grace');
        resetHero() {}
      }
    `,
    '/src/app/app.component.html': `<app-hero-card [name]="heroName()"></app-hero-card>\n`,
  };
  const filesJson = JSON.stringify(files);

  const completions = JSON.parse(
    wasm.get_angular_template_completions(filesJson, '/src/app/app.component.html'),
  );
  const memberNames = (completions.members || []).map((m) => m.name);
  const selectorNames = (completions.selectors || []).map((s) => s.selector);
  assert.ok(memberNames.includes('heroName'), `Expected heroName in members: ${JSON.stringify(memberNames)}`);
  assert.ok(memberNames.includes('resetHero'), `Expected resetHero method in members`);
  assert.ok(selectorNames.includes('app-hero-card'), `Expected app-hero-card in selectors: ${JSON.stringify(selectorNames)}`);

  const targetSelector = JSON.parse(
    wasm.resolve_angular_template_target(filesJson, '/src/app/app.component.html', 1, 5),
  );
  assert.ok(
    targetSelector && String(targetSelector.path || '').includes('hero-card.component.ts'),
    `Expected go-to-definition on <app-hero-card> to resolve to hero-card.component.ts, got: ${JSON.stringify(targetSelector)}`,
  );
});

test('ngrs_wasm E2E: resolve_global_styles, unpack_npm_tgz, exec_shell & get_builtin_angular_dts', async (t) => {
  const wasm = await loadNgrsWasm();
  if (!wasm) return t.skip('docs/public/wasm/ngrs_wasm_bg.wasm not built');

  // 1. Builtin .d.ts map
  const dtsMap = JSON.parse(wasm.get_builtin_angular_dts());
  assert.ok(
    Object.keys(dtsMap).some((k) => k.includes('@angular/core')),
    'Expected @angular/core .d.ts in builtin bundle',
  );

  // 2. Global style resolution across angular.json + /node_modules
  const mergedCss = wasm.resolve_global_styles(
    JSON.stringify({
      '/angular.json': JSON.stringify({
        projects: {
          app: {
            architect: {
              build: {
                options: {
                  styles: [
                    '@angular/material/prebuilt-themes/azure-blue.css',
                    'src/styles.css',
                  ],
                },
              },
            },
          },
        },
      }),
      '/src/styles.css': '.local-shell { display: grid; }',
    }),
    JSON.stringify({
      '/node_modules/@angular/material/prebuilt-themes/azure-blue.css':
        ':root { --mat-sys-primary: #005cbb; }',
    }),
    JSON.stringify({}),
  );
  assert.match(mergedCss, /--mat-sys-primary:\s*#005cbb/);
  assert.match(mergedCss, /\.local-shell/);

  // 3. unpack_npm_tgz
  const tgzBytes = buildMinimalTgz({
    'package/package.json': JSON.stringify({ name: '@demo/pkg', version: '1.0.0', module: 'fesm2022/demo.mjs' }),
    'package/fesm2022/demo.mjs': 'export const DEMO = 123;\n',
    'package/index.d.ts': 'export declare const DEMO: number;\n',
  });
  const unpacked = JSON.parse(wasm.unpack_npm_tgz('@demo/pkg', new Uint8Array(tgzBytes)));
  const unpackedFiles = unpacked.files || unpacked;
  assert.ok(
    Object.keys(unpackedFiles).some((k) => k.endsWith('/@demo/pkg/package.json')),
    `Expected unpacked package.json in ${JSON.stringify(Object.keys(unpackedFiles))}`,
  );

  // 4. exec_shell VFS operations
  const shellRes = JSON.parse(
    wasm.exec_shell(
      JSON.stringify({ '/src/main.ts': 'console.log(1);\n' }),
      JSON.stringify(['/src']),
      '/',
      'mkdir /src/features && touch /src/features/home.ts && ls /src',
    ),
  );
  assert.equal(shellRes.exitCode ?? 0, 0);
  assert.ok(
    (shellRes.folders || []).includes('/src/features') ||
      Object.keys(shellRes.files || {}).includes('/src/features/home.ts'),
    `Expected shell VFS mutation in ${JSON.stringify(shellRes)}`,
  );

  // 5. assemble_sandbox_preview_html
  const previewHtml = wasm.assemble_sandbox_preview_html(
    JSON.stringify({
      mode: 'live',
      userHtml: '<!doctype html><html><head></head><body><app-root></app-root></body></html>',
      cssText: 'body { margin: 0; }',
      theme: 'dark',
      vendorModules: { '@angular/core': 'export const VERSION = "21";' },
      entrySrc: './src/main.js',
    }),
  );
  assert.match(previewHtml, /im\.type = 'importmap'/);
  assert.match(previewHtml, /globalThis\.__ngrsHot/);
  assert.match(previewHtml, /id="ngrs-global-style"/);
  assert.match(previewHtml, /body \{ margin: 0; \}/);
});
