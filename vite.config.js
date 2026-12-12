import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import fs from 'node:fs';
import path from 'node:path';
import pkg from './package.json' with { type: 'json' };

// Dev: Vite serves the UI on :1420 (also to phones on the LAN) and proxies to the Rust core on :7778.
// CD_CORE points a second dev server at a test instance (see kb/debugging.md).
const core = process.env.CD_CORE ?? 'http://127.0.0.1:7778';

// pdf.js loads its fonts, character maps, colour profiles and decoders by URL at run time. They ship with the app
// under /pdfjs/ so a PDF renders offline, never from a CDN during a service.
const PDFJS = path.resolve('node_modules/pdfjs-dist');
const PDFJS_DIRS = ['cmaps', 'standard_fonts', 'wasm', 'iccs'];
const pdfjsData = {
  name: 'pdfjs-data',
  configureServer(server) {
    server.middlewares.use('/pdfjs', (req, res, next) => {
      const file = path.join(PDFJS, decodeURIComponent(req.url.split('?')[0]));
      if (!file.startsWith(PDFJS + path.sep) || !PDFJS_DIRS.includes(path.relative(PDFJS, file).split(path.sep)[0]) || !fs.existsSync(file)) return next();
      fs.createReadStream(file).pipe(res);
    });
  },
  writeBundle(opts) {
    for (const d of PDFJS_DIRS) fs.cpSync(path.join(PDFJS, d), path.join(opts.dir, 'pdfjs', d), { recursive: true });
  },
};

export default defineConfig(({ command }) => ({
  // Dev: each component's CSS rides inside its JS. As separate ?svelte&type=style modules, a style request that beat
  // the compile (WebKitGTK's cached module graph after a restart) got the raw .svelte file, unscoped (kb/debugging.md).
  plugins: [svelte({ emitCss: command === 'build' }), pdfjsData],
  clearScreen: false,
  // package.json holds the one app version; tauri.conf.json reads it from there too.
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  server: {
    port: 1420,
    strictPort: true,
    host: true,
    // Windows locks the .exe while Cargo writes it: watching src-tauri/target crashes Vite with EBUSY.
    watch: { ignored: ['**/src-tauri/**'] },
    // changeOrigin off: the core's PC-only guard compares Origin with Host, and the shorthand form would rewrite Host
    // to the core's address, refusing every PC-only POST (backups, sync, log folder) from the dev window.
    proxy: { '/api': { target: core, changeOrigin: false }, '/ws': { target: core, ws: true, changeOrigin: false } },
  },
}));
