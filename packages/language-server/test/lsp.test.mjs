import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { getVersion } from '../src/index.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LSP_BIN = path.resolve(__dirname, '..', 'bin', 'ngrs-lsp.mjs');

function encodeRpc(msg) {
  const json = JSON.stringify(msg);
  return `Content-Length: ${Buffer.byteLength(json, 'utf8')}\r\n\r\n${json}`;
}

function runLspSession(messages) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [LSP_BIN, '--stdio'], {
      stdio: ['pipe', 'pipe', 'pipe'],
    });

    const responses = [];
    let buf = Buffer.alloc(0);
    let stderr = '';

    child.stdout.on('data', (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      while (true) {
        const headerEnd = buf.indexOf('\r\n\r\n');
        if (headerEnd === -1) break;
        const header = buf.subarray(0, headerEnd).toString('utf8');
        const m = /Content-Length:\s*(\d+)/i.exec(header);
        if (!m) break;
        const len = Number(m[1]);
        const bodyStart = headerEnd + 4;
        if (buf.length < bodyStart + len) break;
        const body = buf.subarray(bodyStart, bodyStart + len).toString('utf8');
        buf = buf.subarray(bodyStart + len);
        responses.push(JSON.parse(body));
      }
    });

    child.stderr.on('data', (chunk) => {
      stderr += chunk.toString('utf8');
    });

    child.on('error', reject);
    child.on('exit', (code) => {
      resolve({ exitCode: code ?? 0, responses, stderr });
    });

    for (const msg of messages) {
      child.stdin.write(encodeRpc(msg));
    }
    child.stdin.end();
  });
}

test('@ngrs/language-server CLI --version, --help, getVersion(), and clean stdio lifecycle', async () => {
  const ver = getVersion();
  assert.match(ver, /^\d+\.\d+\.\d+/);

  const verCli = spawnSync(process.execPath, [LSP_BIN, '--version'], { encoding: 'utf8' });
  assert.equal(verCli.status, 0);
  assert.equal(verCli.stdout.trim(), ver);

  const helpCli = spawnSync(process.execPath, [LSP_BIN, '--help'], { encoding: 'utf8' });
  assert.equal(helpCli.status, 0);
  assert.match(helpCli.stdout, /ngrs-lsp v/);
  assert.match(helpCli.stdout, /--stdio/);

  const { exitCode, responses } = await runLspSession([
    {
      jsonrpc: '2.0',
      id: 1,
      method: 'initialize',
      params: { processId: process.pid, rootUri: null, capabilities: {} },
    },
    { jsonrpc: '2.0', method: 'initialized', params: {} },
    { jsonrpc: '2.0', id: 2, method: 'shutdown', params: null },
    { jsonrpc: '2.0', method: 'exit', params: null },
  ]);

  assert.equal(exitCode, 0);
  const initRes = responses.find((r) => r.id === 1);
  assert.ok(initRes?.result?.capabilities?.completionProvider);
  assert.equal(initRes?.result?.capabilities?.hoverProvider, true);
  assert.equal(initRes?.result?.capabilities?.definitionProvider, true);
  assert.equal(initRes?.result?.capabilities?.referencesProvider, true);
  assert.equal(initRes?.result?.capabilities?.renameProvider !== undefined, true);
  assert.equal(initRes?.result?.serverInfo?.name, 'ngrs-lsp');
});

test('@ngrs/language-server full Angular LSP protocol over stdio: diagnostics, completion, hover, definition, references, rename, codeAction, signatureHelp, symbols, folding, semanticTokens & inlayHints', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-lsp-e2e-'));
  try {
    const srcDir = path.join(tmpDir, 'src');
    const coreDir = path.join(tmpDir, 'node_modules', '@angular', 'core');
    await fs.mkdir(srcDir, { recursive: true });
    await fs.mkdir(coreDir, { recursive: true });

    await fs.writeFile(
      path.join(coreDir, 'package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', types: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'index.d.ts'),
      [
        'export interface Component { selector?: string; standalone?: boolean; imports?: any[]; template?: string; templateUrl?: string; }',
        'export declare function Component(m: Component): ClassDecorator;',
        'export declare function Input(): PropertyDecorator;',
        'export declare function Output(): PropertyDecorator;',
        'export declare class EventEmitter<T = any> { emit(v?: T): void; }',
      ].join('\n'),
      'utf8',
    );

    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.app.json'),
      JSON.stringify(
        {
          compilerOptions: {
            target: 'ES2022',
            module: 'ES2022',
            moduleResolution: 'bundler',
            experimentalDecorators: true,
          },
          angularCompilerOptions: {
            strictTemplates: true,
          },
          files: ['src/app.component.ts', 'src/user-card.component.ts'],
        },
        null,
        2,
      ),
      'utf8',
    );

    const cardTsPath = path.join(srcDir, 'user-card.component.ts');
    const cardTsText = [
      "import { Component, Input, Output, EventEmitter } from '@angular/core';",
      '',
      '@Component({',
      "  selector: 'app-user-card',",
      '  standalone: true,',
      '  template: `<div>{{ label }}</div>`,',
      '})',
      'export class UserCardComponent {',
      "  @Input() label: string = '';",
      '  @Output() saved = new EventEmitter<string>();',
      '}',
      '',
    ].join('\n');
    await fs.writeFile(cardTsPath, cardTsText, 'utf8');

    const appTsPath = path.join(srcDir, 'app.component.ts');
    const appTsWithoutImport = [
      "import { Component } from '@angular/core';",
      '',
      '@Component({',
      "  selector: 'app-root',",
      '  standalone: true,',
      '  imports: [],',
      "  templateUrl: './app.component.html',",
      '})',
      'export class AppComponent {',
      "  readonly title: string = 'Hello LSP';",
      "  readonly items: string[] = ['a', 'b'];",
      '  onSave(name: string, force: boolean): void {}',
      '}',
      '',
    ].join('\n');
    await fs.writeFile(appTsPath, appTsWithoutImport, 'utf8');

    const appHtmlPath = path.join(srcDir, 'app.component.html');
    const appHtmlText = [
      '<h1>{{ title }}</h1>',
      '@for (item of items; track item) {',
      '  <app-user-card [label]="item" (saved)="onSave(item, true)"></app-user-card>',
      '}',
      '@',
    ].join('\n');
    await fs.writeFile(appHtmlPath, appHtmlText, 'utf8');

    const rootUri = pathToFileURL(tmpDir).href;
    const htmlUri = pathToFileURL(appHtmlPath).href;
    const tsUri = pathToFileURL(appTsPath).href;
    const cardUri = pathToFileURL(cardTsPath).href;

    const { exitCode, responses } = await runLspSession([
      {
        jsonrpc: '2.0',
        id: 1,
        method: 'initialize',
        params: { processId: process.pid, rootUri, capabilities: {} },
      },
      { jsonrpc: '2.0', method: 'initialized', params: {} },
      {
        jsonrpc: '2.0',
        method: 'textDocument/didOpen',
        params: {
          textDocument: { uri: htmlUri, languageId: 'html', version: 1, text: appHtmlText },
        },
      },
      // Completion on `<app-user-card [label]`
      {
        jsonrpc: '2.0',
        id: 2,
        method: 'textDocument/completion',
        params: { textDocument: { uri: htmlUri }, position: { line: 2, character: 18 } },
      },
      // Completion on `@` control-flow trigger
      {
        jsonrpc: '2.0',
        id: 3,
        method: 'textDocument/completion',
        params: { textDocument: { uri: htmlUri }, position: { line: 4, character: 1 } },
      },
      // Hover on `[label]`
      {
        jsonrpc: '2.0',
        id: 4,
        method: 'textDocument/hover',
        params: { textDocument: { uri: htmlUri }, position: { line: 2, character: 18 } },
      },
      // Definition on `<app-user-card>`
      {
        jsonrpc: '2.0',
        id: 5,
        method: 'textDocument/definition',
        params: { textDocument: { uri: htmlUri }, position: { line: 2, character: 6 } },
      },
      // SignatureHelp inside `onSave(item, true)`
      {
        jsonrpc: '2.0',
        id: 6,
        method: 'textDocument/signatureHelp',
        params: { textDocument: { uri: htmlUri }, position: { line: 2, character: 54 } },
      },
      // Cross-file References on `title`
      {
        jsonrpc: '2.0',
        id: 7,
        method: 'textDocument/references',
        params: {
          textDocument: { uri: htmlUri },
          position: { line: 0, character: 8 },
          context: { includeDeclaration: true },
        },
      },
      // Cross-file Rename `title` -> `pageTitle`
      {
        jsonrpc: '2.0',
        id: 8,
        method: 'textDocument/rename',
        params: {
          textDocument: { uri: htmlUri },
          position: { line: 0, character: 8 },
          newName: 'pageTitle',
        },
      },
      // CodeAction quick-fix for NG8001 missing standalone import
      {
        jsonrpc: '2.0',
        id: 9,
        method: 'textDocument/codeAction',
        params: {
          textDocument: { uri: htmlUri },
          range: { start: { line: 2, character: 2 }, end: { line: 2, character: 16 } },
          context: {
            diagnostics: [
              {
                code: 'NG8001',
                message: "'app-user-card' is not a known element",
                range: { start: { line: 2, character: 2 }, end: { line: 2, character: 16 } },
              },
            ],
          },
        },
      },
      // DocumentSymbols, FoldingRanges, LinkedEditingRange, SemanticTokens, InlayHints
      {
        jsonrpc: '2.0',
        id: 10,
        method: 'textDocument/documentSymbol',
        params: { textDocument: { uri: htmlUri } },
      },
      {
        jsonrpc: '2.0',
        id: 11,
        method: 'textDocument/foldingRange',
        params: { textDocument: { uri: htmlUri } },
      },
      {
        jsonrpc: '2.0',
        id: 12,
        method: 'textDocument/linkedEditingRange',
        params: { textDocument: { uri: htmlUri }, position: { line: 2, character: 6 } },
      },
      {
        jsonrpc: '2.0',
        id: 13,
        method: 'textDocument/semanticTokens/full',
        params: { textDocument: { uri: htmlUri } },
      },
      {
        jsonrpc: '2.0',
        id: 14,
        method: 'textDocument/inlayHint',
        params: { textDocument: { uri: htmlUri } },
      },
      // Inline template hover in `user-card.component.ts` (`{{ label }}`)
      {
        jsonrpc: '2.0',
        id: 15,
        method: 'textDocument/hover',
        params: { textDocument: { uri: cardUri }, position: { line: 5, character: 22 } },
      },
      { jsonrpc: '2.0', id: 99, method: 'shutdown', params: null },
      { jsonrpc: '2.0', method: 'exit', params: null },
    ]);

    assert.equal(exitCode, 0);
    const byId = (id) => responses.find((m) => m.id === id);

    // Verify published diagnostics caught NG8001 on `<app-user-card>`
    const diagNotifications = responses.filter(
      (m) => m.method === 'textDocument/publishDiagnostics' && m.params?.uri === htmlUri,
    );
    assert.ok(diagNotifications.length >= 1, 'Expected publishDiagnostics notification for HTML');
    const allDiagCodes = diagNotifications.flatMap((n) =>
      (n.params?.diagnostics || []).map((d) => String(d.code)),
    );
    assert.ok(
      allDiagCodes.some((c) => c.includes('8001')),
      `Expected NG8001 diagnostic in: ${JSON.stringify(diagNotifications)}`,
    );

    // 2. Attribute completions include `[label]` and `(saved)`
    const attrLabels = (byId(2)?.result || []).map((i) => i.label);
    assert.ok(attrLabels.includes('[label]'), `Missing [label] in ${attrLabels}`);
    assert.ok(attrLabels.includes('(saved)'), `Missing (saved) in ${attrLabels}`);

    // 3. Control-flow completions include `@if` and `@for`
    const cfLabels = (byId(3)?.result || []).map((i) => i.label);
    assert.ok(cfLabels.includes('@if'));
    assert.ok(cfLabels.includes('@for'));

    // 4. Hover on `[label]`
    const hoverText = byId(4)?.result?.contents?.value || '';
    assert.match(hoverText, /UserCardComponent\.label/);

    // 5. Go-to-Definition on `<app-user-card>` jumps to `user-card.component.ts`
    const defResult = byId(5)?.result;
    const defUri = Array.isArray(defResult) ? defResult[0]?.uri : defResult?.uri;
    assert.equal(defUri, cardUri);

    // 6. SignatureHelp activeParameter = 1 (`force: boolean`)
    assert.equal(byId(6)?.result?.activeParameter, 1);

    // 7. Cross-file References finds both `.html` and `.ts`
    const refUris = (byId(7)?.result || []).map((loc) => loc.uri);
    assert.ok(refUris.includes(htmlUri), `Expected HTML uri in references: ${refUris}`);
    assert.ok(refUris.includes(tsUri), `Expected TS uri in references: ${refUris}`);

    // 8. Cross-file Rename edits both `.html` and `.ts`
    const changes = byId(8)?.result?.changes || {};
    assert.ok(Array.isArray(changes[htmlUri]) && changes[htmlUri].length >= 1);
    assert.ok(Array.isArray(changes[tsUri]) && changes[tsUri].length >= 1);
    assert.equal(changes[htmlUri][0].newText, 'pageTitle');

    // 9. CodeAction offers auto-import for UserCardComponent
    const codeActions = byId(9)?.result || [];
    assert.ok(codeActions.length >= 1, 'Expected auto-import CodeAction for NG8001');
    assert.ok(
      codeActions.some((ca) => JSON.stringify(ca).includes('UserCardComponent')),
      `Expected UserCardComponent in codeActions: ${JSON.stringify(codeActions)}`,
    );

    // 10-15. Symbols, Folding, LinkedEditing, SemanticTokens, InlayHints, Inline Hover
    assert.ok(Array.isArray(byId(10)?.result) && byId(10).result.length >= 1);
    assert.ok(Array.isArray(byId(11)?.result) && byId(11).result.length >= 1);
    assert.equal(byId(12)?.result?.ranges?.length, 2);
    assert.ok(Array.isArray(byId(13)?.result?.data) && byId(13).result.data.length > 0);
    assert.ok(Array.isArray(byId(14)?.result));
    const inlineHover = byId(15)?.result?.contents?.value || '';
    assert.match(inlineHover, /label/);
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test('@ngrs/language-server updates diagnostics live on textDocument/didChange when template error is introduced and fixed', async () => {
  const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'ngrs-lsp-didchange-'));
  try {
    const srcDir = path.join(tmpDir, 'src');
    const coreDir = path.join(tmpDir, 'node_modules', '@angular', 'core');
    await fs.mkdir(srcDir, { recursive: true });
    await fs.mkdir(coreDir, { recursive: true });

    await fs.writeFile(
      path.join(coreDir, 'package.json'),
      JSON.stringify({ name: '@angular/core', version: '21.0.0', types: './index.d.ts' }),
      'utf8',
    );
    await fs.writeFile(
      path.join(coreDir, 'index.d.ts'),
      'export interface Component { selector?: string; standalone?: boolean; template?: string; templateUrl?: string; }\nexport declare function Component(m: Component): ClassDecorator;\n',
      'utf8',
    );
    await fs.writeFile(
      path.join(tmpDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'ES2022',
          module: 'ES2022',
          moduleResolution: 'bundler',
          experimentalDecorators: true,
          strict: true,
        },
        angularCompilerOptions: { strictTemplates: true },
        files: ['src/counter.component.ts'],
      }),
      'utf8',
    );

    const tsPath = path.join(srcDir, 'counter.component.ts');
    const htmlPath = path.join(srcDir, 'counter.component.html');
    await fs.writeFile(
      tsPath,
      `import { Component } from '@angular/core';\n@Component({ selector: 'app-counter', standalone: true, templateUrl: './counter.component.html' })\nexport class CounterComponent { count = 42; }\n`,
      'utf8',
    );
    await fs.writeFile(htmlPath, '<p>{{ unknownProp }}</p>\n', 'utf8');

    const rootUri = pathToFileURL(tmpDir).href;
    const htmlUri = pathToFileURL(htmlPath).href;

    const { exitCode, responses } = await runLspSession([
      { jsonrpc: '2.0', id: 1, method: 'initialize', params: { rootUri, capabilities: {} } },
      { jsonrpc: '2.0', method: 'initialized', params: {} },
      {
        jsonrpc: '2.0',
        method: 'textDocument/didOpen',
        params: {
          textDocument: {
            uri: htmlUri,
            languageId: 'html',
            version: 1,
            text: '<p>{{ unknownProp }}</p>\n',
          },
        },
      },
      {
        jsonrpc: '2.0',
        method: 'textDocument/didChange',
        params: {
          textDocument: { uri: htmlUri, version: 2 },
          contentChanges: [{ text: '<p>{{ count }}</p>\n' }],
        },
      },
      { jsonrpc: '2.0', id: 2, method: 'shutdown', params: null },
      { jsonrpc: '2.0', method: 'exit', params: null },
    ]);

    assert.equal(exitCode, 0);
    const htmlDiags = responses.filter(
      (m) => m.method === 'textDocument/publishDiagnostics' && m.params?.uri === htmlUri,
    );
    assert.ok(htmlDiags.length >= 2, `Expected >=2 diagnostic updates, got ${htmlDiags.length}`);
    // First didOpen has an error for `unknownProp`
    assert.ok(htmlDiags[0].params.diagnostics.length >= 1);
    // Final didChange fixes template to `{{ count }}` -> 0 errors!
    const lastDiag = htmlDiags[htmlDiags.length - 1];
    assert.equal(
      lastDiag.params.diagnostics.length,
      0,
      `Expected 0 diagnostics after fix, got: ${JSON.stringify(lastDiag.params.diagnostics)}`,
    );
  } finally {
    await fs.rm(tmpDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
