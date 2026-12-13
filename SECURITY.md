# Security Policy

## Supported Versions

Security fixes are released on the latest `0.3.x` release line across all `@ngrs/*` and `create-ngrs` npm packages, prebuilt native platform binaries, and `https://ngrs.dev`.

| Version | Supported |
| :--- | :--- |
| `0.3.x` (latest) | ✅ Yes |
| `< 0.3.0` | ❌ Upgrade to latest `0.3.x` |

## Security Architecture Notes

- **Local Compiler & LSP Execution**: `ngrs`, `@ngrs/compiler`, `@ngrs/build`, `@ngrs/lint`, and `@ngrs/language-server` execute locally in-process with zero telemetry or outbound network calls during compilation, linking, linting, or LSP sessions.
- **Browser Sandbox & Cross-Origin Preview Isolation**:
  - `https://ngrs.dev/sandbox` compiles and runs user code 100% client-side in WebAssembly (`ngrs_wasm` + Dockrs Micro-Kernel).
  - Published standalone previews are served strictly from isolated wildcard subdomains (`https://p-<id>.ngrs.dev`) with `X-Content-Type-Options: nosniff` and never share cookies, `localStorage`, `IndexedDB`, or Service Worker origin scope with `https://ngrs.dev`.
  - R2 workspace updates (`PUT /api/playground/:id`) require a per-workspace SHA-256 secret write token and enforce strict payload size, file count, and per-IP / daily write rate limits.

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

Instead, please report them privately via **[GitHub Private Vulnerability Reporting](https://github.com/truonglv95/ngrs/security/advisories/new)** on this repository. Include:

1. Affected component (`@ngrs/compiler`, `@ngrs/build`, `ngrs lsp`, `ngrs.dev` Cloudflare Pages Functions, etc.).
2. Minimal reproduction steps or proof-of-concept (without exploiting production infrastructure).
3. Impact assessment.

We aim to acknowledge reports within **48 hours** and ship a patched release promptly.
