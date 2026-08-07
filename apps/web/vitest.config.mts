import { defineConfig } from 'vitest/config';
import { resolve } from 'node:path';

const here = import.meta.dirname;

export default defineConfig({
  // Without an explicit root, vitest walks up to the workspace root and picks
  // up the engine's tests too — and those run under node:test, not vitest.
  root: here,
  test: {
    // Most tests are plain Node; the hook tests need a DOM, and they say so
    // with a `@vitest-environment jsdom` comment at the top of the file.
    environment: 'node',
    include: ['test/**/*.test.ts'],
    // PGlite boots a WebAssembly Postgres; the first run is not instant.
    testTimeout: 30_000,
  },
  resolve: {
    alias: {
      '@': here,
      '@tectora/core': resolve(here, '../../packages/core/src/index.ts'),
    },
  },
});
