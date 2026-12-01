# `@ngrs/nx`

First-class **Nx Monorepo** plugin (`createNodesV2`), executors (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test`, `extract-i18n`, `package`), `init` generator, and `ngrs-nx` CLI powered by 100% Rust `@ngrs/compiler` and Vite 8 (Rolldown).

## Quick Setup (1 Command)

```bash
# Option A: Standard Nx CLI
npx nx add @ngrs/nx

# Option B: Direct zero-prompt CLI (works offline / behind corporate proxies)
npm i -D @ngrs/nx vite@^8.3.8
npx ngrs-nx init
```

What `init` configures automatically (while preserving JSONC comments and existing `jsdom` or `happy-dom` test setups):
- Pins `@ngrs/nx` in `devDependencies` and ensures `vite` (`^8.3.8`) is installed at workspace root.
- Registers `@ngrs/nx/plugin` (`createNodesV2`) in `nx.json` for automatic `cache: true` and `outputs` inference (`nx affected`).
- Migrates `nx.json` `targetDefaults` and all Angular `apps/**/project.json` + `libs/**/project.json` targets (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test`, `extract-i18n`, `package`), supporting `{projectRoot}`, `{workspaceRoot}`, `{projectName}` tokens and APF secondary entry points out of the box.

Optional flags for `npx nx g @ngrs/nx:init` / `npx ngrs-nx init`:
- `--project <name>`: Migrate only a single Nx project.
- `--migrate-karma`: Also migrate `@angular-devkit/build-angular:karma` targets to `@ngrs/nx:unit-test`.
- `--migrate-jest`: Also migrate `@nx/jest:jest` targets on Angular projects to `@ngrs/nx:unit-test`.
- `--no-plugin`: Skip adding `@ngrs/nx/plugin` to `nx.json`.
