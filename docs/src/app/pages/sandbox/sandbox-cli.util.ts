/**
 * Browser-side Angular CLI schematic generator (`ng g c/s/p/d/guard/interceptor`)
 * and `package.json` uninstall helper for `/sandbox`.
 */

function toKebabCase(str: string): string {
  return str
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .replace(/[_\s]+/g, '-')
    .toLowerCase()
    .replace(/^-+|-+$/g, '');
}

function toPascalCase(kebab: string): string {
  return kebab
    .split(/[-_./]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join('');
}

function toCamelCase(kebab: string): string {
  const pascal = toPascalCase(kebab);
  return pascal ? pascal.charAt(0).toLowerCase() + pascal.slice(1) : '';
}

export type SandboxSchematicKind =
  | 'component'
  | 'service'
  | 'pipe'
  | 'directive'
  | 'guard'
  | 'interceptor';

const SCHEMATIC_ALIASES: Record<string, SandboxSchematicKind> = {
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
};

export function generateAngularSchematic(
  schematicRaw: string,
  nameRaw: string,
  existingFiles: Record<string, string>,
  flat = false,
):
  | { created: Record<string, string>; primaryPath: string; summary: string[] }
  | { error: string } {
  const kind = SCHEMATIC_ALIASES[(schematicRaw || '').trim().toLowerCase()];
  if (!kind) {
    return {
      error: `Unknown schematic "${schematicRaw}". Supported: component (c), service (s), pipe (p), directive (d), guard, interceptor.`,
    };
  }
  const cleaned = (nameRaw || '')
    .trim()
    .replace(/\\/g, '/')
    .replace(/^\/+|\/+$/g, '')
    .replace(/^src\/app\//, '');
  if (!cleaned) {
    return { error: `Usage: ng generate ${kind} <name> (e.g. ng g ${schematicRaw} features/hero)` };
  }

  const segments = cleaned.split('/').filter(Boolean);
  const baseSlug = toKebabCase(segments[segments.length - 1] || '');
  if (!baseSlug) {
    return { error: `Invalid artifact name "${nameRaw}".` };
  }
  const parentSegments = segments.slice(0, -1).map(toKebabCase);
  const pascal = toPascalCase(baseSlug);
  const camel = toCamelCase(baseSlug);

  let prefix = 'app';
  try {
    const ngJson = JSON.parse(existingFiles['/angular.json'] || '{}');
    const firstProj = Object.values<any>(ngJson?.projects ?? {})[0];
    if (typeof firstProj?.prefix === 'string' && firstProj.prefix.trim()) {
      prefix = firstProj.prefix.trim();
    }
  } catch {}

  const dirParts = ['src', 'app', ...parentSegments];
  if (kind === 'component' && !flat) {
    dirParts.push(baseSlug);
  }
  const dirPath = '/' + dirParts.join('/');
  const created: Record<string, string> = {};
  let primaryPath = '';

  if (kind === 'component') {
    const tsPath = `${dirPath}/${baseSlug}.component.ts`;
    const htmlPath = `${dirPath}/${baseSlug}.component.html`;
    const scssPath = `${dirPath}/${baseSlug}.component.scss`;
    if (tsPath in existingFiles) {
      return { error: `File already exists: ${tsPath}` };
    }
    created[tsPath] = `import { Component, signal } from '@angular/core';

@Component({
  selector: '${prefix}-${baseSlug}',
  standalone: true,
  templateUrl: './${baseSlug}.component.html',
  styleUrl: './${baseSlug}.component.scss',
})
export class ${pascal}Component {
  readonly title = signal('${pascal}');
}
`;
    created[htmlPath] = `<section class="${baseSlug}-box">
  <h3>{{ title() }} works!</h3>
</section>
`;
    created[scssPath] = `.${baseSlug}-box {
  padding: 12px 16px;
  border-radius: 10px;
}
`;
    primaryPath = tsPath;
  } else if (kind === 'service') {
    const tsPath = `${dirPath}/${baseSlug}.service.ts`;
    if (tsPath in existingFiles) return { error: `File already exists: ${tsPath}` };
    created[tsPath] = `import { Injectable, signal } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class ${pascal}Service {
  readonly ready = signal(true);
}
`;
    primaryPath = tsPath;
  } else if (kind === 'pipe') {
    const tsPath = `${dirPath}/${baseSlug}.pipe.ts`;
    if (tsPath in existingFiles) return { error: `File already exists: ${tsPath}` };
    created[tsPath] = `import { Pipe, PipeTransform } from '@angular/core';

@Pipe({
  name: '${camel}',
  standalone: true,
})
export class ${pascal}Pipe implements PipeTransform {
  transform(value: unknown): string {
    return String(value ?? '');
  }
}
`;
    primaryPath = tsPath;
  } else if (kind === 'directive') {
    const tsPath = `${dirPath}/${baseSlug}.directive.ts`;
    if (tsPath in existingFiles) return { error: `File already exists: ${tsPath}` };
    const attrSelector = `${prefix}${pascal}`;
    created[tsPath] = `import { Directive, ElementRef, inject } from '@angular/core';

@Directive({
  selector: '[${attrSelector}]',
  standalone: true,
})
export class ${pascal}Directive {
  readonly el = inject(ElementRef<HTMLElement>);
}
`;
    primaryPath = tsPath;
  } else if (kind === 'guard') {
    const tsPath = `${dirPath}/${baseSlug}.guard.ts`;
    if (tsPath in existingFiles) return { error: `File already exists: ${tsPath}` };
    created[tsPath] = `import { CanActivateFn } from '@angular/router';

export const ${camel}Guard: CanActivateFn = () => {
  return true;
};
`;
    primaryPath = tsPath;
  } else {
    const tsPath = `${dirPath}/${baseSlug}.interceptor.ts`;
    if (tsPath in existingFiles) return { error: `File already exists: ${tsPath}` };
    created[tsPath] = `import { HttpInterceptorFn } from '@angular/common/http';

export const ${camel}Interceptor: HttpInterceptorFn = (req, next) => {
  return next(req);
};
`;
    primaryPath = tsPath;
  }

  const summary = Object.entries(created).map(
    ([p, content]) => `CREATE ${p.replace(/^\/+/, '')} (${content.length} bytes)`,
  );
  return { created, primaryPath, summary };
}

export function removePackagesFromPackageJson(
  rawPkgJson: string,
  pkgNames: string[],
): { nextJson: string; removed: string[] } {
  const removed: string[] = [];
  try {
    const parsed = JSON.parse(rawPkgJson || '{}');
    for (const name of pkgNames) {
      let hit = false;
      if (parsed.dependencies && name in parsed.dependencies) {
        delete parsed.dependencies[name];
        hit = true;
      }
      if (parsed.devDependencies && name in parsed.devDependencies) {
        delete parsed.devDependencies[name];
        hit = true;
      }
      if (hit) removed.push(name);
    }
    return { nextJson: JSON.stringify(parsed, null, 2) + '\n', removed };
  } catch {
    return { nextJson: rawPkgJson, removed };
  }
}
