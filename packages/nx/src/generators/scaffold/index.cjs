'use strict';

const path = require('node:path');
const { applyEdits, modify, parse } = require('jsonc-parser');

function toKebabCase(str) {
  return String(str || '')
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .replace(/[^a-zA-Z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .toLowerCase();
}

function toPascalCase(str) {
  return toKebabCase(str)
    .split('-')
    .filter(Boolean)
    .map((s) => s.charAt(0).toUpperCase() + s.slice(1))
    .join('');
}

function readTreeText(tree, relPath) {
  if (!tree.exists(relPath)) return null;
  const buf = tree.read(relPath);
  return buf ? buf.toString('utf8') : null;
}

function computeUpPath(projectRoot) {
  const depth = projectRoot
    .replace(/^\/+|\/+$/g, '')
    .split('/')
    .filter(Boolean).length;
  return depth > 0 ? Array(depth).fill('..').join('/') : '.';
}

function detectWorkspaceScope(tree) {
  const pkgRaw = readTreeText(tree, 'package.json');
  if (pkgRaw) {
    try {
      const pkg = JSON.parse(pkgRaw);
      if (typeof pkg.name === 'string' && pkg.name.startsWith('@') && pkg.name.includes('/')) {
        return pkg.name.split('/')[0];
      }
    } catch {}
  }
  return '@org';
}

function resolveBaseTsconfigRel(tree) {
  return tree.exists('tsconfig.base.json') ? 'tsconfig.base.json' : 'tsconfig.json';
}

function wrapDualModeGenerator(executeFn) {
  return function generator(firstArg, secondArg) {
    if (firstArg && typeof firstArg === 'object' && typeof firstArg.exists === 'function') {
      const tree = firstArg;
      const options = secondArg || {};
      executeFn(tree, options);
      return async () => {};
    }
    const options = firstArg || {};
    return (tree) => {
      executeFn(tree, options);
      return tree;
    };
  };
}

function executeApplicationOnTree(tree, options = {}) {
  if (!options.name) {
    throw new Error('[@ngrs/nx:application] Missing required "name" option.');
  }
  const projectName = toKebabCase(options.name);
  const pascal = toPascalCase(projectName);
  const style = options.style || 'css';
  const prefix = options.prefix || 'app';
  const port = Number(options.port || 4200);
  const projectRoot = (options.directory ? options.directory : `apps/${projectName}`).replace(
    /^\/+|\/+$/g,
    '',
  );
  const up = computeUpPath(projectRoot);
  const baseTs = resolveBaseTsconfigRel(tree);

  const projectJson = {
    name: projectName,
    $schema: `${up}/node_modules/nx/schemas/project-schema.json`,
    projectType: 'application',
    prefix,
    sourceRoot: `${projectRoot}/src`,
    tags: options.tags
      ? String(options.tags)
          .split(',')
          .map((t) => t.trim())
          .filter(Boolean)
      : ['type:app', 'framework:angular'],
    targets: {
      build: {
        executor: '@ngrs/nx:application',
        outputs: ['{options.outputPath}'],
        options: {
          ...(options.bun ? { bundler: 'bun' } : {}),
          outputPath: `dist/${projectRoot}`,
          index: `${projectRoot}/src/index.html`,
          browser: `${projectRoot}/src/main.ts`,
          polyfills: ['zone.js'],
          tsConfig: `${projectRoot}/tsconfig.app.json`,
          inlineStyleLanguage: style,
          assets: [{ glob: '**/*', input: `${projectRoot}/public` }],
          styles: [`${projectRoot}/src/styles.${style}`],
          ...(options.ssr
            ? {
                server: `${projectRoot}/src/server.ts`,
                ssr: { entry: `${projectRoot}/src/server.ts` },
                outputMode: 'server',
              }
            : {}),
        },
        configurations: {
          production: {
            outputHashing: 'all',
          },
          development: {
            optimization: false,
            extractLicenses: false,
            sourceMap: true,
          },
        },
        defaultConfiguration: 'production',
      },
      serve: {
        executor: '@ngrs/nx:dev-server',
        options: {
          port,
        },
        configurations: {
          production: { buildTarget: `${projectName}:build:production` },
          development: { buildTarget: `${projectName}:build:development` },
        },
        defaultConfiguration: 'development',
      },
      test: {
        executor: '@ngrs/nx:unit-test',
        options: {
          ...(options.bun ? { runner: 'bun' } : {}),
          tsConfig: `${projectRoot}/tsconfig.spec.json`,
        },
      },
      lint: {
        executor: '@ngrs/lint:lint',
        options: {
          tsConfig: `${projectRoot}/tsconfig.app.json`,
        },
      },
    },
  };

  tree.write(`${projectRoot}/project.json`, JSON.stringify(projectJson, null, 2) + '\n');
  tree.write(
    `${projectRoot}/tsconfig.json`,
    JSON.stringify(
      {
        extends: `${up}/${baseTs}`,
        compilerOptions: {
          target: 'ES2022',
          module: 'preserve',
          moduleResolution: 'bundler',
          strict: true,
        },
        angularCompilerOptions: {
          strictInjectionParameters: true,
          strictInputAccessModifiers: true,
          strictTemplates: true,
        },
      },
      null,
      2,
    ) + '\n',
  );
  tree.write(
    `${projectRoot}/tsconfig.app.json`,
    JSON.stringify(
      {
        extends: './tsconfig.json',
        compilerOptions: { outDir: `${up}/dist/out-tsc` },
        include: ['src/**/*.ts'],
        exclude: ['src/**/*.spec.ts', 'src/**/*.test.ts'],
      },
      null,
      2,
    ) + '\n',
  );
  tree.write(
    `${projectRoot}/tsconfig.spec.json`,
    JSON.stringify(
      {
        extends: './tsconfig.json',
        compilerOptions: { outDir: `${up}/dist/out-tsc` },
        include: ['src/**/*.ts'],
      },
      null,
      2,
    ) + '\n',
  );
  tree.write(`${projectRoot}/public/.gitkeep`, '');
  tree.write(
    `${projectRoot}/src/index.html`,
    `<!doctype html>\n<html lang="en">\n  <head>\n    <meta charset="utf-8" />\n    <title>${pascal}</title>\n    <base href="/" />\n    <meta name="viewport" content="width=device-width, initial-scale=1" />\n  </head>\n  <body>\n    <${prefix}-root></${prefix}-root>\n  </body>\n</html>\n`,
  );
  tree.write(`${projectRoot}/src/styles.${style}`, `/* Global styles for ${projectName} */\n`);
  tree.write(
    `${projectRoot}/src/app/app.routes.ts`,
    `import { Routes } from '@angular/router';\n\nexport const appRoutes: Routes = [];\n`,
  );
  tree.write(
    `${projectRoot}/src/app/app.config.ts`,
    `import { ApplicationConfig, provideZoneChangeDetection } from '@angular/core';\nimport { provideRouter } from '@angular/router';\nimport { appRoutes } from './app.routes';\n\nexport const appConfig: ApplicationConfig = {\n  providers: [\n    provideZoneChangeDetection({ eventCoalescing: true }),\n    provideRouter(appRoutes),\n  ],\n};\n`,
  );
  tree.write(
    `${projectRoot}/src/app/app.component.ts`,
    `import { ChangeDetectionStrategy, Component } from '@angular/core';\nimport { RouterOutlet } from '@angular/router';\n\n@Component({\n  selector: '${prefix}-root',\n  imports: [RouterOutlet],\n  templateUrl: './app.component.html',\n  styleUrl: './app.component.${style}',\n  changeDetection: ChangeDetectionStrategy.OnPush,\n})\nexport class AppComponent {\n  readonly title = '${projectName}';\n}\n`,
  );
  tree.write(
    `${projectRoot}/src/app/app.component.html`,
    `<main>\n  <h1>Welcome to {{ title }}!</h1>\n  <router-outlet />\n</main>\n`,
  );
  tree.write(`${projectRoot}/src/app/app.component.${style}`, '');
  tree.write(
    `${projectRoot}/src/app/app.component.spec.ts`,
    `import { TestBed } from '@angular/core/testing';\nimport { AppComponent } from './app.component';\n\ndescribe('AppComponent', () => {\n  it('should create the app', async () => {\n    await TestBed.configureTestingModule({ imports: [AppComponent] }).compileComponents();\n    const fixture = TestBed.createComponent(AppComponent);\n    expect(fixture.componentInstance.title).toBe('${projectName}');\n  });\n});\n`,
  );
  tree.write(
    `${projectRoot}/src/main.ts`,
    `import { bootstrapApplication } from '@angular/platform-browser';\nimport { AppComponent } from './app/app.component';\nimport { appConfig } from './app/app.config';\n\nbootstrapApplication(AppComponent, appConfig).catch((err) => console.error(err));\n`,
  );
  if (options.ssr) {
    tree.write(
      `${projectRoot}/src/server.ts`,
      `export async function renderRoute(_url: string, baseHtml: string): Promise<string> {\n  return baseHtml;\n}\n`,
    );
  }
}

function executeLibraryOnTree(tree, options = {}) {
  if (!options.name) {
    throw new Error('[@ngrs/nx:library] Missing required "name" option.');
  }
  const libName = toKebabCase(options.name);
  const pascal = toPascalCase(libName);
  const prefix = options.prefix || 'lib';
  const buildable = options.buildable !== false || Boolean(options.publishable);
  const scope = detectWorkspaceScope(tree);
  const importPath = options.importPath || `${scope}/${libName}`;
  const projectRoot = (options.directory ? options.directory : `libs/${libName}`).replace(
    /^\/+|\/+$/g,
    '',
  );
  const up = computeUpPath(projectRoot);
  const baseTs = resolveBaseTsconfigRel(tree);

  const targets = {
    ...(buildable
      ? {
          build: {
            executor: '@ngrs/nx:package',
            outputs: ['{workspaceRoot}/dist/' + projectRoot],
            options: {
              project: `${projectRoot}/ng-package.json`,
              tsConfig: `${projectRoot}/tsconfig.lib.json`,
            },
          },
        }
      : {}),
    test: {
      executor: '@ngrs/nx:unit-test',
      options: {
        ...(options.bun ? { runner: 'bun' } : {}),
        tsConfig: `${projectRoot}/tsconfig.spec.json`,
      },
    },
    lint: {
      executor: '@ngrs/lint:lint',
      options: {
        tsConfig: `${projectRoot}/tsconfig.lib.json`,
      },
    },
  };

  tree.write(
    `${projectRoot}/project.json`,
    JSON.stringify(
      {
        name: libName,
        $schema: `${up}/node_modules/nx/schemas/project-schema.json`,
        projectType: 'library',
        prefix,
        sourceRoot: `${projectRoot}/src`,
        tags: ['type:lib', 'framework:angular'],
        targets,
      },
      null,
      2,
    ) + '\n',
  );

  if (buildable) {
    tree.write(
      `${projectRoot}/ng-package.json`,
      JSON.stringify(
        {
          $schema: `${up}/node_modules/ng-packagr/ng-package.schema.json`,
          dest: `${up}/dist/${projectRoot}`,
          lib: {
            entryFile: 'src/index.ts',
          },
        },
        null,
        2,
      ) + '\n',
    );
    tree.write(
      `${projectRoot}/package.json`,
      JSON.stringify(
        {
          name: importPath,
          version: '0.0.1',
          peerDependencies: {
            '@angular/common': '^19.0.0 || ^20.0.0 || ^21.0.0',
            '@angular/core': '^19.0.0 || ^20.0.0 || ^21.0.0',
          },
          sideEffects: false,
        },
        null,
        2,
      ) + '\n',
    );
  }

  tree.write(
    `${projectRoot}/tsconfig.json`,
    JSON.stringify(
      {
        extends: `${up}/${baseTs}`,
        compilerOptions: {
          target: 'ES2022',
          module: 'preserve',
          moduleResolution: 'bundler',
          strict: true,
        },
        angularCompilerOptions: {
          strictInjectionParameters: true,
          strictInputAccessModifiers: true,
          strictTemplates: true,
        },
      },
      null,
      2,
    ) + '\n',
  );
  tree.write(
    `${projectRoot}/tsconfig.lib.json`,
    JSON.stringify(
      {
        extends: './tsconfig.json',
        compilerOptions: {
          outDir: `${up}/dist/out-tsc`,
          declaration: true,
          declarationMap: true,
        },
        include: ['src/**/*.ts'],
        exclude: ['src/**/*.spec.ts', 'src/**/*.test.ts'],
      },
      null,
      2,
    ) + '\n',
  );
  tree.write(
    `${projectRoot}/tsconfig.spec.json`,
    JSON.stringify(
      {
        extends: './tsconfig.json',
        compilerOptions: { outDir: `${up}/dist/out-tsc` },
        include: ['src/**/*.ts'],
      },
      null,
      2,
    ) + '\n',
  );
  tree.write(
    `${projectRoot}/src/lib/${libName}.component.ts`,
    `import { ChangeDetectionStrategy, Component } from '@angular/core';\n\n@Component({\n  selector: '${prefix}-${libName}',\n  imports: [],\n  template: \`<p>${libName} library works!</p>\`,\n  changeDetection: ChangeDetectionStrategy.OnPush,\n})\nexport class ${pascal}Component {}\n`,
  );
  tree.write(
    `${projectRoot}/src/index.ts`,
    `export * from './lib/${libName}.component';\n`,
  );

  // Register `importPath` in `tsconfig.base.json` / `tsconfig.json` `compilerOptions.paths`
  const tsBaseRaw = readTreeText(tree, baseTs);
  if (tsBaseRaw) {
    const edits = modify(
      tsBaseRaw,
      ['compilerOptions', 'paths', importPath],
      [`${projectRoot}/src/index.ts`],
      { formattingOptions: { tabSize: 2, insertSpaces: true } },
    );
    tree.write(baseTs, applyEdits(tsBaseRaw, edits));
  }
}

function executeRemoteOnTree(tree, options = {}) {
  if (!options.name) {
    throw new Error('[@ngrs/nx:remote] Missing required "name" option.');
  }
  const remoteName = toKebabCase(options.name);
  const pascal = toPascalCase(remoteName);
  const port = Number(options.port || 4201);
  const style = options.style || 'css';
  const projectRoot = (options.directory ? options.directory : `apps/${remoteName}`).replace(
    /^\/+|\/+$/g,
    '',
  );

  executeApplicationOnTree(tree, {
    ...options,
    name: remoteName,
    directory: projectRoot,
    port,
    style,
  });

  // Upgrade `project.json` build/serve targets to `@ngrs/module-federation`
  const projJsonPath = `${projectRoot}/project.json`;
  const projObj = parse(readTreeText(tree, projJsonPath) || '{}', [], { allowTrailingComma: true });
  projObj.targets.build.executor = '@ngrs/module-federation:build';
  projObj.targets.build.options.federationConfig = `${projectRoot}/federation.config.mjs`;
  projObj.targets.serve.executor = '@ngrs/module-federation:dev-server';
  tree.write(projJsonPath, JSON.stringify(projObj, null, 2) + '\n');

  tree.write(
    `${projectRoot}/federation.config.mjs`,
    `import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';\n\nexport default withNativeFederation({\n  name: '${remoteName}',\n  exposes: {\n    './Routes': './${projectRoot}/src/app/remote-entry/entry.routes.ts',\n    './Component': './${projectRoot}/src/app/remote-entry/entry.component.ts',\n  },\n  shared: {\n    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),\n  },\n});\n`,
  );

  tree.write(
    `${projectRoot}/src/app/remote-entry/entry.component.ts`,
    `import { ChangeDetectionStrategy, Component } from '@angular/core';\n\n@Component({\n  selector: 'app-${remoteName}-entry',\n  imports: [],\n  template: \`<section><h2>Remote ${pascal}</h2></section>\`,\n  changeDetection: ChangeDetectionStrategy.OnPush,\n})\nexport class RemoteEntryComponent {}\n`,
  );
  tree.write(
    `${projectRoot}/src/app/remote-entry/entry.routes.ts`,
    `import { Route } from '@angular/router';\nimport { RemoteEntryComponent } from './entry.component';\n\nexport const remoteRoutes: Route[] = [\n  { path: '', component: RemoteEntryComponent },\n];\n`,
  );
  tree.write(
    `${projectRoot}/src/app/app.routes.ts`,
    `import { Route } from '@angular/router';\n\nexport const appRoutes: Route[] = [\n  {\n    path: '',\n    loadChildren: () => import('./remote-entry/entry.routes').then((m) => m.remoteRoutes),\n  },\n];\n`,
  );
  tree.write(
    `${projectRoot}/src/bootstrap.ts`,
    `import { bootstrapApplication } from '@angular/platform-browser';\nimport { AppComponent } from './app/app.component';\nimport { appConfig } from './app/app.config';\n\nbootstrapApplication(AppComponent, appConfig).catch((err) => console.error(err));\n`,
  );
  tree.write(
    `${projectRoot}/src/main.ts`,
    `import { initFederation } from '@ngrs/module-federation/runtime';\n\ninitFederation()\n  .catch((err) => console.error(err))\n  .then(() => import('./bootstrap'))\n  .catch((err) => console.error(err));\n`,
  );

  // Wire into Host `federation.manifest.json` & `app.routes.ts` when `options.host` is specified
  if (options.host) {
    const hostName = toKebabCase(options.host);
    const hostRoot = tree.exists(`apps/${hostName}/project.json`) ? `apps/${hostName}` : hostName;
    const manifestPath = `${hostRoot}/public/federation.manifest.json`;
    if (tree.exists(manifestPath)) {
      const manifest = JSON.parse(readTreeText(tree, manifestPath) || '{}');
      manifest[remoteName] = `http://localhost:${port}/remoteEntry.json`;
      tree.write(manifestPath, JSON.stringify(manifest, null, 2) + '\n');
    }
    const hostRoutesPath = `${hostRoot}/src/app/app.routes.ts`;
    const hostRoutesRaw = readTreeText(tree, hostRoutesPath);
    if (hostRoutesRaw && !hostRoutesRaw.includes(`'${remoteName}'`)) {
      const routeSnippet = `  {\n    path: '${remoteName}',\n    loadChildren: () =>\n      loadRemoteModule('${remoteName}', './Routes').then((m) => m.remoteRoutes),\n  },\n`;
      let nextRoutes = hostRoutesRaw;
      if (!nextRoutes.includes('loadRemoteModule')) {
        nextRoutes = `import { loadRemoteModule } from '@ngrs/module-federation/runtime';\n${nextRoutes}`;
      }
      nextRoutes = nextRoutes.replace(
        /export const appRoutes:\s*Routes\s*=\s*\[/,
        `export const appRoutes: Routes = [\n${routeSnippet}`,
      );
      tree.write(hostRoutesPath, nextRoutes);
    }
  }
}

function executeHostOnTree(tree, options = {}) {
  const hostName = toKebabCase(options.name || 'shell');
  const port = Number(options.port || 4200);
  const style = options.style || 'css';
  const projectRoot = (options.directory ? options.directory : `apps/${hostName}`).replace(
    /^\/+|\/+$/g,
    '',
  );

  executeApplicationOnTree(tree, {
    ...options,
    name: hostName,
    directory: projectRoot,
    port,
    style,
  });

  const projJsonPath = `${projectRoot}/project.json`;
  const projObj = parse(readTreeText(tree, projJsonPath) || '{}', [], { allowTrailingComma: true });
  projObj.targets.build.executor = '@ngrs/module-federation:build';
  projObj.targets.build.options.federationConfig = `${projectRoot}/federation.config.mjs`;
  projObj.targets.serve.executor = '@ngrs/module-federation:dev-server';
  tree.write(projJsonPath, JSON.stringify(projObj, null, 2) + '\n');

  tree.write(
    `${projectRoot}/federation.config.mjs`,
    `import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';\n\nexport default withNativeFederation({\n  name: '${hostName}',\n  remotes: {},\n  shared: {\n    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),\n  },\n});\n`,
  );
  tree.write(`${projectRoot}/public/federation.manifest.json`, '{}\n');
  tree.write(
    `${projectRoot}/src/bootstrap.ts`,
    `import { bootstrapApplication } from '@angular/platform-browser';\nimport { AppComponent } from './app/app.component';\nimport { appConfig } from './app/app.config';\n\nbootstrapApplication(AppComponent, appConfig).catch((err) => console.error(err));\n`,
  );
  tree.write(
    `${projectRoot}/src/main.ts`,
    `import { initFederation } from '@ngrs/module-federation/runtime';\n\ninitFederation('/federation.manifest.json')\n  .catch((err) => console.error(err))\n  .then(() => import('./bootstrap'))\n  .catch((err) => console.error(err));\n`,
  );

  const remoteList = Array.isArray(options.remotes)
    ? options.remotes
    : typeof options.remotes === 'string'
      ? options.remotes
          .split(',')
          .map((r) => r.trim())
          .filter(Boolean)
      : [];

  let nextPort = port + 1;
  for (const rem of remoteList) {
    const remName = toKebabCase(rem);
    if (!tree.exists(`apps/${remName}/project.json`)) {
      executeRemoteOnTree(tree, {
        name: remName,
        host: hostName,
        port: nextPort++,
        style,
      });
    }
  }
}

const applicationGenerator = wrapDualModeGenerator(executeApplicationOnTree);
const libraryGenerator = wrapDualModeGenerator(executeLibraryOnTree);
const hostGenerator = wrapDualModeGenerator(executeHostOnTree);
const remoteGenerator = wrapDualModeGenerator(executeRemoteOnTree);

module.exports = {
  applicationGenerator,
  libraryGenerator,
  hostGenerator,
  remoteGenerator,
  executeApplicationOnTree,
  executeLibraryOnTree,
  executeHostOnTree,
  executeRemoteOnTree,
};
