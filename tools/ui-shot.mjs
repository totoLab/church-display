import { spawn } from 'node:child_process';
import fs from 'node:fs';
// Usage: node tools/ui-shot.mjs <url> <width> <height> <out.png> [click:Label | sel:css-selector | type:text | fill:css=text | pick:css=option-value | js:expression | drag:x1,y,x2 ...]  (DARK=1 for dark mode, TOUCH=1 for a touch screen)
const [,, url, w, h, out, ...steps] = process.argv;
const B = process.env.CHROME || `${process.env.HOME}/.cache/ms-playwright/chromium_headless_shell-1243/chrome-headless-shell-linux64/chrome-headless-shell`;
const port = 9300 + Math.floor(Math.random() * 500);
const proc = spawn(B, ['--no-sandbox', '--disable-gpu', '--autoplay-policy=no-user-gesture-required', `--remote-debugging-port=${port}`, `--window-size=${w},${h}`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let tabs;
for (let i = 0; i < 50; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); break; } catch { await sleep(100); } }
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map();
ws.onmessage = (e) => { const m = JSON.parse(e.data); pending.get(m.id)?.(m); };
const call = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await call('Emulation.setDeviceMetricsOverride', { width: +w, height: +h, deviceScaleFactor: 1, mobile: +w < 600 });
if (process.env.TOUCH) await call('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
if (process.env.DARK) await call('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
await call('Page.navigate', { url });
await sleep(1500);
const ev = (expression) => call('Runtime.evaluate', { expression, awaitPromise: true });
for (const s of steps) {
  if (s.startsWith('click:')) await ev(`[...document.querySelectorAll('button')].find(b=>b.textContent.trim().startsWith(${JSON.stringify(s.slice(6))}))?.click()`);
  else if (s.startsWith('sel:')) await ev(`document.querySelector(${JSON.stringify(s.slice(4))})?.click()`);
  else if (s.startsWith('drag:')) { const [x1, y, x2] = s.slice(5).split(',').map(Number); const m = (type, x) => call('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 }); await m('mouseMoved', x1); await m('mousePressed', x1); for (let x = x1; Math.abs(x - x2) > 20; x += Math.sign(x2 - x1) * 20) await m('mouseMoved', x); await m('mouseMoved', x2); await m('mouseReleased', x2); }
  else if (s.startsWith('type:')) await ev(`(()=>{const i=document.querySelector('[data-search]');i.focus();i.value=${JSON.stringify(s.slice(5))};i.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  else if (s.startsWith('fill:')) { const [sel, ...v] = s.slice(5).split('='); await ev(`(()=>{const i=document.querySelector(${JSON.stringify(sel)});i.focus();i.value=${JSON.stringify(v.join('=').replaceAll('\\n', '\n'))};i.dispatchEvent(new Event('input',{bubbles:true}))})()`); }
  else if (s.startsWith('wait:')) await sleep(+s.slice(5));
  else if (s.startsWith('js:')) console.log('js:', (await ev(s.slice(3))).result?.result?.value);
  else if (s.startsWith('pick:')) { const [sel, ...v] = s.slice(5).split('='); await ev(`(()=>{const i=document.querySelector(${JSON.stringify(sel)});i.value=${JSON.stringify(v.join('='))};i.dispatchEvent(new Event('change',{bubbles:true}))})()`); }
  await sleep(500);
}
console.log('stored widths:', (await ev("localStorage.getItem('churchdisplay-widths')")).result.result.value);
const shot = await call('Page.captureScreenshot', { format: 'png' });
fs.writeFileSync(out, Buffer.from(shot.result.data, 'base64'));
proc.kill(); process.exit(0);
