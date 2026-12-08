#!/usr/bin/env python3
"""Turn a ChurchDisplay service log into the spike's --song and --truth files.

The app writes every on-air command to <app data>/service-log/YYYY-MM-DD.jsonl (UTC date). Record the room during the
service, note when the recording started, then:

  log-to-truth.py LOG.jsonl --start "2026-11-29 10:31:05" [--db library.sqlite] [--out DIR]

--start is local time (or a Unix time in seconds). For every song put on air during the recording it writes
DIR/NN-truth.txt ("seconds slide_index" per slide change, seconds from the start of the recording) and, with --db,
DIR/NN-song.txt with the slides as the app showed them. Without --db it lists the songs so you can use vp-song.py.
Blank or logo ends the stretch; so does the next song. The song files hold real lyrics: keep them out of git.

App data: Linux ~/.local/share/<identifier>/, Windows %APPDATA%\\<identifier>\\ (identifier in tauri.conf.json).
"""
import argparse, datetime, json, os, sqlite3, sys

ap = argparse.ArgumentParser()
ap.add_argument('log')
ap.add_argument('--start', required=True, help='recording start: "YYYY-MM-DD HH:MM:SS" local time, or Unix seconds')
ap.add_argument('--db', help='library.sqlite, to write the song files too')
ap.add_argument('--out', default='.')
a = ap.parse_args()

start = float(a.start) if a.start.replace('.', '').isdigit() else datetime.datetime.fromisoformat(a.start).timestamp()
lines = [json.loads(l) for l in open(a.log, encoding='utf-8') if l.strip()]

# Stretches of one song on air, without blank/logo: (song_id, title, [(seconds, index, by)]).
runs, cur = [], None
for e in lines:
    sec = e['t'] / 1000 - start
    on = e['kind'] == 'song' and not e['blank'] and not e['logo']
    if cur and (not on or e['song_id'] != cur[0]):
        runs.append(cur); cur = None
    if on:
        if cur is None:
            cur = (e['song_id'], e['title'], [])
        if not cur[2] or cur[2][-1][1] != e['index']:
            cur[2].append((sec, e['index'], e['by']))
if cur:
    runs.append(cur)
runs = [r for r in runs if r[2][-1][0] >= 0]  # drop what ended before the recording started
if not runs:
    sys.exit('no song on air during the recording (check --start and the log date: files are named by UTC date)')

db = sqlite3.connect(a.db) if a.db else None
os.makedirs(a.out, exist_ok=True)
for n, (sid, title, changes) in enumerate(runs, 1):
    base = os.path.join(a.out, f'{n:02d}')
    with open(base + '-truth.txt', 'w') as f:
        for sec, idx, _ in changes:
            f.write(f'{max(sec, 0):.1f} {idx}\n')
    phone = sum(by == 'phone' for *_, by in changes)
    print(f'{n:02d}  {changes[0][0]:7.1f}s  {len(changes) - 1:2d} changes{f" ({phone} from the phone)" if phone else ""}  {title}')
    if db:
        row = db.execute('SELECT book, number, title, sections FROM songs WHERE id = ?', (sid,)).fetchone()
        if not row:
            print(f'    song {sid} not in the library (deleted?)'); continue
        book, number, title, sections = row
        with open(base + '-song.txt', 'w', encoding='utf-8') as f:
            f.write(f'# {number}. {title} ({book})\n')
            for s in json.loads(sections):
                f.write(s['text'].strip() + '\n\n')
