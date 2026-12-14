//! Song library and Bibles in SQLite.
//!
//! The `changes` table is the source of truth and the edit history: one row per change to a song
//! (the full song, or a deletion), stamped with a hybrid logical clock (HLC). `songs` and `songs_fts`
//! are a materialized view of the latest change per song, so "last edit wins" is just `max(hlc)`.
//! Themes, the theme defaults and the active Bible are logged the same way (`kind`), so sync (`sync.rs`)
//! exchanges every `changes` row between machines; merging them is idempotent.
use crate::import::{Bible, Song, Verse};
use crate::settings::{Defaults, Settings, Theme};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use crate::util::now_ms;

mod recent;

pub type Result<T> = rusqlite::Result<T>;
use crate::bible::FEW;

/// Append the songs of `more` that `out` lacks, up to `limit`.
fn add_new(out: &mut Vec<SongRef>, more: Vec<SongRef>, limit: usize) {
    for r in more {
        if out.len() < limit && !out.iter().any(|o| o.id == r.id) {
            out.push(r);
        }
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS changes (
    hlc TEXT PRIMARY KEY,          -- '<ms:13>.<counter:05>.<machine>': sorts in causal order
    machine TEXT NOT NULL,
    song_id TEXT NOT NULL,
    song TEXT                      -- full song as JSON; NULL = deleted
);
CREATE TABLE IF NOT EXISTS sync_seen (name TEXT PRIMARY KEY);   -- sync files from other PCs already merged
CREATE TABLE IF NOT EXISTS sync_log (id INTEGER PRIMARY KEY, round TEXT NOT NULL);   -- this PC's sync rounds (JSON), never synced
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
-- Same rows, for matches inside words (`itta` finds `città`). rowid = songs.rowid.
CREATE VIRTUAL TABLE IF NOT EXISTS songs_tri USING fts5 (title, body, tokenize = 'trigram remove_diacritics 1');
-- Every word in the index, for the typo fallback.
CREATE VIRTUAL TABLE IF NOT EXISTS songs_vocab USING fts5vocab (songs_fts, 'row');
CREATE TABLE IF NOT EXISTS bible_verses (
    translation TEXT NOT NULL,
    book INTEGER NOT NULL,
    book_name TEXT NOT NULL,
    chapter INTEGER NOT NULL,
    verse INTEGER NOT NULL,
    text TEXT NOT NULL,
    PRIMARY KEY (translation, book, chapter, verse)
) WITHOUT ROWID;
-- Every Bible stored here; `hash` = its file in assets/ ('' = not prepared for sync yet). meta.bible = the active one.
CREATE TABLE IF NOT EXISTS bibles (translation TEXT PRIMARY KEY, hash TEXT NOT NULL);
";

/// One entry of a song's history.
#[derive(Debug, Clone, Serialize)]
pub struct Change {
    pub hlc: String,
    pub machine: String,
    pub song_id: String,
    /// `None` = the song was deleted.
    pub song: Option<Song>,
}

/// What a change is about. `song`, `theme` and `bibles` ids are song ids, theme ids and translations (a stored Bible,
/// `null` = deleted); `defaults` and `bible` (the active Bible) have one id each.
pub const KINDS: [&str; 5] = ["song", "theme", "defaults", "bible", "bibles"];

/// Any change, as it travels between PCs: one line of a sync file. `data` is the JSON stored in `changes.song`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub hlc: String,
    pub machine: String,
    pub kind: String,
    pub id: String,
    pub data: Option<serde_json::Value>,
}

impl Entry {
    /// Whether this PC can read the entry's data. Unknown kinds count as readable: they are skipped anyway.
    fn readable(&self) -> bool {
        fn ok<T: serde::de::DeserializeOwned>(d: &serde_json::Value) -> bool {
            T::deserialize(d).is_ok()
        }
        let Some(d) = &self.data else { return true };
        match self.kind.as_str() {
            "song" => ok::<Song>(d),
            "theme" => ok::<Theme>(d),
            "defaults" => ok::<Defaults>(d),
            "bible" | "bibles" => ok::<BibleRef>(d),
            _ => true,
        }
    }
}

/// The Bible on sync: its file is `assets/<hash>` (plain JSON Bible format).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BibleRef {
    pub translation: String,
    pub hash: String,
}

/// What a merge changed, so the core knows what to reload, and what it brought in, for the sync log.
#[derive(Debug, Default, PartialEq)]
pub struct Touched {
    pub songs: bool,
    pub settings: bool,
    pub bible: bool,
    pub applied: Vec<Applied>,
    /// Files held back because an entry doesn't read (corrupt, or from a newer version): not marked seen, so they are
    /// tried again every round and merge once this PC can read them.
    pub skipped: Vec<String>,
}

/// One change from another PC that a merge brought in (changes already known are not listed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Applied {
    pub hlc: String,
    pub machine: String,
    /// song | theme | defaults | bible
    pub kind: String,
    /// new | edit | deleted
    pub action: String,
    /// What it is: "12. Titolo (Raccolta)", a theme's name, the Bible's translation.
    pub label: String,
    /// false: older than the version already here (last edit wins), so it only went into the history.
    pub current: bool,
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

fn parse_hlc(h: &str) -> Option<(u64, u32)> {
    let mut p = h.splitn(3, '.');
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

/// How the sync log names a change: "12. Titolo (Raccolta)", a theme's name, the Bible's translation.
fn label(kind: &str, data: Option<&serde_json::Value>) -> String {
    let s = |k: &str| data.and_then(|d| d.get(k)).and_then(|v| v.as_str()).unwrap_or("").to_string();
    match kind {
        "song" => {
            let n = data.and_then(|d| d.get("number")).and_then(|v| v.as_u64()).unwrap_or(0);
            let title = if n > 0 { format!("{n}. {}", s("title")) } else { s("title") };
            format!("{title} ({})", s("book"))
        }
        "theme" => s("name"),
        "bible" | "bibles" => s("translation"),
        _ => "Tema per contenuto".into(),
    }
}

fn json_err(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// A second, read-only connection to the same file. With WAL it reads the last committed state while the main
    /// connection is inside a write (a sync merge), so songs open and search without waiting for it. Never writes.
    pub fn reader(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(Db { conn, machine: String::new(), clock: (0, 0) })
    }

    #[cfg(test)]
    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        // Libraries from before the in-word index: fill it once.
        conn.execute_batch("INSERT INTO songs_tri (rowid, title, body) SELECT rowid, title, body FROM songs_fts WHERE NOT EXISTS (SELECT 1 FROM songs_tri)")?;
        // Libraries from before themes were synced: every existing change is a song.
        let has_kind: bool = conn.query_row("SELECT count(*) FROM pragma_table_info('changes') WHERE name = 'kind'", [], |r| r.get(0))?;
        if !has_kind {
            conn.execute_batch("ALTER TABLE changes ADD COLUMN kind TEXT NOT NULL DEFAULT 'song'")?;
        }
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
        // Libraries from when only one Bible was kept: list it.
        conn.execute_batch(
            "INSERT OR IGNORE INTO bibles (translation, hash)
             SELECT value, coalesce((SELECT value FROM meta WHERE key = 'bible_hash'), '') FROM meta WHERE key = 'bible'",
        )?;
        let mut db = Db { conn, machine, clock };
        db.log_existing_settings()?;
        // Logos used to belong to themes: fill the list once (every PC derives the same ids, so they agree).
        if db.meta("logos_migrated")?.is_none() {
            let mut s = db.settings()?;
            if s.migrate_logos() {
                db.save_settings(&s)?;
            }
            db.set_meta("logos_migrated", "1")?;
        }
        Ok(db)
    }

    /// Libraries from before themes were synced: log the themes and defaults once, so other PCs get them.
    /// Untouched defaults are not logged: a fresh PC must never overwrite another PC's customised "default" theme.
    fn log_existing_settings(&mut self) -> Result<()> {
        let logged: bool = self.conn.query_row("SELECT count(*) FROM changes WHERE kind IN ('theme', 'defaults')", [], |r| r.get(0))?;
        if logged {
            return Ok(());
        }
        let fresh = Settings::default();
        let s = self.settings()?;
        for t in s.themes.iter().filter(|t| !fresh.themes.contains(t)) {
            self.log("theme", &t.id, Some(serde_json::to_value(t).map_err(json_err)?))?;
        }
        if Defaults::of(&s) != Defaults::of(&fresh) {
            self.log("defaults", "defaults", Some(serde_json::to_value(Defaults::of(&s)).map_err(json_err)?))?;
        }
        Ok(())
    }

    /// Log a local change that isn't a song (songs go through `save_song`/`delete_song`).
    fn log(&mut self, kind: &str, id: &str, data: Option<serde_json::Value>) -> Result<()> {
        let hlc = self.tick();
        let json = data.map(|d| d.to_string());
        self.conn.execute("INSERT INTO changes (hlc, machine, kind, song_id, song) VALUES (?1, ?2, ?3, ?4, ?5)", params![hlc, self.machine, kind, id, json])?;
        Ok(())
    }

    fn meta(&self, key: &str) -> Result<Option<String>> {
        self.conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()
    }

    fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])?;
        Ok(())
    }

    /// Latest version that wasn't a deletion, to name something that was deleted.
    fn last_version(&self, kind: &str, id: &str) -> Result<Option<serde_json::Value>> {
        let json: Option<String> = self
            .conn
            .query_row("SELECT song FROM changes WHERE kind = ?1 AND song_id = ?2 AND song IS NOT NULL ORDER BY hlc DESC LIMIT 1", [kind, id], |r| r.get(0))
            .optional()?;
        json.map(|j| serde_json::from_str(&j).map_err(json_err)).transpose()
    }

    /// Latest data logged for a non-song entity (`None` = never logged, `Some(None)` = deleted).
    fn latest(&self, kind: &str, id: &str) -> Result<Option<Option<String>>> {
        self.conn
            .query_row("SELECT song FROM changes WHERE kind = ?1 AND song_id = ?2 ORDER BY hlc DESC LIMIT 1", [kind, id], |r| r.get(0))
            .optional()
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

    /// How an imported song fits the library: "present" (this song is or was here: same id, even if deleted since, so an
    /// import never undoes an edit or a delete), "duplicate" (another song has its number in that songbook, or, when
    /// either has no number, its title) or "new".
    pub fn song_fit(&self, s: &Song) -> Result<&'static str> {
        let known: bool = self.conn.query_row("SELECT count(*) FROM changes WHERE kind = 'song' AND song_id = ?1", [&s.id], |r| r.get(0))?;
        let here: bool = self.conn.query_row("SELECT count(*) FROM songs WHERE id = ?1", [&s.id], |r| r.get(0))?;
        if known || here {
            return Ok("present");
        }
        let taken: bool = s.number > 0 && self.conn.query_row("SELECT count(*) FROM songs WHERE book = ?1 AND number = ?2", params![s.book, s.number], |r| r.get(0))?;
        if taken {
            return Ok("duplicate");
        }
        // ponytail: folds the songbook's titles once per imported song; cache them if a huge import gets slow.
        let title = crate::bible::fold(&s.title);
        let mut q = self.conn.prepare_cached("SELECT title FROM songs WHERE book = ?1 AND (?2 = 0 OR number = 0)")?;
        let mut rows = q.query(params![s.book, s.number])?;
        while let Some(r) = rows.next()? {
            if crate::bible::fold(&r.get::<_, String>(0)?) == title {
                return Ok("duplicate");
            }
        }
        Ok("new")
    }

    /// Import many songs in one transaction. Unchanged songs log nothing. Returns how many changed.
    pub fn import_songs(&mut self, songs: &[Song]) -> Result<usize> {
        self.conn.execute_batch("BEGIN")?;
        let r = songs.iter().try_fold(0, |n, s| Ok(n + self.save_song(s)? as usize));
        self.conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        r
    }

    /// Every change to a song, newest first.
    pub fn history(&self, song_id: &str) -> Result<Vec<Change>> {
        let mut st = self.conn.prepare("SELECT hlc, machine, song_id, song FROM changes WHERE kind = 'song' AND song_id = ?1 ORDER BY hlc DESC")?;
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
            .query_row("SELECT song FROM changes WHERE kind = 'song' AND song_id = ?1 AND hlc = ?2", [song_id, hlc], |r| r.get(0))
            .optional()?;
        match old {
            None => Ok(false),
            Some(None) => self.delete_song(song_id),
            Some(Some(json)) => self.save_song(&serde_json::from_str(&json).map_err(json_err)?),
        }
    }

    // ---- backups (see backup.rs) ----

    /// A consistent copy of the library at `path` (must not exist), safe while the app runs.
    pub fn backup_to(&self, path: &Path) -> Result<()> {
        self.conn.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()]).map(|_| ())
    }

    /// Local date and time as it goes in a backup's name: `2026-12-05_110203`.
    pub fn stamp(&self) -> Result<String> {
        self.conn.query_row("SELECT strftime('%Y-%m-%d_%H%M%S', 'now', 'localtime')", [], |r| r.get(0))
    }

    /// How many backups to keep (per PC; default 10).
    pub fn backup_keep(&self) -> Result<usize> {
        Ok(self.meta("backup_keep")?.and_then(|v| v.parse().ok()).unwrap_or(10))
    }

    pub fn set_backup_keep(&self, n: usize) -> Result<()> {
        self.set_meta("backup_keep", &n.to_string())
    }

    pub fn update_auto(&self) -> Result<bool> {
        Ok(self.meta("update_auto")?.as_deref() != Some("0"))
    }

    pub fn set_update_auto(&self, on: bool) -> Result<()> {
        self.set_meta("update_auto", if on { "1" } else { "0" })
    }

    /// Phones may use this PC as a remote (Settings → Generale, per PC, default on).
    pub fn remote_on(&self) -> Result<bool> {
        Ok(self.meta("remote")?.as_deref() != Some("0"))
    }

    pub fn set_remote_on(&self, on: bool) -> Result<()> {
        self.set_meta("remote", if on { "1" } else { "0" })
    }

    /// Run `f` as one transaction: all its changes, or none if it fails.
    pub fn atomic<T>(&mut self, f: impl FnOnce(&mut Db) -> std::result::Result<T, String>) -> std::result::Result<T, String> {
        self.conn.execute_batch("BEGIN").map_err(|e| e.to_string())?;
        let r = f(self);
        self.conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" }).map_err(|e| e.to_string())?;
        r
    }

    /// Every song, for restoring a backup.
    pub fn all_songs(&self) -> Result<Vec<Song>> {
        let ids: Vec<String> = self.conn.prepare("SELECT id FROM songs")?.query_map([], |r| r.get(0))?.collect::<Result<_>>()?;
        ids.iter().filter_map(|id| self.song(id).transpose()).collect()
    }

    // ---- sync (see sync.rs) ----

    /// This PC's changes after `after` (an HLC; "" = all), oldest first: what still has to go to the sync folder.
    pub fn local_changes(&self, after: &str) -> Result<Vec<Entry>> {
        let mut st = self.conn.prepare("SELECT hlc, machine, kind, song_id, song FROM changes WHERE machine = ?1 AND hlc > ?2 ORDER BY hlc")?;
        let rows = st.query_map([&self.machine, after], |r| {
            let data: Option<String> = r.get(4)?;
            Ok(Entry { hlc: r.get(0)?, machine: r.get(1)?, kind: r.get(2)?, id: r.get(3)?, data: data.map(|d| serde_json::from_str(&d)).transpose().map_err(json_err)? })
        })?;
        rows.collect()
    }

    /// HLC of the last own change written to the sync folder ("" = nothing yet).
    pub fn pushed(&self) -> Result<String> {
        Ok(self.meta("sync_pushed")?.unwrap_or_default())
    }

    pub fn set_pushed(&self, hlc: &str) -> Result<()> {
        self.set_meta("sync_pushed", hlc)
    }

    /// Add a round to this PC's sync log (JSON from the core) and keep only the newest `keep`.
    pub fn add_sync_round(&self, json: &str, keep: usize) -> Result<()> {
        self.conn.execute("INSERT INTO sync_log (round) VALUES (?1)", [json])?;
        self.conn.execute("DELETE FROM sync_log WHERE id <= (SELECT max(id) FROM sync_log) - ?1", [keep as i64])?;
        Ok(())
    }

    /// This PC's sync log, newest first.
    pub fn sync_rounds(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT round FROM sync_log ORDER BY id DESC")?;
        let rows = st.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    /// Whether this library has `machine`'s change `hlc` (or a later one); "" = nothing to have.
    pub fn has_change(&self, machine: &str, hlc: &str) -> Result<bool> {
        self.conn.query_row("SELECT ?2 = '' OR EXISTS (SELECT 1 FROM changes WHERE machine = ?1 AND hlc >= ?2)", [machine, hlc], |r| r.get(0))
    }

    pub fn seen(&self, name: &str) -> Result<bool> {
        self.conn.query_row("SELECT count(*) FROM sync_seen WHERE name = ?1", [name], |r| r.get(0))
    }

    /// The shared folder ("" = not syncing). Per PC. Changing it starts over: everything is written to and read from the new folder.
    pub fn sync_folder(&self) -> Result<String> {
        Ok(self.meta("sync_folder")?.unwrap_or_default())
    }

    pub fn set_sync_folder(&self, folder: &str) -> Result<()> {
        self.conn.execute_batch("DELETE FROM sync_seen; DELETE FROM meta WHERE key = 'sync_pushed'")?;
        self.set_sync_ok(now_ms())?;
        self.set_meta("sync_folder", folder)
    }

    /// When this PC last heard from the others (Unix ms, its own clock): a round found another PC's new change file or
    /// heartbeat, or there are no others (or only older versions, which send no heartbeat). Also set when the folder is
    /// chosen, after "away" is answered and after a reset.
    pub fn set_sync_ok(&self, ms: u64) -> Result<()> {
        self.set_meta("sync_ok", &ms.to_string())
    }

    /// This PC's unsent changes, if it hasn't heard from the others for longer than `after_ms` (never recorded = not away).
    pub fn away(&self, after_ms: u64) -> Result<Option<Vec<Entry>>> {
        let Some(ok) = self.meta("sync_ok")?.and_then(|v| v.parse::<u64>().ok()) else { return Ok(None) };
        if now_ms().saturating_sub(ok) < after_ms {
            return Ok(None);
        }
        let unsent = self.local_changes(&self.pushed()?)?;
        Ok((!unsent.is_empty()).then_some(unsent))
    }

    /// Discard everything that syncs (songs, themes and defaults, Bibles, history) so a round rebuilds it from the folder.
    /// Per-PC settings (monitor, startup screen, preview), the machine id and the sync folder stay.
    pub fn reset_synced(&mut self) -> Result<()> {
        let (mut s, fresh) = (self.settings()?, Settings::default());
        Defaults::of(&fresh).apply_to(&mut s);
        s.themes = fresh.themes;
        // One transaction: a crash after the log is gone but before the settings are reset would make the next start
        // log the discarded themes again, as the newest edits.
        self.conn.execute_batch(
            "BEGIN;
             DELETE FROM changes; DELETE FROM songs; DELETE FROM songs_fts; DELETE FROM songs_tri; DELETE FROM sync_seen;
             DELETE FROM bibles; DELETE FROM bible_verses;
             DELETE FROM meta WHERE key IN ('sync_pushed', 'bible', 'bible_hash');",
        )?;
        let r = self.write_settings(&s).and_then(|_| self.set_sync_ok(now_ms()));
        self.conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        r
    }

    /// How the "away" dialog names an unsent change; a deletion is named by the version it deleted.
    pub fn away_label(&self, e: &Entry) -> Result<String> {
        let data = match &e.data {
            Some(d) => Some(d.clone()),
            None => self.last_version(&e.kind, &e.id)?,
        };
        Ok(label(&e.kind, data.as_ref()))
    }

    /// This PC's own history for a compacted sync file: the latest change of every item, plus everything newer than
    /// `keep_ms` ago, up to what is already in the folder (`sync_pushed`).
    pub fn snapshot(&self, keep_ms: u64) -> Result<Vec<Entry>> {
        let (pushed, cutoff) = (self.pushed()?, format!("{:013}", now_ms().saturating_sub(keep_ms)));
        let mut st = self.conn.prepare(
            "SELECT hlc, machine, kind, song_id, song FROM changes c WHERE machine = ?1 AND hlc <= ?2
             AND (hlc >= ?3 OR hlc = (SELECT max(hlc) FROM changes WHERE machine = ?1 AND hlc <= ?2 AND kind = c.kind AND song_id = c.song_id))
             ORDER BY hlc",
        )?;
        let rows = st.query_map(params![self.machine, pushed, cutoff], |r| {
            let data: Option<String> = r.get(4)?;
            Ok(Entry { hlc: r.get(0)?, machine: r.get(1)?, kind: r.get(2)?, id: r.get(3)?, data: data.map(|d| serde_json::from_str(&d)).transpose().map_err(json_err)? })
        })?;
        rows.collect()
    }

    /// Remember a sync file as merged (own files, which are never read back unless the library is reset).
    pub fn mark_seen(&self, name: &str) -> Result<()> {
        self.conn.execute("INSERT OR IGNORE INTO sync_seen (name) VALUES (?1)", [name])?;
        Ok(())
    }

    /// Forget files that are gone from the folder (compacted away), so the list doesn't grow forever.
    pub fn retain_seen(&self, names: &std::collections::HashSet<String>) -> Result<()> {
        let mut st = self.conn.prepare("SELECT name FROM sync_seen")?;
        let all: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_>>()?;
        for n in all.iter().filter(|n| !names.contains(*n)) {
            self.conn.execute("DELETE FROM sync_seen WHERE name = ?1", [n])?;
        }
        Ok(())
    }

    /// Changes from other PCs (one sync file each, by name), merged in one transaction and remembered as seen.
    /// Already-known changes are ignored, so merging twice is harmless. Unknown kinds (a newer version) are skipped.
    /// Entries this PC can't read are held back (`Touched::skipped` names their file, which stays unseen); the rest merge.
    pub fn merge(&mut self, files: &[(String, Vec<Entry>)]) -> Result<Touched> {
        let mut touched = Touched::default();
        let (mut themes, mut defaults) = (vec![], false);
        self.conn.execute_batch("BEGIN")?;
        let r = (|| {
            for (name, entries) in files {
                // Entries this PC can't read are held back on their own; the file stays unseen so they're tried again.
                // Holding back the whole file would hide all of a PC's changes once its files are compacted into one.
                let held = !entries.iter().all(Entry::readable);
                if held {
                    touched.skipped.push(name.clone());
                }
                for e in entries.iter().filter(|e| KINDS.contains(&e.kind.as_str()) && e.readable()) {
                    let Some(t) = parse_hlc(&e.hlc) else { continue };
                    self.clock = self.clock.max(t);
                    let json = e.data.as_ref().map(|d| d.to_string());
                    let known: bool = self.conn.query_row("SELECT count(*) FROM changes WHERE hlc = ?1", [&e.hlc], |r| r.get(0))?;
                    if !known {
                        let before = self.latest(&e.kind, &e.id)?; // None = never seen; Some(None) = deleted
                        let shown = match (&e.data, &before) {
                            (Some(d), _) => Some(d.clone()),
                            (None, _) => self.last_version(&e.kind, &e.id)?,
                        };
                        // A theme never edited here (e.g. the stock "default") has no log yet but already exists.
                        let exists = e.kind == "theme" && self.settings()?.themes.iter().any(|t| t.id == e.id);
                        let action = match (&e.data, before) {
                            (None, _) => "deleted",
                            (Some(_), None | Some(None)) if !exists => "new",
                            _ => "edit",
                        };
                        touched.applied.push(Applied { hlc: e.hlc.clone(), machine: e.machine.clone(), kind: e.kind.clone(), action: action.into(), label: label(&e.kind, shown.as_ref()), current: false });
                    }
                    if e.kind == "song" {
                        let song = json.as_deref().map(serde_json::from_str::<Song>).transpose().map_err(json_err)?;
                        self.record(&Change { hlc: e.hlc.clone(), machine: e.machine.clone(), song_id: e.id.clone(), song })?;
                        touched.songs = true;
                        continue;
                    }
                    self.conn.execute(
                        "INSERT OR IGNORE INTO changes (hlc, machine, kind, song_id, song) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![e.hlc, e.machine, e.kind, e.id, json],
                    )?;
                    match e.kind.as_str() {
                        "theme" => themes.push(e.id.clone()),
                        "defaults" => defaults = true,
                        _ => touched.bible = true,
                    }
                }
                if !held {
                    self.conn.execute("INSERT OR IGNORE INTO sync_seen (name) VALUES (?1)", [name])?;
                }
            }
            if !themes.is_empty() || defaults {
                touched.settings = self.apply_settings(&themes)?;
            }
            for a in &mut touched.applied {
                let latest: String = self.conn.query_row("SELECT max(hlc) FROM changes WHERE kind = ?1 AND song_id = (SELECT song_id FROM changes WHERE hlc = ?2)", [&a.kind, &a.hlc], |r| r.get(0))?;
                a.current = latest == a.hlc;
            }
            Ok(())
        })();
        self.conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        r.map(|_| touched)
    }

    /// Rebuild the settings from the latest logged themes and defaults. Keeps the per-PC output monitor and the theme order
    /// (new themes go last). A merged state that doesn't validate (e.g. every theme deleted) is not applied.
    fn apply_settings(&self, themes: &[String]) -> Result<bool> {
        let mut s = self.settings()?;
        for id in themes {
            match self.latest("theme", id)? {
                Some(Some(json)) => {
                    let t: crate::settings::Theme = serde_json::from_str(&json).map_err(json_err)?;
                    match s.themes.iter_mut().find(|x| x.id == *id) {
                        Some(x) => *x = t,
                        None => s.themes.push(t),
                    }
                }
                _ => s.themes.retain(|x| x.id != *id),
            }
        }
        if let Some(Some(json)) = self.latest("defaults", "defaults")? {
            let d: Defaults = serde_json::from_str(&json).map_err(json_err)?;
            d.apply_to(&mut s);
        }
        let Ok(s) = s.validated() else { return Ok(false) };
        let changed = s != self.settings()?;
        self.write_settings(&s)?;
        Ok(changed)
    }

    /// What sync asks of this PC's Bibles: files to load (new or changed elsewhere), translations deleted elsewhere,
    /// and the active one, if other PCs chose a different one than this PC uses.
    pub fn synced_bibles(&self) -> Result<(Vec<BibleRef>, Vec<String>, Option<String>)> {
        let ids: Vec<String> = self.conn.prepare("SELECT DISTINCT song_id FROM changes WHERE kind = 'bibles'")?.query_map([], |r| r.get(0))?.collect::<Result<_>>()?;
        let (mut load, mut gone) = (vec![], vec![]);
        for id in ids {
            match self.latest("bibles", &id)? {
                Some(Some(json)) => load.push(serde_json::from_str::<BibleRef>(&json).map_err(json_err)?),
                _ => gone.push(id),
            }
        }
        let mut active = None;
        if let Some(Some(json)) = self.latest("bible", "bible")? {
            let r: BibleRef = serde_json::from_str(&json).map_err(json_err)?;
            if !load.iter().any(|b| b.translation == r.translation) {
                load.push(r.clone()); // a PC from before several Bibles only logs the active one
            }
            if self.meta("bible")?.as_deref() != Some(r.translation.as_str()) {
                active = Some(r.translation);
            }
        }
        load.retain(|r| self.bible_hash(&r.translation).ok().flatten().as_deref() != Some(r.hash.as_str()));
        gone.retain(|t| self.bible_hash(t).ok().flatten().is_some());
        Ok((load, gone, active))
    }

    fn bible_hash(&self, translation: &str) -> Result<Option<String>> {
        self.conn.query_row("SELECT hash FROM bibles WHERE translation = ?1", [translation], |r| r.get(0)).optional()
    }

    /// Bibles stored here but never logged for sync (imported before sync, or by an older version), and whether the
    /// active one still needs logging.
    pub fn unlogged_bibles(&self) -> Result<(Vec<String>, bool)> {
        let list = self
            .conn
            .prepare("SELECT translation FROM bibles WHERE translation NOT IN (SELECT song_id FROM changes WHERE kind = 'bibles')")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_>>()?;
        Ok((list, self.meta("bible")?.is_some() && self.latest("bible", "bible")?.is_none()))
    }

    /// Log a Bible stored here (its file is already in `assets/<hash>`), so other PCs get it too.
    pub fn log_bible(&mut self, b: &BibleRef) -> Result<()> {
        self.conn.execute("UPDATE bibles SET hash = ?2 WHERE translation = ?1", [&b.translation, &b.hash])?;
        self.log("bibles", &b.translation, Some(serde_json::to_value(b).map_err(json_err)?))
    }

    /// A Bible imported or downloaded here: store it and log it. The first Bible becomes the active one.
    pub fn add_bible(&mut self, b: &Bible, hash: &str) -> Result<()> {
        let first = self.meta("bible")?.is_none();
        self.store_bible(b, hash)?;
        self.log_bible(&BibleRef { translation: b.translation.clone(), hash: hash.into() })?;
        if first {
            self.use_bible(&b.translation, true)?;
        }
        Ok(())
    }

    /// Make `translation` the active Bible; `log` = chosen here (other PCs follow), not brought in by sync.
    pub fn use_bible(&mut self, translation: &str, log: bool) -> Result<bool> {
        let Some(hash) = self.bible_hash(translation)? else { return Ok(false) };
        self.set_meta("bible", translation)?;
        if log {
            self.log("bible", "bible", Some(serde_json::to_value(BibleRef { translation: translation.into(), hash }).map_err(json_err)?))?;
        }
        Ok(true)
    }

    /// Remove a stored Bible (one already gone counts as removed). The active one can't be removed (switch first): `false`. `log` = deleted here, not by sync.
    pub fn delete_bible(&mut self, translation: &str, log: bool) -> Result<bool> {
        if self.meta("bible")?.as_deref() == Some(translation) {
            return Ok(false);
        }
        if self.bible_hash(translation)?.is_none() {
            return Ok(true); // already gone
        }
        self.conn.execute("DELETE FROM bible_verses WHERE translation = ?1", [translation])?;
        self.conn.execute("DELETE FROM bibles WHERE translation = ?1", [translation])?;
        if log {
            self.log("bibles", translation, None)?;
        }
        Ok(true)
    }

    /// The stored Bibles, by name: (translation, verse count, active).
    pub fn bibles(&self) -> Result<Vec<(String, usize, bool)>> {
        let active = self.meta("bible")?.unwrap_or_default();
        self.conn
            .prepare("SELECT translation, (SELECT count(*) FROM bible_verses v WHERE v.translation = b.translation) FROM bibles b ORDER BY translation COLLATE NOCASE")?
            .query_map([], |r| {
                let t: String = r.get(0)?;
                Ok((t.clone(), r.get::<_, i64>(1)? as usize, t == active))
            })?
            .collect()
    }


    /// Append a change to the log, then refresh that song's materialized row from its latest change.
    fn record(&self, c: &Change) -> Result<()> {
        let json = c.song.as_ref().map(serde_json::to_string).transpose().map_err(json_err)?;
        self.conn.execute(
            "INSERT OR IGNORE INTO changes (hlc, machine, song_id, song) VALUES (?1, ?2, ?3, ?4)",
            params![c.hlc, c.machine, c.song_id, json],
        )?;
        let (hlc, latest): (String, Option<String>) =
            self.conn.query_row("SELECT hlc, song FROM changes WHERE kind = 'song' AND song_id = ?1 ORDER BY hlc DESC LIMIT 1", [&c.song_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let current: Option<(i64, String)> =
            self.conn.query_row("SELECT rowid, hlc FROM songs WHERE id = ?1", [&c.song_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if current.as_ref().is_some_and(|(_, h)| *h == hlc) {
            return Ok(()); // the view already shows the latest change
        }
        if let Some((rowid, _)) = current {
            self.conn.execute("DELETE FROM songs_fts WHERE rowid = ?1", [rowid])?;
            self.conn.execute("DELETE FROM songs_tri WHERE rowid = ?1", [rowid])?;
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
        self.conn.execute("INSERT INTO songs_tri (rowid, title, body) VALUES (last_insert_rowid(), ?1, ?2)", params![s.title, body])?;
        Ok(())
    }

    /// A fresh id for a song typed in the editor (imported songs keep their VideoPsalm GUID).
    pub fn new_song_id(&self) -> Result<String> {
        self.conn.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
    }

    /// Songs whose latest change is a deletion, newest deletion first, as they were before being deleted.
    pub fn deleted_songs(&self, limit: usize) -> Result<Vec<SongRef>> {
        let mut st = self.conn.prepare(
            "SELECT (SELECT song FROM changes p WHERE p.kind = 'song' AND p.song_id = c.song_id AND p.song IS NOT NULL ORDER BY p.hlc DESC LIMIT 1)
             FROM changes c
             WHERE c.kind = 'song' AND c.song IS NULL AND c.hlc = (SELECT max(hlc) FROM changes WHERE kind = 'song' AND song_id = c.song_id)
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
    /// or be the song number. An exact title (or, for a numeric query, exact song number) comes first, then songs whose title (or number)
    /// matches every word, then library order.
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
        let (num, trimmed) = (q.trim().parse::<u32>().unwrap_or(0), q.trim());
        let run = |all: &str| -> Result<Vec<SongRef>> {
            let in_title = format!("{{title number}} : ({all})");
            let sql = format!(
                "SELECT s.id, s.title, s.book, s.number FROM songs_fts f JOIN songs s ON s.rowid = f.rowid
                 WHERE songs_fts MATCH ?1 AND (?2 IS NULL OR s.book = ?2)
                 ORDER BY (lower(s.title) = lower(?5) OR (?6 > 0 AND s.number = ?6)) DESC,
                          s.rowid NOT IN (SELECT rowid FROM songs_fts WHERE songs_fts MATCH ?3), {order}
                 LIMIT ?4"
            );
            self.conn.prepare(&sql)?.query_map(params![all, book, in_title, limit as i64, trimmed, num], row)?.collect()
        };
        let mut out = run(&words.join(" "))?;
        // Few hits: look inside words, then forgive typos. Both come after the exact matches.
        let plain: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        if out.len() < FEW && plain.iter().all(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit())) {
            let inside = plain.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" AND ");
            let sql = format!(
                "SELECT s.id, s.title, s.book, s.number FROM songs_tri f JOIN songs s ON s.rowid = f.rowid
                 WHERE songs_tri MATCH ?1 AND (?2 IS NULL OR s.book = ?2)
                 ORDER BY s.rowid NOT IN (SELECT rowid FROM songs_tri WHERE songs_tri MATCH ?4), {order} LIMIT ?3"
            );
            let more: Vec<SongRef> = self.conn.prepare(&sql)?.query_map(params![inside, book, limit as i64, format!("title : ({inside})")], row)?.collect::<Result<_>>()?;
            add_new(&mut out, more, limit);
        }
        if out.len() < FEW {
            let vocab: Vec<String> = self.conn.prepare("SELECT term FROM songs_vocab")?.query_map([], |r| r.get(0))?.collect::<Result<_>>()?;
            let fuzzy: Vec<String> = plain
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let w = crate::bible::fold(w);
                    let n = w.chars().count();
                    if w.chars().all(|c| c.is_ascii_digit()) {
                        return format!("\"{w}\"");
                    }
                    let mut alt = vec![format!("\"{w}\"*")];
                    if n >= 4 {
                        // A term that matches only by its start (still being typed) is also matched as a prefix.
                        let typing = i == plain.len() - 1;
                        alt.extend(vocab.iter().filter_map(|t| {
                            if crate::bible::typo(&w, t, false) {
                                Some(format!("\"{t}\""))
                            } else {
                                crate::bible::typo(&w, t, typing).then(|| format!("\"{t}\"*"))
                            }
                        }));
                    }
                    format!("({})", alt.join(" OR "))
                })
                .collect();
            add_new(&mut out, run(&fuzzy.join(" AND "))?, limit);
        }
        Ok(out)
    }

    /// Songbook names with their song counts, alphabetical.
    pub fn songbooks(&self) -> Result<Vec<(String, usize)>> {
        self.conn.prepare("SELECT book, count(*) FROM songs GROUP BY book ORDER BY book")?.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect()
    }

    // ---- settings (saved as one value per PC; themes and defaults are also logged, so they sync) ----

    /// Saved settings, or the defaults on first run. Unreadable settings (e.g. from a newer version) also fall back.
    pub fn settings(&self) -> Result<Settings> {
        let json: Option<String> = self.conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).optional()?;
        let mut s = json.and_then(|j| serde_json::from_str::<Settings>(&j).ok()).and_then(|s| s.validated().ok()).unwrap_or_default();
        // Kept under their own keys, so unreadable settings can't switch the remote or the update check back on.
        (s.remote, s.update_auto) = (self.remote_on()?, self.update_auto()?);
        Ok(s)
    }

    /// Save settings changed on this PC, logging every theme and default that changed so it syncs.
    pub fn save_settings(&mut self, s: &Settings) -> Result<()> {
        let old = self.settings()?;
        for t in &s.themes {
            if old.themes.iter().find(|x| x.id == t.id) != Some(t) {
                self.log("theme", &t.id, Some(serde_json::to_value(t).map_err(json_err)?))?;
            }
        }
        for t in old.themes.iter().filter(|t| !s.themes.iter().any(|x| x.id == t.id)) {
            self.log("theme", &t.id, None)?;
        }
        if Defaults::of(s) != Defaults::of(&old) {
            self.log("defaults", "defaults", Some(serde_json::to_value(Defaults::of(s)).map_err(json_err)?))?;
        }
        self.write_settings(s)
    }

    /// Every version of a theme, newest first: (hlc, machine, theme; `None` = deleted).
    pub fn theme_history(&self, id: &str) -> Result<Vec<(String, String, Option<Theme>)>> {
        let mut st = self.conn.prepare("SELECT hlc, machine, song FROM changes WHERE kind = 'theme' AND song_id = ?1 ORDER BY hlc DESC")?;
        let rows = st.query_map([id], |r| {
            let json: Option<String> = r.get(2)?;
            Ok((r.get(0)?, r.get(1)?, json.map(|j| serde_json::from_str(&j)).transpose().map_err(json_err)?))
        })?;
        rows.collect()
    }

    /// Deleted themes (latest change is a deletion), each as its last version (hlc, theme), most recently deleted first.
    pub fn deleted_themes(&self) -> Result<Vec<(String, Theme)>> {
        let mut st = self.conn.prepare(
            "SELECT p.hlc, p.song FROM changes c
             JOIN changes p ON p.hlc = (SELECT max(hlc) FROM changes WHERE kind = 'theme' AND song_id = c.song_id AND song IS NOT NULL)
             WHERE c.kind = 'theme' AND c.song IS NULL AND c.hlc = (SELECT max(hlc) FROM changes WHERE kind = 'theme' AND song_id = c.song_id)
             ORDER BY c.hlc DESC",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, serde_json::from_str(&r.get::<_, String>(1)?).map_err(json_err)?)))?;
        rows.collect()
    }

    /// Bring back a theme as it was at `hlc` (also undoes a deletion), as a new change. `Ok(None)`: no such version.
    pub fn restore_theme(&mut self, id: &str, hlc: &str) -> Result<Option<Settings>> {
        let old: Option<Option<String>> = self
            .conn
            .query_row("SELECT song FROM changes WHERE kind = 'theme' AND song_id = ?1 AND hlc = ?2", [id, hlc], |r| r.get(0))
            .optional()?;
        let Some(Some(json)) = old else { return Ok(None) };
        let t: Theme = serde_json::from_str(&json).map_err(json_err)?;
        let mut s = self.settings()?;
        match s.themes.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = t,
            None => s.themes.push(t),
        }
        let s = s.validated().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        self.save_settings(&s)?;
        Ok(Some(s))
    }

    fn write_settings(&self, s: &Settings) -> Result<()> {
        let json = serde_json::to_string(s).map_err(json_err)?;
        self.conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('settings', ?1)", [json])?;
        self.set_remote_on(s.remote)?;
        self.set_update_auto(s.update_auto)
    }

    // ---- Bibles (verses are read-only; adding, choosing and deleting a Bible is logged) ----

    /// Store a Bible's verses (replacing an older copy of the same translation; other translations stay), not logged.
    pub fn store_bible(&mut self, b: &Bible, hash: &str) -> Result<()> {
        let tx = self.conn.savepoint()?; // a savepoint, so a restore can run it inside its own transaction
        tx.execute("DELETE FROM bible_verses WHERE translation = ?1", [&b.translation])?;
        {
            let mut st = tx.prepare("INSERT OR REPLACE INTO bible_verses (translation, book, book_name, chapter, verse, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for v in &b.verses {
                st.execute(params![b.translation, v.0, v.1, v.2, v.3, v.4])?;
            }
        }
        tx.execute("INSERT OR REPLACE INTO bibles (translation, hash) VALUES (?1, ?2)", [&b.translation, hash])?;
        tx.commit()
    }

    /// The active translation, if one was imported.
    pub fn bible(&self) -> Result<Option<Bible>> {
        match self.meta("bible")? {
            Some(t) => self.bible_named(&t),
            None => Ok(None),
        }
    }

    pub fn bible_named(&self, translation: &str) -> Result<Option<Bible>> {
        if self.bible_hash(translation)?.is_none() {
            return Ok(None);
        }
        let translation = translation.to_string();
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
        assert_eq!(ids(db.search("città sul monte", None, 10).unwrap())[0], "a"); // exact title first
        assert_eq!(ids(db.search("citta", Some("Libro B"), 10).unwrap()), Vec::<String>::new());
        assert_eq!(ids(db.search("", Some("Libro B"), 10).unwrap()), ["d", "c"]); // numbered first, unnumbered last
        assert_eq!(ids(db.search("\"*:(", None, 10).unwrap()), ["b", "a", "d", "c"]); // FTS syntax can't break a query
        assert_eq!(ids(db.search("itta", None, 10).unwrap()), ["a", "b"]); // inside a word
        assert_eq!(ids(db.search("cittta", None, 10).unwrap()), ["a", "b"]); // a typo
        assert_eq!(db.songbooks().unwrap(), [("Libro A".into(), 2), ("Libro B".into(), 2)]);
    }

    #[test]
    fn search_forgives_typos_after_exact_hits() {
        let mut db = Db::memory().unwrap();
        db.import_songs(&[
            song("a", "L", 1, "Il pastore", "lontananza"),
            song("b", "L", 2, "Il pastora", "x"),
            song("c", "L", 230, "Salmo", "x"),
            song("d", "L", 23, "Salmo", "x"),
        ])
        .unwrap();
        let find = |q: &str| ids(db.search(q, None, 20).unwrap());
        assert_eq!(find("salmo 23"), ["d"]); // numbers stay exact in the typo pass
        assert_eq!(find("pastroe"), ["a", "b"]); // swapped letters (and `pastora`, 2 edits)
        assert_eq!(find("lontna"), ["a"]); // typo in an unfinished last word
        assert!(find("lontna pastore").is_empty()); // only the last word may be unfinished
        assert_eq!(find("pastora"), ["b", "a"]); // exact before typo, despite library order
        assert!(find("psa").is_empty()); // too short for the typo pass
        assert!(find("to").is_empty()); // too short to match inside words
        assert_eq!(find("tor"), ["a", "b"]);
    }

    #[test]
    fn no_fallback_with_enough_exact_hits() {
        let mut db = Db::memory().unwrap();
        let mut songs: Vec<Song> = (1..FEW as u32).map(|i| song(&format!("e{i}"), "L", i, "Grazia", "x")).collect();
        songs.push(song("typo", "L", 100, "Grazie", "x"));
        db.import_songs(&songs).unwrap();
        assert_eq!(db.search("grazia", None, 20).unwrap().len(), FEW); // 7 exact: the typo is added
        db.save_song(&song("e8", "L", 8, "Grazia", "x")).unwrap();
        assert!(!ids(db.search("grazia", None, 20).unwrap()).contains(&"typo".to_string()));
    }

    #[test]
    fn in_word_index_follows_the_library() {
        let mut db = library();
        let find = |db: &Db, q: &str| ids(db.search(q, None, 10).unwrap());
        db.save_song(&song("a", "Libro A", 2, "Montagna", "parole")).unwrap();
        assert_eq!(find(&db, "ntagn"), ["a"]);
        assert_eq!(find(&db, "itta"), ["b"]); // the old title is gone
        db.delete_song("a").unwrap();
        assert!(find(&db, "ntagn").is_empty());
        // A library from before the update has neither table: opening it creates and fills them, once.
        db.conn.execute_batch("DROP TABLE songs_vocab; DROP TABLE songs_tri").unwrap();
        let db = Db::init(db.conn).unwrap();
        let mut db = Db::init(db.conn).unwrap();
        assert_eq!(find(&db, "itta"), ["b"]); // inside a word
        assert_eq!(find(&db, "lontnaa"), ["b"]); // a typo
        db.reset_synced().unwrap();
        let rows: i64 = db.conn.query_row("SELECT count(*) FROM songs_tri", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0);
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

    /// Everything `db` has to send, as one sync file.
    fn file(db: &Db, name: &str) -> Vec<(String, Vec<Entry>)> {
        vec![(name.into(), db.local_changes("").unwrap())]
    }

    #[test]
    fn sync_log_keeps_the_newest_rounds() {
        let db = Db::memory().unwrap();
        for i in 0..5 {
            db.add_sync_round(&i.to_string(), 3).unwrap();
        }
        assert_eq!(db.sync_rounds().unwrap(), ["4", "3", "2"]);
    }

    #[test]
    fn merge_lists_what_it_brought_in() {
        fn row(a: &Applied) -> (&str, &str, bool) {
            (a.action.as_str(), a.label.as_str(), a.current)
        }
        let mut here = library();
        let mut there = Db::memory().unwrap();
        let got = there.merge(&file(&here, "h1")).unwrap().applied;
        assert_eq!(got.iter().map(row).collect::<Vec<_>>(), [
            ("new", "2. Città sul monte (Libro A)", true),
            ("new", "1. Prima canzone (Libro A)", true),
            ("new", "Senza numero (Libro B)", true),
            ("new", "12. Dodici (Libro B)", true),
        ]);
        assert!(there.merge(&file(&here, "h1")).unwrap().applied.is_empty()); // already known: nothing new

        // An edit and a deletion; an edit older than what is here only goes into history.
        let after = here.local_changes("").unwrap().last().unwrap().hlc.clone();
        here.save_song(&song("a", "Libro A", 2, "Città, corretto", "x")).unwrap();
        here.delete_song("d").unwrap();
        let old = here.local_changes(&after).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        there.save_song(&song("a", "Libro A", 2, "Più recente qui", "y")).unwrap();
        let got = there.merge(&[("h2".into(), old)]).unwrap().applied;
        assert_eq!(got.iter().map(row).collect::<Vec<_>>(), [("edit", "2. Città, corretto (Libro A)", false), ("deleted", "12. Dodici (Libro B)", true)]);
        assert!(got.iter().all(|a| a.machine == here.machine() && a.kind == "song"));
    }

    #[test]
    fn merge_is_last_edit_wins_and_idempotent() {
        let mut here = library();
        let mut there = Db::memory().unwrap();
        assert_ne!(here.machine(), there.machine());
        there.merge(&file(&here, "h1")).unwrap();
        assert_eq!(there.song("a").unwrap().unwrap().title, "Città sul monte");
        assert!(there.seen("h1").unwrap() && !there.seen("h2").unwrap());

        // Both edit "a"; the later edit wins on both machines, whatever order the logs arrive in.
        let before = here.local_changes("").unwrap().last().unwrap().hlc.clone();
        here.save_song(&song("a", "Libro A", 2, "Versione qui", "x")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        there.save_song(&song("a", "Libro A", 2, "Versione là", "x")).unwrap();
        let mine = here.local_changes(&before).unwrap();
        assert_eq!(mine.len(), 1); // only what changed since the last push
        here.merge(&file(&there, "t1")).unwrap();
        there.merge(&[("h2".into(), mine.clone())]).unwrap();
        there.merge(&[("h2".into(), mine.clone())]).unwrap();
        for db in [&here, &there] {
            assert_eq!(db.song("a").unwrap().unwrap().title, "Versione là");
            assert_eq!(db.history("a").unwrap().len(), 3);
        }
        // An older change arriving late doesn't overwrite a newer one.
        here.merge(&[("h2".into(), mine)]).unwrap();
        assert_eq!(here.song("a").unwrap().unwrap().title, "Versione là");
        // After seeing a change, the local clock never issues an earlier timestamp.
        here.save_song(&song("a", "Libro A", 2, "Dopo", "x")).unwrap();
        assert_eq!(here.history("a").unwrap()[0].song.as_ref().unwrap().title, "Dopo");
    }

    #[test]
    fn themes_and_defaults_sync_but_not_the_monitor() {
        let mut here = Db::memory().unwrap();
        let mut there = Db::memory().unwrap();
        assert!(here.local_changes("").unwrap().is_empty()); // untouched defaults are never logged

        let mut s = here.settings().unwrap();
        s.themes[0].size = 150;
        s.themes.push(Theme { id: "t2".into(), name: "Due".into(), ..Theme::default() });
        s.bible_theme = "t2".into();
        s.output_monitor = "HDMI-1".into();
        s.preview = true;
        s.logos.push(crate::settings::Logo { id: "l1".into(), name: "L".into(), image: "a".repeat(64), ..Default::default() });
        s.active_logo = "l1".into();
        here.save_settings(&s).unwrap();
        let mut theirs = there.settings().unwrap();
        theirs.output_monitor = "DP-2".into();
        there.save_settings(&theirs).unwrap(); // monitor only: nothing to sync
        assert!(there.local_changes("").unwrap().is_empty());

        assert!(there.merge(&file(&here, "h1")).unwrap().settings);
        let got = there.settings().unwrap();
        assert_eq!((got.themes.len(), got.themes[0].size, got.bible_theme.as_str(), got.output_monitor.as_str()), (2, 150, "t2", "DP-2"));
        assert!(!got.preview); // per PC, like the monitor
        assert_eq!((got.logos.len(), got.active_logo.as_str()), (1, "")); // the list syncs, the logo in use is per PC
        assert_eq!(got.themes[0].id, "default"); // order kept, new theme last

        // Deleting a theme syncs; deleting every theme is refused rather than wiping the other PC.
        let after = here.local_changes("").unwrap().last().unwrap().hlc.clone();
        s.themes.retain(|t| t.id != "t2");
        here.save_settings(&s.clone().validated().unwrap()).unwrap();
        there.merge(&[("h2".into(), here.local_changes(&after).unwrap())]).unwrap();
        let got = there.settings().unwrap();
        assert_eq!((got.themes.len(), got.bible_theme.as_str()), (1, ""));
        let gone = Entry { hlc: "9999999999999.00000.zz".into(), machine: "zz".into(), kind: "theme".into(), id: "default".into(), data: None };
        assert!(!there.merge(&[("z".into(), vec![gone])]).unwrap().settings);
        assert_eq!(there.settings().unwrap().themes.len(), 1);
    }

    #[test]
    fn theme_history_and_restore() {
        let mut db = Db::memory().unwrap();
        let mut s = db.settings().unwrap();
        s.themes.push(Theme { id: "t2".into(), name: "Due".into(), size: 120, ..Theme::default() });
        db.save_settings(&s).unwrap();
        s.themes[1].size = 160;
        db.save_settings(&s).unwrap();
        s.themes.retain(|t| t.id != "t2");
        db.save_settings(&s).unwrap();

        let h = db.theme_history("t2").unwrap();
        assert_eq!(h.iter().map(|(_, _, t)| t.as_ref().map(|t| t.size)).collect::<Vec<_>>(), [None, Some(160), Some(120)]);
        assert_eq!(db.deleted_themes().unwrap().iter().map(|(h, t)| (h.as_str(), t.size)).collect::<Vec<_>>(), [(h[1].0.as_str(), 160)]);

        // Restoring the first version brings the theme back as a new change; it is no longer listed as deleted.
        let got = db.restore_theme("t2", &h[2].0).unwrap().unwrap();
        assert_eq!(got.themes.iter().find(|t| t.id == "t2").unwrap().size, 120);
        assert_eq!(db.theme_history("t2").unwrap().len(), 4);
        assert!(db.deleted_themes().unwrap().is_empty());
        assert!(db.restore_theme("t2", "nope").unwrap().is_none());
    }

    #[test]
    fn old_libraries_log_their_themes_once() {
        let mut db = Db::memory().unwrap();
        let mut s = db.settings().unwrap();
        s.themes[0].size = 120;
        db.write_settings(&s).unwrap(); // as saved by a version without sync
        db.log_existing_settings().unwrap();
        db.log_existing_settings().unwrap();
        let c = db.local_changes("").unwrap();
        assert_eq!((c.len(), c[0].kind.as_str()), (1, "theme"));
    }

    #[test]
    fn import_only_adds_missing_songs() {
        let mut db = Db::memory().unwrap();
        db.import_songs(&[song("a", "L", 1, "Uno", "x"), song("b", "L", 2, "Due", "x")]).unwrap();
        db.delete_song("b").unwrap();
        let fit = |db: &Db, s: Song| db.song_fit(&s).unwrap();
        assert_eq!(fit(&db, song("a", "L", 1, "Uno, nuova versione", "y")), "present");
        assert_eq!(fit(&db, song("b", "L", 2, "Due", "x")), "present"); // deleted here: stays deleted
        assert_eq!(fit(&db, song("c", "L", 1, "Altro", "x")), "duplicate");
        assert_eq!(fit(&db, song("d", "L", 3, "Tre", "x")), "new");
        assert_eq!(fit(&db, song("e", "L", 0, "Senza numero", "x")), "new");
        // Unnumbered songs can't clash by number: the same title (accents and case aside) in the songbook does.
        db.import_songs(&[song("f", "L", 0, "Città", "x")]).unwrap();
        assert_eq!(fit(&db, song("g", "L", 0, "CITTA", "y")), "duplicate");
        assert_eq!(fit(&db, song("h", "L", 0, "uno, ", "y")), "new");
        assert_eq!(fit(&db, song("i", "L", 0, "UNO", "y")), "duplicate"); // the one here is numbered
        assert_eq!(fit(&db, song("j", "L", 9, "Citta", "y")), "duplicate"); // the one here is unnumbered
        assert_eq!(fit(&db, song("k", "L", 9, "Uno", "y")), "new"); // two numbered songs may share a title
        assert_eq!(fit(&db, song("l", "Altra", 0, "Uno", "y")), "new");
    }

    #[test]
    fn bible_roundtrip() {
        let mut db = Db::memory().unwrap();
        assert!(db.bible().unwrap().is_none());
        let b = Bible { translation: "T".into(), verses: vec![Verse(43, "Giovanni".into(), 3, 16, "uno".into()), Verse(1, "Genesi".into(), 1, 1, "due".into())] };
        db.add_bible(&b, "h1").unwrap();
        let got = db.bible().unwrap().unwrap();
        assert_eq!(got.translation, "T");
        assert_eq!((got.verses[0].0, got.verses[1].0, got.verses[1].4.as_str()), (1, 43, "uno"));

        // A second Bible is kept next to the first; the first stays active until the operator switches.
        let other = Bible { translation: "U".into(), verses: vec![Verse(1, "Genesi".into(), 1, 1, "tre".into())] };
        db.add_bible(&other, "h2").unwrap();
        assert_eq!(db.bibles().unwrap(), vec![("T".into(), 2, true), ("U".into(), 1, false)]);
        assert!(!db.delete_bible("T", true).unwrap()); // never the active one
        assert!(db.use_bible("U", true).unwrap() && !db.use_bible("nope", true).unwrap());
        assert_eq!(db.bible().unwrap().unwrap().verses[0].4, "tre");
        assert!(db.delete_bible("T", true).unwrap());
        assert_eq!(db.bibles().unwrap(), vec![("U".into(), 1, true)]);
        let logged = db.local_changes("").unwrap().len();
        assert!(db.delete_bible("T", true).unwrap()); // already gone: done, not "in use"
        assert_eq!(db.local_changes("").unwrap().len(), logged); // and nothing logged again
        assert_eq!(db.unlogged_bibles().unwrap(), (vec![], false));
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
        let mut db = Db::open(&path).unwrap();
        assert_eq!(db.machine(), machine);
        assert_eq!(db.song_count().unwrap(), 1);
        assert_eq!(db.settings().unwrap(), Settings::default());
        db.save_settings(&Settings { output_monitor: "HDMI-1".into(), ..Settings::default() }).unwrap();
        drop(db);
        assert_eq!(Db::open(&path).unwrap().settings().unwrap().output_monitor, "HDMI-1");
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// Discard is one transaction: a crash inside it leaves the library as it was, never with the log gone and the
    /// themes still there (the next start would log them again as the newest edits).
    #[test]
    fn reset_is_all_or_nothing() {
        let dir = std::env::temp_dir().join(format!("cd-reset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lib.sqlite");
        let mut db = Db::open(&path).unwrap();
        let mut s = db.settings().unwrap();
        let mut t = s.themes[0].clone();
        (t.id, t.name) = ("mine".into(), "Mio".into());
        s.themes.push(t);
        db.save_settings(&s).unwrap();
        // A crash before COMMIT: make the settings write fail inside the transaction.
        db.conn.execute_batch("CREATE TRIGGER boom BEFORE INSERT ON meta WHEN NEW.key = 'settings' BEGIN SELECT RAISE(ABORT, 'crash'); END").unwrap();
        assert!(db.reset_synced().is_err());
        db.conn.execute_batch("DROP TRIGGER boom").unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        assert!(db.settings().unwrap().themes.iter().any(|t| t.id == "mine"));
        assert_eq!(db.local_changes("").unwrap().len(), 1, "the theme was logged again");
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The "away" dialog names a deleted song by the version it deleted, not an empty line.
    #[test]
    fn away_names_deleted_items() {
        let mut db = library();
        let id = db.all_songs().unwrap()[0].id.clone();
        let title = db.song(&id).unwrap().unwrap().title;
        db.delete_song(&id).unwrap();
        let e = db.local_changes("").unwrap().pop().unwrap();
        assert!(e.data.is_none() && db.away_label(&e).unwrap().contains(&title));
    }

    /// Timings on synthetic data, to compare before and after a change (never part of a normal test run):
    /// `cargo test --release bench_library -- --ignored --nocapture`. 8000 songs, 10 saved versions each.
    #[test]
    #[ignore]
    fn bench_library() {
        use std::time::Instant;
        const SONGS: usize = 8000;
        const VERSIONS: usize = 10;
        let words = ["amore", "gloria", "signore", "luce", "cielo", "pace", "grazia", "fede", "vita", "canto", "popolo", "terra"];
        let text = |i: usize, v: usize| (0..30).map(|w| words[(i * 7 + w * 3 + v) % words.len()]).collect::<Vec<_>>().join(" ");
        let make = |i: usize, v: usize| Song {
            id: format!("s{i}"),
            book: format!("Libro {}", i % 8),
            number: (i / 8 + 1) as u32,
            title: format!("Canto {i}"),
            sections: (0..5).map(|k| Section { label: format!("S{k}"), text: text(i + k, v) }).collect(),
        };
        let dir = std::env::temp_dir().join(format!("cd-bench-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut db = Db::open(&dir.join("library.sqlite")).unwrap();
        let t = Instant::now();
        db.import_songs(&(0..SONGS).map(|i| make(i, 0)).collect::<Vec<_>>()).unwrap();
        println!("import {SONGS} songs: {:?}", t.elapsed());
        let t = Instant::now();
        for v in 1..VERSIONS {
            for i in 0..SONGS {
                db.save_song(&make(i, v)).unwrap();
            }
        }
        println!("{} edits: {:?}", SONGS * (VERSIONS - 1), t.elapsed());
        let avg = |n: u32, f: &mut dyn FnMut()| {
            let t = Instant::now();
            (0..n).for_each(|_| f());
            format!("{:?}", t.elapsed() / n)
        };
        println!("search 'amore' (100 of {SONGS}): {}", avg(20, &mut || drop(db.search("amore", None, 100).unwrap())));
        println!("search 'gl': {}", avg(20, &mut || drop(db.search("gl", None, 100).unwrap())));
        println!("search number '57': {}", avg(20, &mut || drop(db.search("57", None, 100).unwrap())));
        println!("search empty, one songbook: {}", avg(20, &mut || drop(db.search("", Some("Libro 3"), 100).unwrap())));
        println!("song(): {}", avg(200, &mut || drop(db.song("s4000").unwrap())));
        println!("history() of one song: {}", avg(200, &mut || drop(db.history("s4000").unwrap())));
        let t = Instant::now();
        db.backup_to(&dir.join("backup.sqlite")).unwrap();
        println!("backup (VACUUM INTO): {:?}", t.elapsed());
        let size = |n: &str| std::fs::metadata(dir.join(n)).map(|m| m.len() / 1024).unwrap_or(0);
        println!("library.sqlite {} KiB (+wal {} KiB), backup {} KiB", size("library.sqlite"), size("library.sqlite-wal"), size("backup.sqlite"));
        // Another PC's edits, all new to this one: what a first sync brings in.
        let entries: Vec<Entry> = (0..SONGS)
            .map(|i| Entry { hlc: format!("{:013}.00000.other", now_ms() + 1000 + i as u64), machine: "other".into(), kind: "song".into(), id: format!("n{i}"), data: Some(serde_json::to_value(make(i, 99)).unwrap()) })
            .collect();
        let entries: Vec<Entry> = entries.into_iter().map(|mut e| { e.data.as_mut().unwrap()["id"] = e.id.clone().into(); e }).collect();
        let t = Instant::now();
        db.merge(&[("other-1.jsonl".into(), entries)]).unwrap();
        println!("merge of {SONGS} new entries (lock held): {:?}", t.elapsed());
        std::fs::remove_dir_all(&dir).ok();
    }
}
