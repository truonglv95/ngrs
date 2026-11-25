# `ngrs` — Angular Compiler & CLI in Rust

`ngrs` is a native Rust Angular Ivy compiler (`@angular/compiler` + `@angular/compiler-cli`), CLI (`ngc` / `ng-xi18n`), and Node.js N-API toolchain powered in-process by **`tsrs`** (TypeScript 7 in Rust).

---

## Workspace Architecture

```text
ngrs/
├── crates/
│   ├── ngrs_compiler/   # Core Angular template, expression, CSS, i18n, Defer & Ivy R3 codegen
│   └── ngrs_ngtsc/      # Static TypeScript analysis, scope resolution, TCB template type-checking,
│                        # extended diagnostics, incremental graph, watch mode, xi18n & CLI driver
├── bins/
│   └── ngrs/            # Native `ngrs` CLI binary (`ngc` + `ng-xi18n` drop-in compatible)
└── napi/                # `ngrs_napi` Node.js / Vite / Bundler N-API native bindings (`cdylib`)
```

### Crate Overview

| Crate | Responsibility |
| :--- | :--- |
| **`ngrs_compiler`** | HTML/XML/ICU lexer & AST (`ml_parser`), Angular expression parser & validator (`expression_parser`), `ShadowCss` & CSS keyframes/variable scoping, `ConstantPool`, `SelectorMatcher`, XLIFF 1.2 / XLIFF 2.0 / XMB `i18n` pipeline, `@if`/`@for`/`@switch`/`@let`/`@defer` R3 AST, `TemplatePipeline` (70+ compilation phases), partial linker declarations (`ɵɵngDeclare*`), and JS emitter with source maps. |
| **`ngrs_ngtsc`** | Virtual & OS file systems (`tsrs_vfs`), TypeScript reflection (`TypeScriptReflectionHost`), static `PartialEvaluator`, `.d.ts` + local metadata & standalone/`NgModule` scope registries, all 6 Angular decorator handlers (`@Component`, `@Directive`, `@Pipe`, `@Injectable`, `@NgModule`, service DI), Type Check Block (`TCB`) synthesis & `TemplateTypeChecker`, 19 extended template diagnostics (`NG8101`–`NG8119`), HMR codegen, template indexer, API docs extractor, incremental dependency graph, Angular Ivy Linker (`linker`), `perform_compile`, `perform_watch`, `extract_i18n`, and `cli`. |
| **`ngrs` (`bins/ngrs`)** | Standalone native CLI executable supporting both drop-in `ngc` flags and explicit `compile`, `watch`, `xi18n`, and `link` subcommands. |
| **`ngrs_napi` (`napi/`)** | Zero-IPC Node.js N-API bindings exposing template compilation, CSS encapsulation shimming, in-memory multi-file compilation, on-disk `tsconfig.json` builds, `i18n` extraction, and native Angular Ivy linking (`needsLinking` / `linkFile`) for Vite/esbuild/Rspack/Rolldown/Webpack plugins. |

### Powered by `tsrs`

`ngrs_ngtsc` runs entirely in-process on top of `tsrs` (`7.1.0-beta.tsrs4`) with zero external `node` or `tsc` subprocesses:
- **`tsrs_parser` / `tsrs_scanner` / `tsrs_ast`** — ECMAScript & TypeScript AST parsing and synthetic Ivy AST construction.
- **`tsrs_binder` / `tsrs_checker` / `tsrs_compiler`** — Full TypeScript symbol binding and semantic type-checking over both user `.ts` files and generated `.ngtypecheck.ts` Type Check Blocks (including Signal inputs, generic directives, control-flow narrowing, and `@let` declarations).
- **`tsrs_tsoptions` / `tsrs_module` / `tsrs_vfs`** — `tsconfig.json` (`extends`, JSONC, globs) parsing, bundler/Node module resolution, and virtual/physical filesystem integration.
- **`tsrs_transformers` / `tsrs_declarations` / `tsrs_printer` / `tsrs_sourcemap`** — TypeScript decorator stripping, ES2022 type erasure, `.d.ts` declaration emission with `static ɵcmp` / `ɵdir` / `ɵpipe` / `ɵmod` / `ɵfac` type signatures, and source map generation.

---

## CLI Usage (`ngrs`)

`ngrs` accepts standard `ngc` flags directly as well as explicit subcommands (`compile`, `watch`, `xi18n`, `link`).

### Build an Angular Project (`full` Ivy mode)

```bash
# Drop-in ngc invocation
ngrs -p tsconfig.json

# Explicit subcommand with CLI overrides
ngrs compile ./tsconfig.app.json --outDir ./dist --declaration --sourceMap
```

### Type-Check Templates Without Emitting (`--noEmit`)

```bash
ngrs -p tsconfig.json --noEmit
```

Runs full TypeScript + Angular TCB template type-checking and extended diagnostics (`NG8xxx`), formatting diagnostics with file/line/column code frames and returning exit code `1` on errors without writing output files.

### Incremental Watch Mode (`-w` / `watch`)

```bash
ngrs -p tsconfig.json -w
# or
ngrs watch ./tsconfig.app.json
```

Watches `.ts`, `.html`, `.css`/`.scss`, and `tsconfig.json` files via OS file notifications (`notify`), debouncing bursts and incrementally reusing `NgCompiler` analysis and semantic dependency state.

### Extract `i18n` Messages (`xi18n`)

```bash
# Extract XLIFF 1.2 (default), XLIFF 2.0 (xlf2), or XMB (xmb)
ngrs xi18n -p tsconfig.json --i18nFormat xlf2 --outFile messages.xlf --locale en-US
```

### Link Partially Compiled Angular Libraries (`link`)

Links partially compiled Angular Ivy `.js` / `.mjs` packages (`ɵɵngDeclareComponent`, `ɵɵngDeclareDirective`, `ɵɵngDeclarePipe`, `ɵɵngDeclareInjectable`, `ɵɵngDeclareNgModule`, `ɵɵngDeclareFactory`, etc.) into finalized `ɵɵdefine*` Ivy runtime definitions without Babel:

```bash
# Link a single .mjs/.js file into an output file
ngrs link ./dist-lib/fesm2022/my-lib.mjs -o ./dist-linked/my-lib.mjs

# Link an entire directory tree with flattened Source Map v3 (.map) emission
ngrs link ./dist-lib -o ./dist-linked --source-map

# Link in-place when -o is omitted
ngrs link ./node_modules/@acme/ui/fesm2022
```

### Compilation Modes (`angularCompilerOptions.compilationMode`)

Configure `"angularCompilerOptions"` in `tsconfig.json` (including across single or array `"extends"` chains):

```jsonc
{
  "extends": "./tsconfig.base.json",
  "compilerOptions": {
    "target": "es2022",
    "module": "es2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "strict": true,
    "declaration": true,
    "outDir": "./dist"
  },
  "angularCompilerOptions": {
    "strictTemplates": true,
    // "full" (default)       -> emits ɵɵdefineComponent / ɵɵdefineDirective (application build)
    // "partial"              -> emits ɵɵngDeclareComponent / ɵɵngDeclare* (npm library publishing)
    // "experimental-local"   -> fast single-file compile with ɵɵgetComponentDepsFactory (dev/Vite)
    "compilationMode": "full"
  }
}
```

---

## Node.js / Vite N-API Usage (`ngrs_napi`)

Build the native `.dylib` / `.so` / `.dll` N-API addon:

```bash
cargo build --release -p ngrs_napi
```

Exported N-API functions:

```js
const {
  compileTemplate,
  shimStyles,
  transformAngularFiles,
  compileProjectOnDisk,
  extractI18nFromTemplate,
  needsLinking,
  linkFile,
  version,
} = require('./ngrs_napi.node');

// 1. Standalone HTML template + style compilation
const tpl = compileTemplate(
  '@if (ready) { <button class="cta" (click)="save()">{{ label }}</button> }',
  'SaveButtonComponent',
  'app-save-btn',
  {
    encapsulation: 'Emulated',
    styles: ['.cta { color: royalblue; }'],
    compilationMode: 'full',
  },
);

// 2. Fast ViewEncapsulation.Emulated CSS shimming
const scopedCss = shimStyles(
  ':host { display: block; } .card { padding: 1rem; }',
  '_ngcontent-ng-c1',
  '_nghost-ng-c1',
);

// 3. In-memory multi-file TypeScript + Angular compilation (full | partial | experimental-local)
const memBuild = transformAngularFiles(
  [{ path: '/src/app.component.ts', content: '/* ... */' }],
  {
    compilationMode: 'experimental-local',
    sourceMap: true,
    strictTemplates: false,
    additionalFiles: [{ path: '/src/app.component.html', content: '<h1>Hello</h1>' }],
  },
);

// 4. Full tsconfig.json compilation on disk
const diskBuild = compileProjectOnDisk('./tsconfig.json');

// 5. Extract i18n messages (xlf | xlf2 | xmb)
const i18n = extractI18nFromTemplate(
  '<h1 i18n="@@welcomeTitle">Hello {{ user }}!</h1>',
  'xlf2',
  'en',
);

// 6. Native Rust Angular Ivy Linker for Vite / esbuild / Rspack / Rolldown / Webpack plugins
if (needsLinking(filePath, code)) {
  const linked = linkFile(filePath, code, {
    sourceMapping: true,
    linkerJitMode: false,
    unknownDeclarationVersionHandling: 'error', // 'ignore' | 'warn' | 'error'
  });
  // linked.code        -> transformed JS with ɵɵdefine*
  // linked.sourceMap   -> optional Source Map v3 JSON string
  // linked.linked      -> boolean
  // linked.diagnostics -> structured errors/warnings
}
```

---

## Development & Verification

```bash
# Type-check & lint with zero warnings
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings

# Build CLI binary + N-API cdylib
cargo build --workspace

# Run full test suite across all crates
perl -e 'alarm 45; exec @ARGV' cargo test --workspace
```
