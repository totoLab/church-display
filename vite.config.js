import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Dev: Vite serves the UI on :1420 (also to phones on the LAN) and proxies to the Rust core on :7777.
const core = 'http://127.0.0.1:7777';
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: true,
    proxy: { '/api': core, '/ws': { target: core, ws: true } },
  },
});
