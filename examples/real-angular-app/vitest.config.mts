import { defineConfig } from 'vitest/config';
import { angularTesting } from '@ngrs/vite/testing';

export default defineConfig({
  plugins: [
    angularTesting({
      inlineStyleLanguage: 'scss',
    }),
  ],
});
