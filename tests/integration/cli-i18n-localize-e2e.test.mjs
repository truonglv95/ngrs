import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import {
  bootBrowserBundleInHappyDom,
  hasRealAngular,
  runBuild,
  runExtractI18n,
  withAngularWorkspace,
} from './_harness.mjs';

test('angular-cli/e2e [i18n/extract-ivy & extract-ivy-libraries]: extract-i18n emits XLIFF 1.2, XLIFF 2.0, JSON, and ARB translation catalogs', async (t) => {
  if (!hasRealAngular('@angular/localize')) {
    return t.skip('benchmarks/node_modules/@angular/localize not installed');
  }

  await withAngularWorkspace(
    {
      'src/app/shared-banner.ts': `
        export const LIB_MSG = $localize\`:@@libSharedId:Shared library message\`;
      `,
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        import { LIB_MSG } from './shared-banner';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: \`
            <h1 i18n="Site header|Main welcome@@welcomeHeader">Welcome to Angular!</h1>
            <img src="/logo.png" i18n-alt="@@logoAlt" alt="Company Logo" />
            <p>{{ libMsg }}</p>
          \`,
        })
        export class AppComponent {
          libMsg = LIB_MSG;
        }
      `,
      'src/main.ts': `
        import '@angular/localize/init';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent);
      `,
    },
    async (ws) => {
      for (const [format, outFile, expectedPattern] of [
        ['xlf', 'messages.xlf', /<trans-unit id="welcomeHeader"/],
        ['xlf2', 'messages.xlf2', /<unit id="welcomeHeader"/],
        ['json', 'messages.json', /"welcomeHeader":\s*"Welcome to Angular!"/],
        ['arb', 'messages.arb', /"libSharedId":\s*"Shared library message"/],
      ]) {
        const { result } = await runExtractI18n(ws, {
          format,
          outputPath: 'extracted',
          outFile,
        });
        assert.equal(result?.success, true, `extract-i18n failed for format=${format}`);
        const content = await ws.readText(`extracted/${outFile}`);
        assert.match(content, expectedPattern);
        assert.match(content, /logoAlt/);
      }
    },
  );
});

test('angular-cli/e2e [i18n/ivy-localize-basehref, basehref-absolute, sub-path, sourcelocale, merging, missingTranslation]: custom subPath, absolute baseHref, multi-file merging & error on missing translation', async (t) => {
  if (!hasRealAngular('@angular/localize')) {
    return t.skip('benchmarks/node_modules/@angular/localize not installed');
  }

  await withAngularWorkspace(
    {
      'src/locales/fr-part1.xlf': `<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en-GB" datatype="plaintext" original="ng2.template">
    <body>
      <trans-unit id="heroTitle" datatype="html">
        <source>Hello</source>
        <target>Salut</target>
      </trans-unit>
    </body>
  </file>
</xliff>`,
      'src/locales/fr-part2.json': {
        locale: 'fr',
        translations: {
          subTitle: 'Bienvenue {$USER}',
        },
      },
      'src/locales/de-incomplete.json': {
        locale: 'de',
        translations: {
          heroTitle: 'Hallo',
          // `subTitle` intentionally omitted to test `i18nMissingTranslation: 'error'`
        },
      },
      'src/app/app.component.ts': `
        import { Component } from '@angular/core';
        @Component({
          selector: 'app-root',
          standalone: true,
          template: \`
            <h1 i18n="@@heroTitle">Hello</h1>
            <p i18n="@@subTitle">Welcome {{ user }}</p>
          \`,
        })
        export class AppComponent {
          user = 'Marie';
        }
      `,
      'src/main.ts': `
        import '@angular/localize/init';
        import { provideZonelessChangeDetection } from '@angular/core';
        import { bootstrapApplication } from '@angular/platform-browser';
        import { AppComponent } from './app/app.component';
        bootstrapApplication(AppComponent, { providers: [provideZonelessChangeDetection()] });
      `,
    },
    {
      i18n: {
        sourceLocale: {
          code: 'en-GB',
          subPath: 'uk',
          baseHref: '/uk-store/',
        },
        locales: {
          fr: {
            translation: ['src/locales/fr-part1.xlf', 'src/locales/fr-part2.json'],
            subPath: 'france',
            baseHref: 'https://cdn.example.fr/app/',
          },
          de: {
            translation: 'src/locales/de-incomplete.json',
          },
        },
      },
    },
    async (ws) => {
      // 1. Localize `en-GB` (`subPath: "uk"`) + `fr` (`subPath: "france"`, absolute `baseHref`, merged XLIFF + JSON)
      const ok = await runBuild(ws, {
        localize: ['en-GB', 'fr'],
      });
      assert.equal(ok.result?.success, true, `Localize build failed: ${JSON.stringify(ok.logs)}`);

      const ukHtml = await fs.readFile(path.join(ok.browserDir, 'uk/index.html'), 'utf8');
      assert.match(ukHtml, /lang="en-GB"/);
      assert.match(ukHtml, /<base href="\/uk-store\/">/);

      const frHtml = await fs.readFile(path.join(ok.browserDir, 'france/index.html'), 'utf8');
      assert.match(frHtml, /lang="fr"/);
      assert.match(frHtml, /<base href="https:\/\/cdn\.example\.fr\/app\/">/);

      const frDom = bootBrowserBundleInHappyDom(path.join(ok.browserDir, 'france'));
      assert.deepEqual(frDom.errors, []);
      assert.match(frDom.text, /Salut/);
      assert.match(frDom.text, /Bienvenue Marie/);

      // 2. `i18nMissingTranslation: 'error'` on `de` (missing `subTitle`) MUST fail the build
      const errRes = await runBuild(ws, {
        localize: ['de'],
        i18nMissingTranslation: 'error',
      });
      assert.equal(errRes.result?.success, false, 'Expected build failure when i18nMissingTranslation="error"');
      assert.ok(
        errRes.logs.errors.some((e) => e.includes('missing translations') || e.includes('subTitle')),
        `Expected missing translation error log, got: ${JSON.stringify(errRes.logs.errors)}`,
      );
    },
  );
});
