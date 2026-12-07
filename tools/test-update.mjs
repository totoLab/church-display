// Try a real update on this PC without publishing: builds this version and the next one (debug, signed with a
// throwaway key), then serves the next one. Windows and Linux. See kb/updates.md.
import { execSync } from 'node:child_process';
import { createReadStream, copyFileSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';

const win = process.platform === 'win32';
const out = 'src-tauri/target/update-test';
const bundle = win ? 'nsis' : 'appimage';
const ext = win ? '.exe' : '.AppImage';
const pkg = readFileSync('package.json', 'utf8');
const old = JSON.parse(pkg).version;
const next = old.replace(/\d+$/, (n) => +n + 1);
mkdirSync(out, { recursive: true });

const sh = (cmd, env) => execSync(cmd, { stdio: 'inherit', env: { ...process.env, ...env } });
sh(`npx tauri signer generate --ci -f -w ${out}/key`);
// Its own public key: the real private key never has to leave the home PC.
writeFileSync(`${out}/conf.json`, JSON.stringify({ plugins: { updater: { pubkey: readFileSync(`${out}/key.pub`, 'utf8').trim() } } }));
const env = { TAURI_SIGNING_PRIVATE_KEY: readFileSync(`${out}/key`, 'utf8'), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '', NO_STRIP: 'true' };

function build(version, name) {
  writeFileSync('package.json', pkg.replace(`"version": "${old}"`, `"version": "${version}"`));
  try {
    sh(`npx tauri build --debug --bundles ${bundle} --config ${out}/conf.json`, env);
  } finally {
    writeFileSync('package.json', pkg);
  }
  const dir = `src-tauri/target/debug/bundle/${bundle}`;
  const file = readdirSync(dir).find((f) => f.includes(`_${version}_`) && f.endsWith(ext));
  copyFileSync(`${dir}/${file}`, `${out}/${name}${ext}`);
  return readFileSync(`${dir}/${file}.sig`, 'utf8');
}

build(old, 'old');
const signature = build(next, 'new');
const url = 'http://127.0.0.1:8765';
const latest = JSON.stringify({ version: next, notes: 'test', platforms: { [`${win ? 'windows' : 'linux'}-x86_64`]: { signature, url: `${url}/new` } } });
createServer((req, res) => (req.url === '/new' ? createReadStream(`${out}/new${ext}`).pipe(res) : res.end(latest))).listen(8765, '127.0.0.1', () => {
  const how = win
    ? `1. Run ${out}\\old.exe to install ${old}, and close the app if it opens.
2. In another PowerShell:
   $env:CD_UPDATE_URL="${url}/latest.json"; & "$env:LOCALAPPDATA\\ChurchDisplay\\churchdisplay.exe"`
    : `1. In another terminal (separate test library):
   XDG_DATA_HOME=$PWD/${out}/data CD_UPDATE_URL=${url}/latest.json ${out}/old.AppImage`;
  console.log(`\n${how}\nThen Settings → "Update and restart": it must come back as ${next}. Ctrl C here when done.`);
});
