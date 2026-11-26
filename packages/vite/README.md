# `@ngrs/vite`

Native Rust Angular compiler, HMR & Ivy linker plugin for **Vite 8 (Rolldown)** and **Vitest** (`@ngrs/vite/testing`).

## Install

```bash
npm install -D @ngrs/vite
```

## Usage (`vite.config.ts`)

```ts
import { defineConfig } from 'vite';
import { angular } from '@ngrs/vite';

export default defineConfig({
  plugins: [angular()],
});
```

## Vitest + `happy-dom` (`vitest.config.mts`)

```ts
import { defineConfig } from 'vitest/config';
import { angularTesting } from '@ngrs/vite/testing';

export default defineConfig({
  plugins: [angularTesting({ inlineStyleLanguage: 'scss' })],
});
```
