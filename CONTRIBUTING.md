# Contributing to `ngrs`

Thank you for contributing to **`ngrs`** — the 100% Rust Angular Ivy compiler, Partial-Ivy linker, Language Server, Linter, Vite 8 / Bun bundler, Nx plugin, Native Federation toolchain, and Browser WASM IDE.

## Reporting Bugs (Fastest Way)

Whenever possible, create a minimal reproduction in the **[ngrs Browser Sandbox](https://ngrs.dev/sandbox)**:

1. Open **[https://ngrs.dev/sandbox](https://ngrs.dev/sandbox)** (no installation required).
2. Reproduce the compiler, template, HMR, or Partial-Ivy linker issue.
3. Click **Save R2** (or **Share**) and paste the `https://ngrs.dev/sandbox?id=...` URL into your GitHub Issue.

## Local Development Prerequisites

- **Rust** (`rust-toolchain.toml` pins the workspace toolchain; install via `rustup`)
- **Node.js** `>= 20.19` (or `22` / `24` LTS)
- **Optional**: **Bun** `>= 1.2` (for `@ngrs/bun` integration tests) & **`wasm-pack`** (for rebuilding `crates/ngrs_wasm` into `docs/public/wasm/`)

## Repository Layout

| Path | Description |
| :--- | :--- |
| `crates/ngrs_compiler` | Angular HTML / Ivy template, ShadowCss, `@defer`, and i18n codegen in Rust |
| `crates/ngrs_ngtsc` | Angular TypeScript analysis, TCB type-checker, Partial-Ivy linker, LSP, formatter, linter, and codemods |
| `crates/ngrs_wasm` | `wasm32-unknown-unknown` compiler, linker, npm `.tgz` unpacker & HTML template LSP for `/sandbox` |
| `napi/` | `@ngrs/compiler` Node-API bridge |
| `packages/build` | `@ngrs/build` Architect builders (`application`, `dev-server`, `unit-test`, `ng-packagr`, `extract-i18n`) & `ngrs` CLI |
| `packages/create-ngrs` | `npm create ngrs@latest` / `bun create ngrs` zero-dependency project scaffolder |
| `packages/vite` & `packages/bun` | Vite 8 (Rolldown) plugin, Vitest helpers, and native Bun bundler/runner |
| `packages/nx` & `packages/module-federation` | Nx monorepo graph plugin and zero-Webpack Native Federation |
| `packages/language-server` & `packages/lint` | `@ngrs/language-server` (`ngrs lsp`) and `@ngrs/lint` wrappers |
| `editors/` | Official VS Code, Zed, and Neovim extensions |
| `docs/` | `https://ngrs.dev` Angular 21 SSG documentation site & browser WASM `/sandbox` |

## Common Commands

```bash
# Build native Rust N-API binding (.node) for your host OS/CPU:
npm run build:napi

# Run all JavaScript / Builder / Ecosystem E2E tests:
npm run test:js

# Run Rust workspace unit tests & Clippy (strict -D warnings):
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Build & prerender https://ngrs.dev documentation site:
npm run docs:build
```

## License

By contributing to `ngrs`, you agree that your contributions will be licensed under the [MIT License](./LICENSE).
