// Runs inside the projector page (production build). run.mjs prepends `const T = <test name>, SINK = <url>, H = <ids>`.
(async () => {
  const out = (s) => fetch(SINK, { method: 'POST', body: s });
  try {
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    const until = async (f, max = 20000) => { const t = performance.now(); while (!f()) { if (performance.now() - t > max) return NaN; await sleep(0); } return performance.now() - t; };
    await until(() => window.cdPerf);
    const m = window.cdPerf;
    // Every sample is printed, so a single slow one can be told apart from a slow run.
    const st = (a) => {
      const ok = a.filter((x) => !isNaN(x)), s = [...ok].sort((x, y) => x - y), fail = a.length - ok.length;
      if (!s.length) return 'FAILED (no samples)';
      return `n=${a.length}${fail ? ` (${fail} timed out)` : ''}, median ${s[s.length >> 1].toFixed(0)} ms, p95 ${s[Math.floor(s.length * 0.95)].toFixed(0)}, max ${s.at(-1).toFixed(0)} | ${a.map((x) => (isNaN(x) ? 'x' : x.toFixed(0))).join(' ')}`;
    };
    const check = (key, value, name) => out(`CHECK ${key} ${value} ${name}`);
    // Every sample counts against a limit: the worst one, and a timeout (NaN) fails.
    const max = (a) => (a.length ? Math.max(...a) : NaN), min = (a) => (a.length ? Math.min(...a) : NaN);
    const loaded = performance.now();
    await sleep(500);
    await out(`${T}: page ${innerWidth}x${innerHeight} css px, dpr ${devicePixelRatio}`);

    if (T === 'latency') {
      await check('start', H.coreStart + loaded, 'start to ready (core with 8000 songs + projector page)');
      // 600 ms apart: the 400 ms fade of one slide is over before the next (an operator is seconds apart).
      const latency = async (name) => {
        const a = [];
        for (let i = 0; i < 30; i++) {
          const want = (m.live.index + 1) % m.live.slides.length, t = performance.now();
          m.send({ cmd: 'goto', index: want });
          await until(() => m.live.index === want); await frame(); await frame();
          a.push(performance.now() - t); await sleep(600);
        }
        await out(`click to painted, ${name} (${m.live.slides.length} slides): ${st(a)}`);
        await check('click', max(a), `click to painted, ${name}, worst`);
      };
      m.send({ cmd: 'show_song', id: H.song }); await sleep(800); await latency('song');
      m.send({ cmd: 'show_verse', book: 19, chapter: 119, verse: 1 }); await sleep(800); await latency('long chapter');
    }

    if (T === 'search') {
      // The operator's own search box, over the 8000-song library: keystroke to the result row on screen, debounce included.
      const box = await (async () => { await until(() => document.querySelector('#song-q')); return document.querySelector('#song-q'); })();
      const a = [];
      for (let i = 0; i < 20; i++) {
        const want = `Canto ${1000 + i * 137}`, t = performance.now();
        box.value = want;
        box.dispatchEvent(new Event('input', { bubbles: true }));
        const took = await until(() => [...document.querySelectorAll('button.song')].some((b) => b.textContent.includes(want)), 5000);
        await frame(); await frame();
        a.push(isNaN(took) ? NaN : performance.now() - t); await sleep(400);
      }
      await out(`search, typed to shown: ${st(a)}`);
      await check('search', max(a), 'search, typed to shown, worst');
    }

    if (T === 'fade') {
      const cur = async () => (await m.api('/api/settings')).settings;
      const set = async (patch) => { const base = await cur(), settings = structuredClone(base); Object.assign(settings.themes[0], patch); const r = await m.post('/api/settings', { base, settings }); if (r.error) throw r.error; };
      // rAF here isn't always tied to the display: an idle baseline says what one frame is on this PC.
      const idle = []; let last = 0;
      for (let t = performance.now(); performance.now() - t < 1000;) { await frame(); const n = performance.now(); if (last) idle.push(n - last); last = n; }
      await out(`idle frame gap: ${st(idle).split(' | ')[0]}`);
      m.send({ cmd: 'show_song', id: H.song }); await sleep(500);
      for (const [name, p] of [['plain black', { bg_image: '', blur: 0 }], ['4K image', { bg_image: H.bg, blur: 0 }], ['4K image, blur 40', { bg_image: H.bg, blur: 40 }]]) {
        await set(p); await sleep(1500);
        const ms = m.live.theme?.transition_ms ?? 400;
        // Per fade: frames drawn during the transition itself, and its worst gap. Fades are 1 s apart, never stacked.
        const frames = [], worst = [], gaps = [];
        for (let i = 0; i < 20; i++) {
          const t = performance.now(); m.send({ cmd: 'goto', index: (m.live.index + 1) % m.live.slides.length });
          let prev = t, n = 0, w = 0;
          while (performance.now() - t < ms) { await frame(); const now = performance.now(); gaps.push(now - prev); w = Math.max(w, now - prev); prev = now; n++; }
          frames.push(n); worst.push(w);
          await sleep(1000);
        }
        await out(`fade ${name}: frames per ${ms} ms fade ${frames.join(' ')}; gap ${st(gaps).split(' | ')[0]}; worst gap per fade: ${st(worst)}`);
        await check('fadeFrames', min(frames), `fade ${name}, fewest frames`);
        await check('fadeGap', max(worst), `fade ${name}, longest freeze`);
      }
      await set({ bg_image: '', blur: 0 });
    }

    if (T === 'pdf') {
      const canvases = () => [...document.querySelectorAll('.page canvas')];
      m.send({ cmd: 'show_doc', hash: H.pdf, page: 0 });
      const first = await until(() => canvases().length, 60000);
      await out(`pdf first page: ${first.toFixed(0)} ms`);
      await check('pdfFirst', first, 'pdf first page');
      // `wait` is the pause between a page appearing and the next Next. With a fade two canvases are on the page:
      // wait for a new one, not the first one.
      const step = async (wait, n) => { const a = []; for (let i = 0; i < n; i++) { await sleep(wait); const old = new Set(canvases()), at = m.live.index; m.send({ cmd: 'next' }); a.push(await until(() => m.live.index === at + 1 && canvases().some((c) => !old.has(c)))); } return a; };
      for (const [name, wait, n] of [['2.5 s after the page appeared', 2500, 10], ['0.5 s after the page appeared', 500, 10], ['back to back', 0, 8]]) {
        const a = await step(wait, n);
        await out(`pdf next, ${name}: ${st(a)}`);
        await check('pdfNext', max(a), `pdf next, ${name}, worst`);
      }
    }

    if (T.startsWith('video')) {
      // The app's own path: put on air like the operator does, played by VideoLayer (with sound, as on the projector).
      const t = performance.now();
      m.send({ cmd: 'show_doc', hash: H[T] });
      const v = await new Promise((ok) => { const i = setInterval(() => { const e = document.querySelector('video'); if (e) (clearInterval(i), ok(e)); }, 5); });
      await until(() => v.currentTime > 0 && !v.paused, 15000);
      const start = performance.now() - t;
      const q0 = v.getVideoPlaybackQuality?.(), c = v.currentTime, t2 = performance.now();
      await sleep(10000); // the source is 30 fps: ~300 frames
      const q = v.getVideoPlaybackQuality?.();
      const dropped = q && q0 ? `, frames ${q.totalVideoFrames - q0.totalVideoFrames} dropped ${q.droppedVideoFrames - q0.droppedVideoFrames}` : '';
      await out(`${T}: started after ${start.toFixed(0)} ms, ${v.videoWidth}x${v.videoHeight}, clock advanced ${(v.currentTime - c).toFixed(1)} s in ${((performance.now() - t2) / 1000).toFixed(1)} s${dropped}`);
      if (T !== 'video4K') { // 4K is not supported: reported, not checked
        await check('videoStart', start, `${T} start`);
        await check('videoClock', v.currentTime - c, `${T} played in 10 s`);
      }
      m.send({ cmd: 'blank' });
    }

    if (T === 'editor') {
      // Typing in the song editor, which keeps a hidden miniature screen per section to measure the fit (audit finding 3).
      // Keystroke to painted, with a plain theme and with a blurred 4K picture behind (12 sections).
      const set = async (patch) => { const base = (await m.api('/api/settings')).settings, settings = structuredClone(base); Object.assign(settings.themes[0], patch); const r = await m.post('/api/settings', { base, settings }); if (r.error) throw r.error; };
      m.send({ cmd: 'show_song', id: H.long }); await sleep(800);
      document.querySelector('.head .edit').click();
      await until(() => document.querySelectorAll('textarea').length >= 12);
      for (const [name, p] of [['plain', { bg_image: '', blur: 0 }], ['4K image, blur 40', { bg_image: H.bg, blur: 40 }]]) {
        await set(p); await sleep(1500);
        const box = document.querySelectorAll('textarea')[5], a = [];
        for (let i = 0; i < 30; i++) {
          const t = performance.now();
          box.value += i % 8 === 7 ? ' ' : 'x';
          box.dispatchEvent(new Event('input', { bubbles: true }));
          await frame(); await frame();
          a.push(performance.now() - t); await sleep(150);
        }
        await out(`editor, 12 sections, ${name}: keystroke to painted ${st(a)}`);
      }
      await set({ bg_image: '', blur: 0 });
    }

    if (T === 'service') {
      // A service in fast forward: songs, a long chapter, a PDF, a video, blank and logo, again and again, behind a
      // blurred picture. run.mjs reads the memory at each `cycle` line: it should level off, not climb.
      const set = async (patch) => { const base = (await m.api('/api/settings')).settings, settings = structuredClone(base); Object.assign(settings.themes[0], patch); const r = await m.post('/api/settings', { base, settings }); if (r.error) throw r.error; };
      await set({ bg_image: H.bg, blur: 20 });
      const steps = async (n, gap) => { for (let i = 0; i < n; i++) { m.send({ cmd: 'next' }); await sleep(gap); } };
      // Slowdown: one timed click per cycle, the same one, all service long.
      const clicks = [], until_ = performance.now() + H.minutes * 60000;
      for (let k = 1; H.minutes ? performance.now() < until_ : k <= H.cycles; k++) {
        m.send({ cmd: 'show_song', id: k % 2 ? H.song : H.long, index: 0 }); await sleep(600); await steps(5, 600);
        const t = performance.now();
        m.send({ cmd: 'goto', index: 0 }); const took = await until(() => m.live.index === 0); await frame(); await frame();
        clicks.push(isNaN(took) ? NaN : performance.now() - t); await sleep(600);
        m.send({ cmd: 'show_verse', book: 19, chapter: 119, verse: 1 }); await sleep(600); await steps(8, 600);
        m.send({ cmd: 'show_doc', hash: H.pdf, page: (k * 5) % 35 }); await sleep(2500); await steps(4, 1200);
        m.send({ cmd: 'show_doc', hash: H.video1080p }); await sleep(5000);
        m.send({ cmd: 'blank' }); await sleep(800); m.send({ cmd: 'blank' });
        m.send({ cmd: 'logo' }); await sleep(800); m.send({ cmd: 'logo' });
        await out(`cycle ${k}`);
      }
      await out(`service, one click per cycle: ${st(clicks)}`);
      await check('click', max(clicks), 'click to painted during the service, worst');
      await set({ bg_image: '', blur: 0 });
    }
  } catch (e) {
    await out(`${T} ERROR ${e} ${e?.stack ?? ''}`);
    await out(`CHECK finished 0 ${T} crashed`); // the checks it never reached would otherwise just be missing
  }
  await out('DONE');
})();
