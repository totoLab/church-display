// Usage: CORE=http://127.0.0.1:7788 node tools/seed-worst-case.mjs
// Fills a THROWAWAY instance (kb/debugging.md §2b) with synthetic worst-case songs. Never point it at the real library: songs sync.
const CORE = process.env.CORE || 'http://127.0.0.1:7788';
if (/:777[78]$/.test(CORE)) { console.error('Refusing: that looks like the live core. Use a throwaway port.'); process.exit(1); }
const sec = (n, text) => Array.from({ length: n }, (_, i) => ({ label: `S${i + 1}`, text: typeof text === 'function' ? text(i) : text }));
const songs = [
  { title: 'Un titolo lunghissimo che continua e continua senza mai finire per mettere alla prova il ritorno a capo della lista', book: 'Libro con un nome molto molto lungo da testare', number: 1, sections: sec(2, 'Riga breve\nSeconda riga') },
  { title: 'A'.repeat(120), book: 'Unbroken', number: 2, sections: sec(1, 'B'.repeat(200)) },
  { title: 'X', book: 'Uno', number: 3, sections: sec(1, 'Una riga') },
  { title: 'Sessanta strofe', book: 'Libro con un nome molto molto lungo da testare', number: 4, sections: sec(60, (i) => `Strofa ${i + 1}\nriga due\nriga tre\nriga quattro`) },
  { title: 'Accenti è à ù ò, emoji 🙏🎶, 日本語', book: 'Unicode', number: 5, sections: sec(2, 'Gloria à Dio ✝️\nÈ ancora «così»') },
  { title: 'Strofa enorme', book: 'Uno', number: 6, sections: sec(1, Array.from({ length: 30 }, (_, i) => `Riga ${i + 1} di una strofa troppo alta per lo schermo`).join('\n')) },
  ...Array.from({ length: 300 }, (_, i) => ({ title: `Canto ${i + 1}`, book: `Raccolta ${i % 40}`, number: i + 1, sections: sec(3, 'Testo di prova\nsecondo verso') })),
];
let ok = 0;
for (const s of songs) {
  const r = await fetch(`${CORE}/api/songs`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ id: '', ...s }) });
  if (r.ok) ok++; else console.log('rejected:', s.title.slice(0, 30), r.status, await r.text());
}
console.log(`${ok}/${songs.length} songs seeded into ${CORE}`);
