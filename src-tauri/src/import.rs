//! Importers: VideoPsalm songbooks, the plain JSON verse-list Bible and getBible (api.getbible.net/v2) translations.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub book: String,
    /// Song number in its songbook (VideoPsalm's song-level `ID`); 0 = unnumbered.
    pub number: u32,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub label: String,
    pub text: String,
}

impl Song {
    /// Clean up a song typed in the editor: trimmed fields, empty sections dropped, missing labels filled (S1, S2…).
    /// Errors are Italian, shown as-is in the editor.
    pub fn validated(mut self) -> Result<Song, String> {
        self.title = self.title.trim().to_string();
        self.book = self.book.trim().to_string();
        if self.title.is_empty() {
            return Err("manca il titolo".into());
        }
        if self.book.is_empty() {
            return Err("manca la raccolta".into());
        }
        self.sections = self
            .sections
            .into_iter()
            .map(|s| Section { label: s.label.trim().to_string(), text: s.text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string() })
            .filter(|s| !s.text.is_empty())
            .collect();
        if self.sections.is_empty() {
            return Err("scrivi almeno una strofa".into());
        }
        for (i, s) in self.sections.iter_mut().enumerate() {
            if s.label.is_empty() {
                s.label = format!("S{}", i + 1);
            }
        }
        Ok(self)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VpBook {
    #[serde(default)]
    text: String,
    songs: Vec<VpSong>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VpSong {
    guid: String,
    /// The song number in its songbook (what VideoPsalm and the old proiettore site show as "12. Title").
    /// Negative or missing means the song has no number.
    #[serde(rename = "ID", default)]
    id: Option<i64>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    verses: Vec<VpVerse>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VpVerse {
    tag: Option<u32>,
    #[serde(default)]
    text: String,
}

/// VideoPsalm writes relaxed JSON: BOM, unquoted keys, raw newlines and stray control chars inside strings.
fn relaxed_to_json(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + src.len() / 8);
    let mut chars = src.trim_start_matches('\u{feff}').chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            match c {
                '\\' => {
                    out.push(c);
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => {
                    in_str = false;
                    out.push(c);
                }
                '\n' => out.push_str("\\n"),
                '\t' => out.push(' '),
                c if c < ' ' => {} // stray control chars (\r, 0x1F after accents, …)
                c => out.push(c),
            }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut word = String::from(c);
            while let Some(&n) = chars.peek().filter(|n| n.is_ascii_alphanumeric() || **n == '_') {
                word.push(n);
                chars.next();
            }
            while chars.peek().is_some_and(|n| n.is_whitespace()) {
                chars.next();
            }
            if chars.peek() == Some(&':') {
                out.push('"');
                out.push_str(&word);
                out.push('"');
            } else {
                out.push_str(&word); // true / false / null
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Strip VideoPsalm inline markup like `<b>`, `</i>`, `<cFF0000>`, `<s40>`.
// ponytail: drops any `<…>` on one line; real lyrics never contain angle brackets in our samples.
fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        match rest[start..].find(['>', '\n']) {
            Some(end) if rest.as_bytes()[start + end] == b'>' => rest = &rest[start + end + 1..],
            _ => {
                out.push('<');
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

pub fn videopsalm_songs(src: &str) -> Result<Vec<Song>, serde_json::Error> {
    let book: VpBook = serde_json::from_str(&relaxed_to_json(src))?;
    let book_name = strip_markup(&book.text);
    Ok(book
        .songs
        .into_iter()
        .map(|s| {
            let mut verse_no = 0;
            Song {
                id: s.guid,
                title: strip_markup(&s.text),
                book: book_name.clone(),
                number: s.id.and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
                sections: s
                    .verses
                    .into_iter()
                    .map(|v| Section {
                        label: match v.tag {
                            None => {
                                verse_no += 1;
                                format!("S{verse_no}")
                            }
                            Some(1) => "Rit.".into(),
                            Some(n) => format!("T{n}"), // meaning of 2..9 still unconfirmed (PLAN.md)
                        },
                        text: strip_markup(&v.text),
                    })
                    .filter(|s| !s.text.is_empty())
                    .collect(),
            }
        })
        .filter(|s| !s.sections.is_empty()) // VideoPsalm books can hold empty placeholder songs
        .collect())
}

// ── Songs from other software ──

/// The songs in a file, whatever wrote it: the format is told from the content, never the extension (OpenSong files
/// have none, `.pro` is two different things). `name` is the file name, the title of last resort. Errors are Italian,
/// shown as-is in Settings.
pub fn song_file(name: &str, data: &[u8]) -> Result<Vec<Song>, String> {
    const UNKNOWN: &str = "formato non riconosciuto";
    let songs = if data.starts_with(b"SQLite format 3\0") {
        openlp_songs(data).map_err(|e| {
            log::warn!("import: {name}: {e}");
            "database non riconosciuto: serve songs.sqlite di OpenLP".to_string()
        })?
    } else {
        let src = std::str::from_utf8(data).ok().filter(|s| !s.contains('\0')).ok_or(UNKNOWN)?.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        match src.trim_start().chars().next() {
            Some('<') => {
                let doc = roxmltree::Document::parse(src.trim()).map_err(|e| {
                    log::warn!("import: {name}: {e}");
                    UNKNOWN
                })?;
                let root = doc.root_element();
                if root.tag_name().name() != "song" {
                    return Err(UNKNOWN.into());
                }
                let song = if child(root, "properties").is_some() { openlyrics(root) } else if child(root, "lyrics").is_some() { opensong(root, name) } else { return Err(UNKNOWN.into()) };
                song.into_iter().collect()
            }
            _ if ["{title:", "{title ", "{t:", "{t ", "{soc}", "{start_of_"].iter().any(|d| src.contains(d)) => chordpro(&src, name).into_iter().collect(),
            Some('{') => videopsalm_songs(&src).map_err(|e| {
                // Only where it failed: serde's message can quote the value, and that may be a lyric.
                log::warn!("import: {name}: bad JSON at line {} column {}", e.line(), e.column());
                UNKNOWN
            })?,
            _ => plain_song(&src).into_iter().collect(),
        }
    };
    if songs.is_empty() {
        return Err(UNKNOWN.into());
    }
    Ok(songs)
}

/// A song from a format with no id of its own: the id is a hash of what it says, so importing the same file again finds
/// it already here. None if it has no title or no text.
fn new_song(format: &str, title: &str, book: &str, number: u32, mut sections: Vec<Section>) -> Option<Song> {
    use sha2::{Digest, Sha256};
    sections.retain(|s| !s.text.is_empty());
    let (title, book) = (title.trim(), book.trim());
    if title.is_empty() || sections.is_empty() {
        log::info!("import: a {format} song without a title or text was skipped");
        return None;
    }
    let mut h = Sha256::new();
    for part in [format, book, title].into_iter().chain(sections.iter().map(|s| s.text.as_str())) {
        h.update(part);
        h.update([0]);
    }
    let id = h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect::<String>();
    Some(Song { id: format!("imp-{id}"), title: title.into(), book: book.into(), number, sections })
}

/// Leading digits of a songbook entry ("550A" → 550); 0 = unnumbered.
fn leading_number(s: &str) -> u32 {
    s.trim().chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

/// Trimmed lines, runs of spaces (left by removed chords) collapsed, blank lines at both ends dropped.
fn tidy(s: &str) -> String {
    s.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// Drop `open…close` spans that don't cross a line (chords, formatting tags).
fn strip_between(s: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        match rest[start..].find([close, '\n']) {
            Some(end) if rest[start + end..].starts_with(close) => rest = &rest[start + end + close.len_utf8()..],
            _ => {
                out.push(open);
                rest = &rest[start + open.len_utf8()..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A verse as the source names it ("v1", "c", "b2"): its name and its slides.
type Verses = Vec<(String, Vec<String>)>;

/// "C" and "c1" are the same verse.
fn verse_name(n: &str) -> String {
    let n = n.trim().to_lowercase();
    if n.chars().any(|c| c.is_ascii_digit()) { n } else { n + "1" }
}

fn add_slides(verses: &mut Verses, name: &str, slides: impl IntoIterator<Item = String>) {
    let name = verse_name(name);
    let slides: Vec<_> = slides.into_iter().filter(|s| !s.is_empty()).collect();
    match verses.iter_mut().find(|v| v.0 == name) {
        Some(v) => v.1.extend(slides),
        None => verses.push((name, slides)),
    }
}

/// Our sections are in the order they are sung, chorus repeated inline: expand the source's verse order. Names it
/// doesn't have are dropped; no usable order = file order.
fn ordered(verses: &Verses, order: &str) -> Vec<Section> {
    let mut picked: Vec<_> = order.split_whitespace().filter_map(|n| verses.iter().find(|v| v.0 == verse_name(n))).collect();
    if picked.is_empty() {
        picked = verses.iter().collect();
    }
    picked.into_iter().flat_map(|(name, slides)| slides.iter().map(move |text| Section { label: verse_label(name), text: text.clone() })).collect()
}

fn verse_label(name: &str) -> String {
    let (kind, n) = name.split_at(name.chars().next().map_or(0, char::len_utf8));
    match kind {
        "v" => format!("S{n}"),
        "c" => "Rit.".into(),
        "b" => "Bridge".into(),
        "p" => "Pre-Chorus".into(),
        "i" => "Intro".into(),
        "e" => "Finale".into(),
        "t" => "Tag".into(),
        _ => name.to_uppercase(),
    }
}

fn child<'a, 'i>(n: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == name)
}

/// Text of an element and its children, CDATA included.
fn all_text(n: roxmltree::Node) -> String {
    n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect()
}

fn child_text(n: roxmltree::Node, name: &str) -> String {
    child(n, name).map(all_text).unwrap_or_default().trim().to_string()
}

/// The text of `<lines>`: `<br/>` breaks, chords and formatting keep only the words inside them, comments go. Line
/// breaks in the XML source are only layout.
fn openlyrics_text(n: roxmltree::Node, out: &mut String) {
    for c in n.children() {
        if c.is_text() {
            out.push_str(&c.text().unwrap_or_default().replace('\n', " "));
            continue;
        }
        match c.tag_name().name() {
            "br" => out.push('\n'),
            "comment" => {}
            // OpenLP exports chords as formatting tags holding `[D]`.
            "tag" if { let t = all_text(c); t.starts_with('[') && t.ends_with(']') } => {}
            tag => {
                openlyrics_text(c, out);
                if tag == "line" {
                    out.push('\n'); // OpenLyrics 0.7
                }
            }
        }
    }
}

fn openlyrics(root: roxmltree::Node) -> Option<Song> {
    let props = child(root, "properties")?;
    let title = child(props, "titles").map(|t| child_text(t, "title")).unwrap_or_default();
    let book = child(props, "songbooks").and_then(|b| child(b, "songbook"));
    let attr = |name| book.and_then(|b| b.attribute(name)).unwrap_or_default();
    let mut verses = Verses::new();
    let mut lang = None; // one language per song: the first one
    let mut keep = |n: roxmltree::Node| n.attribute("lang").is_none_or(|l| *lang.get_or_insert_with(|| l.to_string()) == l);
    for v in child(root, "lyrics")?.children().filter(|v| v.tag_name().name() == "verse") {
        if !keep(v) {
            continue;
        }
        let mut slides: Vec<String> = vec![];
        let mut new_slide = true;
        for lines in v.children().filter(|l| l.tag_name().name() == "lines") {
            if !keep(lines) {
                continue;
            }
            let mut text = String::new();
            openlyrics_text(lines, &mut text);
            let repeat = lines.attribute("repeat").and_then(|r| r.parse().ok()).unwrap_or(1).clamp(1, 10);
            let text = vec![tidy(&text); repeat].join("\n");
            match slides.last_mut() {
                Some(last) if !new_slide => {
                    last.push('\n');
                    last.push_str(&text);
                }
                _ => slides.push(text),
            }
            new_slide = lines.attribute("break") == Some("optional");
        }
        add_slides(&mut verses, v.attribute("name").unwrap_or("v"), slides);
    }
    new_song("openlyrics", &title, attr("name"), leading_number(attr("entry")), ordered(&verses, &child_text(props, "verseOrder")))
}

/// OpenSong's lyrics: `[V1]` headers, `.` chord and `;` comment lines, a leading digit for stacked verses (`1 text` and
/// `2 text` under one `[V]`), `|` a line break, `||` a new slide. Same rules as OpenLP's importer.
fn opensong(root: roxmltree::Node, file: &str) -> Option<Song> {
    let mut slides: Vec<(String, String)> = vec![]; // (verse, text), a new entry at each header or `||`
    let mut header = "v".to_string();
    let mut fresh = true;
    for line in child_text(root, "lyrics").lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with(['.', ';']) || line.starts_with("---") || line.starts_with("-!!") {
            continue;
        }
        if let Some(h) = line.trim().strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            header = h.trim().to_lowercase();
            fresh = true;
            continue;
        }
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        let (name, text) = if digits > 0 {
            (format!("{}{}", header.trim_end_matches(|c: char| c.is_ascii_digit()), &line[..digits]), &line[digits..])
        } else {
            (header.clone(), line)
        };
        for (i, part) in text.replace('_', "").split("||").enumerate() {
            if fresh || i > 0 || slides.last().is_none_or(|s| s.0 != name) {
                // Stacked verses alternate line by line: keep adding to that verse's last slide.
                match slides.iter().rposition(|s| s.0 == name).filter(|_| digits > 0 && i == 0) {
                    Some(at) => {
                        slides[at].1.push('\n');
                        slides[at].1.push_str(&part.replace('|', "\n"));
                        continue;
                    }
                    None => slides.push((name.clone(), String::new())),
                }
                fresh = false;
            }
            let s = &mut slides.last_mut().unwrap().1;
            s.push('\n');
            s.push_str(&part.replace('|', "\n"));
        }
    }
    let mut verses = Verses::new();
    for (name, text) in slides {
        add_slides(&mut verses, &name, [tidy(&text)]);
    }
    let title = Some(child_text(root, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| file.to_string());
    new_song("opensong", &title, "", leading_number(&child_text(root, "hymn_number")), ordered(&verses, &child_text(root, "presentation")))
}

/// An OpenLP `songs.sqlite`. Its lyrics are OpenLyrics-like XML with `{st}…{/st}` formatting, ChordPro-style `[G]`
/// chords and `[---]` optional slide breaks in the text.
fn openlp_songs(data: &[u8]) -> Result<Vec<Song>, Box<dyn std::error::Error>> {
    with_sqlite(data, |db| {
        // Since 2.4 a song can be in many songbooks (we take one); before, `songs` itself held the only one.
        let (book, join) = if db.table_exists(None, "songs_songbooks")? {
            ("x.entry", "LEFT JOIN songs_songbooks x ON x.song_id = s.id LEFT JOIN song_books b ON b.id = x.songbook_id")
        } else {
            ("s.song_number", "LEFT JOIN song_books b ON b.id = s.song_book_id")
        };
        let mut q = db.prepare(&format!(
            "SELECT s.title, s.lyrics, coalesce(s.verse_order, ''), coalesce(b.name, ''), coalesce({book}, '') FROM songs s {join}
             GROUP BY s.id ORDER BY s.id"
        ))?;
        let mut rows = q.query([])?;
        let mut songs = vec![];
        while let Some(r) = rows.next()? {
            let (title, xml): (String, String) = (r.get(0)?, r.get(1)?);
            let (order, book, entry): (String, String, String) = (r.get(2)?, r.get(3)?, r.get(4)?);
            let Ok(doc) = roxmltree::Document::parse(xml.trim()) else {
                log::warn!("import: OpenLP song {} skipped, its lyrics are not XML", songs.len() + 1);
                continue;
            };
            let mut verses = Verses::new();
            let mut lang = None;
            for v in doc.descendants().filter(|n| n.tag_name().name() == "verse") {
                if v.attribute("lang").is_some_and(|l| *lang.get_or_insert_with(|| l.to_string()) != l) {
                    continue;
                }
                let kind = v.attribute("type").and_then(|t| t.chars().next()).unwrap_or('v');
                let text = all_text(v).replace("{br}", "\n");
                let text = strip_between(&strip_between(&text.replace("[---]", "\u{c}"), '[', ']'), '{', '}');
                add_slides(&mut verses, &format!("{kind}{}", v.attribute("label").unwrap_or_default()), text.split('\u{c}').map(tidy));
            }
            songs.extend(new_song("openlp", &title, &book, leading_number(&entry), ordered(&verses, &order)));
        }
        Ok(songs)
    })
}

/// SQLite reads files, not bytes: write them to a temporary one, read it, remove it.
fn with_sqlite<T>(data: &[u8], read: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> Result<T, Box<dyn std::error::Error>> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!("churchdisplay-import-{}-{}.sqlite", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&path, data)?;
    let r = rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|db| read(&db));
    if let Err(e) = std::fs::remove_file(&path) {
        log::warn!("import: could not remove {}: {e}", path.display());
    }
    Ok(r?)
}

/// ChordPro: chords dropped, a blank line starts a new slide, `{start_of_chorus}` / `{soc}` marks the chorus.
fn chordpro(src: &str, file: &str) -> Option<Song> {
    let mut title = String::new();
    let mut sections: Vec<Section> = vec![];
    let (mut text, mut part, mut verse, mut tab) = (String::new(), None::<&str>, 0, false);
    let mut flush = |text: &mut String, part: Option<&str>| {
        let t = tidy(text);
        text.clear();
        if !t.is_empty() {
            let label = part.map(str::to_string).unwrap_or_else(|| {
                verse += 1;
                format!("S{verse}")
            });
            sections.push(Section { label, text: t });
        }
    };
    for line in src.lines().chain([""]) {
        let line = line.trim();
        if let Some(d) = line.strip_prefix('{').and_then(|d| d.strip_suffix('}')) {
            let (key, value) = d.split_once([':', ' ']).unwrap_or((d, ""));
            match key.trim().to_lowercase().as_str() {
                "title" | "t" => title = value.trim().to_string(),
                k @ ("start_of_chorus" | "soc" | "start_of_bridge" | "sob" | "start_of_verse" | "sov") => {
                    flush(&mut text, part);
                    part = match k {
                        "start_of_chorus" | "soc" => Some("Rit."),
                        "start_of_bridge" | "sob" => Some("Bridge"),
                        _ => None,
                    };
                }
                "end_of_chorus" | "eoc" | "end_of_bridge" | "eob" | "end_of_verse" | "eov" => {
                    flush(&mut text, part);
                    part = None;
                }
                "start_of_tab" | "sot" => tab = true,
                "end_of_tab" | "eot" => tab = false,
                _ => {} // comments, key, tempo…
            }
        } else if line.is_empty() {
            flush(&mut text, part);
        } else if !tab && !line.starts_with('#') {
            let words = strip_between(line, '[', ']');
            if !words.trim().is_empty() {
                text.push_str(words.trim());
                text.push('\n');
            }
        }
    }
    let title = if title.is_empty() { file } else { &title };
    new_song("chordpro", title, "", 0, sections)
}

/// Slides from plain text, as pasted in the editor or read from a `.txt`: a blank line starts a new slide, and a first
/// line that is only a heading ("Rit.", "Chorus", "Strofa 2", "2."…) names it.
pub fn split_text(text: &str) -> Vec<Section> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut verse = 0;
    lines
        .split(|l| l.is_empty())
        .filter(|b| !b.is_empty())
        .map(|block| {
            let head = block[0].trim_end_matches(['.', ':', ')']).trim_end().to_lowercase();
            let (word, n) = head.split_once(' ').unwrap_or((head.as_str(), ""));
            let numbered = n.chars().all(|c| c.is_ascii_digit());
            let named = match word {
                "rit" | "ritornello" | "coro" | "chorus" | "refrain" if numbered => Some("Rit."),
                "bridge" | "ponte" if numbered => Some("Bridge"),
                "pre-chorus" | "prechorus" if numbered => Some("Pre-Chorus"),
                "intro" if numbered => Some("Intro"),
                "finale" | "ending" | "outro" if numbered => Some("Finale"),
                _ => None,
            };
            let bare = head.strip_prefix("strofa").or_else(|| head.strip_prefix("verse")).map_or(head.as_str(), str::trim_start);
            let is_verse = !bare.is_empty() && bare.chars().all(|c| c.is_ascii_digit());
            let body = if block.len() > 1 && (named.is_some() || is_verse) { &block[1..] } else { block };
            let label = match named.filter(|_| block.len() > 1) {
                Some(l) => l.to_string(),
                None => {
                    verse += 1;
                    format!("S{verse}")
                }
            };
            Section { label, text: body.join("\n") }
        })
        .collect()
}

/// A `.txt` song (CCLI SongSelect's layout): the title on the first line, then blank-separated blocks. SongSelect's
/// closing block (authors, copyright, licence) is dropped: we have no field for it.
fn plain_song(src: &str) -> Option<Song> {
    let (title, body) = src.trim_start().split_once('\n')?;
    // Other programs' files (SongBeamer `#…`, SongSelect `.usr` `[File]`, CSV, RTF) are not lyrics with odd titles.
    let foreign = !title.chars().any(char::is_alphabetic)
        || title.starts_with(['#', '['])
        || (title.starts_with('"') && title.contains("\","))
        || title.matches(',').count() >= 4 && !title.contains(", ")
        || body.contains("{\\rtf");
    if foreign {
        return None;
    }
    let body: Vec<&str> = body.lines().take_while(|l| !["CCLI", "©", "(c) "].iter().any(|m| l.trim_start().starts_with(m))).collect();
    new_song("text", title, "", 0, split_text(&body.join("\n")))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Bible {
    pub translation: String,
    pub verses: Vec<Verse>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Verse(pub u8, pub String, pub u16, pub u16, pub String); // book_no, book_name, chapter, verse, text

pub fn json_bible(src: &str) -> Result<Bible, serde_json::Error> {
    serde_json::from_str(src)
}

#[derive(Deserialize)]
struct GbBible {
    translation: String,
    books: Vec<GbBook>,
}
#[derive(Deserialize)]
struct GbBook {
    nr: u8,
    name: String,
    chapters: Vec<GbChapter>,
}
#[derive(Deserialize)]
struct GbChapter {
    chapter: u16,
    verses: Vec<GbVerse>,
}
#[derive(Deserialize)]
struct GbVerse {
    verse: u16,
    text: String,
}

/// A Bible file in any format we read: our plain JSON verse list, a getBible v2 translation (`{translation, books:
/// [{nr, name, chapters: [{chapter, verses: [{verse, text}]}]}]}`), Zefania XML or an OpenLP Bible (`.sqlite`), told
/// apart by content. Only the 66 books are kept. Errors are Italian, shown as-is in Settings.
pub fn any_bible(data: &[u8]) -> Result<Bible, String> {
    const UNKNOWN: &str = "file non riconosciuto: serve una Bibbia JSON, Zefania (.xml) o OpenLP (.sqlite)";
    let b = if data.starts_with(b"SQLite format 3\0") {
        openlp_bible(data).map_err(|e| {
            log::warn!("import: OpenLP Bible: {e}");
            UNKNOWN
        })?
    } else {
        let src = std::str::from_utf8(data).map_err(|_| UNKNOWN)?.trim_start_matches('\u{feff}').trim();
        if src.starts_with('<') {
            zefania(src).ok_or(UNKNOWN)?
        } else {
            match serde_json::from_str::<GbBible>(src) {
                Ok(g) => getbible(g),
                Err(_) => json_bible(src).map_err(|_| UNKNOWN)?,
            }
        }
    };
    let mut skipped: Vec<(u8, &str)> = b.verses.iter().filter(|v| !(1..=66).contains(&v.0)).map(|v| (v.0, v.1.as_str())).collect();
    skipped.dedup();
    for (no, name) in skipped {
        log::warn!("import: Bible «{}»: book {no} ({name}) skipped, only the 66 books are supported", b.translation);
    }
    let b = Bible {
        translation: b.translation.trim().to_string(),
        verses: b.verses.into_iter().filter(|v| (1..=66).contains(&v.0) && !v.4.is_empty()).collect(),
    };
    if b.translation.is_empty() {
        return Err("la Bibbia non ha un nome".into());
    }
    if b.verses.is_empty() {
        return Err("nessun versetto nel file".into());
    }
    Ok(b)
}

fn getbible(g: GbBible) -> Bible {
    Bible {
        translation: g.translation,
        verses: g
            .books
            .into_iter()
            .flat_map(|b| {
                let (nr, name) = (b.nr, b.name);
                b.chapters.into_iter().flat_map(move |c| {
                    let name = name.clone();
                    c.verses.into_iter().map(move |v| Verse(nr, name.clone(), c.chapter, v.verse, v.text.trim().to_string()))
                })
            })
            .collect(),
    }
}

/// Zefania XML: `XMLBIBLE/BIBLEBOOK[@bnumber]/CHAPTER[@cnumber]/VERS[@vnumber]`.
fn zefania(src: &str) -> Option<Bible> {
    let doc = roxmltree::Document::parse(src).map_err(|e| log::warn!("import: Zefania Bible: {e}")).ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "XMLBIBLE" {
        return None;
    }
    fn words(n: roxmltree::Node, out: &mut String) {
        for c in n.children() {
            match c.tag_name().name() {
                _ if c.is_text() => out.push_str(c.text().unwrap_or_default()),
                "NOTE" | "XREF" => {}
                "BR" => out.push(' '),
                _ => words(c, out),
            }
        }
    }
    let number = |n: roxmltree::Node, a| n.attribute(a).and_then(|v| v.trim().parse::<u16>().ok());
    let mut verses = vec![];
    for book in root.children().filter(|n| n.tag_name().name() == "BIBLEBOOK") {
        let Some(no) = number(book, "bnumber").and_then(|n| u8::try_from(n).ok()) else { continue };
        // ponytail: a file without book names gets the English ones; add `bsname` or a localised list if one turns up.
        let name = book.attribute("bname").unwrap_or_else(|| crate::bible::EN_NAMES.get(usize::from(no).wrapping_sub(1)).copied().unwrap_or_default());
        for chapter in book.children().filter(|n| n.tag_name().name() == "CHAPTER") {
            let Some(c) = number(chapter, "cnumber") else { continue };
            for v in chapter.children().filter(|n| n.tag_name().name() == "VERS") {
                let Some(n) = number(v, "vnumber") else { continue };
                let mut text = String::new();
                words(v, &mut text);
                verses.push(Verse(no, name.to_string(), c, n, tidy(&text.replace('\n', " "))));
            }
        }
    }
    let translation = root.attribute("biblename").map(str::to_string).or_else(|| child(root, "INFORMATION").map(|i| child_text(i, "title")))?;
    Some(Bible { translation, verses })
}

/// An OpenLP Bible: its `book_reference_id` is the canonical book number (67 on are deuterocanonical).
fn openlp_bible(data: &[u8]) -> Result<Bible, Box<dyn std::error::Error>> {
    with_sqlite(data, |db| {
        let translation = db.query_row("SELECT value FROM metadata WHERE key = 'name'", [], |r| r.get(0))?;
        let mut q = db.prepare("SELECT b.book_reference_id, b.name, v.chapter, v.verse, v.text FROM verse v JOIN book b ON b.id = v.book_id")?;
        let verses = q
            .query_map([], |r| {
                let text: String = r.get(4)?;
                Ok(Verse(r.get::<_, u32>(0)?.try_into().unwrap_or(0), r.get(1)?, r.get(2)?, r.get(3)?, tidy(&strip_between(&text.replace("{br}", " "), '{', '}'))))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Bible { translation, verses })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_relaxed_videopsalm() {
        let src = "\u{feff}{Text:\"Book\",Guid:\"b1\",Songs:[{Guid:\"s1\",ID:42,Text:\"Canto <b>uno</b>\",Verses:[\
            {ID:1,Text:\"riga a\u{1f}\nriga b\"},{ID:2,Tag:1,Text:\"<cFF0000>coro</c>\"},{ID:3,Tag:3,Text:\"x\"}]}],Live:true}";
        let songs = videopsalm_songs(src).unwrap();
        assert_eq!(songs[0].title, "Canto uno");
        assert_eq!(songs[0].book, "Book");
        assert_eq!(songs[0].number, 42);
        assert_eq!(videopsalm_songs(&src.replace("ID:42", "ID:-1")).unwrap()[0].number, 0);
        let s = &songs[0].sections;
        assert_eq!((s[0].label.as_str(), s[0].text.as_str()), ("S1", "riga a\nriga b"));
        assert_eq!((s[1].label.as_str(), s[1].text.as_str()), ("Rit.", "coro"));
        assert_eq!(s[2].label, "T3");
    }

    #[test]
    fn validates_edited_songs() {
        let sec = |label: &str, text: &str| Section { label: label.into(), text: text.into() };
        let s = Song { id: "x".into(), title: " Titolo ".into(), book: " Libro ".into(), number: 3, sections: vec![sec("", "  riga a  \nriga b \n"), sec("Rit.", " \n "), sec(" ", "c")] };
        let v = s.clone().validated().unwrap();
        assert_eq!((v.title.as_str(), v.book.as_str()), ("Titolo", "Libro"));
        assert_eq!(v.sections, [sec("S1", "riga a\nriga b"), sec("S2", "c")]);
        assert!(Song { title: " ".into(), ..s.clone() }.validated().is_err());
        assert!(Song { book: "".into(), ..s.clone() }.validated().is_err());
        assert!(Song { sections: vec![sec("S1", " ")], ..s }.validated().is_err());
    }

    #[test]
    fn parses_json_bible() {
        let b = json_bible(r#"{"translation":"T","verses":[[43,"Giovanni",3,16,"testo"]]}"#).unwrap();
        assert_eq!((b.verses[0].0, b.verses[0].2, b.verses[0].3), (43, 3, 16));
    }

    #[test]
    fn reads_either_bible_format() {
        let gb = r#"{"translation":" Prova ","lang":"it","books":[{"nr":43,"name":"Giovanni","chapters":[{"chapter":3,"name":"Giovanni 3",
            "verses":[{"chapter":3,"verse":16,"name":"Giovanni 3:16","text":"testo uno "},{"chapter":3,"verse":17,"text":" "}]}]}]}"#;
        let b = any_bible(gb.as_bytes()).unwrap();
        assert_eq!(b.translation, "Prova");
        assert_eq!(b.verses.len(), 1); // the empty verse is dropped
        assert_eq!((b.verses[0].0, b.verses[0].1.as_str(), b.verses[0].2, b.verses[0].3, b.verses[0].4.as_str()), (43, "Giovanni", 3, 16, "testo uno"));
        assert_eq!(any_bible("\u{feff}{\"translation\":\"T\",\"verses\":[[1,\"Genesi\",1,1,\"a\"]]}".as_bytes()).unwrap().verses.len(), 1);
        assert!(any_bible(b"{}").is_err() && any_bible(br#"{"translation":"T","verses":[]}"#).is_err());
    }

    fn parsed(data: &str) -> Vec<Song> {
        song_file("file", data.as_bytes()).unwrap()
    }
    fn slides(s: &Song) -> Vec<(&str, &str)> {
        s.sections.iter().map(|x| (x.label.as_str(), x.text.as_str())).collect()
    }

    #[test]
    fn reads_openlyrics() {
        let src = r#"<?xml version="1.0" encoding="UTF-8"?>
<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.9">
  <properties><titles><title>Titolo prova</title><title>Altro</title></titles>
    <songbooks><songbook name="Libro" entry="550A"/></songbooks><verseOrder>v1 c v2 c</verseOrder></properties>
  <lyrics>
    <verse name="v1" lang="it"><lines><chord name="C"/>uno <chord name="G">due</chord><br/>
        <tag name="red">tre</tag><comment>nota</comment></lines></verse>
    <verse name="v1" lang="en"><lines>one</lines></verse>
    <verse name="c"><lines break="optional">coro a</lines><lines repeat="2">coro b</lines></verse>
    <verse name="v2"><lines>quattro</lines></verse>
    <instrument name="i"><lines><line>x</line></lines></instrument>
  </lyrics>
</song>"#;
        let s = &parsed(src)[0];
        assert_eq!((s.title.as_str(), s.book.as_str(), s.number), ("Titolo prova", "Libro", 550));
        let chorus = [("Rit.", "coro a"), ("Rit.", "coro b\ncoro b")];
        assert_eq!(slides(s), [&[("S1", "uno due\ntre")][..], &chorus, &[("S2", "quattro")], &chorus].concat());
        // Same file → same id; other lyrics → another id.
        assert_eq!(s.id, parsed(src)[0].id);
        assert_ne!(s.id, parsed(&src.replace("quattro", "cinque"))[0].id);
    }

    #[test]
    fn reads_opensong() {
        let src = "<song><title>Aperta</title><hymn_number>12</hymn_number><presentation>V1 C V2 C X</presentation><lyrics>\
[V]\n.C   G\n1 pri_ma| riga\n2 seconda\n;commento\n[C]\n.Am\n coro || seguito\n---\n</lyrics></song>";
        let s = &parsed(src)[0];
        assert_eq!((s.title.as_str(), s.book.as_str(), s.number), ("Aperta", "", 12));
        assert_eq!(slides(s), [("S1", "prima\nriga"), ("Rit.", "coro"), ("Rit.", "seguito"), ("S2", "seconda"), ("Rit.", "coro"), ("Rit.", "seguito")]);
    }

    #[test]
    fn reads_chordpro() {
        let src = "{title: Accordi}\n# nota\n{c: piano}\n[C]uno [G]due\n[Am]\ntre\n\n{soc}\ncoro\n{eoc}\n{start_of_tab}\ne|--\n{end_of_tab}\nquattro\n\n{start_of_bridge}\nponte\n{end_of_bridge}\n";
        let s = &parsed(src)[0];
        assert_eq!(s.title, "Accordi");
        assert_eq!(slides(s), [("S1", "uno due\ntre"), ("Rit.", "coro"), ("S2", "quattro"), ("Bridge", "ponte")]);
    }

    #[test]
    fn reads_plain_text() {
        let src = "Testo semplice\r\n\r\nVerse 1\r\nuno\r\ndue\r\n\r\nChorus\r\ncoro\r\n\r\n2.\r\ntre\r\n\r\nBridge\r\nponte\r\n\r\nCCLI Song # 1\r\nAutore\r\n© Editore\r\n";
        let s = &parsed(src)[0];
        assert_eq!(s.title, "Testo semplice");
        assert_eq!(slides(s), [("S1", "uno\ndue"), ("Rit.", "coro"), ("S2", "tre"), ("Bridge", "ponte")]);
    }

    #[test]
    fn reads_openlp_database() {
        let path = std::env::temp_dir().join(format!("cd-test-openlp-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            r#"CREATE TABLE songs(id INTEGER PRIMARY KEY, title TEXT, lyrics TEXT, verse_order TEXT);
            CREATE TABLE song_books(id INTEGER PRIMARY KEY, name TEXT);
            CREATE TABLE songs_songbooks(songbook_id INTEGER, song_id INTEGER, entry TEXT);
            INSERT INTO songs VALUES(1, 'Dal database', '<?xml version=''1.0'' encoding=''UTF-8''?><song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[{st}uno{/st} [G]due{br}tre
[---]
quattro]]></verse><verse type="c" label="1"><![CDATA[coro]]></verse></lyrics></song>', 'c1 v1');
            INSERT INTO songs VALUES(2, 'Vuoto', '<song><lyrics/></song>', '');
            INSERT INTO song_books VALUES(7, 'Innario'); INSERT INTO songs_songbooks VALUES(7, 1, '3');"#,
        )
        .unwrap();
        drop(c);
        let songs = song_file("songs.sqlite", &std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!((songs[0].title.as_str(), songs[0].book.as_str(), songs[0].number), ("Dal database", "Innario", 3));
        assert_eq!(slides(&songs[0]), [("Rit.", "coro"), ("S1", "uno due\ntre"), ("S1", "quattro")]);
    }

    #[test]
    fn openlyrics_drops_chords_written_as_formatting_tags() {
        let src = r#"<song version="0.8"><properties><titles><title>T</title></titles></properties>
<lyrics><verse name="v1"><lines><tag name="c">[D]</tag>uno <tag name="c">[Ami]</tag>due <tag name="red">tre</tag></lines></verse></lyrics></song>"#;
        assert_eq!(slides(&parsed(src)[0]), [("S1", "uno due tre")]);
    }

    #[test]
    fn opensong_ignores_blank_lines() {
        let src = "<song><title>T</title><lyrics>[V1]\n uno\n \n\n due\n</lyrics></song>";
        assert_eq!(slides(&parsed(src)[0]), [("S1", "uno\ndue")]);
    }

    #[test]
    fn reads_chordpro_directives_without_a_colon() {
        assert_eq!(parsed("{t Prova}\n[C]uno")[0].title, "Prova");
        assert_eq!(parsed("{title Prova}\n[C]uno")[0].title, "Prova");
    }

    /// Other programs' files must not come in as plain-text songs with their headers as lyrics.
    #[test]
    fn rejects_other_programs_text_files() {
        for data in [
            "#LangCount=1\n#Title=x\n---\nuno",                  // SongBeamer
            "[File]\nType=SongSelect Import File\n[S A1]\nx=1", // SongSelect .usr
            "\"SongID\",\"Title\"\n\"1\",\"x\"",                // CSV
            "SONGNR,TITLE,AUTHOR,COPYRIGHT,LYRICS\n1,x,y,z,w",  // CSV without quotes
            "\n-------------\nA002\n\nuno",                     // Lyrix
            "1\nuno\ndue",                                      // no title
            "Titolo\n\n{\\rtf1 uno}",                           // RTF inside
        ] {
            assert_eq!(song_file("x", data.as_bytes()).unwrap_err(), "formato non riconosciuto", "{data:?}");
        }
        assert_eq!(parsed("\"Osanna\" al Re\n\nuno")[0].title, "\"Osanna\" al Re");
    }

    /// Before 2.4, OpenLP kept one songbook per song, in `songs` itself.
    #[test]
    fn reads_an_old_openlp_database() {
        let path = std::env::temp_dir().join(format!("cd-test-openlp-old-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE songs(id INTEGER PRIMARY KEY, title TEXT, lyrics TEXT, verse_order TEXT, song_book_id INTEGER, song_number TEXT);
            CREATE TABLE song_books(id INTEGER PRIMARY KEY, name TEXT);
            INSERT INTO songs VALUES(1, 'Vecchio', '<song><lyrics><verse type=\"v\" label=\"1\"><![CDATA[uno]]></verse></lyrics></song>', '', 7, '12');
            INSERT INTO song_books VALUES(7, 'Innario');",
        )
        .unwrap();
        drop(c);
        let songs = song_file("songs.sqlite", &std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((songs[0].title.as_str(), songs[0].book.as_str(), songs[0].number), ("Vecchio", "Innario", 12));
    }

    /// Runs against other programs' real files, downloaded into `samples/import/` (kb/import.md says from where).
    /// `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn parses_downloaded_samples() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/import");
        let read = |p: &str| std::fs::read(dir.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        let songs = |p: &str| song_file("x", &read(&format!("openlp/tests/resources/songs/{p}")));
        for p in [
            "openlp/songs-1.9.7.sqlite", "openlp/songs-2.4.6.sqlite", "songs-2.2-invalid.sqlite",
            "openlyrics/duchu-tags.xml", "openlyrics/What a friend we have in Jesus.xml", "opensong/Amazing Grace",
            "opensong/Beautiful Garden Of Prayer", "chordpro/swing-low.chordpro", "songselect/TestSong.txt",
            "videopsalm/videopsalm-as-safe-a-stronghold.json",
        ] {
            let s = songs(p).unwrap_or_else(|e| panic!("{p}: {e}"));
            // No chords or markup left on screen.
            assert!(s.iter().flat_map(|s| &s.sections).all(|x| !x.text.contains(['[', '{', '<'])), "{p}: {s:?}");
        }
        for p in [
            "songbeamer/Amazing Grace.sng", "songpro/amazing-grace.txt", "songselect/TestSong.bin", "lyrix/A002.TXT",
            "sundayplus/Amazing Grace.ptf", "worshipassistant/du_herr.csv", "zionworx/amazing-grace-arabic.csv",
            "propresenter/Amazing Grace.pro6", "easyworship/Songs.DB",
        ] {
            assert!(songs(p).is_err(), "{p} should not be recognised");
        }
        let examples = std::fs::read_dir(dir.join("openlyrics/songs")).unwrap();
        for e in examples {
            let p = e.unwrap().path();
            song_file("x", &std::fs::read(&p).unwrap()).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        }
        let b = any_bible(&read("zefania/SF_2009-01-23_ITA_ITADIO_(1649 ITALIAN GIOVANNI DIODATI BIBBIA).xml")).unwrap();
        assert_eq!((b.verses.len(), b.verses[0].1.as_str()), (31_102, "Genesi"));
        assert!(any_bible(&read("openlp/tests/resources/bibles/tests.sqlite")).is_ok());
    }

    #[test]
    fn rejects_unknown_files() {
        for data in [&b"\x89PNG\r\n\x1a\n\0\0"[..], b"una riga sola", b"<html><body>x</body></html>", b"{\"a\":1}", b""] {
            assert_eq!(song_file("x", data).unwrap_err(), "formato non riconosciuto", "{data:?}");
        }
    }

    /// The verses as (book, book name, chapter, verse, text).
    fn verses(b: &Bible) -> Vec<(u8, &str, u16, u16, &str)> {
        b.verses.iter().map(|v| (v.0, v.1.as_str(), v.2, v.3, v.4.as_str())).collect()
    }

    #[test]
    fn reads_zefania_without_deuterocanonical_books() {
        let src = r#"<?xml version="1.0" encoding="utf-8"?>
<XMLBIBLE biblename="Prova Zefania"><INFORMATION><title>x</title></INFORMATION>
  <BIBLEBOOK bnumber="43" bname="Giovanni"><CHAPTER cnumber="3">
    <VERS vnumber="16">uno <STYLE css="x">due</STYLE><NOTE type="x">nota</NOTE><BR art="x-nl"/>tre</VERS></CHAPTER></BIBLEBOOK>
  <BIBLEBOOK bnumber="1"><CHAPTER cnumber="1"><VERS vnumber="1">in principio</VERS></CHAPTER></BIBLEBOOK>
  <BIBLEBOOK bnumber="67" bname="Tobia"><CHAPTER cnumber="1"><VERS vnumber="1">no</VERS></CHAPTER></BIBLEBOOK>
</XMLBIBLE>"#;
        let b = any_bible(src.as_bytes()).unwrap();
        assert_eq!(b.translation, "Prova Zefania");
        assert_eq!(verses(&b), [(43, "Giovanni", 3, 16, "uno due tre"), (1, "Genesis", 1, 1, "in principio")]);
        assert!(any_bible(b"<html/>").is_err());
    }

    #[test]
    fn reads_openlp_bible() {
        let path = std::env::temp_dir().join(format!("cd-test-openlp-bible-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE metadata(key TEXT, value TEXT);
            CREATE TABLE book(id INTEGER PRIMARY KEY, book_reference_id INTEGER, testament_reference_id INTEGER, name TEXT);
            CREATE TABLE verse(id INTEGER PRIMARY KEY, book_id INTEGER, chapter INTEGER, verse INTEGER, text TEXT);
            INSERT INTO metadata VALUES('name', 'Prova OpenLP');
            INSERT INTO book VALUES(1, 43, 2, 'Giovanni'); INSERT INTO book VALUES(2, 67, 3, 'Tobia');
            INSERT INTO verse VALUES(1, 1, 3, 16, '{wj}testo{/wj} uno'); INSERT INTO verse VALUES(2, 2, 1, 1, 'no');",
        )
        .unwrap();
        drop(c);
        let b = any_bible(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(b.translation, "Prova OpenLP");
        assert_eq!(verses(&b), [(43, "Giovanni", 3, 16, "testo uno")]);
    }

    /// Runs against the user's real files in `samples/` (gitignored). `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn parses_real_samples() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples");
        let mut songs = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "json") {
                continue; // subfolders, .vpc, .bak
            }
            let src = std::fs::read_to_string(&p).unwrap();
            if p.ends_with("bible.json") {
                let b = json_bible(&src).unwrap();
                assert_eq!(b.verses.len(), 31_105);
            } else {
                let s = videopsalm_songs(&src).unwrap_or_else(|e| panic!("{p:?}: {e}"));
                let bad: Vec<_> = s.iter().filter(|s| s.title.is_empty() || s.sections.is_empty()).map(|s| (s.title.len(), s.sections.len())).collect();
                assert!(bad.is_empty(), "{p:?} (title_len, sections): {bad:?}");
                songs += s.len();
            }
        }
        assert_eq!(songs, 1_306); // 1,309 in the files, 3 are empty
    }
}
