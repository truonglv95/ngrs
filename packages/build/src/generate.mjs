import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { loadWorkspace, resolveProjectName } from './workspace.mjs';

const SCHEMATIC_ALIASES = {
  c: 'component',
  component: 'component',
  s: 'service',
  service: 'service',
  p: 'pipe',
  pipe: 'pipe',
  d: 'directive',
  directive: 'directive',
  g: 'guard',
  guard: 'guard',
  i: 'interceptor',
  interceptor: 'interceptor',
  interface: 'interface',
};

function toKebabCase(input) {
  return String(input)
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .replace(/[^a-zA-Z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .toLowerCase();
}

function toPascalCase(input) {
  return toKebabCase(input)
    .split('-')
    .filter(Boolean)
    .map((s) => s.charAt(0).toUpperCase() + s.slice(1))
    .join('');
}

function toCamelCase(input) {
  const pascal = toPascalCase(input);
  return pascal ? pascal.charAt(0).toLowerCase() + pascal.slice(1) : '';
}

/**
 * Generates modern standalone Angular 19-21 artifacts (`component`, `service`, `pipe`,
 * `directive`, `guard`, `interceptor`, `interface`) instantly with zero external dependencies,
 * delegating custom `collection:schematic` names to `@angular/cli` (`ng generate`) when requested.
 */
export async function generateAngularArtifact({
  schematic,
  name,
  workspaceRoot = process.cwd(),
  project,
  prefix,
  style,
  inlineTemplate = false,
  inlineStyle = false,
  skipTests = false,
  flat = false,
  changeDetection = 'OnPush',
  dryRun = false,
  rawArgs = [],
}) {
  if (!schematic) {
    throw new Error('Missing schematic type (e.g. component, service, pipe, directive, guard, interceptor).');
  }

  // Delegate custom third-party schematic collections (`@ngrx/schematics:store`, etc.) to `ng generate`
  if (schematic.includes(':') && !schematic.startsWith('@schematics/angular:')) {
    const res = spawnSync('npx', ['--no-install', 'ng', 'generate', ...rawArgs], {
      cwd: workspaceRoot,
      stdio: 'inherit',
    });
    return { delegated: true, exitCode: res.status ?? 1, files: [] };
  }

  const normalizedType =
    SCHEMATIC_ALIASES[schematic.replace(/^@schematics\/angular:/, '')] || null;
  if (!normalizedType) {
    throw new Error(
      `Unsupported schematic "${schematic}". Supported built-in schematics: component (c), service (s), pipe (p), directive (d), guard (g), interceptor (i), interface.`,
    );
  }
  if (!name) {
    throw new Error(`Missing artifact name for \`ngrs generate ${normalizedType} <name>\`.`);
  }

  let baseSourceAppDir = path.join(workspaceRoot, 'src', 'app');
  let effectivePrefix = prefix || 'app';
  let effectiveStyle = style || 'css';

  try {
    const loaded = await loadWorkspace(workspaceRoot);
    const projName = resolveProjectName(loaded.workspace, project);
    const projMeta = loaded.workspace.projects[projName] || {};
    effectivePrefix = prefix || projMeta.prefix || 'app';
    const projSourceRoot = projMeta.sourceRoot
      ? path.resolve(workspaceRoot, projMeta.sourceRoot)
      : path.resolve(workspaceRoot, projMeta.root || '', 'src');
    const subFolder = projMeta.projectType === 'library' ? 'lib' : 'app';
    const candSub = path.join(projSourceRoot, subFolder);
    baseSourceAppDir = fs.existsSync(candSub) ? candSub : projSourceRoot;
    const compSchematicOpts =
      projMeta.schematics?.['@schematics/angular:component'] ||
      loaded.workspace.schematics?.['@schematics/angular:component'] ||
      {};
    if (!style && compSchematicOpts.style) {
      effectiveStyle = compSchematicOpts.style;
    }
  } catch {
    // Standalone folder without angular.json — fall back to `<cwd>/src/app` or `<cwd>`
    if (!fs.existsSync(baseSourceAppDir)) {
      baseSourceAppDir = workspaceRoot;
    }
  }

  const cleanRel = name.replace(/\\/g, '/').replace(/^\/+|\/+$/g, '');
  const dirPart = path.posix.dirname(cleanRel);
  const rawLeaf = path.posix.basename(cleanRel);
  const kebab = toKebabCase(rawLeaf);
  const pascal = toPascalCase(rawLeaf);
  const camel = toCamelCase(rawLeaf);

  const shouldNestDir = normalizedType === 'component' && !flat;
  const targetDir = path.join(
    baseSourceAppDir,
    dirPart === '.' ? '' : dirPart,
    shouldNestDir ? kebab : '',
  );

  /** @type {Array<{ path: string, content: string }>} */
  const plannedFiles = [];

  if (normalizedType === 'component') {
    const selector = `${effectivePrefix}-${kebab}`;
    const className = `${pascal}Component`;
    const useOnPush = changeDetection === 'OnPush';
    const coreImports = useOnPush
      ? `import { ChangeDetectionStrategy, Component } from '@angular/core';`
      : `import { Component } from '@angular/core';`;
    const cdLine = useOnPush ? `\n  changeDetection: ChangeDetectionStrategy.OnPush,` : '';
    const tplLine = inlineTemplate
      ? `\n  template: \`<p>${kebab} works!</p>\`,`
      : `\n  templateUrl: './${kebab}.component.html',`;
    const styleLine = inlineStyle
      ? `\n  styles: \`\`,`
      : `\n  styleUrl: './${kebab}.component.${effectiveStyle}',`;

    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.component.ts`),
      content: `${coreImports}\n\n@Component({\n  selector: '${selector}',\n  imports: [],${tplLine}${styleLine}${cdLine}\n})\nexport class ${className} {}\n`,
    });
    if (!inlineTemplate) {
      plannedFiles.push({
        path: path.join(targetDir, `${kebab}.component.html`),
        content: `<p>${kebab} works!</p>\n`,
      });
    }
    if (!inlineStyle) {
      plannedFiles.push({
        path: path.join(targetDir, `${kebab}.component.${effectiveStyle}`),
        content: ``,
      });
    }
    if (!skipTests) {
      plannedFiles.push({
        path: path.join(targetDir, `${kebab}.component.spec.ts`),
        content: `import { ComponentFixture, TestBed } from '@angular/core/testing';\nimport { ${className} } from './${kebab}.component';\n\ndescribe('${className}', () => {\n  let component: ${className};\n  let fixture: ComponentFixture<${className}>;\n\n  beforeEach(async () => {\n    await TestBed.configureTestingModule({\n      imports: [${className}],\n    }).compileComponents();\n\n    fixture = TestBed.createComponent(${className});\n    component = fixture.componentInstance;\n    fixture.detectChanges();\n  });\n\n  it('should create', () => {\n    expect(component).toBeTruthy();\n  });\n});\n`,
      });
    }
  } else if (normalizedType === 'service') {
    const className = `${pascal}Service`;
    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.service.ts`),
      content: `import { Injectable } from '@angular/core';\n\n@Injectable({\n  providedIn: 'root',\n})\nexport class ${className} {}\n`,
    });
    if (!skipTests) {
      plannedFiles.push({
        path: path.join(targetDir, `${kebab}.service.spec.ts`),
        content: `import { TestBed } from '@angular/core/testing';\nimport { ${className} } from './${kebab}.service';\n\ndescribe('${className}', () => {\n  let service: ${className};\n\n  beforeEach(() => {\n    TestBed.configureTestingModule({});\n    service = TestBed.inject(${className});\n  });\n\n  it('should be created', () => {\n    expect(service).toBeTruthy();\n  });\n});\n`,
      });
    }
  } else if (normalizedType === 'pipe') {
    const className = `${pascal}Pipe`;
    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.pipe.ts`),
      content: `import { Pipe, PipeTransform } from '@angular/core';\n\n@Pipe({\n  name: '${camel}',\n})\nexport class ${className} implements PipeTransform {\n  transform(value: unknown, ...args: unknown[]): unknown {\n    return value;\n  }\n}\n`,
    });
    if (!skipTests) {
      plannedFiles.push({
        path: path.join(targetDir, `${kebab}.pipe.spec.ts`),
        content: `import { ${className} } from './${kebab}.pipe';\n\ndescribe('${className}', () => {\n  it('create an instance', () => {\n    const pipe = new ${className}();\n    expect(pipe).toBeTruthy();\n  });\n});\n`,
      });
    }
  } else if (normalizedType === 'directive') {
    const className = `${pascal}Directive`;
    const selectorAttr = `${effectivePrefix}${pascal}`;
    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.directive.ts`),
      content: `import { Directive } from '@angular/core';\n\n@Directive({\n  selector: '[${selectorAttr}]',\n})\nexport class ${className} {}\n`,
    });
    if (!skipTests) {
      plannedFiles.push({
        path: path.join(targetDir, `${kebab}.directive.spec.ts`),
        content: `import { ${className} } from './${kebab}.directive';\n\ndescribe('${className}', () => {\n  it('should create an instance', () => {\n    const directive = new ${className}();\n    expect(directive).toBeTruthy();\n  });\n});\n`,
      });
    }
  } else if (normalizedType === 'guard') {
    const fnName = `${camel}Guard`;
    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.guard.ts`),
      content: `import { CanActivateFn } from '@angular/router';\n\nexport const ${fnName}: CanActivateFn = (_route, _state) => {\n  return true;\n};\n`,
    });
  } else if (normalizedType === 'interceptor') {
    const fnName = `${camel}Interceptor`;
    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.interceptor.ts`),
      content: `import { HttpInterceptorFn } from '@angular/common/http';\n\nexport const ${fnName}: HttpInterceptorFn = (req, next) => {\n  return next(req);\n};\n`,
    });
  } else if (normalizedType === 'interface') {
    plannedFiles.push({
      path: path.join(targetDir, `${kebab}.model.ts`),
      content: `export interface ${pascal} {}\n`,
    });
  }

  if (!dryRun) {
    await mkdir(targetDir, { recursive: true });
    for (const f of plannedFiles) {
      await writeFile(f.path, f.content, 'utf8');
    }
  }

  return {
    delegated: false,
    exitCode: 0,
    dryRun,
    files: plannedFiles.map((f) => f.path),
  };
}
