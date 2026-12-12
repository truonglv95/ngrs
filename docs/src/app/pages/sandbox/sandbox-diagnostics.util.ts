/**
 * Projects `ngrs_wasm` compiler diagnostics (HTML templates, SCSS, TS decorators/syntax)
 * plus Angular template member checks directly onto Monaco Editor models (`owner: 'ngrs'`).
 */

export interface WorkspaceCompilerDiagnostic {
  file?: string | null;
  line?: number | null;
  col?: number | null;
  endLine?: number | null;
  endCol?: number | null;
  code?: number;
  category: string;
  message: string;
}

const TEMPLATE_GLOBALS = new Set([
  'true',
  'false',
  'null',
  'undefined',
  '$event',
  '$any',
  '$index',
  '$first',
  '$last',
  '$even',
  '$odd',
  '$count',
  'typeof',
  'instanceof',
  'in',
  'of',
  'new',
  'void',
  'this',
  'as',
  'let',
  'track',
  'empty',
  'Math',
  'Number',
  'String',
  'Boolean',
  'Array',
  'Object',
  'JSON',
  'Date',
  'RegExp',
  'Infinity',
  'NaN',
  'parseInt',
  'parseFloat',
  'isNaN',
  'encodeURIComponent',
  'console',
]);

const BUILTIN_PIPES = new Set([
  'async',
  'currency',
  'date',
  'decimal',
  'i18nPlural',
  'i18nSelect',
  'json',
  'keyvalue',
  'lowercase',
  'number',
  'percent',
  'slice',
  'titlecase',
  'uppercase',
]);

function stripStringLiterals(expr: string): string {
  return expr.replace(/'(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*"|`(?:\\.|[^`\\])*`/g, (m) =>
    ' '.repeat(m.length),
  );
}

function collectTemplateLocals(html: string): Set<string> {
  const locals = new Set<string>();
  // #templateRef or #ref="exportAs"
  for (const m of html.matchAll(/#([A-Za-z_$][A-Za-z0-9_$]*)/g)) {
    locals.add(m[1]);
  }
  // @for (item of items(); track item.id; let idx = $index, c = $count)
  for (const m of html.matchAll(/@for\s*\(\s*([A-Za-z_$][A-Za-z0-9_$]*)\s+of\b([^)]*)\)/g)) {
    locals.add(m[1]);
    const tail = m[2] || '';
    for (const lm of tail.matchAll(/\blet\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=/g)) {
      locals.add(lm[1]);
    }
  }
  // @if (cond; as alias) / @else if (cond; as alias)
  for (const m of html.matchAll(/;\s*as\s+([A-Za-z_$][A-Za-z0-9_$]*)/g)) {
    locals.add(m[1]);
  }
  // @let foo = ...;
  for (const m of html.matchAll(/@let\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=/g)) {
    locals.add(m[1]);
  }
  // *ngFor="let item of items; let i = index" / *ngIf="obs$ | async as val"
  for (const m of html.matchAll(/\blet\s+([A-Za-z_$][A-Za-z0-9_$]*)\b/g)) {
    locals.add(m[1]);
  }
  for (const m of html.matchAll(/\bas\s+([A-Za-z_$][A-Za-z0-9_$]*)\b/g)) {
    locals.add(m[1]);
  }
  // Arrow function parameters inside `(click)="items.update(n => n + 1)"` or `(x, y) =>`
  for (const m of html.matchAll(/(?:\(\s*([^)]*?)\s*\)|([A-Za-z_$][A-Za-z0-9_$]*))\s*=>/g)) {
    if (m[2]) locals.add(m[2]);
    else if (m[1]) {
      for (const p of m[1].split(',')) {
        const clean = p.trim().split(/[:=]/)[0].trim();
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(clean)) locals.add(clean);
      }
    }
  }
  return locals;
}

function offsetToLineCol1Based(text: string, offset: number): { line: number; col: number } {
  const clamped = Math.max(0, Math.min(offset, text.length));
  let line = 1;
  let lastNl = -1;
  for (let i = 0; i < clamped; i++) {
    if (text.charCodeAt(i) === 10) {
      line += 1;
      lastNl = i;
    }
  }
  return { line, col: clamped - lastNl };
}

/**
 * Checks Angular `.html` component templates for references to undeclared component properties
 * or methods using `wasmMod.get_angular_template_completions`.
 */
export function collectTemplateSemanticDiagnostics(
  files: Record<string, string>,
  wasmMod: any,
): WorkspaceCompilerDiagnostic[] {
  if (!wasmMod?.get_angular_template_completions) return [];
  const out: WorkspaceCompilerDiagnostic[] = [];
  const filesJson = JSON.stringify(files);

  // Collect custom `@Pipe({ name: '...' })` names across the workspace so `| myPipe` isn't flagged
  const workspacePipes = new Set<string>(BUILTIN_PIPES);
  for (const [p, src] of Object.entries(files)) {
    if (!p.endsWith('.ts')) continue;
    for (const pm of src.matchAll(/@Pipe\s*\(\s*\{[\s\S]*?name\s*:\s*['"]([^'"]+)['"]/g)) {
      workspacePipes.add(pm[1]);
    }
  }

  for (const [htmlPath, html] of Object.entries(files)) {
    if (!htmlPath.endsWith('.html') || htmlPath === '/src/index.html') continue;
    const tsGuess = htmlPath.replace(/\.html$/, '.ts');
    const tsCode = files[tsGuess] || '';
    // Skip semantic member check if component inherits from a base class (`extends ...`)
    if (/\bexport\s+class\s+\w+\s+extends\b/.test(tsCode)) continue;

    let knownMembers: Set<string>;
    try {
      const parsed = JSON.parse(wasmMod.get_angular_template_completions(filesJson, htmlPath));
      const members: Array<{ name: string }> = parsed?.members ?? [];
      if (members.length === 0 && !tsCode.includes('export class ')) continue;
      knownMembers = new Set(members.map((m) => m.name));
      // Also capture getters / setters (`get foo()`, `set foo(...)`) and constructor parameter properties
      for (const gm of tsCode.matchAll(/\b(?:get|set)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*\(/g)) {
        knownMembers.add(gm[1]);
      }
      for (const cm of tsCode.matchAll(
        /\b(?:public|protected|private|readonly)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*[?:]/g,
      )) {
        knownMembers.add(cm[1]);
      }
    } catch {
      continue;
    }

    const classMatch = tsCode.match(/export\s+class\s+([A-Za-z0-9_$]+)/);
    const className = classMatch?.[1] || 'Component';
    const locals = collectTemplateLocals(html);
    const strippedHtml = html.replace(/<!--[\s\S]*?-->/g, (m) => ' '.repeat(m.length));

    const exprSpans: Array<{ expr: string; startOffset: number }> = [];
    // 1. Interpolations `{{ ... }}`
    for (const im of strippedHtml.matchAll(/\{\{([\s\S]*?)\}\}/g)) {
      exprSpans.push({ expr: im[1], startOffset: (im.index ?? 0) + 2 });
    }
    // 2. Property / event / two-way bindings `[prop]="..."`, `(click)="..."`, `[(ngModel)]="..."`
    for (const bm of strippedHtml.matchAll(/(?:\[[A-Za-z0-9_$.-]+\]|\([A-Za-z0-9_$.-]+\)|\[\([A-Za-z0-9_$.-]+\)\])\s*=\s*"([^"]*)"/g)) {
      const full = bm[0];
      const valOffset = full.lastIndexOf('"' + bm[1] + '"') + 1;
      exprSpans.push({ expr: bm[1], startOffset: (bm.index ?? 0) + valOffset });
    }
    // 3. `@if (...)` / `@else if (...)` / `@switch (...)`
    for (const cm of strippedHtml.matchAll(/@(?:else\s+)?(?:if|switch)\s*\(([^)]*)\)/g)) {
      const parenIdx = cm[0].indexOf('(') + 1;
      const condPart = cm[1].split(';')[0];
      exprSpans.push({ expr: condPart, startOffset: (cm.index ?? 0) + parenIdx });
    }

    for (const span of exprSpans) {
      const masked = stripStringLiterals(span.expr);
      const identRe = /[A-Za-z_$][A-Za-z0-9_$]*/g;
      let idMatch: RegExpExecArray | null;
      while ((idMatch = identRe.exec(masked)) !== null) {
        const ident = idMatch[0];
        const idx = idMatch.index;
        if (TEMPLATE_GLOBALS.has(ident) || locals.has(ident) || knownMembers.has(ident)) continue;

        const before = masked.slice(0, idx).trimEnd();
        const after = masked.slice(idx + ident.length).trimStart();
        // Member access (`obj.prop`, `obj?.prop`, `obj!.prop`)
        if (before.endsWith('.') || before.endsWith('?.') || before.endsWith('!.')) continue;
        // Pipe name (`val | date` or `val | customPipe`) — single `|` (not `||`)
        if (before.endsWith('|') && !before.endsWith('||')) {
          if (workspacePipes.has(ident)) continue;
        }
        // Object literal key (`{ exact: true }` or `{ active: isOpen() }`)
        if (after.startsWith(':') && (before.endsWith('{') || before.endsWith(','))) continue;

        const absOffset = span.startOffset + idx;
        const startPos = offsetToLineCol1Based(html, absOffset);
        out.push({
          file: htmlPath,
          line: startPos.line,
          col: startPos.col,
          endLine: startPos.line,
          endCol: startPos.col + ident.length,
          code: 8000,
          category: 'error',
          message: `Property '${ident}' does not exist on type '${className}'.`,
        });
      }
    }
  }

  return out;
}

export function projectDiagnosticsToMonaco(
  monacoApi: any,
  getOrCreateModel: (path: string) => any,
  files: Record<string, string>,
  existingModels: Map<string, any>,
  diagnostics: WorkspaceCompilerDiagnostic[],
): number {
  if (!monacoApi?.editor?.setModelMarkers) return 0;

  const byFile = new Map<string, any[]>();
  const errSeverity = monacoApi.MarkerSeverity?.Error ?? 8;
  const warnSeverity = monacoApi.MarkerSeverity?.Warning ?? 4;

  for (const d of diagnostics) {
    if (!d.file) continue;
    const normPath = d.file.startsWith('/') ? d.file : `/${d.file}`;
    if (!(normPath in files)) continue;
    const startLine = Math.max(1, Number(d.line || 1));
    const startCol = Math.max(1, Number(d.col || 1));
    const endLine = Math.max(startLine, Number(d.endLine || startLine));
    const endCol = Math.max(
      endLine === startLine ? startCol + 1 : 1,
      Number(d.endCol || startCol + 1),
    );
    const list = byFile.get(normPath) ?? [];
    list.push({
      severity: d.category === 'warning' ? warnSeverity : errSeverity,
      message: d.message,
      code: d.code ? `NG${d.code}` : 'ngrs',
      source: 'ngrs',
      startLineNumber: startLine,
      startColumn: startCol,
      endLineNumber: endLine,
      endColumn: endCol,
    });
    byFile.set(normPath, list);
  }

  // Clear markers on all currently instantiated models that no longer have diagnostics
  for (const [path, model] of existingModels.entries()) {
    if (!byFile.has(path) && model && !model.isDisposed?.()) {
      monacoApi.editor.setModelMarkers(model, 'ngrs', []);
    }
  }

  let totalMarkers = 0;
  for (const [path, markers] of byFile.entries()) {
    const model = getOrCreateModel(path);
    if (model && !model.isDisposed?.()) {
      monacoApi.editor.setModelMarkers(model, 'ngrs', markers);
      totalMarkers += markers.length;
    }
  }
  return totalMarkers;
}
