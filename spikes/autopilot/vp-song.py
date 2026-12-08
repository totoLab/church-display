#!/usr/bin/env python3
"""Extract one song from a VideoPsalm songbook into the spike's song format.

Usage: vp-song.py SONGBOOK.json NUMBER > song.txt   (or a title fragment instead of NUMBER)
Same relaxed-JSON fix-up and markup stripping as src-tauri/src/import.rs.
The output holds real lyrics: keep it out of git.
"""
import json, re, sys

def relaxed_to_json(src):
    out, i, in_str, n = [], 0, False, len(src)
    src = src.lstrip('﻿')
    n = len(src)
    while i < n:
        c = src[i]
        if in_str:
            if c == '\\':
                out.append(src[i:i + 2]); i += 2; continue
            if c == '"': in_str = False; out.append(c)
            elif c == '\n': out.append('\\n')
            elif c == '\t': out.append(' ')
            elif c < ' ': pass
            else: out.append(c)
        elif c == '"':
            in_str = True; out.append(c)
        elif c.isascii() and (c.isalpha() or c == '_'):
            j = i + 1
            while j < n and src[j].isascii() and (src[j].isalnum() or src[j] == '_'): j += 1
            word = src[i:j]
            while j < n and src[j].isspace(): j += 1
            out.append(f'"{word}"' if j < n and src[j] == ':' else word)
            i = j; continue
        else:
            out.append(c)
        i += 1
    return ''.join(out)

def strip_markup(s):
    return re.sub(r'<[^>\n]*>', '', s).strip()

book = json.loads(relaxed_to_json(open(sys.argv[1], encoding='utf-8').read()))
key = sys.argv[2]
songs = [s for s in book['Songs'] if (str(s.get('ID')) == key if key.lstrip('-').isdigit() else key.lower() in s.get('Text', '').lower())]
if not songs:
    sys.exit(f'no song {key!r}')
song = songs[0]
print(f"# {song.get('ID')}. {strip_markup(song.get('Text', ''))} ({strip_markup(book.get('Text', ''))})")
for v in song.get('Verses', []):
    text = '\n'.join(l.strip() for l in strip_markup(v.get('Text', '')).split('\n') if l.strip())
    if text:
        print(('R: ' if v.get('Tag') == 1 else '') + text + '\n')
