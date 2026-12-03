import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Dev: Vite serves the UI on :1420 (also to phones on the LAN) and proxies to the Rust core on :7777.
// CD_CORE points a second dev server at a test instance (see kb/debugging.md).
const core = process.env.CD_CORE ?? 'http://127.0.0.1:7777';
export default defineConfig(({ command }) => ({
  // Dev: each component's CSS rides inside its JS. As separate ?svelte&type=style modules, a style request that beat
  // the compile (WebKitGTK's cached module graph after a restart) got the raw .svelte file, unscoped (kb/debugging.md).
  plugins: [svelte({ emitCss: command === 'build' })],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: true,
    // Windows locks the .exe while Cargo writes it: watching src-tauri/target crashes Vite with EBUSY.
    watch: { ignored: ['**/src-tauri/**'] },
    proxy: { '/api': core, '/ws': { target: core, ws: true } },
  },
}));
