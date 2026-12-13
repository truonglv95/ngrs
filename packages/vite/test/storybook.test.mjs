import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { build as viteBuild } from 'vite';
import { storybookAngular, withNgrsStorybook } from '@ngrs/vite/storybook';

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PKG_DIR = path.resolve(__dirname, '..');

test('@ngrs/vite/storybook: withNgrsStorybook configures angular() plugins, fesm2022 mainFields & optimizeDeps exclusions', () => {
  const existingPlugin = { name: 'storybook-custom' };
  const merged = withNgrsStorybook(
    {
      plugins: [existingPlugin],
      resolve: { alias: { '@demo': '/src/demo' } },
      optimizeDeps: { exclude: ['my-custom-dep'] },
    },
    { inlineStyleLanguage: 'scss' },
  );

  assert.ok(Array.isArray(merged.plugins));
  assert.ok(merged.plugins.length >= 2, 'should prepend @ngrs/vite angular() plugins');
  assert.equal(merged.plugins[merged.plugins.length - 1], existingPlugin);
  assert.equal(merged.resolve.alias['@demo'], '/src/demo');
  assert.ok(merged.resolve.mainFields.includes('fesm2022'));
  assert.ok(merged.optimizeDeps.exclude.includes('@ngrs/compiler'));
  assert.ok(merged.optimizeDeps.exclude.includes('@ngrs/module-federation'));
  assert.ok(merged.optimizeDeps.exclude.includes('my-custom-dep'));
});

test('@ngrs/vite/storybook builds a real Vite 8 Angular Story with .storybook/tsconfig.json auto-discovery, Signal inputs, SCSS includePaths & Partial-Ivy linking', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-storybook-e2e-'));
  try {
    await fs.mkdir(path.join(tmpDir, '.storybook'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src/styles'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'src/stories'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(tmpDir, 'node_modules/@acme/story-badge/fesm2022'), {
      recursive: true,
    });

    await fs.writeFile(
      path.join(tmpDir, 'package.json'),
      JSON.stringify({ name: 'storybook-e2e', private: true }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({
        name: '@angular/core',
        version: '21.0.0',
        type: 'module',
        main: './index.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.d.ts'),
      [
        'export declare function Component(m: any): ClassDecorator;',
        'export declare function Directive(m: any): ClassDecorator;',
        'export declare function input<T = any>(v?: T): () => T;',
        'export declare namespace input { function required<T = any>(): () => T; }',
        'export declare function output<T = void>(): { emit(v: T): void };',
      ].join('\n'),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@angular/core/index.mjs'),
      [
        'export function Component() { return () => {}; }',
        'export function Directive() { return () => {}; }',
        'export const input = Object.assign((v) => () => v, { required: () => () => undefined });',
        'export function output() { return { emit() {} }; }',
        'export const ɵɵdefineComponent = (d) => d;',
        'export const ɵɵdefineDirective = (d) => d;',
        'export const ɵɵdefineFactory = (d) => d;',
        'export const ɵɵdomElementStart = () => {};',
        'export const ɵɵdomElementEnd = () => {};',
        'export const ɵɵelementStart = () => {};',
        'export const ɵɵelementEnd = () => {};',
        'export const ɵɵtext = () => {};',
        'export const ɵɵtextInterpolate1 = () => {};',
        'export const ɵɵadvance = () => {};',
        'export const ɵɵFactoryTarget = { Directive: 1 };',
        'export const ɵsetClassMetadata = () => {};',
        'export const ɵsetClassDebugInfo = () => {};',
      ].join('\n'),
      'utf8',
    );

    // Partial-Ivy library imported inside the Story component
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@acme/story-badge/package.json'),
      JSON.stringify({
        name: '@acme/story-badge',
        version: '1.0.0',
        type: 'module',
        fesm2022: './fesm2022/story-badge.mjs',
        types: './index.d.ts',
      }),
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@acme/story-badge/index.d.ts'),
      `import * as i0 from '@angular/core';
export declare class StoryBadgeDir {
  static ɵfac: i0.ɵɵFactoryDeclaration<StoryBadgeDir, never>;
  static ɵdir: i0.ɵɵDirectiveDeclaration<StoryBadgeDir, '[acmeStoryBadge]', never, {}, {}, never, never, true, never>;
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'node_modules/@acme/story-badge/fesm2022/story-badge.mjs'),
      `import * as i0 from '@angular/core';
export class StoryBadgeDir {
  static ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "21.0.0", ngImport: i0, type: StoryBadgeDir, deps: [], target: i0.ɵɵFactoryTarget.Directive });
  static ɵdir = i0.ɵɵngDeclareDirective({ minVersion: "14.0.0", version: "21.0.0", type: StoryBadgeDir, isStandalone: true, selector: "[acmeStoryBadge]", ngImport: i0 });
}
`,
      'utf8',
    );

    await fs.writeFile(path.join(tmpDir, 'src/styles/_theme.scss'), '$story-bg: #224488;\n', 'utf8');
    await fs.writeFile(
      path.join(tmpDir, '.storybook/tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
        },
        include: ['../src/**/*.ts'],
      }),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'src/stories/cta-button.component.ts'),
      `import { Component, input, output } from '@angular/core';
import { StoryBadgeDir } from '@acme/story-badge';

@Component({
  selector: 'sb-cta-button',
  standalone: true,
  imports: [StoryBadgeDir],
  styles: [\`@use 'theme'; :host { background: theme.$story-bg; }\`],
  template: \`<button acmeStoryBadge>{{ label() }}</button>\`
})
export class CtaButtonComponent {
  readonly label = input.required<string>();
  readonly clicked = output<void>();
}
`,
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'src/stories/cta-button.stories.ts'),
      `import { CtaButtonComponent } from './cta-button.component';

export default {
  title: 'DesignSystem/CtaButton',
  component: CtaButtonComponent,
};

export const Primary = {
  args: { label: 'Launch Rocket' },
};
`,
      'utf8',
    );

    // Verify `storybookAngular()` auto-discovers `.storybook/tsconfig.json` without explicit `tsconfig` option!
    const pluginsOnly = storybookAngular({ workspaceRoot: tmpDir });
    assert.ok(Array.isArray(pluginsOnly) && pluginsOnly.length >= 2);

    const finalViteCfg = withNgrsStorybook(
      {
        root: tmpDir,
        logLevel: 'silent',
        build: {
          outDir: path.join(tmpDir, 'storybook-static'),
          minify: false,
          rollupOptions: {
            input: path.join(tmpDir, 'src/stories/cta-button.stories.ts'),
            preserveEntrySignatures: 'exports-only',
            output: { entryFileNames: 'story-bundle.js' },
          },
        },
      },
      {
        workspaceRoot: tmpDir,
        inlineStyleLanguage: 'scss',
        stylePreprocessorOptions: { includePaths: [path.join(tmpDir, 'src/styles')] },
      },
    );

    await viteBuild(finalViteCfg);
    const bundleCode = await fs.readFile(
      path.join(tmpDir, 'storybook-static/story-bundle.js'),
      'utf8',
    );
    assert.match(bundleCode, /ɵɵdefineComponent/);
    assert.match(bundleCode, /ɵɵdefineDirective/);
    assert.equal(bundleCode.includes('ɵɵngDeclareDirective'), false);
    assert.match(bundleCode, /#224488/);
    assert.match(bundleCode, /Launch Rocket/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/vite CJS entrypoints (index.cjs & testing.cjs) load cleanly and CJS shallowComponent works synchronously on Node 22+', async () => {
  const cjsVite = require(path.join(PKG_DIR, 'src/index.cjs'));
  const cjsTesting = require(path.join(PKG_DIR, 'src/testing.cjs'));

  assert.equal(typeof cjsVite, 'function');
  assert.equal(typeof cjsVite.angular, 'function');
  const pluginPromises = cjsVite({ jit: false });
  assert.equal(pluginPromises.length, 2);
  const resolvedCompilerPlugin = await pluginPromises[0];
  assert.ok(resolvedCompilerPlugin?.name?.includes('ngrs'));

  assert.equal(typeof cjsTesting, 'function');
  assert.equal(typeof cjsTesting.angularTesting, 'function');
  assert.equal(typeof cjsTesting.shallowComponent, 'function');

    if (process.features?.require_module) {
    class ChildComp {
      static ɵcmp = { type: ChildComp, selectors: [['app-child']] };
    }
    class ParentComp {
      static ɵcmp = {
        type: ParentComp,
        standalone: true,
        selectors: [['app-parent']],
        dependencies: () => [ChildComp],
      };
    }
    cjsTesting.shallowComponent(ParentComp);
    assert.deepEqual(ParentComp.ɵcmp.dependencies(), []);
  }
});

test('NgrsProgram HMR component IDs (@ng/component?c=...) use project/workspace-relative paths across .storybook, Nx monorepos (with & without rootDir), and sibling file:// libraries — never OS user root paths', async () => {
  const { NgrsProgram } = require('@ngrs/compiler');
  const outerDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-hmr-relpath-'));
  try {
    const wsDir = path.join(outerDir, 'nx-workspace');
    const siblingLibDir = path.join(outerDir, 'design-system');
    await fs.mkdir(path.join(wsDir, 'apps/shell/src/app'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'apps/shell/.storybook'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'libs/shared-ui/src'), { recursive: true });
    await fs.mkdir(path.join(wsDir, 'node_modules/@angular/core'), { recursive: true });
    await fs.mkdir(path.join(siblingLibDir, 'src'), { recursive: true });

    await fs.writeFile(path.join(wsDir, 'nx.json'), JSON.stringify({ version: 3 }), 'utf8');
    await fs.writeFile(
      path.join(wsDir, 'package.json'),
      JSON.stringify({ name: 'nx-workspace', private: true }),
      'utf8',
    );
    await fs.writeFile(
      path.join(siblingLibDir, 'package.json'),
      JSON.stringify({ name: '@ext/design-system', version: '1.0.0' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', types: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/index.d.ts'),
      'export declare function Component(m: any): ClassDecorator;\n',
      'utf8',
    );

    // Modern Nx 19/20/21 tsconfig.base.json WITHOUT `"rootDir": "."`
    await fs.writeFile(
      path.join(wsDir, 'tsconfig.base.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ESNext',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          paths: {
            '@org/shared-ui': ['libs/shared-ui/src/index.ts'],
            '@ext/design-system': ['../design-system/src/index.ts'],
          },
        },
      }),
      'utf8',
    );

    const appFile = path.join(wsDir, 'apps/shell/src/app/app.component.ts');
    const libFile = path.join(wsDir, 'libs/shared-ui/src/index.ts');
    const extFile = path.join(siblingLibDir, 'src/index.ts');

    await fs.writeFile(
      extFile,
      `import { Component } from '@angular/core';
@Component({ selector: 'ds-pill', standalone: true, template: '<span>Pill</span>' })
export class DsPillComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      libFile,
      `import { Component } from '@angular/core';
@Component({ selector: 'org-card', standalone: true, template: '<div>Card</div>' })
export class OrgCardComponent {}
`,
      'utf8',
    );
    await fs.writeFile(
      appFile,
      `import { Component } from '@angular/core';
import { OrgCardComponent } from '@org/shared-ui';
import { DsPillComponent } from '@ext/design-system';
@Component({
  selector: 'app-root',
  standalone: true,
  imports: [OrgCardComponent, DsPillComponent],
  template: '<org-card /><ds-pill />',
})
export class AppComponent {}
`,
      'utf8',
    );

    // 1. Nx app tsconfig WITHOUT rootDir (auto-discovers nx.json workspaceRoot even when workspaceRoot option omitted!)
    const appTsconfig = path.join(wsDir, 'apps/shell/tsconfig.app.json');
    await fs.writeFile(
      appTsconfig,
      JSON.stringify({ extends: '../../tsconfig.base.json', include: ['src/**/*.ts'] }),
      'utf8',
    );

    const prog1 = NgrsProgram.open(appTsconfig, { hmr: true, skipTypecheck: true });
    for (const [absPath, expectedPrefix] of [
      [appFile, 'apps%2Fshell%2Fsrc%2Fapp%2Fapp.component.ts%40AppComponent'],
      [libFile, 'libs%2Fshared-ui%2Fsrc%2Findex.ts%40OrgCardComponent'],
      [extFile, 'design-system%2Fsrc%2Findex.ts%40DsPillComponent'],
    ]) {
      const ids = prog1.getHmrIdsForFile(absPath);
      assert.equal(ids.length, 1, `expected 1 HMR ID for ${absPath}, got ${JSON.stringify(ids)}`);
      assert.equal(ids[0].startsWith('%2F'), false, `HMR ID must NOT start from OS root: ${ids[0]}`);
      assert.equal(ids[0], expectedPrefix);
      const upd = prog1.getHmrUpdateModule(ids[0]);
      assert.ok(upd && upd.includes('export default function'), `HMR update module must resolve for ${ids[0]}`);
    }

    // 2. Storybook `.storybook/tsconfig.json` (`include: ['../src/**/*.ts']`) with workspaceRoot = apps/shell
    const sbTsconfig = path.join(wsDir, 'apps/shell/.storybook/tsconfig.json');
    await fs.writeFile(
      sbTsconfig,
      JSON.stringify({ extends: '../../../tsconfig.base.json', include: ['../src/**/*.ts'] }),
      'utf8',
    );
    const prog2 = NgrsProgram.open(sbTsconfig, {
      workspaceRoot: path.join(wsDir, 'apps/shell'),
      hmr: true,
      skipTypecheck: true,
    });
    assert.deepEqual(prog2.getHmrIdsForFile(appFile), ['src%2Fapp%2Fapp.component.ts%40AppComponent']);
    assert.deepEqual(prog2.getHmrIdsForFile(libFile), [
      'nx-workspace%2Flibs%2Fshared-ui%2Fsrc%2Findex.ts%40OrgCardComponent',
    ]);
    assert.match(prog1.getEmittedJs(libFile), /ɵɵdomElementStart/);

    // 3. Angular 20.0.x (< 20.1.0, before DOM-only instructions existed) emits ɵɵelementStart instead of ɵɵdomElementStart!
    await fs.writeFile(
      path.join(wsDir, 'node_modules/@angular/core/package.json'),
      JSON.stringify({ name: '@angular/core', version: '20.0.7', types: './index.d.ts' }),
      'utf8',
    );
    const progNg200 = NgrsProgram.open(appTsconfig, { hmr: true, skipTypecheck: true });
    const ng200LibJs = progNg200.getEmittedJs(libFile);
    assert.match(ng200LibJs, /ɵɵelementStart/);
    assert.equal(ng200LibJs.includes('ɵɵdomElementStart'), false);
  } finally {
    await fs.rm(outerDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
