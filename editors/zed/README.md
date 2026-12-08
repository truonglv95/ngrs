# Zed Editor Setup (`ngrs lsp`)

`ngrs` includes a native Rust Angular Language Server (`ngrs lsp --stdio`) that integrates directly with Zed over JSON-RPC `stdio`.

## Configuration (`.zed/settings.json` or Global `settings.json`)

Install `@ngrs/build` or `@ngrs/language-server` in your Angular workspace (or globally) and add the following to `.zed/settings.json`:

```json
{
  "lsp": {
    "angular": {
      "binary": {
        "path": "npx",
        "arguments": ["--no-install", "ngrs", "lsp", "--stdio"]
      },
      "initialization_options": {
        "ngrs": {
          "lsp": {
            "strictTemplates": true,
            "inlayHints": true,
            "codeLens": true,
            "maxActiveProjects": 4
          }
        }
      }
    }
  }
}
```

> **Tip:** If you installed `@ngrs/language-server` globally (`npm i -g @ngrs/language-server`), set `"path": "ngrs-lsp"` and `"arguments": ["--stdio"]` for zero `npx` startup overhead.
