//! Sync through a shared folder that another tool keeps in sync (Google Drive for desktop, a NAS, Dropbox, Syncthing…).
//! The app never talks to a cloud: it only reads and writes files there.
//!
//! Layout of the folder:
//! - `changes/<machine>-<last hlc>-<count>.jsonl`: one file per push, one `Entry` per line. Written once by one PC,
//!   never rewritten, so no sync tool can make conflicted copies. `count` lets a reader tell a file that is still
//!   arriving (fewer lines) from a complete one; such files are skipped and read on a later round.
//! - `assets/<sha256>`: images and Bible files, named by content, so the same file has the same name on every PC.
//!
//! Files are written under a `.tmp` name and renamed, so other PCs never read half a file.
//! Assets are checked against their name when copied: a damaged copy is dropped, so a good one can take its place.
use crate::db::{BibleRef, Db, Entry, Touched};
use crate::import::{json_bible, Bible};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

/// What a round brought in. `bible` is set when the active Bible changed (another PC switched, or updated it).
#[derive(Default)]
pub struct Outcome {
    pub touched: Touched,
    pub bible: Option<Bible>,
    /// How many of this PC's changes went to the folder.
    pub pushed: usize,
    /// What the round couldn't do (in Italian, like every core message), for the sync log and the status line.
    pub problems: Vec<String>,
    /// Set instead of syncing: back from a long silence with edits of its own (`Db::away`); nothing was pushed or merged.
    pub away: Option<Vec<Entry>>,
}

/// A file still arriving gets this long before it counts as stuck.
const STUCK: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Not touched for `STUCK`: a sync tool still copying it would have.
fn stuck(path: &Path) -> bool {
    fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > STUCK)
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn other(e: impl ToString) -> io::Error {
    io::Error::other(e.to_string())
}

fn is_hash(name: &str) -> bool {
    name.len() == 64 && name.chars().all(|c| c.is_ascii_hexdigit())
}

/// Write `bytes` to `dir/name` via a temp file, so readers never see it half-written.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    fs::rename(&tmp, dir.join(name))
}

/// Assets `from` has and `to` lacks.
fn missing(from: &Path, to: &Path) -> io::Result<Vec<String>> {
    Ok(fs::read_dir(from)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| is_hash(n) && !to.join(n).exists())
        .collect())
}

/// Save the Bible as `assets/<sha256>` (what other PCs download) and return the hash.
pub fn bible_asset(assets: &Path, b: &Bible) -> io::Result<String> {
    let json = serde_json::to_vec(b).map_err(other)?;
    let hash = sha256(&json);
    if !assets.join(&hash).exists() {
        write_atomic(assets, &hash, &json)?;
    }
    Ok(hash)
}

/// Prepare a Bible stored here before sync (or before several Bibles) for sync: its file, and its log entry.
pub fn publish_bible(db: &Mutex<Db>, assets: &Path, b: &Bible) -> io::Result<()> {
    let hash = bible_asset(assets, b)?;
    db.lock().unwrap().log_bible(&BibleRef { translation: b.translation.clone(), hash }).map_err(other)
}

/// Parse a sync file; `None` if it is not complete yet.
fn read_file(path: &Path, count: usize) -> Option<Vec<Entry>> {
    let src = fs::read_to_string(path).ok()?;
    let entries: Vec<Entry> = src.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>().ok()?;
    (entries.len() == count).then_some(entries)
}

/// This PC's heartbeat in `changes/`: "<Unix ms> <last HLC pushed>", rewritten daily or after a push, so the others hear
/// from it even when it edits nothing. Not `.jsonl`: older versions ignore it.
const ALIVE: &str = ".alive";
const BEAT_MS: u64 = 24 * 3600 * 1000;
/// Status message while edits are held back (translated in EN_ERRORS).
const HELD: &str = "modifiche trattenute: nessuna notizia dagli altri PC da oltre 30 giorni";

fn beat(db: &Mutex<Db>, changes: &Path, machine: &str) -> io::Result<()> {
    let (name, now, pushed) = (format!("{machine}{ALIVE}"), crate::docs::now_ms(), db.lock().unwrap().pushed().map_err(other)?);
    let old = fs::read_to_string(changes.join(&name)).unwrap_or_default();
    let mut it = old.split_whitespace();
    let (at, had) = (it.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0), it.next().unwrap_or_default());
    if had != pushed || now.saturating_sub(at) >= BEAT_MS {
        write_atomic(changes, &name, format!("{now} {pushed}").as_bytes())?;
    }
    Ok(())
}

/// How long without news from the other PCs before their new files make this PC ask about its own edits (`Db::away`).
pub const AWAY_MS: u64 = 30 * 24 * 3600 * 1000;

/// One sync round: copy assets both ways, push this PC's new changes, merge the other PCs' files.
/// The database lock is only held for the database work, never while files are copied.
/// `progress` gets the round's percentage after each step (a file copied or read, the push, the merge).

pub fn run(db: &Mutex<Db>, folder: &Path, assets: &Path, progress: &dyn Fn(u8)) -> io::Result<Outcome> {
    if !folder.is_dir() {
        return Err(other("cartella non raggiungibile"));
    }
    let (changes, remote_assets) = (folder.join("changes"), folder.join("assets"));
    fs::create_dir_all(&changes)?;
    fs::create_dir_all(&remote_assets)?;
    let machine = db.lock().unwrap().machine().to_string();
    let own = format!("{machine}-");

    // Count the work first, so the percentage only goes up.
    let up = missing(assets, &remote_assets)?;
    let down = missing(&remote_assets, assets)?;
    let mut pending = vec![]; // files not merged yet
    let mut listed = std::collections::HashSet::new();
    let mut beats = vec![]; // other PCs' heartbeats not seen before: (machine, HLC they had pushed)
    let mut modern = false; // another PC writes heartbeats (none, or only older versions: every round counts as news)
    for e in fs::read_dir(&changes)?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(m) = name.strip_suffix(ALIVE).filter(|m| *m != machine) {
            let Ok(beat) = fs::read_to_string(e.path()) else { continue };
            let key = format!("{name} {}", beat.trim()); // remembered as seen per content: a new beat is news
            modern = true;
            listed.insert(key.clone());
            if !db.lock().unwrap().seen(&key).map_err(other)? {
                beats.push((m.to_string(), beat.split_whitespace().nth(1).unwrap_or_default().to_string(), key));
            }
            continue;
        }
        let Some(stem) = name.strip_suffix(".jsonl") else { continue };
        let Some((_, count)) = stem.rsplit_once('-') else { continue };
        let Ok(count) = count.parse::<usize>() else { continue };
        listed.insert(name.clone());
        // Own files are marked seen when written, so they are only read back after a reset.
        if name.starts_with('.') || db.lock().unwrap().seen(&name).map_err(other)? {
            continue;
        }
        pending.push((name, count));
    }
    db.lock().unwrap().retain_seen(&listed).map_err(other)?;
    // A reachable folder proves nothing (Drive & co. are local mirrors, there with no internet for months): what proves
    // this PC is connected is news from the others, a change file or a new heartbeat. After a long silence its own edits
    // are held back (a mirror would upload them blindly later), until news comes: if the others bring edits of their own
    // (or say they pushed some not here yet), ask first (`Db::away`); if not, nothing conflicts, so send.
    let heard = !beats.is_empty() || pending.iter().any(|(n, _)| !n.starts_with(&own));
    let mut hold = false;
    if modern {
        let db = db.lock().unwrap();
        if let Some(unsent) = db.away(AWAY_MS).map_err(other)? {
            let behind = beats.iter().map(|(m, hlc, _)| db.has_change(m, hlc)).collect::<rusqlite::Result<Vec<_>>>().map_err(other)?;
            if pending.iter().any(|(n, _)| !n.starts_with(&own)) || behind.contains(&false) {
                return Ok(Outcome { away: Some(unsent), ..Outcome::default() });
            }
            hold = !heard;
        }
    }
    let total = up.len() + down.len() + pending.len() + 2; // + push + merge
    let mut done = 0;
    let mut step = || {
        done += 1;
        progress((done * 100 / total) as u8);
    };

    // Assets first, so a theme or Bible never arrives before its file. Each copy must match its name (the hash).
    // A damaged one here is deleted, so it is fetched again; one in the folder is deleted once it is stuck (not while a
    // sync tool may still be writing it), so the PC that has it uploads it again.
    // A file that can't be read or written (offline placeholder, antivirus lock, full disk) is reported and skipped,
    // never fatal: otherwise one such file would stop every round, and after "discard" leave the library empty.
    let mut problems = vec![];
    for n in &up {
        match fs::read(assets.join(n)) {
            Ok(bytes) if sha256(&bytes) == *n => {
                if let Err(e) = write_atomic(&remote_assets, n, &bytes) {
                    problems.push(format!("file non copiato: {n}: {e}"));
                }
            }
            Ok(_) => {
                let _ = fs::remove_file(assets.join(n));
                problems.push(format!("file danneggiato scartato: {n}"));
            }
            Err(e) => problems.push(format!("file non copiato: {n}: {e}")),
        }
        step();
    }
    for n in &down {
        match fs::read(remote_assets.join(n)) {
            Ok(bytes) if sha256(&bytes) == *n => {
                if let Err(e) = write_atomic(assets, n, &bytes) {
                    problems.push(format!("file non copiato: {n}: {e}"));
                }
            }
            Ok(_) if stuck(&remote_assets.join(n)) => {
                let _ = fs::remove_file(remote_assets.join(n));
                problems.push(format!("file danneggiato scartato: {n}"));
            }
            Ok(_) => {} // may still be arriving
            Err(e) => problems.push(format!("file non copiato: {n}: {e}")),
        }
        step();
    }

    // Push.
    let mine = if hold {
        problems.push(HELD.into());
        vec![]
    } else {
        let db = db.lock().unwrap();
        db.local_changes(&db.pushed().map_err(other)?).map_err(other)?
    };
    if let Some(last) = mine.last() {
        let mut out = Vec::new();
        for e in &mine {
            serde_json::to_writer(&mut out, e).map_err(other)?;
            out.push(b'\n');
        }
        let name = format!("{machine}-{}-{}.jsonl", last.hlc, mine.len());
        write_atomic(&changes, &name, &out)?;
        let db = db.lock().unwrap();
        db.set_pushed(&last.hlc).map_err(other)?;
        db.mark_seen(&name).map_err(other)?;
    }
    step();

    // Pull.
    let mut files = vec![];
    for (name, count) in pending {
        match read_file(&changes.join(&name), count) {
            Some(entries) => files.push((name, entries)),
            None if stuck(&changes.join(&name)) => problems.push(format!("file incompleto o illeggibile: {name}")),
            None => {} // still arriving: next round
        }
        step();
    }
    let mut out = Outcome { pushed: mine.len(), ..Outcome::default() };
    if !files.is_empty() {
        out.touched = db.lock().unwrap().merge(&files).map_err(other)?;
    }
    // Heard from the others; with none, or only older versions without heartbeats, every round counts (as before).
    if heard || !modern {
        let db = db.lock().unwrap();
        for (_, _, key) in &beats {
            db.mark_seen(key).map_err(other)?;
        }
        db.set_sync_ok(crate::docs::now_ms()).map_err(other)?;
    }
    beat(db, &changes, &machine)?;
    for name in &out.touched.skipped {
        problems.push(format!("file di una versione più recente, aggiorna il programma: {name}"));
    }
    step();

    // Bibles added, updated, deleted or switched on other PCs. A file not here yet is loaded on a later round.
    let (load, gone, active) = db.lock().unwrap().synced_bibles().map_err(other)?;
    let current = db.lock().unwrap().bible().map_err(other)?.map(|b| b.translation);
    let mut reload = false;
    for r in &load {
        let Ok(src) = fs::read_to_string(assets.join(&r.hash)) else { continue };
        match json_bible(&src) {
            Ok(b) => {
                db.lock().unwrap().store_bible(&b, &r.hash).map_err(other)?;
                reload |= current.as_deref() == Some(r.translation.as_str());
            }
            Err(_) => problems.push(format!("Bibbia illeggibile: {}", r.translation)),
        }
    }
    if let Some(t) = active {
        reload |= db.lock().unwrap().use_bible(&t, false).map_err(other)?;
    }
    for t in &gone {
        db.lock().unwrap().delete_bible(t, false).map_err(other)?;
    }
    if reload || current.is_none() {
        out.bible = db.lock().unwrap().bible().map_err(other)?;
    }
    out.problems = problems;
    if let Err(e) = compact(db, &changes, &machine) {
        eprintln!("sync: compaction failed: {e}"); // only housekeeping: the round itself worked
    }
    Ok(out)
}

/// Whether the folder holds change files, i.e. a library could be rebuilt from it.
pub fn has_changes(folder: &Path) -> bool {
    fs::read_dir(folder.join("changes")).is_ok_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".jsonl")))
}

/// Own files in `changes/` before this PC folds them into one.
const COMPACT_AFTER: usize = 50;
/// History kept in full in the compacted file; older changes keep only the latest version of each item.
const KEEP_HISTORY_MS: u64 = 90 * 24 * 3600 * 1000;

/// Fold this PC's own files into one: the latest version of every item plus the last 90 days. Only this PC touches its
/// own files, so there is no race. Readers just see a new file whose changes they already have. The new file is written
/// before the old ones go, so a crash in between only leaves duplicates (merging twice is harmless). The full history stays here.
fn compact(db: &Mutex<Db>, changes: &Path, machine: &str) -> io::Result<()> {
    let prefix = format!("{machine}-");
    let mine: Vec<String> = fs::read_dir(changes)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".jsonl"))
        .collect();
    if mine.len() <= COMPACT_AFTER {
        return Ok(());
    }
    let entries = db.lock().unwrap().snapshot(KEEP_HISTORY_MS).map_err(other)?;
    let Some(last) = entries.last() else { return Ok(()) };
    let name = format!("{machine}-{}-{}.jsonl", last.hlc, entries.len());
    // Never rewrite a file. Already there = a crash after writing it: just finish deleting the old ones.
    if !mine.contains(&name) {
        let mut out = Vec::new();
        for e in &entries {
            serde_json::to_writer(&mut out, e).map_err(other)?;
            out.push(b'\n');
        }
        write_atomic(changes, &name, &out)?;
    }
    db.lock().unwrap().mark_seen(&name).map_err(other)?;
    // Only files this library has merged: one still arriving or held back isn't in the snapshot.
    for n in mine.iter().filter(|n| **n != name) {
        if db.lock().unwrap().seen(n).map_err(other)? {
            fs::remove_file(changes.join(n))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{Section, Song, Verse};

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cd-sync-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Change files in the folder (heartbeats aside).
    fn jsonl(folder: &Path) -> usize {
        fs::read_dir(folder.join("changes")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".jsonl")).count()
    }

    fn song(id: &str, title: &str) -> Song {
        Song { id: id.into(), book: "L".into(), number: 1, title: title.into(), sections: vec![Section { label: "S1".into(), text: "testo".into() }] }
    }

    #[test]
    fn two_pcs_through_a_folder() {
        let folder = tmp("folder");
        let (a_assets, b_assets) = (tmp("a"), tmp("b"));
        let a = Mutex::new(Db::memory().unwrap());
        let b = Mutex::new(Db::memory().unwrap());

        a.lock().unwrap().save_song(&song("s1", "Uno")).unwrap();
        let img = sha256(b"img");
        fs::write(a_assets.join(&img), b"img").unwrap();
        let bible = Bible { translation: "T".into(), verses: vec![Verse(1, "Genesi".into(), 1, 1, "uno".into())] };
        let hash = bible_asset(&a_assets, &bible).unwrap();
        a.lock().unwrap().add_bible(&bible, &hash).unwrap();
        run(&a, &folder, &a_assets, &|_| {}).unwrap();
        assert_eq!(jsonl(&folder), 1); // one file per push

        let steps = std::cell::RefCell::new(vec![]);
        let got = run(&b, &folder, &b_assets, &|p| steps.borrow_mut().push(p)).unwrap();
        let steps = steps.into_inner();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]) && steps.last() == Some(&100), "progress {steps:?}");
        assert!(got.touched.songs && got.touched.bible);
        assert_eq!(got.bible.unwrap().translation, "T");
        assert_eq!(b.lock().unwrap().song("s1").unwrap().unwrap().title, "Uno");
        assert!(b_assets.join(&img).exists());
        assert_eq!(b.lock().unwrap().bible().unwrap().unwrap().verses.len(), 1);

        // Nothing new: nothing pushed, nothing merged, the Bible isn't loaded again.
        let again = run(&b, &folder, &b_assets, &|_| {}).unwrap();
        assert!(again.touched == Touched::default() && again.bible.is_none());
        assert!(run(&a, &folder, &a_assets, &|_| {}).unwrap().touched == Touched::default());

        // A second Bible added and chosen on A: B keeps both and switches; deleting the old one on A removes it on B.
        let other = Bible { translation: "U".into(), verses: vec![Verse(1, "Genesi".into(), 1, 1, "due".into())] };
        let hash = bible_asset(&a_assets, &other).unwrap();
        a.lock().unwrap().add_bible(&other, &hash).unwrap();
        a.lock().unwrap().use_bible("U", true).unwrap();
        run(&a, &folder, &a_assets, &|_| {}).unwrap();
        assert_eq!(run(&b, &folder, &b_assets, &|_| {}).unwrap().bible.unwrap().translation, "U");
        assert_eq!(b.lock().unwrap().bibles().unwrap(), vec![("T".into(), 1, false), ("U".into(), 1, true)]);
        a.lock().unwrap().delete_bible("T", true).unwrap();
        run(&a, &folder, &a_assets, &|_| {}).unwrap();
        assert!(run(&b, &folder, &b_assets, &|_| {}).unwrap().bible.is_none()); // the active one didn't change
        assert_eq!(b.lock().unwrap().bibles().unwrap(), vec![("U".into(), 1, true)]);

        // An edit on B reaches A; a half-arrived file is skipped until it is complete.
        b.lock().unwrap().save_song(&song("s1", "Uno, corretto")).unwrap();
        run(&b, &folder, &b_assets, &|_| {}).unwrap();
        let part = folder.join("changes").join("ffff-9999999999999.00000.ffff-2.jsonl");
        fs::write(&part, "{}\n").unwrap();
        run(&a, &folder, &a_assets, &|_| {}).unwrap();
        assert_eq!(a.lock().unwrap().song("s1").unwrap().unwrap().title, "Uno, corretto");
        assert!(!a.lock().unwrap().seen("ffff-9999999999999.00000.ffff-2.jsonl").unwrap());

        // Damaged assets: a bad local copy is deleted (fetched again); a bad one in the folder too, once it is stuck.
        let bad = "cd".repeat(32);
        fs::write(a_assets.join(&bad), b"broken").unwrap();
        let got = run(&a, &folder, &a_assets, &|_| {}).unwrap();
        assert!(!a_assets.join(&bad).exists() && !folder.join("assets").join(&bad).exists());
        assert_eq!(got.problems, [format!("file danneggiato scartato: {bad}")]);
        let remote = folder.join("assets").join(&bad);
        fs::write(&remote, b"half").unwrap();
        assert!(run(&b, &folder, &b_assets, &|_| {}).unwrap().problems.is_empty()); // may still be arriving
        assert!(remote.exists() && !b_assets.join(&bad).exists());
        let old = std::time::SystemTime::now() - STUCK * 2;
        fs::File::options().write(true).open(&remote).unwrap().set_modified(old).unwrap();
        fs::File::options().write(true).open(&part).unwrap().set_modified(old).unwrap();
        let got = run(&b, &folder, &b_assets, &|_| {}).unwrap();
        assert!(!remote.exists());
        assert!(got.problems.contains(&"file incompleto o illeggibile: ffff-9999999999999.00000.ffff-2.jsonl".to_string()));

        // A file this version can't read is held back, the rest still merges, and it is tried again next round.
        let odd = r#"{"hlc":"9999999999998.00000.eeee","machine":"eeee","kind":"song","id":"x","data":{"nope":1}}"#;
        fs::write(folder.join("changes").join("eeee-9999999999998.00000.eeee-1.jsonl"), format!("{odd}\n")).unwrap();
        a.lock().unwrap().save_song(&song("s2", "Due")).unwrap();
        run(&a, &folder, &a_assets, &|_| {}).unwrap();
        let got = run(&b, &folder, &b_assets, &|_| {}).unwrap();
        assert!(got.problems.iter().any(|p| p.starts_with("file di una versione più recente")));
        assert_eq!(b.lock().unwrap().song("s2").unwrap().unwrap().title, "Due");
        assert!(!b.lock().unwrap().seen("eeee-9999999999998.00000.eeee-1.jsonl").unwrap());

        assert!(run(&a, &folder.join("missing"), &a_assets, &|_| {}).is_err()); // NAS offline: an error, not a panic
        for d in [folder, a_assets, b_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn compaction_and_reset() {
        let folder = tmp("c-folder");
        let (a_assets, b_assets) = (tmp("c-a"), tmp("c-b"));
        let a = Mutex::new(Db::memory().unwrap());
        let b = Mutex::new(Db::memory().unwrap());
        let files = || jsonl(&folder);

        // A pushes one file per round; past the limit they fold into one, and the latest version survives.
        for i in 0..=COMPACT_AFTER {
            a.lock().unwrap().save_song(&song("s1", &format!("v{i}"))).unwrap();
            run(&a, &folder, &a_assets, &|_| {}).unwrap();
        }
        assert_eq!(files(), 1);
        assert!(run(&a, &folder, &a_assets, &|_| {}).unwrap().touched == Touched::default()); // own file isn't read back
        assert_eq!(a.lock().unwrap().history("s1").unwrap().len(), COMPACT_AFTER + 1); // full history stays here
        let got = run(&b, &folder, &b_assets, &|_| {}).unwrap();
        assert!(got.touched.songs);
        assert_eq!(b.lock().unwrap().song("s1").unwrap().unwrap().title, format!("v{COMPACT_AFTER}"));

        // B has an unsent edit after a long time away: it is listed, and "discard" rebuilds from the folder.
        b.lock().unwrap().save_song(&song("s2", "Sent")).unwrap();
        run(&b, &folder, &b_assets, &|_| {}).unwrap();
        b.lock().unwrap().save_song(&song("s3", "Unsent")).unwrap();
        let mut st = b.lock().unwrap().settings().unwrap();
        st.output_monitor = "HDMI-1".into();
        b.lock().unwrap().save_settings(&st).unwrap();
        assert!(b.lock().unwrap().away(30 * 24 * 3600 * 1000).unwrap().is_none()); // synced recently: no question
        b.lock().unwrap().set_sync_ok(1).unwrap();
        assert_eq!(b.lock().unwrap().away(30 * 24 * 3600 * 1000).unwrap().unwrap().len(), 1);
        b.lock().unwrap().reset_synced().unwrap();
        assert!(b.lock().unwrap().song("s1").unwrap().is_none() && b.lock().unwrap().away(0).unwrap().is_none());
        run(&b, &folder, &b_assets, &|_| {}).unwrap();
        let db = b.lock().unwrap();
        assert_eq!(db.song("s1").unwrap().unwrap().title, format!("v{COMPACT_AFTER}"));
        assert_eq!(db.song("s2").unwrap().unwrap().title, "Sent"); // its own earlier edits come back
        assert!(db.song("s3").unwrap().is_none()); // the unsent one is gone
        assert_eq!(db.settings().unwrap().output_monitor, "HDMI-1"); // per-PC settings stay
        drop(db);

        // Discard is only allowed when there is something to rebuild from.
        assert!(has_changes(&folder) && !has_changes(&folder.join("missing")) && !has_changes(&a_assets));

        // Compaction leaves an own file it never merged (still arriving, say).
        let unread = folder.join("changes").join(format!("{}-0-9.jsonl", a.lock().unwrap().machine()));
        fs::write(&unread, "half").unwrap();
        for i in 0..=COMPACT_AFTER {
            a.lock().unwrap().save_song(&song("s1", &format!("w{i}"))).unwrap();
            run(&a, &folder, &a_assets, &|_| {}).unwrap();
        }
        assert!(unread.exists());

        for d in [folder, a_assets, b_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }
    /// Re-choosing the folder: the next round on the new folder pushes everything again (sync_pushed is cleared).
    /// Regression: a round still running on the old folder used to mark the push done after the folder changed;
    /// main.rs now changes the folder under the job lock, so this test drives the order that remains.
    #[test]
    fn new_folder_gets_the_whole_library() {
        let (f1, f2, a_assets, b_assets) = (tmp("nf1"), tmp("nf2"), tmp("na"), tmp("nb"));
        let a = Mutex::new(Db::memory().unwrap());
        let b = Mutex::new(Db::memory().unwrap());
        a.lock().unwrap().save_song(&song("s1", "Uno")).unwrap();
        run(&a, &f1, &a_assets, &|_| {}).unwrap();
        a.lock().unwrap().set_sync_folder(f2.to_str().unwrap()).unwrap();
        run(&a, &f2, &a_assets, &|_| {}).unwrap();
        run(&b, &f2, &b_assets, &|_| {}).unwrap();
        assert!(b.lock().unwrap().song("s1").unwrap().is_some());
        for d in [f1, f2, a_assets, b_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// An asset that can't be read (Drive placeholder offline, antivirus lock) is reported, and the rest still merges:
    /// after "discard" the library comes back.
    #[cfg(unix)]
    #[test]
    fn unreadable_asset_does_not_block_the_round() {
        use std::os::unix::fs::PermissionsExt;
        let (folder, a_assets, b_assets) = (tmp("uf"), tmp("ua"), tmp("ub"));
        let a = Mutex::new(Db::memory().unwrap());
        let b = Mutex::new(Db::memory().unwrap());
        a.lock().unwrap().save_song(&song("s1", "Uno")).unwrap();
        run(&a, &folder, &a_assets, &|_| {}).unwrap();
        run(&b, &folder, &b_assets, &|_| {}).unwrap();
        b.lock().unwrap().reset_synced().unwrap();
        let bad = folder.join("assets").join(sha256(b"x"));
        fs::write(&bad, b"x").unwrap();
        fs::set_permissions(&bad, fs::Permissions::from_mode(0o000)).unwrap();
        let r = run(&b, &folder, &b_assets, &|_| {});
        fs::set_permissions(&bad, fs::Permissions::from_mode(0o644)).unwrap();
        let r = r.unwrap();
        assert!(r.problems.iter().any(|p| p.starts_with("file non copiato: ")), "{:?}", r.problems);
        assert!(b.lock().unwrap().song("s1").unwrap().is_some());
        for d in [folder, a_assets, b_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// One entry this version can't read is held back alone: a compacted file is all of a PC's changes.
    #[test]
    fn unreadable_entry_holds_back_only_itself() {
        let (folder, b_assets) = (tmp("hf"), tmp("hb"));
        let b = Mutex::new(Db::memory().unwrap());
        let good = Entry { hlc: "0000000000001.00000.eeee".into(), machine: "eeee".into(), kind: "song".into(), id: "s1".into(), data: Some(serde_json::to_value(song("s1", "Uno")).unwrap()) };
        let odd = r#"{"hlc":"0000000000002.00000.eeee","machine":"eeee","kind":"song","id":"x","data":{"nope":1}}"#;
        fs::create_dir_all(folder.join("changes")).unwrap();
        fs::write(folder.join("changes").join("eeee-0000000000002.00000.eeee-2.jsonl"), format!("{}\n{odd}\n", serde_json::to_string(&good).unwrap())).unwrap();
        run(&b, &folder, &b_assets, &|_| {}).unwrap();
        assert!(b.lock().unwrap().song("s1").unwrap().is_some(), "the readable song was held back with the unreadable one");
        for d in [folder, b_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// A crash between writing the compacted file and deleting the old ones: the next compaction finishes the job.
    #[test]
    fn compaction_finishes_after_a_crash() {
        let (folder, a_assets) = (tmp("kf"), tmp("ka"));
        let a = Mutex::new(Db::memory().unwrap());
        for i in 0..=COMPACT_AFTER {
            a.lock().unwrap().save_song(&song("s1", &format!("v{i}"))).unwrap();
            run(&a, &folder, &a_assets, &|_| {}).unwrap();
        }
        // Put back seen own files, as if the process died before deleting them.
        let changes = folder.join("changes");
        let machine = a.lock().unwrap().machine().to_string();
        for i in 0..=COMPACT_AFTER {
            let n = format!("{machine}-0000000000000.{i:05}.{machine}-1.jsonl");
            fs::write(changes.join(&n), "{}\n").unwrap();
            a.lock().unwrap().mark_seen(&n).unwrap();
        }
        compact(&a, &changes, &machine).unwrap();
        assert_eq!(jsonl(&folder), 1, "old files left behind");
        for d in [folder, a_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// Audit: two PCs sharing a machine id (app data copied) compact each other's files away; check that
    /// nothing is lost for a third PC.
    #[test]
    fn cloned_machine_id_loses_nothing() {
        let (dir, folder) = (tmp("cl"), tmp("clf"));
        let (a1_assets, a2_assets, b_assets) = (tmp("cl1"), tmp("cl2"), tmp("clb"));
        Db::open(&dir.join("a.sqlite")).unwrap();
        fs::copy(dir.join("a.sqlite"), dir.join("a2.sqlite")).unwrap();
        let a1 = Mutex::new(Db::open(&dir.join("a.sqlite")).unwrap());
        let a2 = Mutex::new(Db::open(&dir.join("a2.sqlite")).unwrap());
        let b = Mutex::new(Db::memory().unwrap());
        assert_eq!(a1.lock().unwrap().machine(), a2.lock().unwrap().machine());
        for i in 0..=COMPACT_AFTER {
            a1.lock().unwrap().save_song(&song(&format!("a{i}"), "Uno")).unwrap();
            run(&a1, &folder, &a1_assets, &|_| {}).unwrap();
            a2.lock().unwrap().save_song(&song(&format!("z{i}"), "Due")).unwrap();
            run(&a2, &folder, &a2_assets, &|_| {}).unwrap();
        }
        run(&a1, &folder, &a1_assets, &|_| {}).unwrap();
        run(&a2, &folder, &a2_assets, &|_| {}).unwrap();
        run(&b, &folder, &b_assets, &|_| {}).unwrap();
        assert_eq!(b.lock().unwrap().song_count().unwrap(), 2 * (COMPACT_AFTER + 1));
        for d in [dir, folder, a1_assets, a2_assets, b_assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// Google Drive for desktop: each PC writes to its own local mirror; "online" = the mirrors swap their files.
    fn drive(from: &Path, to: &Path) {
        fs::create_dir_all(to.join("changes")).unwrap();
        for e in fs::read_dir(from.join("changes")).unwrap().flatten() {
            fs::copy(e.path(), to.join("changes").join(e.file_name())).unwrap();
        }
    }

    const LONG_AGO: u64 = 31 * 24 * 3600 * 1000;

    fn pair(name: &str) -> (Mutex<Db>, Mutex<Db>, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let (a, b) = (Mutex::new(Db::memory().unwrap()), Mutex::new(Db::memory().unwrap()));
        let (fa, fb, assets) = (tmp(&format!("{name}-fa")), tmp(&format!("{name}-fb")), tmp(&format!("{name}-as")));
        a.lock().unwrap().save_song(&song("s1", "Start")).unwrap();
        run(&a, &fa, &assets, &|_| {}).unwrap();
        drive(&fa, &fb);
        run(&b, &fb, &assets, &|_| {}).unwrap();
        drive(&fb, &fa);
        run(&a, &fa, &assets, &|_| {}).unwrap();
        (a, b, fa, fb, assets)
    }

    /// The folder (a Drive mirror) stays reachable, but nothing comes from the others for over 30 days: B's edits are held
    /// back, not put in the mirror; when A's edits arrive, B is asked before anything goes out or comes in.
    #[test]
    fn silent_mirror_holds_edits_and_asks() {
        let (a, b, fa, fb, assets) = pair("away");
        b.lock().unwrap().set_sync_ok(crate::docs::now_ms() - LONG_AGO).unwrap();
        b.lock().unwrap().save_song(&song("s1", "B offline")).unwrap();
        let before = jsonl(&fb);
        let o = run(&b, &fb, &assets, &|_| {}).unwrap();
        assert!(o.away.is_none() && o.pushed == 0 && o.problems == [HELD]);
        assert_eq!(jsonl(&fb), before, "held edits must not reach the mirror");

        a.lock().unwrap().save_song(&song("s1", "A meanwhile")).unwrap();
        run(&a, &fa, &assets, &|_| {}).unwrap();
        drive(&fa, &fb); // B is back online
        let o = run(&b, &fb, &assets, &|_| {}).unwrap();
        assert_eq!(o.away.unwrap().len(), 1);
        assert_eq!((jsonl(&fb), b.lock().unwrap().song("s1").unwrap().unwrap().title.as_str()), (before + 1, "B offline")); // nothing in or out

        // «Invia le mie modifiche»: the round goes on as usual, last edit wins.
        b.lock().unwrap().set_sync_ok(crate::docs::now_ms()).unwrap();
        let o = run(&b, &fb, &assets, &|_| {}).unwrap();
        assert!(o.away.is_none() && o.pushed == 1 && o.touched.songs);
        for d in [fa, fb, assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// One PC alone (or only older versions without heartbeats) is never "away", however long.
    #[test]
    fn single_pc_never_asked() {
        let (a, folder, assets) = (Mutex::new(Db::memory().unwrap()), tmp("solo"), tmp("solo-as"));
        a.lock().unwrap().set_sync_ok(1).unwrap();
        a.lock().unwrap().save_song(&song("s1", "Solo")).unwrap();
        let o = run(&a, &folder, &assets, &|_| {}).unwrap();
        assert!(o.away.is_none() && o.pushed == 1 && o.problems.is_empty());
        assert!(a.lock().unwrap().away(LONG_AGO).unwrap().is_none());
        for d in [folder, assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// Everybody offline (a summer break): A, back first, holds its edits; B comes back with nothing new, its heartbeat
    /// says so, and A sends without being asked.
    #[test]
    fn first_back_after_a_break_not_asked() {
        let (a, b, fa, fb, assets) = pair("break");
        let old = crate::docs::now_ms() - LONG_AGO;
        a.lock().unwrap().set_sync_ok(old).unwrap();
        b.lock().unwrap().set_sync_ok(old).unwrap();
        a.lock().unwrap().save_song(&song("s2", "A summer")).unwrap();
        assert_eq!(run(&a, &fa, &assets, &|_| {}).unwrap().pushed, 0); // nobody heard yet: held

        let beat = fb.join("changes").join(format!("{}{ALIVE}", b.lock().unwrap().machine()));
        fs::remove_file(&beat).unwrap(); // stands for "a day has passed": B writes a new heartbeat
        assert!(run(&b, &fb, &assets, &|_| {}).unwrap().away.is_none());
        assert!(beat.exists());
        drive(&fb, &fa);
        let o = run(&a, &fa, &assets, &|_| {}).unwrap();
        assert!(o.away.is_none() && o.pushed == 1);
        assert!(a.lock().unwrap().away(LONG_AGO).unwrap().is_none()); // heard from B
        for d in [fa, fb, assets] {
            fs::remove_dir_all(d).unwrap();
        }
    }
}