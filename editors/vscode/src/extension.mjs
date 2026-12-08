import fs from 'node:fs';
import path from 'node:path';
import * as vscode from 'vscode';
import { LanguageClient, TransportKind } from 'vscode-languageclient/node';

const TCB_SCHEME = 'ngrs-tcb';

/** @type {LanguageClient | undefined} */
let client;
/** @type {vscode.StatusBarItem | undefined} */
let statusBarItem;
/** @type {vscode.OutputChannel | undefined} */
let outputChannel;

/** In-memory store backing `ngrs-tcb://` virtual TypeCheck Block preview documents. */
const tcbDocuments = new Map();
const tcbEmitter = new vscode.EventEmitter();

function makeNodeScriptExecutable(scriptPath, scriptArgs, displayLabel) {
  return {
    command: process.execPath,
    args: [scriptPath, ...scriptArgs],
    options: {
      env: {
        ...process.env,
        ELECTRON_RUN_AS_NODE: '1',
      },
    },
    label: displayLabel,
  };
}

function findBundledVsixNodeServer(extensionPath) {
  const serverDir = path.join(extensionPath, 'server');
  const entryScript = path.join(serverDir, 'ngrs-lsp.cjs');
  if (!fs.existsSync(entryScript)) {
    return null;
  }
  try {
    const hasAddon = fs.readdirSync(serverDir).some((f) => f.endsWith('.node'));
    if (hasAddon) {
      return makeNodeScriptExecutable(
        entryScript,
        ['--stdio'],
        'bundled zero-install ngrs-lsp (.node)',
      );
    }
  } catch {
    // Ignore missing server directory
  }
  return null;
}

function resolveLspExecutable(context) {
  const cfg = vscode.workspace.getConfiguration('ngrs.lsp');
  const configured = (cfg.get('path', '') || '').trim();
  if (configured && configured !== 'ngrs') {
    if (
      configured.endsWith('.mjs') ||
      configured.endsWith('.js') ||
      configured.endsWith('.cjs')
    ) {
      return makeNodeScriptExecutable(configured, ['--stdio'], `node ${configured}`);
    }
    return { command: configured, args: ['lsp'], label: `${configured} lsp` };
  }

  const isWin = process.platform === 'win32';
  const exeName = isWin ? 'ngrs.exe' : 'ngrs';

  // 1. Workspace local Cargo binary OR workspace npm N-API packages (`@ngrs/language-server` / `@ngrs/build`),
  //    walking up parent directories so opening a sub-project inside an Nx/pnpm/npm monorepo finds root `node_modules`
  //    and honors the workspace-pinned `@ngrs/*` version!
  for (const folder of vscode.workspace.workspaceFolders || []) {
    let cur = folder.uri.fsPath;
    for (let depth = 0; depth < 6 && cur; depth++) {
      for (const nativeCand of [
        path.join(cur, 'target', 'release', exeName),
        path.join(cur, 'target', 'debug', exeName),
      ]) {
        if (fs.existsSync(nativeCand)) {
          return { command: nativeCand, args: ['lsp'], label: `${nativeCand} lsp` };
        }
      }

      for (const [scriptRel, scriptArgs] of [
        [path.join('node_modules', '@ngrs', 'language-server', 'bin', 'ngrs-lsp.mjs'), ['--stdio']],
        [path.join('packages', 'language-server', 'bin', 'ngrs-lsp.mjs'), ['--stdio']],
        [path.join('node_modules', '@ngrs', 'build', 'bin', 'ngrs.mjs'), ['lsp']],
        [path.join('packages', 'build', 'bin', 'ngrs.mjs'), ['lsp']],
      ]) {
        const absScript = path.join(cur, scriptRel);
        if (fs.existsSync(absScript)) {
          return makeNodeScriptExecutable(
            absScript,
            scriptArgs,
            `${scriptRel} ${scriptArgs.join(' ')}`,
          );
        }
      }

      const parent = path.dirname(cur);
      if (!parent || parent === cur) break;
      cur = parent;
    }
  }

  // 2. Zero-install bundled binary or embedded N-API `.node` server inside platform-specific VSIX!
  //    Works on ANY Angular repository without `@ngrs/*` in `node_modules` and without global `node` on PATH!
  const extCandidates = [
    path.join(
      context.extensionPath,
      'bin',
      `ngrs-${process.platform}-${process.arch}${isWin ? '.exe' : ''}`,
    ),
    path.join(context.extensionPath, 'bin', exeName),
  ];
  for (const cand of extCandidates) {
    if (fs.existsSync(cand)) {
      return { command: cand, args: ['lsp'], label: `${cand} lsp` };
    }
  }

  const bundledNodeServer = findBundledVsixNodeServer(context.extensionPath);
  if (bundledNodeServer) {
    return bundledNodeServer;
  }

  const fallback = configured || 'ngrs';
  return { command: fallback, args: ['lsp'], label: `${fallback} lsp` };
}

function readInitializationOptions() {
  const cfg = vscode.workspace.getConfiguration('ngrs.lsp');
  return {
    strictTemplates: cfg.get('strictTemplates', false),
    inlayHints: cfg.get('inlayHints', true),
    codeLens: cfg.get('codeLens', true),
    lint: cfg.get('lint', true),
    lintRules: cfg.get('lintRules', {}),
    format: cfg.get('format', true),
    suppressDiagnosticCodes: cfg.get('suppressDiagnosticCodes', []),
  };
}

async function openLocation(uriStr, rangeObj) {
  const uri = vscode.Uri.parse(uriStr);
  const doc = await vscode.workspace.openTextDocument(uri);
  const start = new vscode.Position(
    rangeObj?.start?.line ?? 0,
    rangeObj?.start?.character ?? 0,
  );
  const end = new vscode.Position(
    rangeObj?.end?.line ?? start.line,
    rangeObj?.end?.character ?? start.character,
  );
  const selection = new vscode.Range(start, end);
  await vscode.window.showTextDocument(doc, { selection, preview: true });
}

async function startLanguageClient(context) {
  const cfg = vscode.workspace.getConfiguration('ngrs.lsp');
  if (!cfg.get('enable', true)) {
    if (statusBarItem) {
      statusBarItem.text = '$(circle-slash) Angular (ngrs disabled)';
    }
    return;
  }

  const resolved = resolveLspExecutable(context);
  const execSpec = {
    command: resolved.command,
    args: resolved.args,
    ...(resolved.options ? { options: resolved.options } : {}),
    transport: TransportKind.stdio,
  };
  const serverOptions = {
    run: execSpec,
    debug: execSpec,
  };

  const clientOptions = {
    documentSelector: [
      { scheme: 'file', language: 'html' },
      { scheme: 'file', language: 'typescript' },
    ],
    initializationOptions: readInitializationOptions(),
    outputChannel,
    synchronize: {
      configurationSection: 'ngrs.lsp',
      fileEvents: vscode.workspace.createFileSystemWatcher('**/*.{ts,html,scss,css,json}'),
    },
  };

  client = new LanguageClient(
    'ngrsAngularLsp',
    'ngrs Angular Language Server',
    serverOptions,
    clientOptions,
  );

  if (statusBarItem) {
    statusBarItem.text = '$(sync~spin) Angular (ngrs)';
    statusBarItem.show();
  }

  try {
    await client.start();
    if (statusBarItem) {
      statusBarItem.text = '$(zap) Angular (ngrs)';
      statusBarItem.tooltip = `Rust Angular Language Server running (${resolved.label}) — Click to restart`;
    }
  } catch (err) {
    if (statusBarItem) {
      statusBarItem.text = '$(error) Angular (ngrs)';
    }
    vscode.window.showWarningMessage(
      `ngrs Angular Language Server failed to start ("${resolved.label}"). Install @ngrs/language-server (or @ngrs/build) or set "ngrs.lsp.path". (${err?.message || err})`,
    );
  }
}

export function activate(context) {
  outputChannel = vscode.window.createOutputChannel('ngrs Angular Language Server');
  statusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
  statusBarItem.command = 'ngrs.restartServer';
  context.subscriptions.push(outputChannel, statusBarItem);

  // Virtual document provider for `angular/getTcb` ("View Typecheck Block")
  context.subscriptions.push(
    vscode.workspace.registerTextDocumentContentProvider(TCB_SCHEME, {
      onDidChange: tcbEmitter.event,
      provideTextDocumentContent(uri) {
        return tcbDocuments.get(uri.toString()) ?? '// No TypeCheck Block available';
      },
    }),
  );

  // Internal command invoked by CodeLens (`Used as templateUrl in AppComponent`)
  context.subscriptions.push(
    vscode.commands.registerCommand('ngrs.goToLocation', async (uriStr, rangeObj) => {
      if (uriStr) {
        await openLocation(uriStr, rangeObj);
      }
    }),
  );

  // Command: View Typecheck Block (`angular/getTcb`)
  context.subscriptions.push(
    vscode.commands.registerCommand('ngrs.openTcb', async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || !client) return;
      const res = await client.sendRequest('angular/getTcb', {
        textDocument: { uri: editor.document.uri.toString() },
        position: {
          line: editor.selection.active.line,
          character: editor.selection.active.character,
        },
      });
      if (!res || !res.content) {
        vscode.window.showInformationMessage('No Angular Typecheck Block available at cursor.');
        return;
      }
      const virtualUri = vscode.Uri.parse(`${TCB_SCHEME}:${res.fileName || '/typecheck.ngtypecheck.ts'}`);
      tcbDocuments.set(virtualUri.toString(), res.content);
      tcbEmitter.fire(virtualUri);
      const doc = await vscode.workspace.openTextDocument(virtualUri);
      await vscode.languages.setTextDocumentLanguage(doc, 'typescript');
      const shown = await vscode.window.showTextDocument(doc, {
        viewColumn: vscode.ViewColumn.Beside,
        preview: true,
        preserveFocus: false,
      });
      if (Array.isArray(res.selections) && res.selections.length > 0) {
        shown.selections = res.selections.map(
          (r) =>
            new vscode.Selection(
              new vscode.Position(r.start.line, r.start.character),
              new vscode.Position(r.end.line, r.end.character),
            ),
        );
        shown.revealRange(shown.selections[0], vscode.TextEditorRevealType.InCenter);
      }
    }),
  );

  // Command: Go to Component (`angular/getComponentsWithTemplateFile`)
  context.subscriptions.push(
    vscode.commands.registerCommand('ngrs.goToComponentWithTemplateFile', async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || !client) return;
      const locs = await client.sendRequest('angular/getComponentsWithTemplateFile', {
        textDocument: { uri: editor.document.uri.toString() },
      });
      if (!Array.isArray(locs) || locs.length === 0) {
        vscode.window.showInformationMessage('No @Component found referencing this template.');
        return;
      }
      await openLocation(locs[0].uri, locs[0].range);
    }),
  );

  // Command: Go to Template (`angular/getTemplateLocationForComponent`)
  context.subscriptions.push(
    vscode.commands.registerCommand('ngrs.goToTemplateForComponent', async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || !client) return;
      const loc = await client.sendRequest('angular/getTemplateLocationForComponent', {
        textDocument: { uri: editor.document.uri.toString() },
        position: {
          line: editor.selection.active.line,
          character: editor.selection.active.character,
        },
      });
      if (!loc || !loc.uri) {
        vscode.window.showInformationMessage('No template found for @Component at cursor.');
        return;
      }
      await openLocation(loc.uri, loc.range);
    }),
  );

  // Command: Format Angular Template (`textDocument/formatting`)
  context.subscriptions.push(
    vscode.commands.registerCommand('ngrs.formatTemplate', async () => {
      await vscode.commands.executeCommand('editor.action.formatDocument');
    }),
  );

  // Command: Restart Language Server
  context.subscriptions.push(
    vscode.commands.registerCommand('ngrs.restartServer', async () => {
      if (client) {
        await client.stop();
        client = undefined;
      }
      await startLanguageClient(context);
    }),
  );

  startLanguageClient(context);

  context.subscriptions.push({
    dispose: () => {
      client?.stop();
    },
  });
}

export function deactivate() {
  if (!client) {
    return undefined;
  }
  return client.stop();
}
