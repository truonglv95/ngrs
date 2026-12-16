---
title: Deploy to Cloudflare, Node & Bun
section: Deployment
order: 12
description: Production deployment guide for Static SSG on Cloudflare Pages, COOP/COEP WebAssembly headers, R2 Edge Functions, Node Express SSR, and zero-copy Bun.serve SSR.
---

# Deploy to Cloudflare, Node & Bun

`@ngrs/build:application` emits standard static HTML, content-hashed ESM chunks, and self-contained SSR server bundles ready for **Cloudflare Pages / Workers**, **Node.js**, **Bun**, **Vercel**, **Netlify**, or **Docker**.

---

## 1. Static SSG Deployment on Cloudflare Pages

This documentation site (`https://ngrs.dev`) is compiled and prerendered by `@ngrs/build:application` with static route prerendering (`prerender: { discoverRoutes: false, routesFile: "routes.txt" }`).

### `angular.json` SSG Configuration

```json
{
  "architect": {
    "build": {
      "builder": "@ngrs/build:application",
      "options": {
        "outputPath": "dist/docs",
        "index": "src/index.html",
        "browser": "src/main.ts",
        "server": "src/main.server.ts",
        "tsConfig": "tsconfig.app.json",
        "prerender": {
          "discoverRoutes": false,
          "routesFile": "routes.txt"
        },
        "optimization": true,
        "outputHashing": "all"
      }
    }
  }
}
```

Build and deploy:

```bash
npx ngrs build
npx wrangler pages deploy dist/docs/browser --project-name=my-angular-site
```

---

## 2. Optimal Cloudflare `_headers` (Immutable Assets + WASM COOP/COEP)

Place a `public/_headers` file in your project so Cloudflare Edge caches hashed JS/CSS bundles immutably (`max-age=31536000, immutable`) while keeping prerendered HTML routes fresh.

If your application embeds **`ngrs_wasm`** or `SharedArrayBuffer` workers (like `/sandbox`), enable `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: credentialless` on that route:

```text
/*
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin

/*.js
  Cache-Control: public, max-age=31536000, immutable

/*.css
  Cache-Control: public, max-age=31536000, immutable

/*.wasm
  Content-Type: application/wasm
  Cache-Control: public, max-age=3600, must-revalidate

/sandbox*
  Cross-Origin-Opener-Policy: same-origin
  Cross-Origin-Embedder-Policy: credentialless
```

> [!IMPORTANT]
> If you register a Service Worker (e.g. `/dockrs-sw.js`) alongside wildcard `/*.js` immutable caching rules in Cloudflare Pages `_headers`, explicitly reset its cache header using `! Cache-Control` followed by `Cache-Control: no-cache, no-store, must-revalidate` so browsers always pick up Service Worker updates immediately.

---

## 3. Isolated Preview Subdomains with Cloudflare R2 (`p-<id>.preview.ngrs.dev`)

When hosting user-generated previews (like `/sandbox`'s **Publish** button), serve untrusted HTML from a dedicated wildcard subdomain (`p-*.example.com`) backed by Cloudflare R2:

- Workspace JSON snapshots are stored at `workspaces/<id>.json` with SHA-256 edit tokens (`workspaces/<id>.meta.json`).
- Self-contained zero-JIT HTML apps are stored at `previews/<id>.html` and served only on `https://p-<id>.example.com` so published user code never shares cookies, `IndexedDB`, or Service Worker scope with the main IDE origin.

---

## 4. Node.js Express SSR Deployment

When `server: "src/main.server.ts"` and `ssr: { entry: "src/server.ts" }` are configured, `npx ngrs build` emits a ready-to-run Node server at `dist/<project>/server/server.mjs`:

```bash
npx ngrs build --configuration production
PORT=4000 node dist/my-app/server/server.mjs
```

---

## 5. High-Throughput `Bun.serve` Zero-Copy SSR Deployment

For maximum SSR throughput and lowest memory footprint in containers, run the emitted SSR build under Bun using `@ngrs/bun/ssr`:

```ts
// server.bun.mjs
import { serveAngularSsrWithBun } from '@ngrs/bun/ssr';

const server = await serveAngularSsrWithBun({
  distDir: './dist/my-app',
  port: Number(process.env.PORT || 4000),
});

console.log(`Angular Bun SSR listening on http://0.0.0.0:${server.port}`);
```

```bash
bun run server.bun.mjs
```
