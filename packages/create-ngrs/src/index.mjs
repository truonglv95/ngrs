import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const OWN_PKG = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'));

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

export function detectPackageManager(userAgent = process.env.npm_config_user_agent || '') {
  if (userAgent.startsWith('bun/')) return 'bun';
  if (userAgent.startsWith('pnpm/')) return 'pnpm';
  if (userAgent.startsWith('yarn/')) return 'yarn';
  return 'npm';
}

export async function scaffoldNgrsApp({
  name,
  cwd = process.cwd(),
  directory,
  style = 'scss',
  prefix = 'app',
  ssr = false,
  zoneless = true,
  bun = false,
  packageManager,
  skipInstall = false,
  skipGit = false,
  dryRun = false,
} = {}) {
  if (!name || !String(name).trim()) {
    throw new Error('Missing project name. Usage: npm create ngrs@latest <project-name> [options]');
  }

  const pm = bun ? 'bun' : packageManager || detectPackageManager();
  const projectName = toKebabCase(name);
  const pascal = toPascalCase(projectName);
  const targetDir = path.resolve(cwd, directory || projectName);
  const isZeroMajor = String(OWN_PKG.version).startsWith('0.');
  const ngrsVer = isZeroMajor ? OWN_PKG.version : `^${OWN_PKG.version}`;

  const files = [];

  const pkgJson = {
    name: projectName,
    version: '0.0.0',
    private: true,
    scripts: {
      ng: 'ngrs',
      start: 'ngrs serve',
      build: 'ngrs build',
      watch: 'ngrs build --watch --configuration development',
      test: 'ngrs test',
      lint: 'ngrs lint',
      ...(ssr ? { 'serve:ssr': `node dist/${projectName}/server/server.mjs` } : {}),
    },
    dependencies: {
      '@angular/common': '^21.2.0',
      '@angular/compiler': '^21.2.0',
      '@angular/core': '^21.2.0',
      '@angular/forms': '^21.2.0',
      '@angular/platform-browser': '^21.2.0',
      '@angular/router': '^21.2.0',
      ...(ssr
        ? {
            '@angular/platform-server': '^21.2.0',
            '@angular/ssr': '^21.2.0',
            express: '^5.1.0',
          }
        : {}),
      rxjs: '~7.8.1',
      tslib: '^2.8.0',
      ...(zoneless ? {} : { 'zone.js': '~0.15.0' }),
    },
    devDependencies: {
      '@ngrs/build': ngrsVer,
      ...(bun ? { '@ngrs/bun': ngrsVer } : {}),
      '@ngrs/compiler': ngrsVer,
      '@ngrs/language-server': ngrsVer,
      '@ngrs/lint': ngrsVer,
      '@ngrs/vite': ngrsVer,
      'happy-dom': '^20.0.0',
      typescript: '~5.8.0',
      vite: '^8.3.8',
      vitest: '^4.0.0',
    },
  };

  const angularJson = {
    $schema: './node_modules/@angular/cli/lib/config/schema.json',
    version: 1,
    cli: { packageManager: pm },
    newProjectRoot: 'projects',
    projects: {
      [projectName]: {
        projectType: 'application',
        schematics: {
          '@schematics/angular:component': {
            style,
            changeDetection: 'OnPush',
          },
        },
        root: '',
        sourceRoot: 'src',
        prefix,
        architect: {
          build: {
            builder: '@ngrs/build:application',
            options: {
              outputPath: `dist/${projectName}`,
              ...(bun ? { bundler: 'bun' } : {}),
              index: 'src/index.html',
              browser: 'src/main.ts',
              polyfills: zoneless ? [] : ['zone.js'],
              tsConfig: 'tsconfig.app.json',
              inlineStyleLanguage: style,
              assets: [{ glob: '**/*', input: 'public' }],
              styles: [`src/styles.${style}`],
              scripts: [],
              ...(ssr
                ? {
                    server: 'src/main.server.ts',
                    outputMode: 'server',
                    ssr: { entry: 'src/server.ts' },
                  }
                : {}),
            },
            configurations: {
              production: {
                budgets: [
                  { type: 'initial', maximumWarning: '500kB', maximumError: '1MB' },
                  { type: 'anyComponentStyle', maximumWarning: '4kB', maximumError: '8kB' },
                ],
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
            builder: '@ngrs/build:dev-server',
            configurations: {
              production: { buildTarget: `${projectName}:build:production` },
              development: { buildTarget: `${projectName}:build:development` },
            },
            defaultConfiguration: 'development',
          },
          test: {
            builder: '@ngrs/build:unit-test',
            options: {
              ...(bun ? { runner: 'bun' } : {}),
              tsConfig: 'tsconfig.spec.json',
            },
          },
          lint: {
            builder: '@ngrs/lint:lint',
            options: { tsConfig: 'tsconfig.app.json' },
          },
        },
      },
    },
  };

  files.push({ rel: 'package.json', content: JSON.stringify(pkgJson, null, 2) + '\n' });
  files.push({ rel: 'angular.json', content: JSON.stringify(angularJson, null, 2) + '\n' });
  if (bun) {
    files.push({ rel: 'bunfig.toml', content: `[test]\npreload = ["@ngrs/bun/preload"]\n` });
  }
  files.push({
    rel: '.gitignore',
    content: `/node_modules\n/dist\n/coverage\n/.angular\n.DS_Store\n`,
  });
  files.push({
    rel: '.vscode/extensions.json',
    content: JSON.stringify({ recommendations: ['ngrs.ngrs-angular-vscode'] }, null, 2) + '\n',
  });
  files.push({
    rel: 'tsconfig.json',
    content:
      JSON.stringify(
        {
          compileOnSave: false,
          compilerOptions: {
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
            module: 'preserve',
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
  });
  files.push({
    rel: 'tsconfig.app.json',
    content:
      JSON.stringify(
        {
          extends: './tsconfig.json',
          compilerOptions: { outDir: './out-tsc/app', types: ssr ? ['node'] : [] },
          include: ['src/**/*.ts'],
          exclude: ['src/**/*.spec.ts'],
        },
        null,
        2,
      ) + '\n',
  });
  files.push({
    rel: 'tsconfig.spec.json',
    content:
      JSON.stringify(
        {
          extends: './tsconfig.json',
          compilerOptions: { outDir: './out-tsc/spec' },
          include: ['src/**/*.ts'],
        },
        null,
        2,
      ) + '\n',
  });
  files.push({ rel: 'public/.gitkeep', content: '' });
  files.push({
    rel: 'src/index.html',
    content: `<!doctype html>\n<html lang="en">\n<head>\n  <meta charset="utf-8">\n  <title>${pascal}</title>\n  <base href="/">\n  <meta name="viewport" content="width=device-width, initial-scale=1">\n</head>\n<body>\n  <${prefix}-root></${prefix}-root>\n</body>\n</html>\n`,
  });
  files.push({ rel: `src/styles.${style}`, content: `/* Global styles */\n` });
  files.push({
    rel: 'src/app/app.routes.ts',
    content: `import { Routes } from '@angular/router';\n\nexport const routes: Routes = [];\n`,
  });

  const cdProviderImport = zoneless
    ? 'provideZonelessChangeDetection'
    : 'provideZoneChangeDetection';
  const cdProviderCall = zoneless
    ? 'provideZonelessChangeDetection()'
    : 'provideZoneChangeDetection({ eventCoalescing: true })';

  files.push({
    rel: 'src/app/app.config.ts',
    content: `import { ApplicationConfig, ${cdProviderImport} } from '@angular/core';\nimport { provideRouter } from '@angular/router';\nimport { routes } from './app.routes';\n${ssr ? "import { provideClientHydration, withEventReplay } from '@angular/platform-browser';\n" : ''}\nexport const appConfig: ApplicationConfig = {\n  providers: [\n    ${cdProviderCall},\n    provideRouter(routes),\n${ssr ? '    provideClientHydration(withEventReplay()),\n' : ''}  ],\n};\n`,
  });
  files.push({
    rel: 'src/app/app.component.ts',
    content: `import { ChangeDetectionStrategy, Component, signal } from '@angular/core';\nimport { RouterOutlet } from '@angular/router';\n\n@Component({\n  selector: '${prefix}-root',\n  imports: [RouterOutlet],\n  templateUrl: './app.component.html',\n  styleUrl: './app.component.${style}',\n  changeDetection: ChangeDetectionStrategy.OnPush,\n})\nexport class AppComponent {\n  readonly title = signal('${projectName}');\n}\n`,
  });
  files.push({
    rel: 'src/app/app.component.html',
    content: `<main>\n  <h1>Hello, {{ title() }}</h1>\n  <router-outlet />\n</main>\n`,
  });
  files.push({ rel: `src/app/app.component.${style}`, content: '' });
  files.push({
    rel: 'src/app/app.component.spec.ts',
    content: `import { TestBed } from '@angular/core/testing';\nimport { AppComponent } from './app.component';\n\ndescribe('AppComponent', () => {\n  it('should create the app', async () => {\n    await TestBed.configureTestingModule({ imports: [AppComponent] }).compileComponents();\n    const fixture = TestBed.createComponent(AppComponent);\n    expect(fixture.componentInstance.title()).toBe('${projectName}');\n  });\n});\n`,
  });
  files.push({
    rel: 'src/main.ts',
    content: `import { bootstrapApplication } from '@angular/platform-browser';\nimport { appConfig } from './app/app.config';\nimport { AppComponent } from './app/app.component';\n\nbootstrapApplication(AppComponent, appConfig).catch((err) => console.error(err));\n`,
  });

  if (ssr) {
    files.push({
      rel: 'src/app/app.routes.server.ts',
      content: `import { RenderMode, ServerRoute } from '@angular/ssr';\n\nexport const serverRoutes: ServerRoute[] = [\n  {\n    path: '**',\n    renderMode: RenderMode.Prerender,\n  },\n];\n`,
    });
    files.push({
      rel: 'src/app/app.config.server.ts',
      content: `import { ApplicationConfig, mergeApplicationConfig } from '@angular/core';\nimport { provideServerRendering, withRoutes } from '@angular/ssr';\nimport { appConfig } from './app.config';\nimport { serverRoutes } from './app.routes.server';\n\nconst serverConfig: ApplicationConfig = {\n  providers: [provideServerRendering(withRoutes(serverRoutes))],\n};\n\nexport const config = mergeApplicationConfig(appConfig, serverConfig);\n`,
    });
    files.push({
      rel: 'src/main.server.ts',
      content: `import { bootstrapApplication } from '@angular/platform-browser';\nimport { AppComponent } from './app.component';\nimport { config } from './app/app.config.server';\n\nconst bootstrap = () => bootstrapApplication(AppComponent, config);\n\nexport default bootstrap;\n`,
    });
    files.push({
      rel: 'src/server.ts',
      content: `import { AngularNodeAppEngine, createNodeRequestHandler, isMainModule, writeResponseToNodeResponse } from '@angular/ssr/node';\nimport express from 'express';\nimport { dirname, resolve } from 'node:path';\nimport { fileURLToPath } from 'node:url';\n\nconst serverDistFolder = dirname(fileURLToPath(import.meta.url));\nconst browserDistFolder = resolve(serverDistFolder, '../browser');\n\nconst app = express();\nconst angularApp = new AngularNodeAppEngine();\n\napp.use(express.static(browserDistFolder, { maxAge: '1y', index: false, redirect: false }));\napp.use('/**', (req, res, next) => {\n  angularApp\n    .handle(req)\n    .then((response) => (response ? writeResponseToNodeResponse(response, res) : next()))\n    .catch(next);\n});\n\nif (isMainModule(import.meta.url)) {\n  const port = process.env['PORT'] || 4000;\n  app.listen(port, () => console.log(\`Node Express SSR listening on http://localhost:\${port}\`));\n}\n\nexport const reqHandler = createNodeRequestHandler(app);\n`,
    });
  }

  if (!dryRun) {
    for (const f of files) {
      const abs = path.join(targetDir, f.rel);
      await mkdir(path.dirname(abs), { recursive: true });
      await writeFile(abs, f.content, 'utf8');
    }
    if (!skipGit && !fs.existsSync(path.join(targetDir, '.git'))) {
      spawnSync('git', ['init', '-q'], { cwd: targetDir });
    }
    if (!skipInstall) {
      const isWin = process.platform === 'win32';
      const pmCmd = isWin && pm !== 'bun' ? `${pm}.cmd` : pm;
      spawnSync(pmCmd, ['install'], {
        cwd: targetDir,
        stdio: 'inherit',
        shell: isWin && pm !== 'bun',
      });
    }
  }

  return {
    projectName,
    targetDir,
    packageManager: pm,
    dryRun,
    files: files.map((f) => path.join(targetDir, f.rel)),
  };
}
