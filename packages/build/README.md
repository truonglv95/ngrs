# `@ngrs/build`

Drop-in 1:1 Rust-native replacement for `@angular/build` (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test` with Vitest + `happy-dom`, and `extract-i18n`), powered by `@ngrs/compiler` and Vite 8 Rolldown.

## Quick Setup (1 Command)

```bash
ng add @ngrs/build
```

Then use standard Angular CLI or `ngrs` commands as usual:

```bash
ng build
ng serve
ng test
# or directly via ngrs CLI:
npx ngrs build
npx ngrs serve
npx ngrs test
```
