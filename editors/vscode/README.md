# `ngrs` — Rust Angular Language Service (`ngrs lsp`)

[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/language-server)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

100% Rust Angular Language Server (LSP 3.17 + Angular Protocol Extensions over stdio) powered in-process by `ngrs_ngtsc` (`NgCompiler` + `TemplateTypeChecker` + `SymbolBuilder` + `CompletionEngine` + `tsrs_checker`) with **1:1 feature parity** with `@angular/language-service`:

- **Live Incremental TCB Diagnostics (`textDocument/publishDiagnostics`)**: Real-time Angular template (`NG8001`–`NG8119`), TypeScript semantic, and `@deprecated` (`TS6385` `DiagnosticTag.Deprecated`) diagnostics across `.html`, inline `template: \`...\``, and `@Directive`/`@Component` `host` bindings using `IncrementalResource` & `IncrementalTypeScript` updates.
- **Full TCB Completions & Auto-Import (`completion` + `completionItem/resolve`)**: Deep dotted/chained expressions (`user().profile?.city.`), string union literals, `[input]` / `(output)` / `[(twoWay)]` / `*structural` / DOM schema attributes, `@if`/`@for`/`@switch`/`@defer`/`@let` blocks, `templateUrl`/`styleUrl` file paths, and automatic `imports: [...]` + ES `import` insertion for out-of-scope components, directives, and pipes.
- **Hover (`quick_info`), Go to Definition, Go to Type Definition (`typeDefinition`) & Overloaded Signature Help**: Full TypeScript types, JSDoc + `@deprecated` tags, built-in `@defer`/`@for` documentation, and `templateUrl`/`styleUrl` navigation.
- **Symbol-Exact References & Rename (`references`, `prepareRename`, `rename`)**: AST-exact cross-file renames across `.ts`, `.html`, inline templates, and host bindings — handling aliased `@Input('alias')`, component tag selectors (`<app-card>`), `@Pipe` names, and local `#ref` / `@let` variables without ever touching comments or unrelated strings.
- **All 5 CodeFixes + Signal Call Fix + `source.fixAll`**:
  1. `NG8001` / `NG8002` / `NG8004` — Auto-import Standalone or `NgModule` directives, components & pipes
  2. `NG8101` — Fix invalid banana-in-box (`([x])` -> `[(x)]`)
  3. `TS2339` / `TS2551` — Fix spelling typo or generate missing property, `signal(...)`, or method on component
  4. `NG8008` — Insert missing required inputs (`[reqInput]=""`)
  5. `NG8113` — Remove unused standalone imports (single & Fix-All)
  6. `NG8109` — Invoke signal with `()`
- **All 8 Signal Refactorings (`refactor.rewrite`)**: Convert individual or full-class `@Input()`s to `input()` / `input.required()` and `@ViewChild` / `@ViewChildren` / `@ContentChild` / `@ContentChildren` queries to `viewChild()` / `viewChildren()` / `contentChild()` / `contentChildren()`, automatically updating `.ts` and template reads to `()`.
- **Rich Editor UX & Custom Angular Commands**: Type-driven Inlay Hints (`: User`, `: number`, `: PointerEvent`), Semantic Tokens, Document Symbols, Folding Ranges, Linked Tag Editing, Smart Selection, `"Used as templateUrl in ..."` CodeLens, Inline Template TextMate Grammar Injection, **View Typecheck Block** (`ngrs.openTcb`), and **Go to Component / Template**.

## Editor Setup

### VS Code / Cursor
1. Install `@ngrs/language-server` (or `@ngrs/build`) in your Angular / Nx workspace (`npm install -D @ngrs/language-server`) — zero Rust toolchain required! The extension automatically walks workspace and monorepo parent directories to locate `node_modules/@ngrs/language-server`, `node_modules/@ngrs/build`, or a native `ngrs` binary on `PATH`.
2. Install the prebuilt `ngrs-angular-vscode.vsix` from [GitHub Releases](https://github.com/truonglv95/ngrs/releases).

### Neovim (`nvim-lspconfig`)
```lua
vim.lsp.config('ngrs', {
  cmd = { 'ngrs', 'lsp' },
  filetypes = { 'html', 'typescript' },
  root_markers = { 'angular.json', 'nx.json', 'tsconfig.json' },
})
vim.lsp.enable('ngrs')
```

### Zed (`settings.json`)
```json
{
  "lsp": {
    "ngrs": {
      "binary": { "path": "ngrs", "arguments": ["lsp"] }
    }
  }
}
```
