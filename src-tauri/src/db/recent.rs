//! What changed lately, for Settings → Cronologia: one row per song, theme, songbook colour, default theme or logo, with
//! the version to go back to. Read from the change log, never stored.

use super::{json_err, label, parse_hlc, Db};
use crate::settings::{Defaults, Settings, Theme};
use crate::import::Song;
use rusqlite::{params, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const DAY_MS: u64 = 86_400_000;
/// How far back the page looks.
const DAYS: u64 = 30;
/// Saves of one item by one PC this close to each other are one change: autosave writes a version every few seconds.
const BURST_MS: u64 = 10 * 60_000;
/// More songs than this changed in one go (an import, a restored backup) make a single row.
const MANY: usize = 5;
const RUN_MS: u64 = 60_000;

/// The items the synced defaults are made of. They travel as one value, but each is listed and put back on its own.
const THEME_FOR: [&str; 3] = ["default_theme", "bible_theme", "pdf_theme"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recent {
    /// song | theme | default_theme | bible_theme | pdf_theme | book_theme | book_color | logo
    pub kind: String,
    pub id: String,
    pub label: String,
    /// new | edit | deleted
    pub action: String,
    /// When (ms) and on which PC.
    pub at: u64,
    pub machine: String,
    /// The item's latest version (`revert` refuses if it is no longer that) and the one before this change ("" = before any).
    pub hlc: String,
    pub to: String,
    /// Theme ids or colours, for the items that are just that.
    pub before: Option<String>,
    pub after: Option<String>,
    /// How many songs this row stands for; more than 1 can't be put back from here.
    pub count: usize,
}

/// `value: None` = not there (deleted, or not added yet). `hlc` "" = the state before the first version.
#[derive(Debug, Clone)]
struct Version {
    hlc: String,
    machine: String,
    value: Option<Value>,
}

impl Version {
    fn at(&self) -> u64 {
        parse_hlc(&self.hlc).map_or(0, |h| h.0)
    }
}

/// One item of the defaults: outer `None` = this version doesn't say (from before the logo list).
fn part(d: &Defaults, kind: &str, id: &str) -> Option<Option<Value>> {
    let text = |s: Option<&String>| s.filter(|s| !s.is_empty()).map(|s| json!(s));
    Some(match kind {
        "default_theme" => text(Some(&d.default_theme)),
        "bible_theme" => text(Some(&d.bible_theme)),
        "pdf_theme" => text(Some(&d.pdf_theme)),
        "book_theme" => text(d.book_themes.get(id)),
        "book_color" => text(d.book_colors.get(id)),
        _ => d.logos.as_ref()?.iter().find(|l| l.id == id).map(|l| json!(l)),
    })
}

/// The other way round: set one theme or one item of the defaults (`None` = take it away).
fn put(s: &mut Settings, kind: &str, id: &str, value: Option<Value>) -> serde_json::Result<()> {
    fn replace<T: serde::de::DeserializeOwned>(list: &mut Vec<T>, is: impl Fn(&T) -> bool, value: Option<Value>) -> serde_json::Result<()> {
        let at = list.iter().position(is);
        match (value.map(serde_json::from_value).transpose()?, at) {
            (Some(x), Some(i)) => list[i] = x,
            (Some(x), None) => list.push(x),
            (None, Some(i)) => _ = list.remove(i),
            (None, None) => {}
        }
        Ok(())
    }
    let text = value.as_ref().and_then(|v| v.as_str()).map(String::from);
    let entry = |map: &mut BTreeMap<String, String>| match text.clone() {
        Some(x) => map.insert(id.into(), x),
        None => map.remove(id),
    };
    match kind {
        "theme" => replace(&mut s.themes, |t| t.id == id, value)?,
        "logo" => replace(&mut s.logos, |l| l.id == id, value)?,
        "default_theme" => s.default_theme = text.unwrap_or_default(),
        "bible_theme" => s.bible_theme = text.unwrap_or_default(),
        "pdf_theme" => s.pdf_theme = text.unwrap_or_default(),
        "book_theme" => _ = entry(&mut s.book_themes),
        "book_color" => _ = entry(&mut s.book_colors),
        _ => {}
    }
    Ok(())
}

/// Newest first, without versions that changed nothing.
fn distinct(all: Vec<Version>) -> Vec<Version> {
    let mut out: Vec<Version> = vec![];
    for v in all {
        if out.last().is_some_and(|newer| newer.value == v.value) {
            out.pop();
        }
        out.push(v);
    }
    out
}

/// The row for one item (versions newest first), or `None` if there is nothing to go back to.
fn row(kind: &str, id: &str, tl: &[Version]) -> Option<Recent> {
    let latest = tl.first()?;
    // Back to how it already was (e.g. just put back): whatever happened in between is undone.
    // Not for deletions: a song deleted by mistake must show even though it once didn't exist either.
    let whole = matches!(kind, "song" | "theme" | "logo");
    let gone = whole && latest.value.is_none();
    let head = if gone { 0 } else { tl.iter().rposition(|v| v.value == latest.value)? };
    let mut j = head + 1;
    // A deletion goes back to the item as it was right then, with the edits made just before.
    while !gone && tl.get(j).is_some_and(|v| !v.hlc.is_empty() && v.machine == tl[head].machine && tl[j - 1].at() - v.at() <= BURST_MS) {
        j += 1;
    }
    let (now, before) = (&tl[head], tl.get(j)?);
    let data = now.value.as_ref().or(before.value.as_ref());
    let plain = |v: &Version| v.value.as_ref().and_then(|v| v.as_str()).map(String::from);
    Some(Recent {
        kind: kind.into(),
        id: id.into(),
        label: match kind {
            "song" | "theme" => label(kind, data),
            "logo" => label("theme", data), // its name
            _ => id.into(),
        },
        action: match (&now.value, &before.value) {
            _ if gone => "deleted",
            (_, None) if whole => "new",
            _ => "edit",
        }
        .into(),
        at: now.at(),
        machine: now.machine.clone(),
        hlc: latest.hlc.clone(),
        to: before.hlc.clone(),
        before: plain(before),
        after: plain(now),
        count: 1,
    })
}

/// Rows are newest first. Songs changed the same way by one PC in one go become one row.
fn group(rows: Vec<Recent>) -> Vec<Recent> {
    let mut runs: Vec<Vec<Recent>> = vec![];
    for r in rows {
        match runs.last_mut() {
            Some(run) if r.kind == "song" && run.last().is_some_and(|l| l.kind == "song" && l.machine == r.machine && l.action == r.action && l.at - r.at <= RUN_MS) => run.push(r),
            _ => runs.push(vec![r]),
        }
    }
    runs.into_iter()
        .flat_map(|mut run| {
            if run.len() > MANY {
                run[0].count = run.len();
                run.truncate(1);
            }
            run
        })
        .collect()
}

impl Db {
    /// Changes of the last 30 days, newest first.
    pub fn recent(&self, now: u64) -> Result<Vec<Recent>> {
        let since = now.saturating_sub(DAYS * DAY_MS);
        let mut rows = vec![];
        for kind in ["song", "theme"] {
            for (id, tl) in self.item_versions(kind, &format!("{since:013}"), None)? {
                rows.extend(row(kind, &id, &tl));
            }
        }
        let all = self.defaults_versions()?;
        let mut items: BTreeSet<(&str, String)> = THEME_FOR.iter().map(|k| (*k, String::new())).collect();
        for (_, _, d) in &all {
            items.extend(d.book_themes.keys().map(|b| ("book_theme", b.clone())));
            items.extend(d.book_colors.keys().map(|b| ("book_color", b.clone())));
            items.extend(d.logos.iter().flatten().map(|l| ("logo", l.id.clone())));
        }
        rows.extend(items.iter().filter_map(|(kind, id)| row(kind, id, &self.part_versions(&all, kind, id))));
        rows.retain(|r| r.at >= since);
        rows.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.hlc.cmp(&a.hlc)));
        Ok(group(rows))
    }

    /// Put one item back as it was at version `to` ("" = before its first one), as a new change. `hlc` = the latest
    /// version the caller saw. Answers the new latest version, or why it was refused.
    pub fn revert(&mut self, kind: &str, id: &str, hlc: &str, to: &str) -> Result<std::result::Result<String, &'static str>> {
        let tl = self.versions(kind, id)?;
        let Some(target) = tl.iter().find(|v| v.hlc == to).filter(|_| tl[0].hlc == hlc) else { return Ok(Err("modificato nel frattempo: guarda di nuovo la cronologia")) };
        match (kind, &target.value) {
            ("song", None) => _ = self.delete_song(id)?,
            ("song", Some(v)) => _ = self.save_song(&serde_json::from_value(v.clone()).map_err(json_err)?)?,
            _ => {
                let mut s = self.settings()?;
                put(&mut s, kind, id, target.value.clone()).map_err(json_err)?;
                // Validation drops what can't stand (a theme no longer here, no theme left at all): then don't save.
                let kept = |s: &Settings| match kind {
                    "theme" => s.themes.iter().find(|t| t.id == id).map(|t| json!(t)),
                    _ => part(&Defaults::of(s), kind, id).flatten(),
                };
                match s.validated() {
                    Ok(s) if kept(&s) == target.value => self.save_settings(&s)?,
                    _ => return Ok(Err("non si può riportare com’era: manca un tema che serve")),
                }
            }
        }
        Ok(Ok(self.versions(kind, id)?[0].hlc.clone()))
    }

    /// What an item was before and after a listed change (`to` and `hlc` as in the row); inner `None` = not there.
    pub fn change_sides(&self, kind: &str, id: &str, hlc: &str, to: &str) -> Result<Option<(Option<Value>, Option<Value>)>> {
        let tl = self.versions(kind, id)?;
        let at = |h: &str| tl.iter().find(|v| v.hlc == h).map(|v| v.value.clone());
        Ok(at(to).zip(at(hlc)))
    }

    fn versions(&self, kind: &str, id: &str) -> Result<Vec<Version>> {
        Ok(match kind {
            "song" | "theme" => self.item_versions(kind, "", Some(id))?.remove(id).unwrap_or_default(),
            _ => self.part_versions(&self.defaults_versions()?, kind, id),
        })
    }

    /// Versions of each song or theme changed after `since` (or just of `only`), newest first.
    fn item_versions(&self, kind: &str, since: &str, only: Option<&str>) -> Result<BTreeMap<String, Vec<Version>>> {
        let mut st = self.conn.prepare(
            "SELECT song_id, hlc, machine, song FROM changes WHERE kind = ?1 AND (?3 IS NULL OR song_id = ?3)
             AND song_id IN (SELECT song_id FROM changes WHERE kind = ?1 AND hlc >= ?2) ORDER BY hlc DESC",
        )?;
        let mut rows = st.query(params![kind, since, only])?;
        let mut out: BTreeMap<String, Vec<Version>> = BTreeMap::new();
        while let Some(r) = rows.next()? {
            // Through the type, so fields added by a later version of the app don't count as a change.
            let read = |j: String| if kind == "song" { serde_json::from_str::<Song>(&j).map(|s| json!(s)) } else { serde_json::from_str::<Theme>(&j).map(|t| json!(t)) };
            let value = r.get::<_, Option<String>>(3)?.map(read).transpose().map_err(json_err)?;
            out.entry(r.get(0)?).or_default().push(Version { hlc: r.get(1)?, machine: r.get(2)?, value });
        }
        for (id, tl) in &mut out {
            let stock = if kind == "theme" { Settings::default().themes.into_iter().find(|t| t.id == *id).map(|t| json!(t)) } else { None };
            self.add_base(tl, stock.is_none(), stock);
            *tl = distinct(std::mem::take(tl));
        }
        Ok(out)
    }

    fn defaults_versions(&self) -> Result<Vec<(String, String, Defaults)>> {
        let mut st = self.conn.prepare("SELECT hlc, machine, song FROM changes WHERE kind = 'defaults' AND song IS NOT NULL ORDER BY hlc DESC")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, serde_json::from_str(&r.get::<_, String>(2)?).map_err(json_err)?)))?;
        rows.collect()
    }

    fn part_versions(&self, all: &[(String, String, Defaults)], kind: &str, id: &str) -> Vec<Version> {
        let mut tl: Vec<Version> = all.iter().filter_map(|(hlc, machine, d)| part(d, kind, id).map(|value| Version { hlc: hlc.clone(), machine: machine.clone(), value })).collect();
        if tl.len() == all.len() {
            self.add_base(&mut tl, false, part(&Defaults::of(&Settings::default()), kind, id).flatten());
        }
        distinct(tl)
    }

    /// The state before the first version: known when this PC wrote that version, or (`sure`) when an item can only have
    /// been missing. Otherwise another PC had it already, and nobody here knows how it was.
    fn add_base(&self, tl: &mut Vec<Version>, sure: bool, value: Option<Value>) {
        if tl.last().is_some_and(|first| sure || first.machine == self.machine) {
            tl.push(Version { hlc: String::new(), machine: String::new(), value });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Entry, settings::Logo, util::now_ms};

    fn song(id: &str, text: &str) -> Song {
        serde_json::from_value(json!({ "id": id, "book": "R", "number": 1, "title": format!("Canto {id}"), "sections": [{ "label": "S1", "text": text }] })).unwrap()
    }
    /// A change by PC "zz", `ago` ms before `now`.
    fn far(now: u64, ago: u64, kind: &str, id: &str, data: Option<Value>) -> Entry {
        Entry { hlc: format!("{:013}.00000.zz", now - ago), machine: "zz".into(), kind: kind.into(), id: id.into(), data }
    }
    fn merge(db: &mut Db, e: Vec<Entry>) {
        let name = format!("f{}", e[0].hlc);
        db.merge(&[(name, e)]).unwrap();
    }
    fn find(db: &Db, kind: &str, id: &str) -> Option<Recent> {
        db.recent(now_ms()).unwrap().into_iter().find(|r| r.kind == kind && r.id == id)
    }
    const MIN: u64 = 60_000;

    #[test]
    fn a_burst_of_saves_is_one_row_going_back_to_before_it() {
        let (mut db, now) = (Db::memory().unwrap(), now_ms());
        merge(&mut db, vec![
            far(now, 5 * DAY_MS, "song", "a", Some(json!(song("a", "prima")))),
            far(now, 3 * MIN, "song", "a", Some(json!(song("a", "bozza")))),
            far(now, 2 * MIN, "song", "a", Some(json!(song("a", "finita")))),
        ]);
        let rows = db.recent(now).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].action.as_str(), rows[0].label.as_str(), rows[0].at), ("edit", "1. Canto a (R)", now - 2 * MIN));
        assert_eq!(rows[0].to, format!("{:013}.00000.zz", now - 5 * DAY_MS));
    }

    #[test]
    fn new_deleted_and_old_items() {
        let (mut db, now) = (Db::memory().unwrap(), now_ms());
        merge(&mut db, vec![
            far(now, 40 * DAY_MS, "song", "old", Some(json!(song("old", "x")))),
            far(now, 40 * DAY_MS - 1, "song", "gone", Some(json!(song("gone", "x")))),
            far(now, 2 * DAY_MS, "song", "gone", None),
            far(now, DAY_MS, "song", "new", Some(json!(song("new", "x")))),
        ]);
        let rows: Vec<_> = db.recent(now).unwrap().into_iter().map(|r| (r.id, r.action, r.label)).collect();
        assert_eq!(rows, [("new".into(), "new".into(), "1. Canto new (R)".into()), ("gone".into(), "deleted".into(), String::from("1. Canto gone (R)"))]);
    }

    #[test]
    fn a_deletion_goes_back_to_the_last_edit() {
        let mut db = Db::memory().unwrap();
        db.save_song(&song("a", "uno")).unwrap();
        db.save_song(&song("a", "due")).unwrap();
        let last = db.history("a").unwrap()[0].hlc.clone();
        db.delete_song("a").unwrap();
        let r = find(&db, "song", "a").unwrap();
        assert_eq!((r.action.as_str(), r.to), ("deleted", last));
    }

    #[test]
    fn many_songs_at_once_are_one_row() {
        let mut db = Db::memory().unwrap();
        let songs: Vec<Song> = (0..20).map(|i| song(&format!("s{i}"), "x")).collect();
        db.import_songs(&songs).unwrap();
        let rows = db.recent(now_ms()).unwrap();
        assert_eq!((rows.len(), rows[0].count, rows[0].action.as_str()), (1, 20, "new"));
    }

    #[test]
    fn defaults_are_listed_item_by_item() {
        let mut db = Db::memory().unwrap();
        let mut s = db.settings().unwrap();
        s.book_colors.insert("R".into(), "#111111".into());
        s.logos = vec![Logo { id: "l".into(), name: "Stemma".into(), image: "a".repeat(64), ..Default::default() }];
        db.save_settings(&s).unwrap();
        let rows: Vec<_> = db.recent(now_ms()).unwrap().into_iter().map(|r| (r.kind, r.label, r.action, r.before, r.after)).collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows.contains(&("book_color".into(), "R".into(), "edit".into(), None, Some("#111111".into()))));
        assert!(rows.contains(&("logo".into(), "Stemma".into(), "new".into(), None, None)));
    }

    #[test]
    fn what_a_new_pc_first_receives_is_not_a_change() {
        let (mut db, now) = (Db::memory().unwrap(), now_ms());
        let mut d = Defaults::of(&Settings::default());
        d.book_colors.insert("R".into(), "#111111".into());
        merge(&mut db, vec![far(now, 2 * DAY_MS, "defaults", "defaults", Some(json!(d))), far(now, DAY_MS, "theme", "default", Some(json!(Theme { size: 120, ..Theme::default() })))]);
        assert_eq!(db.recent(now).unwrap(), []);
        d.book_colors.insert("R".into(), "#222222".into());
        merge(&mut db, vec![far(now, MIN, "defaults", "defaults", Some(json!(d)))]);
        let r = find(&db, "book_color", "R").unwrap();
        assert_eq!((r.before.as_deref(), r.after.as_deref()), (Some("#111111"), Some("#222222")));
    }

    fn revert(db: &mut Db, r: &Recent) -> std::result::Result<String, &'static str> {
        db.revert(&r.kind, &r.id, &r.hlc, &r.to).unwrap()
    }

    #[test]
    fn going_back_and_forth() {
        let (mut db, now) = (Db::memory().unwrap(), now_ms());
        db.save_song(&song("a", "mia")).unwrap();
        // Another PC saves twice before it syncs; in the log it comes after this PC's edit.
        let e = |ms: u64, text: &str| Entry { hlc: format!("{:013}.00000.zz", now + ms), machine: "zz".into(), kind: "song".into(), id: "a".into(), data: Some(json!(song("a", text))) };
        merge(&mut db, vec![e(1000, "loro 1"), e(2000, "loro 2")]);
        let text = |db: &Db| db.song("a").unwrap().map(|s| s.sections[0].text.clone());

        let r = find(&db, "song", "a").unwrap();
        let undone = revert(&mut db, &r).unwrap();
        assert_eq!(text(&db).as_deref(), Some("mia")); // not "loro 1"
        assert!(revert(&mut db, &r).is_err()); // changed since: the list was stale
        // «Annulla» on the undo.
        db.revert("song", "a", &undone, &r.hlc).unwrap().unwrap();
        assert_eq!(text(&db).as_deref(), Some("loro 2"));
    }

    #[test]
    fn the_two_versions_of_a_change() {
        let mut db = Db::memory().unwrap();
        db.save_song(&song("a", "x")).unwrap();
        let r = find(&db, "song", "a").unwrap();
        let (before, after) = db.change_sides("song", "a", &r.hlc, &r.to).unwrap().unwrap();
        assert_eq!((before, after.unwrap()["sections"][0]["text"].as_str()), (None, Some("x")));
        assert!(db.change_sides("song", "a", "nope", "").unwrap().is_none());
    }

    #[test]
    fn going_back_on_a_new_or_deleted_song() {
        let mut db = Db::memory().unwrap();
        db.save_song(&song("a", "x")).unwrap();
        let r = find(&db, "song", "a").unwrap();
        revert(&mut db, &r).unwrap();
        assert!(db.song("a").unwrap().is_none());
        let r = find(&db, "song", "a").unwrap();
        assert_eq!(r.action, "deleted");
        revert(&mut db, &r).unwrap();
        assert!(db.song("a").unwrap().is_some());
    }

    #[test]
    fn going_back_on_one_default_leaves_the_others() {
        let mut db = Db::memory().unwrap();
        let mut s = db.settings().unwrap();
        s.themes.push(Theme { id: "t2".into(), name: "Due".into(), ..Theme::default() });
        s.logos = vec![Logo { id: "l".into(), name: "Stemma".into(), image: "a".repeat(64), ..Default::default() }];
        db.save_settings(&s).unwrap();
        s.book_colors.insert("R".into(), "#111111".into());
        s.bible_theme = "t2".into();
        s.logos.clear();
        db.save_settings(&s).unwrap();

        let r = find(&db, "logo", "l").unwrap();
        revert(&mut db, &r).unwrap();
        let now = db.settings().unwrap();
        assert_eq!((now.logos.len(), now.bible_theme.as_str(), now.book_colors["R"].as_str()), (1, "t2", "#111111"));
        let r = find(&db, "book_color", "R").unwrap();
        revert(&mut db, &r).unwrap();
        assert!(db.settings().unwrap().book_colors.is_empty());

        // The theme it goes back to is gone: refused, nothing changes.
        let mut s = db.settings().unwrap();
        s.bible_theme = String::new();
        db.save_settings(&s).unwrap();
        let all = db.defaults_versions().unwrap();
        let tl = db.part_versions(&all, "bible_theme", "");
        s.themes.retain(|t| t.id != "t2");
        db.save_settings(&s).unwrap();
        let logged = db.defaults_versions().unwrap().len();
        assert!(db.revert("bible_theme", "", &tl[0].hlc, &tl[1].hlc).unwrap().is_err());
        assert_eq!(db.defaults_versions().unwrap().len(), logged);
    }

    #[test]
    fn going_back_on_a_theme() {
        let mut db = Db::memory().unwrap();
        let mut s = db.settings().unwrap();
        s.themes[0].size = 120;
        db.save_settings(&s).unwrap();
        s.themes.push(Theme { id: "t2".into(), name: "Due".into(), ..Theme::default() });
        db.save_settings(&s).unwrap();
        let r = find(&db, "theme", "default").unwrap();
        revert(&mut db, &r).unwrap(); // back to the stock theme
        let r = find(&db, "theme", "t2").unwrap();
        revert(&mut db, &r).unwrap(); // a new theme goes away
        assert_eq!(db.settings().unwrap().themes, Settings::default().themes);
    }
}
