# Neovim Setup (`ngrs lsp`)

`ngrs` ships a native Rust Angular Language Server (`ngrs lsp --stdio`) providing 1:1 parity with `@angular/language-service` (strict template diagnostics, completions, auto-imports, Go-to-Definition, Rename, Inlay Hints, CodeLens, and Signal/Control-Flow Code Actions) with instant cold start and bounded monorepo memory (`maxActiveProjects`).

## Prerequisites

Install `@ngrs/build` or `@ngrs/language-server` in your workspace (or globally):

```bash
npm install -D @ngrs/build
# or: npm install -g @ngrs/language-server
```

## Neovim 0.11+ Native `vim.lsp.config`

Add to your `init.lua`:

```lua
vim.lsp.config('ngrs', {
  cmd = { 'npx', '--no-install', 'ngrs', 'lsp', '--stdio' },
  filetypes = { 'typescript', 'html', 'htmlangular' },
  root_markers = { 'angular.json', 'nx.json', 'project.json', 'tsconfig.app.json' },
  init_options = {
    ngrs = {
      lsp = {
        strictTemplates = true,
        inlayHints = true,
        codeLens = true,
        maxActiveProjects = 4,
      },
    },
  },
})

vim.lsp.enable('ngrs')
```

## `nvim-lspconfig` (Neovim 0.9 / 0.10)

```lua
local lspconfig = require('lspconfig')
local configs = require('lspconfig.configs')

if not configs.ngrs then
  configs.ngrs = {
    default_config = {
      cmd = { 'npx', '--no-install', 'ngrs', 'lsp', '--stdio' },
      filetypes = { 'typescript', 'html', 'htmlangular' },
      root_dir = lspconfig.util.root_pattern('angular.json', 'nx.json', 'tsconfig.app.json'),
      init_options = {
        ngrs = {
          lsp = {
            strictTemplates = true,
            inlayHints = true,
            codeLens = true,
            maxActiveProjects = 4,
          },
        },
      },
    },
  }
end

lspconfig.ngrs.setup({})
```
