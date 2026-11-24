// Drives the live state over the WebSocket (changes what is on screen!). Needs the core on :7777 with the samples loaded.
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const open = (role) => new Promise((res) => { const w = new WebSocket(`ws://127.0.0.1:7777/ws?role=${role}`); w.last = null; w.onmessage = (e) => (w.last = JSON.parse(e.data)); w.onopen = () => res(w); });
const view = await open('view');
const phone = await open('remote');
await wait(200);
console.log('phones after connect:', view.last.phones);
const cmd = async (c) => { phone.send(JSON.stringify(c)); await wait(150); const l = view.last; return `${l.kind} | ${l.title} | idx ${l.index}/${l.slides.length} | ${l.slides[l.index]?.reference || l.slides[l.index]?.label} | blank ${l.blank} logo ${l.logo}`; };
console.log(await cmd({ cmd: 'show_verse', book: 43, chapter: 3, verse: 36 }));
console.log(await cmd({ cmd: 'next' }));   // past last verse of John 3 → John 4:1
console.log(await cmd({ cmd: 'prev' }));   // back to John 3:36
console.log(await cmd({ cmd: 'logo' }));
console.log(await cmd({ cmd: 'blank' }));
console.log(await cmd({ cmd: 'goto', index: 0 }));
const songs = await (await fetch('http://127.0.0.1:7777/api/songs?q=lode')).json();
console.log(await cmd({ cmd: 'show_song', id: songs[0].id }));
console.log(await cmd({ cmd: 'next' }));
console.log(view.last.slides.map((s) => s.label).join(' '));
console.log(await cmd({ cmd: 'show_verse', book: 66, chapter: 22, verse: 21 }));
console.log(await cmd({ cmd: 'next' }), '(end of Bible: stays)');
phone.close(); await wait(200);
console.log('phones after disconnect:', view.last.phones);
process.exit(0);
