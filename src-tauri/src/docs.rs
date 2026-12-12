//! Documents (PDF, MP4/WebM video): used where they are on this PC, never copied and never synced.
//!
//! - `docs/index.json`: what the list shows: each file's path, with what the operator window measured when it was
//!   added (page count, white-margin boxes, duration) and the layout chosen for each document.
//! - `docs/<id>/<page>.jpg`: page thumbnails (1-based; a video has one: its poster frame).
//! - `docs/<id>.<ext>`: copies made by versions up to 0.6.0 (their entries have no path).
//!
//! The id is the SHA-256 of path, size and modification time, so a changed file is measured again.
//! A path only ever enters from this PC's file dialog or a drop on the operator window, never from a request.
//!
//! The core never parses PDF or video itself: the operator window reads page count, margins and duration, so there
//! is no Rust PDF or video library to ship. The core only checks the first bytes of a file.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use crate::live::Kind;
use crate::util::{is_hash, now_ms, sha256, write_atomic};

/// How a page is laid out on the screen. Stretching is left out on purpose: it distorts text.
pub const FITS: [&str; 3] = ["fit", "fill", "width"];
pub const MAX_ZOOM: f32 = 5.0;
pub const MAX_PAGES: usize = 10_000;
const EXTS: [&str; 3] = ["pdf", "mp4", "webm"];

/// The file's extension from its first bytes (never from its name); `None` = not a type we show.
fn sniff(head: &[u8]) -> Option<&'static str> {
    match head {
        [b'%', b'P', b'D', b'F', b'-', ..] => Some("pdf"),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some("mp4"),
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some("webm"),
        _ => None,
    }
}

fn pdf_kind() -> Kind {
    Kind::Pdf
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Doc {
    /// The id (see the module doc).
    pub hash: String,
    /// Where the file is; "" = a copy in `docs/` (up to 0.6.0). Kept off the network (see `list`).
    #[serde(default)]
    pub path: String,
    /// The file is no longer there. Worked out for each list, not remembered.
    #[serde(default)]
    pub missing: bool,
    /// File name without its extension.
    pub name: String,
    /// `Pdf` or `Video`.
    #[serde(default = "pdf_kind")]
    pub kind: Kind,
    /// Video only: length in seconds.
    #[serde(default)]
    pub duration: f64,
    pub pages: usize,
    /// Per page: the box with ink in it, `[x0, y0, x1, y1]` as fractions of the page (top-left origin).
    /// Used when "trim margins" is on; `[0, 0, 1, 1]` = nothing to trim.
    pub crops: Vec<[f32; 4]>,
    /// "fit" | "fill" | "width", remembered per document.
    pub fit: String,
    pub trim: bool,
    /// Unix ms: the list shows the most recently used first.
    pub used: u64,
}

/// What the operator window sends after measuring a new file.
#[derive(Deserialize)]
pub struct NewDoc {
    pub hash: String,
    pub name: String,
    #[serde(default)]
    pub pages: usize,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub crops: Vec<[f32; 4]>,
}

pub struct Docs {
    dir: PathBuf,
    list: Vec<Doc>,
    /// Picked but not measured yet: id → path.
    pending: HashMap<String, PathBuf>,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

impl Docs {
    /// Open (or create) the store in `dir`. An unreadable index starts empty; the files stay where they are.
    pub fn open(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        // Entry by entry: one this version can't read (a kind from a newer version) mustn't take the whole list with it.
        let entries: Vec<serde_json::Value> = fs::read(dir.join("index.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let list = entries.into_iter().filter_map(|e| serde_json::from_value(e).ok()).collect();
        Ok(Docs { dir, list, pending: HashMap::new() })
    }

    fn save(&self) -> io::Result<()> {
        write_atomic(&self.dir, "index.json", &serde_json::to_vec(&self.list)?)
    }

    /// Most recently used first.
    pub fn list(&self) -> Vec<Doc> {
        let mut l = self.list.clone();
        for d in &mut l {
            d.missing = self.file(&d.hash).is_none();
            d.path.clear(); // the list goes to the whole LAN: no folder names
        }
        l.sort_by_key(|d| std::cmp::Reverse(d.used));
        l
    }

    pub fn get(&self, hash: &str) -> Option<&Doc> {
        self.list.iter().find(|d| d.hash == hash)
    }

    /// The document's file, if it is still there.
    pub fn file(&self, hash: &str) -> Option<PathBuf> {
        if !is_hash(hash) {
            return None;
        }
        let linked = self.pending.get(hash).cloned().or_else(|| self.get(hash).filter(|d| !d.path.is_empty()).map(|d| PathBuf::from(&d.path)));
        match linked {
            Some(p) => Some(p).filter(|p| p.is_file()),
            None => EXTS.iter().map(|e| self.dir.join(format!("{hash}.{e}"))).find(|p| p.is_file()),
        }
    }

    pub fn thumb(&self, hash: &str, page: usize) -> Option<PathBuf> {
        is_hash(hash).then(|| self.dir.join(hash).join(format!("{page}.jpg"))).filter(|p| p.exists())
    }

    /// Take note of a file on this PC. Answers its id, and the document if it is already in the list (then there is
    /// nothing more to do); otherwise the operator window measures it and calls `add`.
    pub fn link(&mut self, path: &Path) -> io::Result<(String, Option<Doc>)> {
        kind_of(path)?;
        let meta = fs::metadata(path)?;
        let changed = meta.modified()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let hash = sha256(format!("{}\0{}\0{changed}", path.display(), meta.len()).as_bytes());
        let known = self.touch(&hash)?;
        if known.is_none() {
            self.pending.insert(hash.clone(), path.to_path_buf());
        }
        Ok((hash, known))
    }

    /// Add a linked file with what was measured. Adding the same file again keeps its layout and takes the new name.
    pub fn add(&mut self, n: NewDoc) -> io::Result<Doc> {
        let Some(path) = self.file(&n.hash) else { return Err(bad("file del documento mancante")) };
        // The kind comes from the file, not from the client.
        let video = kind_of(&path)? != "pdf";
        let (pages, duration) = if video { (1, n.duration) } else { (n.pages, 0.0) };
        if video && !(duration.is_finite() && duration > 0.0) {
            return Err(bad("formato video non supportato"));
        }
        if pages == 0 {
            return Err(bad("il PDF non ha pagine"));
        }
        // The count comes from the client (any device on the LAN) and sizes the slides and crops: keep it sane.
        if pages > MAX_PAGES {
            return Err(bad("il PDF ha troppe pagine"));
        }
        let full = [0.0, 0.0, 1.0, 1.0];
        let crops = (0..pages).map(|i| n.crops.get(i).copied().filter(sane_crop).unwrap_or(full)).collect();
        let name = n.name.trim();
        let name = match name.rsplit_once('.') {
            Some((stem, ext)) if EXTS.iter().chain(&["m4v"]).any(|e| ext.eq_ignore_ascii_case(e)) => stem.trim(),
            _ => name,
        };
        let name = if name.is_empty() { "Documento" } else { name }.to_string();
        let kind = if video { Kind::Video } else { Kind::Pdf };
        let linked = self.pending.get(&n.hash).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        // An older version of the same file (edited since) gives way to this one.
        let stale: Vec<String> = self.list.iter().filter(|d| !linked.is_empty() && d.path == linked && d.hash != n.hash).map(|d| d.hash.clone()).collect();
        for h in stale {
            self.delete(&h)?;
        }
        let doc = match self.list.iter_mut().find(|d| d.hash == n.hash) {
            Some(d) => {
                d.name = name;
                d.pages = pages;
                d.duration = duration;
                d.crops = crops;
                d.used = now_ms();
                d.clone()
            }
            None => {
                let d = Doc { hash: n.hash.clone(), path: linked, missing: false, name, kind, duration, pages, crops, fit: "fit".into(), trim: false, used: now_ms() };
                self.list.push(d.clone());
                d
            }
        };
        self.save()?;
        self.pending.remove(&n.hash);
        Ok(doc)
    }

    pub fn put_thumb(&self, hash: &str, page: usize, jpeg: &[u8]) -> io::Result<()> {
        if !jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Err(bad("miniatura non valida"));
        }
        let pages = self.get(hash).map(|d| d.pages).unwrap_or(0);
        if page == 0 || page > pages {
            return Err(bad("pagina inesistente"));
        }
        let dir = self.dir.join(hash);
        fs::create_dir_all(&dir)?;
        write_atomic(&dir, &format!("{page}.jpg"), jpeg)
    }

    /// Mark as just used (shown on air or dropped again). Answers the document.
    pub fn touch(&mut self, hash: &str) -> io::Result<Option<Doc>> {
        let Some(d) = self.list.iter_mut().find(|d| d.hash == hash) else { return Ok(None) };
        d.used = now_ms();
        let d = d.clone();
        self.save()?;
        Ok(Some(d))
    }

    /// Remember the layout chosen for a document (the next time it goes on air it opens the same way).
    pub fn set_layout(&mut self, hash: &str, fit: &str, trim: bool) -> io::Result<()> {
        let Some(d) = self.list.iter_mut().find(|d| d.hash == hash) else { return Ok(()) };
        if d.fit == fit && d.trim == trim {
            return Ok(());
        }
        d.fit = fit.into();
        d.trim = trim;
        self.save()
    }

    /// Close the document: off the list, with its thumbnails. The user's file is never touched (only a copy an old
    /// version made inside `docs/`). Answers false if it wasn't in the list.
    pub fn delete(&mut self, hash: &str) -> io::Result<bool> {
        self.pending.remove(hash);
        let before = self.list.len();
        self.list.retain(|d| d.hash != hash);
        let listed = self.list.len() != before;
        if listed {
            self.save()?;
        }
        if is_hash(hash) {
            for e in EXTS {
                let _ = fs::remove_file(self.dir.join(format!("{hash}.{e}")));
            }
            let _ = fs::remove_dir_all(self.dir.join(hash));
        }
        Ok(listed)
    }
}

/// What the file is, from its first bytes.
fn kind_of(path: &Path) -> io::Result<&'static str> {
    let mut head = Vec::new();
    fs::File::open(path)?.take(16).read_to_end(&mut head)?;
    sniff(&head).ok_or_else(|| bad("formato non supportato: usa PDF, MP4 o WebM"))
}

/// A margin box must be inside the page and not degenerate; anything else means "no trim" for that page.
fn sane_crop(c: &[f32; 4]) -> bool {
    c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)) && c[2] - c[0] > 0.02 && c[3] - c[1] > 0.02
}

fn next_seq() -> u32 {
    static N: AtomicU32 = AtomicU32::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}

/// The video on air: where it is, so the projector plays it and every other screen can follow.
#[derive(Clone, Serialize, Debug)]
pub struct VideoView {
    pub hash: String,
    pub playing: bool,
    /// Seconds. Brought up to date (`advance`) before every send, so a client only counts from when it received it:
    /// phone clocks don't have to agree with the PC's.
    pub pos: f64,
    pub duration: f64,
    /// New on every start, play, pause and seek, never repeated (also when the same video restarts): the players jump to `pos` only then, never on unrelated updates.
    pub seq: u32,
    #[serde(skip)]
    since: Instant,
}

impl VideoView {
    /// Playing from the start.
    pub fn new(d: &Doc) -> Self {
        VideoView { hash: d.hash.clone(), playing: true, pos: 0.0, duration: d.duration, seq: next_seq(), since: Instant::now() }
    }

    pub fn advance(&mut self) {
        let now = Instant::now();
        if self.playing {
            self.pos = (self.pos + (now - self.since).as_secs_f64()).min(self.duration);
        }
        self.since = now;
    }

    /// Play, pause and/or seek. Play at the end starts again.
    pub fn change(&mut self, play: Option<bool>, pos: Option<f64>) {
        self.advance();
        if let Some(p) = pos.filter(|p| p.is_finite()) {
            self.pos = p.clamp(0.0, self.duration);
        }
        if let Some(play) = play {
            if play && pos.is_none() && self.pos > self.duration - 0.5 {
                self.pos = 0.0;
            }
            self.playing = play;
        }
        self.seq = next_seq();
    }
}

/// The live view of a PDF on air. Zoom and pan live here, in the one live state, so the projector, the operator's
/// preview and the phones frame the page the same way at their own resolution.
#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct PdfView {
    pub hash: String,
    pub fit: String,
    /// 1 = the fit mode as is, up to `MAX_ZOOM`.
    pub zoom: f32,
    /// Centre of the view, as fractions of the (trimmed) page. Each screen clamps it so the page edge never
    /// comes into view while the page is bigger than the screen.
    pub cx: f32,
    pub cy: f32,
    pub trim: bool,
    pub crops: Vec<[f32; 4]>,
}

impl PdfView {
    pub fn new(d: &Doc) -> Self {
        let mut v = PdfView { hash: d.hash.clone(), fit: d.fit.clone(), zoom: 1.0, cx: 0.5, cy: 0.5, trim: d.trim, crops: d.crops.clone() };
        v.reset();
        v
    }

    /// Back to the whole fit: zoom 1, centred, or the top of the page when fitting the width (a portrait page
    /// is read from the top).
    pub fn reset(&mut self) {
        self.zoom = 1.0;
        self.cx = 0.5;
        self.cy = if self.fit == "width" { 0.0 } else { 0.5 };
    }

    /// Apply a change from a client. Values out of range are clamped; an unknown fit is ignored.
    /// Answers true if the fit or trim changed (to remember per document).
    pub fn change(&mut self, fit: Option<String>, zoom: Option<f32>, cx: Option<f32>, cy: Option<f32>, trim: Option<bool>) -> bool {
        let mut layout = false;
        if let Some(f) = fit.filter(|f| FITS.contains(&f.as_str()) && *f != self.fit) {
            self.fit = f;
            self.reset();
            layout = true;
        }
        if let Some(t) = trim.filter(|t| *t != self.trim) {
            self.trim = t;
            layout = true;
        }
        if let Some(z) = zoom.filter(|z| z.is_finite()) {
            self.zoom = z.clamp(1.0, MAX_ZOOM);
        }
        if let Some(x) = cx.filter(|x| x.is_finite()) {
            self.cx = x.clamp(0.0, 1.0);
        }
        if let Some(y) = cy.filter(|y| y.is_finite()) {
            self.cy = y.clamp(0.0, 1.0);
        }
        layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cd-docs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    const PDF: &[u8] = b"%PDF-1.4\n% synthetic test file, not a real document\n";

    /// A synthetic file of the user's, outside the store, linked as picking it would.
    fn put(docs: &mut Docs, bytes: &[u8]) -> io::Result<(String, Option<Doc>)> {
        let path = docs.dir.with_extension(format!("user-{}", sha256(bytes)));
        if !path.exists() {
            fs::write(&path, bytes)?;
        }
        docs.link(&path)
    }

    #[test]
    fn videos_are_sniffed_and_play() {
        let dir = tmp("video");
        let mut docs = Docs::open(dir.clone()).unwrap();
        let (hash, _) = put(&mut docs, b"\0\0\0\x18ftypisom synthetic, not a real video").unwrap();
        let n = |duration| NewDoc { hash: hash.clone(), name: "Clip.MP4".into(), pages: 0, duration, crops: vec![] };
        assert!(docs.add(n(0.0)).is_err());
        assert!(docs.add(n(f64::INFINITY)).is_err());
        let d = docs.add(n(60.0)).unwrap();
        assert_eq!((d.kind, d.name.as_str(), d.pages), (Kind::Video, "Clip", 1));

        let mut v = VideoView::new(&d);
        let first = v.seq;
        assert_ne!(VideoView::new(&d).seq, first); // the same video put on air again still makes the players jump
        v.change(Some(false), Some(500.0));
        assert_eq!((v.playing, v.pos), (false, 60.0));
        assert!(v.seq > first);
        v.change(Some(true), None); // play at the end starts again
        assert!(v.playing && v.pos == 0.0);
        v.change(None, Some(f64::NAN));
        assert!(v.pos < 1.0);
        assert!(docs.delete(&hash).unwrap() && docs.file(&hash).is_none());

        let (hash, _) = put(&mut docs, &[0x1A, 0x45, 0xDF, 0xA3, 0]).unwrap();
        assert!(docs.file(&hash).is_some());
        // An index written before videos has no kind: those are PDFs.
        let old: Doc = serde_json::from_str(r#"{"hash":"h","name":"n","pages":1,"crops":[],"fit":"fit","trim":false,"used":0}"#).unwrap();
        assert_eq!(old.kind, Kind::Pdf);

        // A document of a kind this version doesn't know is skipped; the others stay listed.
        let index = docs.dir.clone();
        let doc = |hash: &str, kind: &str| format!(r#"{{"hash":"{hash}","name":"n","pages":1,"crops":[],"fit":"fit","trim":false,"used":0,"kind":"{kind}"}}"#);
        fs::write(index.join("index.json"), format!("[{},{}]", doc("a", "audio"), doc("b", "video"))).unwrap();
        let reopened = Docs::open(index).unwrap();
        assert_eq!(reopened.list.iter().map(|d| (d.hash.as_str(), d.kind)).collect::<Vec<_>>(), [("b", Kind::Video)]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn store_list_and_delete() {
        let dir = tmp("store");
        let mut docs = Docs::open(dir.clone()).unwrap();
        assert!(put(&mut docs, b"not a pdf").is_err());
        let (hash, known) = put(&mut docs, PDF).unwrap();
        assert_eq!(known, None);
        assert!(docs.file(&hash).is_some());
        let d = docs.add(NewDoc { hash: hash.clone(), name: "Notices.pdf".into(), pages: 2, duration: 0.0, crops: vec![[0.1, 0.1, 0.9, 0.9], [5.0, 0.0, 1.0, 1.0]] }).unwrap();
        assert!(docs.add(NewDoc { hash: hash.clone(), name: "x".into(), pages: MAX_PAGES + 1, duration: 0.0, crops: vec![] }).is_err());
        assert_eq!(d.name, "Notices");
        assert_eq!(d.crops, vec![[0.1, 0.1, 0.9, 0.9], [0.0, 0.0, 1.0, 1.0]]); // the broken box falls back to the page
        assert_eq!(d.fit, "fit");

        // Dropping the same file again finds it; its layout is kept.
        docs.set_layout(&hash, "width", true).unwrap();
        let (_, known) = put(&mut docs, PDF).unwrap();
        assert_eq!(known.map(|d| (d.fit, d.trim)), Some(("width".into(), true)));

        // The index survives a restart.
        let mut docs = Docs::open(dir.clone()).unwrap();
        assert_eq!(docs.list().len(), 1);
        docs.put_thumb(&hash, 1, &[0xFF, 0xD8, 0xFF, 0]).unwrap();
        assert!(docs.put_thumb(&hash, 3, &[0xFF, 0xD8, 0xFF, 0]).is_err());
        assert!(docs.thumb(&hash, 1).is_some());

        // Closing never touches the user's file; the path stays off the network.
        let file = docs.file(&hash).unwrap();
        assert_eq!(docs.list()[0].path, "");
        assert!(docs.delete(&hash).unwrap());
        assert!(!docs.delete(&hash).unwrap());
        assert!(file.is_file() && docs.file(&hash).is_none() && docs.thumb(&hash, 1).is_none());
        assert!(docs.list().is_empty());

        // A file moved or deleted shows as missing.
        let (hash, _) = put(&mut docs, PDF).unwrap();
        docs.add(NewDoc { hash: hash.clone(), name: "x".into(), pages: 1, duration: 0.0, crops: vec![] }).unwrap();
        fs::remove_file(file).unwrap();
        assert!(docs.list()[0].missing && docs.file(&hash).is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_paths_that_are_not_hashes() {
        let docs = Docs::open(tmp("paths")).unwrap();
        assert!(docs.file("../library").is_none());
        assert!(docs.thumb("../../etc", 1).is_none());
    }

    #[test]
    fn view_changes() {
        let d = Doc { hash: "h".into(), path: String::new(), missing: false, name: "n".into(), kind: pdf_kind(), duration: 0.0, pages: 3, crops: vec![], fit: "width".into(), trim: false, used: 0 };
        let mut v = PdfView::new(&d);
        assert_eq!((v.zoom, v.cx, v.cy), (1.0, 0.5, 0.0)); // fit width starts at the top
        assert!(!v.change(None, Some(9.0), Some(-1.0), Some(0.7), None));
        assert_eq!((v.zoom, v.cx, v.cy), (MAX_ZOOM, 0.0, 0.7));
        assert!(!v.change(Some("stretch".into()), None, None, None, None)); // not a mode
        assert!(v.change(Some("fill".into()), None, None, None, None));
        assert_eq!((v.fit.as_str(), v.zoom, v.cy), ("fill", 1.0, 0.5)); // a new mode starts from the whole fit
        assert!(v.change(None, None, None, None, Some(true)));
        assert!(!v.change(None, Some(f32::NAN), None, None, Some(true)));
        assert_eq!(v.zoom, 1.0);
    }
}
