//! Song library and Bibles in SQLite.
//!
//! The `changes` table is the source of truth and the edit history: one row per change to a song
//! (the full song, or a deletion), stamped with a hybrid logical clock (HLC). `songs` and `songs_fts`
//! are a materialized view of the latest change per song, so "last edit wins" is just `max(hlc)`.
//! Sync will exchange `changes` rows between machines (see PLAN.md "Sync"); merging them is idempotent.
use crate::import::{Bible, Song, Verse};
use crate::settings::Settings;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub type Result<T> = rusqlite::Result<T>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS changes (
    hlc TEXT PRIMARY KEY,          -- '<ms:13>.<counter:05>.<machine>': sorts in causal order
    machine TEXT NOT NULL,
    song_id TEXT NOT NULL,
    song TEXT                      -- full song as JSON; NULL = deleted
);
CREATE INDEX IF NOT EXISTS changes_song ON changes (song_id, hlc);
CREATE TABLE IF NOT EXISTS songs (
    rowid INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    book TEXT NOT NULL,
    number INTEGER NOT NULL,       -- 0 = unnumbered
    title TEXT NOT NULL,
    sections TEXT NOT NULL,        -- JSON [{label, text}]
    hlc TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS songs_order ON songs (book, number = 0, number, title COLLATE NOCASE);
-- Accent- and case-insensitive word search. rowid = songs.rowid.
CREATE VIRTUAL TABLE IF NOT EXISTS songs_fts USING fts5 (
    title, body, number, tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TABLE IF NOT EXISTS bible_verses (
    translation TEXT NOT NULL,
    book INTEGER NOT NULL,
    book_name TEXT NOT NULL,
    chapter INTEGER NOT NULL,
    verse INTEGER NOT NULL,
    text TEXT NOT NULL,
    PRIMARY KEY (translation, book, chapter, verse)
) WITHOUT ROWID;
";

/// One entry of a song's history (and of the sync log).
#[derive(Debug, Clone, Serialize)]
pub struct Change {
    pub hlc: String,
    pub machine: String,
    pub song_id: String,
    /// `None` = the song was deleted.
    pub song: Option<Song>,
}

#[derive(Debug, Serialize)]
pub struct SongRef {
    pub id: String,
    pub title: String,
    pub book: String,
    pub number: u32,
}

pub struct Db {
    conn: Connection,
    machine: String,
    /// Last HLC issued or seen: (wall ms, counter).
    clock: (u64, u32),
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn parse_hlc(h: &str) -> Option<(u64, u32)> {
    let mut p = h.splitn(3, '.');
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

fn json_err(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        let machine: String = match conn.query_row("SELECT value FROM meta WHERE key = 'machine'", [], |r| r.get(0)).optional()? {
            Some(m) => m,
            None => {
                let m: String = conn.query_row("SELECT lower(hex(randomblob(8)))", [], |r| r.get(0))?;
                conn.execute("INSERT INTO meta (key, value) VALUES ('machine', ?1)", [&m])?;
                m
            }
        };
        let last: Option<String> = conn.query_row("SELECT max(hlc) FROM changes", [], |r| r.get(0))?;
        let clock = last.as_deref().and_then(parse_hlc).unwrap_or((0, 0));
        Ok(Db { conn, machine, clock })
    }

    pub fn machine(&self) -> &str {
        &self.machine
    }

    /// Next timestamp: never behind the wall clock, always after everything issued or seen.
    fn tick(&mut self) -> String {
        let now = now_ms();
        self.clock = if now > self.clock.0 { (now, 0) } else { (self.clock.0, self.clock.1 + 1) };
        format!("{:013}.{:05}.{}", self.clock.0, self.clock.1, self.machine)
    }

    // ---- songs ----

    pub fn song_count(&self) -> Result<usize> {
        self.conn.query_row("SELECT count(*) FROM songs", [], |r| r.get::<_, i64>(0)).map(|n| n as usize)
    }

    pub fn song(&self, id: &str) -> Result<Option<Song>> {
        self.conn
            .query_row("SELECT id, book, number, title, sections FROM songs WHERE id = ?1", [id], |r| {
                Ok(Song { id: r.get(0)?, book: r.get(1)?, number: r.get(2)?, title: r.get(3)?, sections: serde_json::from_str(&r.get::<_, String>(4)?).map_err(json_err)? })
            })
            .optional()
    }

    /// Save a new or edited song. Returns false (and logs nothing) if it is unchanged.
    pub fn save_song(&mut self, song: &Song) -> Result<bool> {
        if self.song(&song.id)?.as_ref() == Some(song) {
            return Ok(false);
        }
        let hlc = self.tick();
        self.record(&Change { hlc, machine: self.machine.clone(), song_id: song.id.clone(), song: Some(song.clone()) })?;
        Ok(true)
    }

    pub fn delete_song(&mut self, id: &str) -> Result<bool> {
        if self.song(id)?.is_none() {
            return Ok(false);
        }
        let hlc = self.tick();
        self.record(&Change { hlc, machine: self.machine.clone(), song_id: id.into(), song: None })?;
        Ok(true)
    }

    /// Import many songs in one transaction (VideoPsalm import). Unchanged songs log nothing. Returns how many changed.
    pub fn import_songs(&mut self, songs: &[Song]) -> Result<usize> {
        self.conn.execute_batch("BEGIN")?;
        let r = songs.iter().try_fold(0, |n, s| Ok(n + self.save_song(s)? as usize));
        self.conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        r
    }

    /// Every change to a song, newest first.
    pub fn history(&self, song_id: &str) -> Result<Vec<Change>> {
        let mut st = self.conn.prepare("SELECT hlc, machine, song_id, song FROM changes WHERE song_id = ?1 ORDER BY hlc DESC")?;
        let rows = st.query_map([song_id], |r| {
            let song: Option<String> = r.get(3)?;
            Ok(Change { hlc: r.get(0)?, machine: r.get(1)?, song_id: r.get(2)?, song: song.map(|s| serde_json::from_str(&s)).transpose().map_err(json_err)? })
        })?;
        rows.collect()
    }

    /// Undo: bring back the song as it was at change `hlc`, as a new change (history is never rewritten).
    pub fn restore(&mut self, song_id: &str, hlc: &str) -> Result<bool> {
        let old: Option<Option<String>> = self
            .conn
            .query_row("SELECT song FROM changes WHERE song_id = ?1 AND hlc = ?2", [song_id, hlc], |r| r.get(0))
            .optional()?;
        match old {
            None => Ok(false),
            Some(None) => self.delete_song(song_id),
            Some(Some(json)) => self.save_song(&serde_json::from_str(&json).map_err(json_err)?),
        }
    }

    #[allow(dead_code)] // used by sync (M1), tested below
    /// Changes from other machines (sync). Already-known changes are ignored, so merging twice is harmless.
    pub fn merge(&mut self, changes: &[Change]) -> Result<()> {
        self.conn.execute_batch("BEGIN")?;
        let r = changes.iter().try_for_each(|c| {
            if let Some(t) = parse_hlc(&c.hlc) {
                self.clock = self.clock.max(t);
            }
            self.record(c)
        });
        self.conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        r
    }

    /// Append a change to the log, then refresh that song's materialized row from its latest change.
    fn record(&self, c: &Change) -> Result<()> {
        let json = c.song.as_ref().map(serde_json::to_string).transpose().map_err(json_err)?;
        self.conn.execute(
            "INSERT OR IGNORE INTO changes (hlc, machine, song_id, song) VALUES (?1, ?2, ?3, ?4)",
            params![c.hlc, c.machine, c.song_id, json],
        )?;
        let (hlc, latest): (String, Option<String>) =
            self.conn.query_row("SELECT hlc, song FROM changes WHERE song_id = ?1 ORDER BY hlc DESC LIMIT 1", [&c.song_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let current: Option<(i64, String)> =
            self.conn.query_row("SELECT rowid, hlc FROM songs WHERE id = ?1", [&c.song_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if current.as_ref().is_some_and(|(_, h)| *h == hlc) {
            return Ok(()); // the view already shows the latest change
        }
        if let Some((rowid, _)) = current {
            self.conn.execute("DELETE FROM songs_fts WHERE rowid = ?1", [rowid])?;
            self.conn.execute("DELETE FROM songs WHERE rowid = ?1", [rowid])?;
        }
        let Some(json) = latest else { return Ok(()) }; // deleted
        let s: Song = serde_json::from_str(&json).map_err(json_err)?;
        let sections = serde_json::to_string(&s.sections).map_err(json_err)?;
        self.conn.execute(
            "INSERT INTO songs (id, book, number, title, sections, hlc) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![s.id, s.book, s.number, s.title, sections, hlc],
        )?;
        let body = s.sections.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join("\n");
        let number = if s.number > 0 { s.number.to_string() } else { String::new() };
        self.conn.execute(
            "INSERT INTO songs_fts (rowid, title, body, number) VALUES (?1, ?2, ?3, ?4)",
            params![self.conn.last_insert_rowid(), s.title, body, number],
        )?;
        Ok(())
    }

    /// A fresh id for a song typed in the editor (imported songs keep their VideoPsalm GUID).
    pub fn new_song_id(&self) -> Result<String> {
        self.conn.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
    }

    /// Songs whose latest change is a deletion, newest deletion first, as they were before being deleted.
    pub fn deleted_songs(&self, limit: usize) -> Result<Vec<SongRef>> {
        let mut st = self.conn.prepare(
            "SELECT (SELECT song FROM changes p WHERE p.song_id = c.song_id AND p.song IS NOT NULL ORDER BY p.hlc DESC LIMIT 1)
             FROM changes c
             WHERE c.song IS NULL AND c.hlc = (SELECT max(hlc) FROM changes WHERE song_id = c.song_id)
             ORDER BY c.hlc DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| r.get::<_, Option<String>>(0))?;
        let mut out = vec![];
        for json in rows {
            if let Some(json) = json? {
                let s: Song = serde_json::from_str(&json).map_err(json_err)?;
                out.push(SongRef { id: s.id, title: s.title, book: s.book, number: s.number });
            }
        }
        Ok(out)
    }

    /// Song search: every word must appear (as a word prefix, accent-insensitive) in the title, the lyrics,
    /// or be the song number. Songs whose title (or number) matches every word come first, then library order.
    /// An empty query lists songs in library order (browsing a songbook).
    pub fn search(&self, q: &str, book: Option<&str>, limit: usize) -> Result<Vec<SongRef>> {
        let words: Vec<String> = q
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| if w.chars().all(|c| c.is_ascii_digit()) { format!("\"{w}\"") } else { format!("\"{w}\"*") })
            .collect();
        let order = "s.book, s.number = 0, s.number, s.title COLLATE NOCASE";
        let row = |r: &rusqlite::Row| Ok(SongRef { id: r.get(0)?, title: r.get(1)?, book: r.get(2)?, number: r.get(3)? });
        if words.is_empty() {
            let sql = format!("SELECT s.id, s.title, s.book, s.number FROM songs s WHERE ?1 IS NULL OR s.book = ?1 ORDER BY {order} LIMIT ?2");
            return self.conn.prepare(&sql)?.query_map(params![book, limit as i64], row)?.collect();
        }
        let all = words.join(" ");
        let in_title = format!("{{title number}} : ({all})");
        let sql = format!(
            "SELECT s.id, s.title, s.book, s.number FROM songs_fts f JOIN songs s ON s.rowid = f.rowid
             WHERE songs_fts MATCH ?1 AND (?2 IS NULL OR s.book = ?2)
             ORDER BY s.rowid NOT IN (SELECT rowid FROM songs_fts WHERE songs_fts MATCH ?3), {order}
             LIMIT ?4"
        );
        self.conn.prepare(&sql)?.query_map(params![all, book, in_title, limit as i64], row)?.collect()
    }

    /// Songbook names with their song counts, alphabetical.
    pub fn songbooks(&self) -> Result<Vec<(String, usize)>> {
        self.conn.prepare("SELECT book, count(*) FROM songs GROUP BY book ORDER BY book")?.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect()
    }

    // ---- settings (this machine only; not part of the change log) ----

    /// Saved settings, or the defaults on first run. Unreadable settings (e.g. from a newer version) also fall back.
    pub fn settings(&self) -> Result<Settings> {
        let json: Option<String> = self.conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).optional()?;
        Ok(json.and_then(|j| serde_json::from_str::<Settings>(&j).ok()).and_then(|s| s.validated().ok()).unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        let json = serde_json::to_string(s).map_err(json_err)?;
        self.conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('settings', ?1)", [json])?;
        Ok(())
    }

    // ---- Bibles (imported files, read-only; not part of the change log) ----

    /// Import (or replace) a translation and make it the active one.
    pub fn import_bible(&mut self, b: &Bible) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM bible_verses WHERE translation = ?1", [&b.translation])?;
        {
            let mut st = tx.prepare("INSERT OR REPLACE INTO bible_verses (translation, book, book_name, chapter, verse, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for v in &b.verses {
                st.execute(params![b.translation, v.0, v.1, v.2, v.3, v.4])?;
            }
        }
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('bible', ?1)", [&b.translation])?;
        tx.commit()
    }

    /// The active translation, if one was imported.
    pub fn bible(&self) -> Result<Option<Bible>> {
        let Some(translation) = self.conn.query_row("SELECT value FROM meta WHERE key = 'bible'", [], |r| r.get::<_, String>(0)).optional()? else {
            return Ok(None);
        };
        let verses = self
            .conn
            .prepare("SELECT book, book_name, chapter, verse, text FROM bible_verses WHERE translation = ?1 ORDER BY book, chapter, verse")?
            .query_map([&translation], |r| Ok(Verse(r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(Bible { translation, verses }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::Section;

    fn song(id: &str, book: &str, number: u32, title: &str, text: &str) -> Song {
        Song { id: id.into(), book: book.into(), number, title: title.into(), sections: vec![Section { label: "S1".into(), text: text.into() }] }
    }

    fn ids(r: Vec<SongRef>) -> Vec<String> {
        r.into_iter().map(|s| s.id).collect()
    }

    fn library() -> Db {
        let mut db = Db::memory().unwrap();
        db.import_songs(&[
            song("a", "Libro A", 2, "Città sul monte", "parole qualsiasi"),
            song("b", "Libro A", 1, "Prima canzone", "la città lontana"),
            song("c", "Libro B", 0, "Senza numero", "testo"),
            song("d", "Libro B", 12, "Dodici", "altro"),
        ])
        .unwrap();
        db
    }

    #[test]
    fn search_ranks_title_first_and_ignores_accents() {
        let db = library();
        assert_eq!(ids(db.search("citta", None, 10).unwrap()), ["a", "b"]); // title match before lyrics match
        assert_eq!(ids(db.search("CITTÀ lont", None, 10).unwrap()), ["b"]); // all words, prefixes
        assert_eq!(ids(db.search("12", None, 10).unwrap()), ["d"]); // song number, exact
        assert_eq!(ids(db.search("1", None, 10).unwrap()), ["b"]);
        assert_eq!(ids(db.search("citta", Some("Libro B"), 10).unwrap()), Vec::<String>::new());
        assert_eq!(ids(db.search("", Some("Libro B"), 10).unwrap()), ["d", "c"]); // numbered first, unnumbered last
        assert_eq!(ids(db.search("\"*:(", None, 10).unwrap()), ["b", "a", "d", "c"]); // FTS syntax can't break a query
        assert_eq!(db.songbooks().unwrap(), [("Libro A".into(), 2), ("Libro B".into(), 2)]);
    }

    #[test]
    fn edits_history_and_restore() {
        let mut db = library();
        assert!(!db.save_song(&song("a", "Libro A", 2, "Città sul monte", "parole qualsiasi")).unwrap()); // unchanged: no log entry
        assert!(db.save_song(&song("a", "Libro A", 2, "Città nuova", "parole qualsiasi")).unwrap());
        assert_eq!(db.song("a").unwrap().unwrap().title, "Città nuova");
        assert_eq!(ids(db.search("nuova", None, 10).unwrap()), ["a"]);
        assert!(db.search("monte", None, 10).unwrap().is_empty()); // old text gone from the index

        assert!(db.delete_song("a").unwrap());
        assert!(db.song("a").unwrap().is_none());
        let h = db.history("a").unwrap();
        assert_eq!(h.len(), 3);
        assert!(h[0].song.is_none() && h[1].song.is_some());
        assert!(h[0].hlc > h[1].hlc && h[1].hlc > h[2].hlc);

        assert_eq!(ids(db.deleted_songs(10).unwrap()), ["a"]);
        assert_eq!(db.deleted_songs(10).unwrap()[0].title, "Città nuova"); // as it was just before deletion

        assert!(db.restore("a", &h[2].hlc).unwrap()); // back to the imported version
        assert!(db.deleted_songs(10).unwrap().is_empty());
        assert_eq!(db.song("a").unwrap().unwrap().title, "Città sul monte");
        assert_eq!(db.history("a").unwrap().len(), 4);
    }

    #[test]
    fn merge_is_last_edit_wins_and_idempotent() {
        let mut here = library();
        let mut there = Db::memory().unwrap();
        assert_ne!(here.machine(), there.machine());
        there.merge(&here.history("a").unwrap()).unwrap();
        assert_eq!(there.song("a").unwrap().unwrap().title, "Città sul monte");

        // Both edit "a"; the later edit wins on both machines, whatever order the logs arrive in.
        here.save_song(&song("a", "Libro A", 2, "Versione qui", "x")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        there.save_song(&song("a", "Libro A", 2, "Versione là", "x")).unwrap();
        let (mine, theirs) = (here.history("a").unwrap(), there.history("a").unwrap());
        here.merge(&theirs).unwrap();
        there.merge(&mine).unwrap();
        there.merge(&mine).unwrap();
        for db in [&here, &there] {
            assert_eq!(db.song("a").unwrap().unwrap().title, "Versione là");
            assert_eq!(db.history("a").unwrap().len(), 3);
        }
        // An older change arriving late doesn't overwrite a newer one.
        here.merge(&[mine[1].clone()]).unwrap();
        assert_eq!(here.song("a").unwrap().unwrap().title, "Versione là");
        // After seeing a change, the local clock never issues an earlier timestamp.
        here.save_song(&song("a", "Libro A", 2, "Dopo", "x")).unwrap();
        assert_eq!(here.history("a").unwrap()[0].song.as_ref().unwrap().title, "Dopo");
    }

    #[test]
    fn bible_roundtrip() {
        let mut db = Db::memory().unwrap();
        assert!(db.bible().unwrap().is_none());
        let b = Bible { translation: "T".into(), verses: vec![Verse(43, "Giovanni".into(), 3, 16, "uno".into()), Verse(1, "Genesi".into(), 1, 1, "due".into())] };
        db.import_bible(&b).unwrap();
        let got = db.bible().unwrap().unwrap();
        assert_eq!(got.translation, "T");
        assert_eq!((got.verses[0].0, got.verses[1].0, got.verses[1].4.as_str()), (1, 43, "uno"));
    }

    #[test]
    fn reopens_with_same_machine_and_data() {
        let dir = std::env::temp_dir().join(format!("cd-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.sqlite");
        let machine = {
            let mut db = Db::open(&path).unwrap();
            db.import_songs(&[song("a", "L", 1, "Titolo", "testo")]).unwrap();
            db.machine().to_string()
        };
        let db = Db::open(&path).unwrap();
        assert_eq!(db.machine(), machine);
        assert_eq!(db.song_count().unwrap(), 1);
        assert_eq!(db.settings().unwrap(), Settings::default());
        let mut s = Settings::default();
        s.output_monitor = "HDMI-1".into();
        db.save_settings(&s).unwrap();
        drop(db);
        assert_eq!(Db::open(&path).unwrap().settings().unwrap().output_monitor, "HDMI-1");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
