// Synthetic documents for the UI checks: a PDF written here (no library) and a tiny test-pattern video (fixtures/).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import { api } from './core.js';

export const VIDEO = path.resolve('tests/ui/fixtures/clip.webm'); // ffmpeg testsrc, 8 s, VP8

/** A 3-page portrait PDF: wide white margins around a black block, and a grey bar that moves with the page number. */
export function makePdf() {
  const file = path.join(os.tmpdir(), `cd-ui-${process.pid}-fogli.pdf`);
  const pages = [1, 2, 3].map((n) => `0 g 150 200 300 400 re f 0.5 g ${100 + n * 80} 650 60 40 re f`);
  const objs = ['<< /Type /Catalog /Pages 2 0 R >>', `<< /Type /Pages /Kids [${pages.map((_, i) => `${3 + i * 2} 0 R`).join(' ')}] /Count 3 >>`];
  pages.forEach((c, i) => objs.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents ${4 + i * 2} 0 R >>`, `<< /Length ${c.length} >>\nstream\n${c}\nendstream`));
  let out = '%PDF-1.4\n';
  const at = objs.map((o, i) => { const x = out.length; out += `${i + 1} 0 obj\n${o}\nendobj\n`; return x; });
  const xref = out.length;
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${at.map((x) => `${String(x).padStart(10, '0')} 00000 n \n`).join('')}`;
  out += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  fs.writeFileSync(file, out);
  return file;
}

/** Add files to the File tab the way «Apri file…» does, with the native dialog answered by the core's test route. */
export async function openFiles(page, files) {
  await page.route('**/api/docs/pick', async (route) => route.fulfill({ json: await api('/api/debug/link', files) }));
  await page.keyboard.press('Alt+o');
}

/** The hash of a listed document, by name (waits until the File tab finished measuring it). */
export async function docHash(name) {
  for (let i = 0; i < 100; i++) {
    const d = (await api('/api/docs')).find((x) => x.name.includes(name) && (x.pages || x.duration));
    if (d) return d.hash;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`document ${name} never listed`);
}

/** A solid-colour PNG, w × h (for logos and theme backgrounds), uploaded to the core; returns its asset hash. */
export const uploadPng = async (w, h, rgb) => (await api('/api/assets', png(w, h, rgb))).hash;

/** The bytes of a PNG, w × h: solid colour, or `pixel(x)` for each column. `animated` marks it as an APNG. */
export function png(w, h, rgb, animated) {
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4); crc.writeUInt32BE(zlib.crc32(Buffer.concat([Buffer.from(type), data])));
    return Buffer.concat([len, Buffer.from(type), data, crc]);
  };
  // One frame declared (acTL) and described (fcTL): enough for the browser and for the app to take it as animated.
  const apng = (w, h) => {
    const fc = Buffer.alloc(26);
    fc.writeUInt32BE(w, 4); fc.writeUInt32BE(h, 8); fc.writeUInt16BE(1, 20); fc.writeUInt16BE(10, 22);
    return [chunk('acTL', Buffer.from([0, 0, 0, 1, 0, 0, 0, 0])), chunk('fcTL', fc)];
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2; // 8-bit RGB
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, (_, x) => (typeof rgb === 'function' ? rgb(x) : rgb)).flat())]);
  const png = Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), ...(animated ? apng(w, h) : []), chunk('IDAT', zlib.deflateSync(Buffer.concat(Array(h).fill(row)))), chunk('IEND', Buffer.alloc(0))]);
  return png;
}
