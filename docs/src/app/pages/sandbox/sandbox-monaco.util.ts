/**
 * Monaco Editor TypeScript extraLibs synchronization (`package.json` `types` / `exports`)
 * and Angular HTML Template Language Service providers (`Definition`, `Hover`, `Completion`).
 */

export function syncSandboxMonacoExtraLibs(
  monacoApi: any,
  files: Record<string, string>,
  nodeModulesFiles: Record<string, string>,
): void {
  const tsDefaults = monacoApi?.languages?.typescript?.typescriptDefaults;
  if (!tsDefaults) return;
  try {
    tsDefaults.setEagerModelSync(true);

    let baseUrl = 'file:///';
    let userPaths: Record<string, string[]> = {};
    const tsconfigRaw = files['/tsconfig.json'];
    if (tsconfigRaw) {
      try {
        const parsed = JSON.parse(tsconfigRaw);
        const co = parsed?.compilerOptions;
        if (co?.baseUrl) {
          const cleaned = String(co.baseUrl).replace(/^\.\//, '').replace(/\/+$/, '');
          baseUrl = cleaned ? `file:///${cleaned}/` : 'file:///';
        }
        if (co?.paths && typeof co.paths === 'object') {
          userPaths = { ...co.paths };
        }
      } catch {}
    }

    const nm = nodeModulesFiles;
    const resolvedPaths: Record<string, string[]> = { ...userPaths };

    for (const [vfsPath, content] of Object.entries(nm)) {
      const pkgMatch = vfsPath.match(/^\/node_modules\/(@[^/]+\/[^/]+|[^/]+)\/package\.json$/);
      if (!pkgMatch) continue;
      const pkgName = pkgMatch[1];
      try {
        const pkgJson = JSON.parse(content);
        const rootTypes = pkgJson?.types || pkgJson?.typings;
        if (typeof rootTypes === 'string') {
          const full = `/node_modules/${pkgName}/${rootTypes.replace(/^\.\//, '')}`;
          if (full in nm) resolvedPaths[pkgName] = [full.replace(/^\/+/, '')];
        }
        const exps = pkgJson?.exports;
        if (exps && typeof exps === 'object') {
          for (const [subKey, val] of Object.entries<any>(exps)) {
            if (subKey.includes('*') || subKey.endsWith('.json') || subKey.endsWith('.css')) continue;
            const importSpec = subKey === '.' ? pkgName : `${pkgName}/${subKey.replace(/^\.\//, '')}`;
            const typesTarget =
              typeof val === 'object' && val
                ? val.types || val.typings || val.default?.types || val.import?.types
                : undefined;
            if (typeof typesTarget === 'string') {
              const full = `/node_modules/${pkgName}/${typesTarget.replace(/^\.\//, '')}`;
              if (full in nm) {
                resolvedPaths[importSpec] = [full.replace(/^\/+/, '')];
              }
            } else {
              const subClean = subKey.replace(/^\.\//, '');
              const candidate =
                subKey === '.'
                  ? `/node_modules/${pkgName}/index.d.ts`
                  : `/node_modules/${pkgName}/${subClean}/index.d.ts`;
              if (candidate in nm) {
                resolvedPaths[importSpec] = [candidate.replace(/^\/+/, '')];
              }
            }
          }
        }
      } catch {}
    }

    tsDefaults.setCompilerOptions({
      target: monacoApi.languages.typescript.ScriptTarget.ES2022,
      module: monacoApi.languages.typescript.ModuleKind.ESNext,
      moduleResolution: monacoApi.languages.typescript.ModuleResolutionKind.NodeJs,
      experimentalDecorators: true,
      allowNonTsExtensions: true,
      skipLibCheck: true,
      baseUrl,
      paths: resolvedPaths,
    });
    const libs: Array<{ content: string; filePath: string }> = [];
    for (const [p, content] of Object.entries(nm)) {
      if (p.endsWith('.d.ts') || p.endsWith('/package.json')) {
        libs.push({ content, filePath: `file://${p}` });
      }
    }
    for (const [p, content] of Object.entries(files)) {
      if (p.endsWith('.ts') || p.endsWith('.mts') || p.endsWith('.d.ts')) {
        libs.push({ content, filePath: `file://${p}` });
      }
    }
    tsDefaults.setExtraLibs(libs);
  } catch {}
}

export function registerSandboxHtmlLanguageProviders(
  monaco: any,
  deps: {
    getActivePath: () => string;
    getFiles: () => Record<string, string>;
    getWasmMod: () => any;
    resolveHtmlTarget: (
      htmlPath: string,
      line: number,
      col: number,
    ) => { path: string; line: number; col: number; lineText: string } | null;
  },
): void {
  if (!monaco?.languages) return;

  monaco.languages.registerDefinitionProvider('html', {
    provideDefinition: (model: any, position: any) => {
      const htmlPath = String(model.uri?.path || deps.getActivePath());
      const target = deps.resolveHtmlTarget(htmlPath, position.lineNumber, position.column);
      if (!target) return null;
      return {
        uri: monaco.Uri.parse(`file://${target.path}`),
        range: new monaco.Range(target.line, target.col, target.line, target.col + 1),
      };
    },
  });

  monaco.languages.registerHoverProvider('html', {
    provideHover: (model: any, position: any) => {
      const htmlPath = String(model.uri?.path || deps.getActivePath());
      const target = deps.resolveHtmlTarget(htmlPath, position.lineNumber, position.column);
      if (!target) return null;
      return {
        contents: [
          { value: `**${target.path}:${target.line}**` },
          { value: `\`\`\`ts\n${target.lineText}\n\`\`\`` },
        ],
      };
    },
  });

  monaco.languages.registerCompletionItemProvider('html', {
    triggerCharacters: ['.', '<', '@', '[', '('],
    provideCompletionItems: (model: any, position: any) => {
      const htmlPath = String(model.uri?.path || deps.getActivePath());
      const suggestions: any[] = [];
      const word = model.getWordUntilPosition(position);
      const range = new monaco.Range(
        position.lineNumber,
        word.startColumn,
        position.lineNumber,
        word.endColumn,
      );
      const wasmMod = deps.getWasmMod();
      if (wasmMod?.get_angular_template_completions) {
        try {
          const parsed = JSON.parse(
            wasmMod.get_angular_template_completions(JSON.stringify(deps.getFiles()), htmlPath),
          );
          for (const m of parsed?.members ?? []) {
            suggestions.push({
              label: m.name,
              kind: m.isMethod
                ? monaco.languages.CompletionItemKind.Method
                : monaco.languages.CompletionItemKind.Property,
              detail: m.detail,
              insertText: m.isMethod ? `${m.name}()` : m.name,
              range,
            });
          }
          for (const sel of parsed?.selectors ?? []) {
            const base = sel.path.split('/').pop() || sel.path;
            suggestions.push({
              label: sel.selector,
              kind: monaco.languages.CompletionItemKind.Class,
              detail: `${base} (${sel.className})`,
              insertText: sel.selector,
              range,
            });
          }
        } catch {}
      }
      for (const kw of ['@if', '@else', '@for', '@switch', '@case', '@defer', '@let']) {
        suggestions.push({
          label: kw,
          kind: monaco.languages.CompletionItemKind.Keyword,
          detail: 'Angular control flow',
          insertText: kw,
          range,
        });
      }
      return { suggestions };
    },
  });

  monaco.languages.registerDocumentFormattingEditProvider('html', {
    provideDocumentFormattingEdits: (model: any) => {
      const wasmMod = deps.getWasmMod();
      if (!wasmMod?.format_angular_html) return [];
      try {
        const current = model.getValue();
        const formatted = wasmMod.format_angular_html(current);
        if (typeof formatted === 'string' && formatted !== current) {
          return [{ range: model.getFullModelRange(), text: formatted }];
        }
      } catch {}
      return [];
    },
  });
}
