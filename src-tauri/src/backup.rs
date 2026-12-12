//! Local backups of this PC's library (never synced), and restoring one.
//!
//! `<app data>/backups/library-YYYY-MM-DD_HHMMSS[-manual|-restore|-update].sqlite`, written with `VACUUM INTO` (a consistent copy
//! while the app runs). "Already backed up today" and the age order are read from the names, so there is no state to keep.
//! Restoring never swaps the file: the backup's content is saved as new edits, so it syncs and stays in history.
use crate::db::Db;
use crate::sync;
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

#[derive(Serialize, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    /// `2026-12-05_110203`, local time.
    pub at: String,
    pub size: u64,
    /// "auto" | "manual" | "restore" | "update" (taken just before a restore or an app update).
    pub kind: String,
}

#[derive(Serialize, Default, Debug)]
pub struct Counts {
    pub songs: usize,
    pub themes: usize,
    pub bibles: usize,
}

fn e(x: impl ToString) -> String {
    x.to_string()
}

/// The backups in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<Item> {
    let mut v: Vec<Item> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().to_string_lossy().to_string();
            let stem = name.strip_prefix("library-")?.strip_suffix(".sqlite")?;
            let (at, kind) = (stem.get(..17)?, &stem[17..]); // `2026-12-05_110203`, then `-manual` or nothing
            let kind = match kind.trim_start_matches('-') {
                "" => "auto",
                k @ ("manual" | "restore" | "update") => k,
                _ => return None,
            };
            Some(Item { size: f.metadata().map(|m| m.len()).unwrap_or(0), at: at.into(), kind: kind.into(), name })
        })
        .collect();
    v.sort_by(|a, b| b.name.cmp(&a.name));
    v
}

/// Back up under the name for `stamp`, then keep only the newest `keep`.
fn make_at(db: &Mutex<Db>, dir: &Path, stamp: &str, kind: &str, keep: usize) -> Result<String, String> {
    fs::create_dir_all(dir).map_err(e)?;
    let name = format!("library-{stamp}{}.sqlite", if kind == "auto" { String::new() } else { format!("-{kind}") });
    if dir.join(&name).exists() {
        return Err("backup già fatto in questo secondo".into());
    }
    let tmp = dir.join(format!(".{name}.tmp")); // never listed, so a half-written copy is never offered
    let _ = fs::remove_file(&tmp);
    db.lock().unwrap().backup_to(&tmp).map_err(e)?;
    fs::rename(&tmp, dir.join(&name)).map_err(e)?;
    trim(dir, keep);
    Ok(name)
}

/// Delete all but the newest `keep` backups.
pub fn trim(dir: &Path, keep: usize) {
    for old in list(dir).into_iter().skip(keep.max(1)) {
        if let Err(err) = fs::remove_file(dir.join(&old.name)) {
            log::warn!("backup: could not delete the old {}: {err}", old.name); // they would pile up unseen
        }
    }
}

/// A backup now. `kind`: "auto" | "manual" | "restore" | "update".
pub fn make(db: &Mutex<Db>, dir: &Path, kind: &str) -> Result<String, String> {
    let (stamp, keep) = {
        let d = db.lock().unwrap();
        // One extra for "restore": the backup about to be restored must not rotate out under it.
        (d.stamp().map_err(e)?, d.backup_keep().map_err(e)? + (kind == "restore") as usize)
    };
    make_at(db, dir, &stamp, kind, keep)
}

/// The first backup of the day: nothing if an automatic one already carries today's date. `true` = one was made.
/// `starting` runs just before a backup is made (not when there is nothing to do).
pub fn daily(db: &Mutex<Db>, dir: &Path, starting: impl FnOnce()) -> Result<bool, String> {
    let today = db.lock().unwrap().stamp().map_err(e)?[..10].to_string();
    if list(dir).iter().any(|b| b.kind == "auto" && b.at.starts_with(&today)) {
        return Ok(false);
    }
    starting();
    make(db, dir, "auto").map(|_| true)
}

/// Save what the backup `name` holds as new edits in `db`: songs, themes, defaults and Bibles. Per-PC settings and
/// state stay. All or nothing: a failure leaves the library as it was. The caller has taken a "restore" backup first and holds the job lock.
pub fn restore(db: &mut Db, dir: &Path, name: &str, assets: &Path) -> Result<Counts, String> {
    if !list(dir).iter().any(|b| b.name == name) {
        return Err("backup non trovato".into());
    }
    // Work on a copy: opening a database migrates it, and the original must stay as it was.
    let tmp = dir.join(".restore.tmp");
    let cleanup = || ["", "-wal", "-shm"].iter().for_each(|x| drop(fs::remove_file(format!("{}{x}", tmp.display()))));
    cleanup();
    fs::copy(dir.join(name), &tmp).map_err(e)?;
    let result = (|| {
        let src = Db::open(&tmp).map_err(e)?;
        db.atomic(|db| {
            let mut n = Counts::default();

            let (mine, theirs) = (db.all_songs().map_err(e)?, src.all_songs().map_err(e)?);
            for s in &theirs {
                n.songs += db.save_song(s).map_err(e)? as usize;
            }
            for s in mine.iter().filter(|s| !theirs.iter().any(|t| t.id == s.id)) {
                n.songs += db.delete_song(&s.id).map_err(e)? as usize;
            }

            let before = db.settings().map_err(e)?;
            let bk = src.settings().map_err(e)?;
            let mut s = before.clone();
            crate::settings::Defaults::of(&bk).apply_to(&mut s);
            s.themes = bk.themes;
            let s = s.validated()?;
            n.themes = s.themes.iter().filter(|t| !before.themes.contains(t)).count() + before.themes.iter().filter(|t| !s.themes.iter().any(|x| x.id == t.id)).count();
            db.save_settings(&s).map_err(e)?;

            let (have, want) = (db.bibles().map_err(e)?, src.bibles().map_err(e)?);
            for (t, _, _) in want.iter().filter(|w| !have.iter().any(|h| h.0 == w.0)) {
                if let Some(b) = src.bible_named(t).map_err(e)? {
                    db.add_bible(&b, &sync::bible_asset(assets, &b).map_err(e)?).map_err(e)?;
                    n.bibles += 1;
                }
            }
            if let Some((t, _, _)) = want.iter().find(|w| w.2) {
                db.use_bible(t, true).map_err(e)?;
            }
            for (t, _, _) in have.iter().filter(|h| !want.iter().any(|w| w.0 == h.0)) {
                n.bibles += db.delete_bible(t, true).map_err(e)? as usize;
            }
            Ok(n)
        })
    })();
    cleanup();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{Section, Song};

    fn song(id: &str, title: &str) -> Song {
        Song { id: id.into(), book: "L".into(), number: 1, title: title.into(), sections: vec![Section { label: "S1".into(), text: "testo".into() }] }
    }

    #[test]
    fn rotate_daily_and_restore() {
        let dir = std::env::temp_dir().join(format!("cd-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Mutex::new(Db::open(&dir.join("lib.sqlite")).unwrap());
        let backups = dir.join("backups");

        // Rotation: the newest `keep` stay, manual ones count.
        for (i, kind) in ["auto", "manual", "auto"].iter().enumerate() {
            make_at(&db, &backups, &format!("2026-12-0{}_100000", i + 1), kind, 2).unwrap();
        }
        let names: Vec<_> = list(&backups).into_iter().map(|b| (b.at, b.kind)).collect();
        assert_eq!(names, vec![("2026-12-03_100000".into(), "auto".into()), ("2026-12-02_100000".into(), "manual".into())]);

        // Only the first automatic backup of a day is made.
        // The core shows "busy: backup" only when one is really made, not every round.
        let started = std::cell::Cell::new(0);
        assert!(daily(&db, &backups, || started.set(started.get() + 1)).unwrap());
        assert!(!daily(&db, &backups, || started.set(started.get() + 1)).unwrap());
        assert_eq!(started.get(), 1);

        // Restore: an edited song comes back, a song added later goes, as new changes; per-PC state stays.
        db.lock().unwrap().save_song(&song("a", "Uno")).unwrap();
        db.lock().unwrap().set_sync_folder("/x").unwrap();
        let name = make(&db, &backups, "manual").unwrap();
        {
            let mut d = db.lock().unwrap();
            d.save_song(&song("a", "Uno, rovinato")).unwrap();
            d.save_song(&song("b", "Nuovo")).unwrap();
            d.set_sync_folder("/y").unwrap();
            let before = d.local_changes("").unwrap().len();
            let n = restore(&mut d, &backups, &name, &dir).unwrap();
            assert_eq!(n.songs, 2);
            assert_eq!(d.song("a").unwrap().unwrap().title, "Uno");
            assert!(d.song("b").unwrap().is_none());
            assert_eq!(d.local_changes("").unwrap().len(), before + 2);
            assert_eq!(d.sync_folder().unwrap(), "/y");
        }
        assert!(restore(&mut db.lock().unwrap(), &backups, "../lib.sqlite", &dir).is_err());

        // A restore that fails halfway changes nothing.
        let mut d = db.lock().unwrap();
        let n = d.atomic(|d| -> Result<(), String> {
            d.save_song(&song("c", "Mezzo")).map_err(e)?;
            Err("rotto".into())
        });
        assert!(n.is_err() && d.song("c").unwrap().is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn list_reads_only_backup_names() {
        let dir = std::env::temp_dir().join(format!("cd-backup-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for n in [
            "library-2026-12-05_110203.sqlite",
            "library-2026-12-06_110203-manual.sqlite",
            "library-2026-12-07_110203-restore.sqlite",
            "library-2026-12-08_110203-update.sqlite",
            "library-2026-12-09_110203-other.sqlite", // unknown kind
            "library-2026-12-09.sqlite",              // stamp too short
            "library-.sqlite",
            "library-2026-12-05_110203.sqlite-wal",
            "notes.txt",
        ] {
            fs::write(dir.join(n), b"x").unwrap();
        }
        let got: Vec<_> = list(&dir).into_iter().map(|b| (b.at, b.kind)).collect();
        let want = [("2026-12-08_110203", "update"), ("2026-12-07_110203", "restore"), ("2026-12-06_110203", "manual"), ("2026-12-05_110203", "auto")];
        assert_eq!(got, want.map(|(a, k)| (a.to_string(), k.to_string())));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restore_brings_bibles_back_or_changes_nothing() {
        use crate::import::{Bible, Verse};
        let dir = std::env::temp_dir().join(format!("cd-backup-bibles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("assets")).unwrap();
        let (backups, assets) = (dir.join("backups"), dir.join("assets"));
        let db = Mutex::new(Db::open(&dir.join("lib.sqlite")).unwrap());
        let bible = |t: &str| Bible { translation: t.into(), verses: vec![Verse(43, "Giovanni".into(), 3, 16, format!("{t} v"))] };
        {
            let mut d = db.lock().unwrap();
            d.save_song(&song("a", "Uno")).unwrap();
            d.add_bible(&bible("T"), "h1").unwrap(); // the first one is active
            d.add_bible(&bible("U"), "h2").unwrap();
        }
        let name = make(&db, &backups, "manual").unwrap();
        let mut d = db.lock().unwrap();
        d.save_song(&song("a", "Rotto")).unwrap();
        assert!(d.use_bible("U", true).unwrap() && d.delete_bible("T", true).unwrap());
        d.add_bible(&bible("V"), "h3").unwrap();
        let now = |d: &Db| (d.song("a").unwrap().unwrap().title, d.bibles().unwrap(), d.local_changes("").unwrap().len());
        let before = now(&d);

        // Fails halfway (the songs are done when T's file can't be written): nothing changes.
        let not_a_dir = dir.join("lib.sqlite");
        assert!(restore(&mut d, &backups, &name, &not_a_dir).is_err());
        assert_eq!(now(&d), before);

        // T comes back as the active Bible, V goes; all inside the restore's transaction.
        let n = restore(&mut d, &backups, &name, &assets).unwrap();
        assert_eq!((n.songs, n.bibles), (1, 2));
        assert_eq!(d.song("a").unwrap().unwrap().title, "Uno");
        assert_eq!(d.bibles().unwrap(), vec![("T".into(), 1, true), ("U".into(), 1, false)]);
        assert_eq!(d.bible().unwrap().unwrap().verses[0].4, "T v");
        drop(d);
        fs::remove_dir_all(dir).unwrap();
    }
}
