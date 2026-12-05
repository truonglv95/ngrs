# `@ngrs/lint`

Native Rust Angular Component & Template Linter powered by `@ngrs/compiler` (50–100x faster than JS AST linters).

## Built-in Rules
- `@angular-eslint/prefer-on-push-component-change-detection` *(auto-fixable with `--fix`)*
- `@angular-eslint/prefer-standalone`
- `@angular-eslint/contextual-lifecycle`
- `@angular-eslint/no-empty-lifecycle-method` *(auto-fixable with `--fix`)*
- `@angular-eslint/no-output-native`
- `@angular-eslint/unused-standalone-imports`
- `@angular-eslint/template/prefer-control-flow`
- `@angular-eslint/template/prefer-self-closing-tags` *(auto-fixable with `--fix`)*
- `@angular-eslint/template/no-negated-async`
- `@angular-eslint/template/alt-text` *(A11y)*
- `@angular-eslint/template/elements-content` *(A11y)*
- `@angular-eslint/template/click-events-have-key-events` *(A11y)*
- `@angular-eslint/template/label-has-associated-control` *(A11y)*

## CLI & Builder Usage

```bash
npx ngrs-lint --fix
# or via @ngrs/build CLI:
npx ngrs lint --fix
```

Also ships `@ngrs/lint:lint` for both `angular.json` (`@angular-devkit/architect`) and Nx `project.json`.
