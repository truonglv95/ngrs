---
title: Deploy to Cloudflare
section: Deployment
order: 10
description: Prerender Angular docs with @ngrs/build SSG and deploy static HTML + hashed assets to Cloudflare Pages.
---

# Deploy to Cloudflare Pages

This documentation site itself is compiled by **`@ngrs/build:application`** with **SSG prerendering** (`prerender: { discoverRoutes: false, routesFile: "routes.txt" }`) and outputs ready-to-serve static HTML, hashed JS bundles, and critical CSS into `docs/dist/docs/browser/`.

## Build Locally

```bash
npm run build:docs
```

This runs two steps:

1. `node docs/scripts/build-docs.mjs` — Compiles `docs/content/*.md` into typed Angular data (`docs/src/app/data/docs.generated.ts`) and updates `docs/routes.txt`.
2. `@ngrs/build` `buildApplication` — Compiles the Angular 21 standalone app + prerenders every docs route into static `index.html` files inside `docs/dist/docs/browser/`.

## Deploy via Wrangler CLI

```bash
npx wrangler pages deploy docs/dist/docs/browser --project-name=ngrs-docs
```

## Caching & Security Headers (`_headers`)

`docs/public/_headers` is copied automatically into the output directory so Cloudflare Edge caches hashed JS/CSS bundles immutably (`max-age=31536000, immutable`) while keeping HTML routes fresh (`max-age=0, must-revalidate`).
