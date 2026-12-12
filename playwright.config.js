// UI checks (kb/ux-audit-2026-12.md): Chromium (= WebView2, the church PC) always; WebKit (close to the Linux app's
// WebKitGTK) where Playwright's build runs, i.e. CI. One throwaway core + one Vite for the whole run, never the live one.
import { defineConfig, devices } from '@playwright/test';
import os from 'node:os';
import path from 'node:path';

export const CORE_PORT = 7801, UI_PORT = 1431;
const data = path.join(os.tmpdir(), `cd-ui-${process.pid}`);

export default defineConfig({
  testDir: 'tests/ui',
  workers: 1, // one core, one live state: tests take turns
  timeout: 30_000,
  expect: { timeout: 5_000 },
  reporter: process.env.CI ? 'list' : [['list'], ['html', { open: 'never' }]],
  globalSetup: './tests/ui/seed.js',
  use: { baseURL: `http://localhost:${UI_PORT}`, locale: 'it-IT', trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    ...(process.env.CI ? [{ name: 'webkit', use: { ...devices['Desktop Safari'] } }] : []),
  ],
  webServer: [
    {
      command: `cargo build --quiet --manifest-path src-tauri/Cargo.toml && rm -rf ${data} && src-tauri/target/debug/churchdisplay`,
      env: { XDG_DATA_HOME: data, CHURCHDISPLAY_PORT: String(CORE_PORT), CHURCHDISPLAY_HEADLESS: '1' },
      url: `http://127.0.0.1:${CORE_PORT}/api/songbooks`,
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      command: `npx vite --port ${UI_PORT}`,
      env: { CD_CORE: `http://127.0.0.1:${CORE_PORT}` },
      url: `http://localhost:${UI_PORT}`,
      reuseExistingServer: false,
    },
  ],
});
