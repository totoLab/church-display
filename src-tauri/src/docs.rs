//! PDF documents: kept on this PC only, never synced (`docs/` sits next to `assets/`, which sync copies both ways).
//!
//! - `docs/<sha256>.pdf`: the file as dropped, named by content, so dropping it again finds the same document.
//! - `docs/<sha256>/<page>.jpg`: page thumbnails (1-based), rendered by the operator window's pdf.js at import.
//! - `docs/index.json`: what the list shows, with what pdf.js measured at import (page count, white-margin boxes)
//!   and the layout chosen for each document.
//!
//! The core never parses PDF itself: pdf.js in the operator window reads the page count and margins, so there is no
//! Rust PDF library to ship.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// How a page is laid out on the screen. Stretching is left out on purpose: it distorts text.
pub const FITS: [&str; 3] = ["fit", "fill", "width"];
pub const MAX_ZOOM: f32 = 5.0;
pub const MAX_PAGES: usize = 10_000;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Doc {
    /// SHA-256 of the file (also its id).
    pub hash: String,
    /// File name without `.pdf`.
    pub name: String,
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
    pub pages: usize,
    #[serde(default)]
    pub crops: Vec<[f32; 4]>,
}

pub struct Docs {
    dir: PathBuf,
    list: Vec<Doc>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A file's SHA-256 as 64 lowercase hex digits.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn valid_hash(h: &str) -> bool {
    h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Write via a temp name and rename, so a crash never leaves half a file under the real name.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("part");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

impl Docs {
    /// Open (or create) the store in `dir`. An unreadable index starts empty; the files stay where they are.
    pub fn open(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        let list = fs::read(dir.join("index.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Ok(Docs { dir, list })
    }

    fn save(&self) -> io::Result<()> {
        write_atomic(&self.dir.join("index.json"), &serde_json::to_vec(&self.list)?)
    }

    /// Most recently used first.
    pub fn list(&self) -> Vec<Doc> {
        let mut l = self.list.clone();
        l.sort_by(|a, b| b.used.cmp(&a.used));
        l
    }

    pub fn get(&self, hash: &str) -> Option<&Doc> {
        self.list.iter().find(|d| d.hash == hash)
    }

    pub fn file(&self, hash: &str) -> Option<PathBuf> {
        valid_hash(hash).then(|| self.dir.join(format!("{hash}.pdf"))).filter(|p| p.exists())
    }

    pub fn thumb(&self, hash: &str, page: usize) -> Option<PathBuf> {
        valid_hash(hash).then(|| self.dir.join(hash).join(format!("{page}.jpg"))).filter(|p| p.exists())
    }

    /// Store the file. Answers its hash and the document if it is already in the list (then nothing more to do).
    pub fn put_file(&mut self, bytes: &[u8]) -> io::Result<(String, Option<Doc>)> {
        if !bytes.starts_with(b"%PDF-") {
            return Err(bad("non è un file PDF"));
        }
        let hash = sha256(bytes);
        let path = self.dir.join(format!("{hash}.pdf"));
        if !path.exists() {
            write_atomic(&path, bytes)?;
        }
        let known = self.touch(&hash)?;
        Ok((hash, known))
    }

    /// Add a document whose file is stored. Dropping the same file again keeps its layout and takes the new name.
    pub fn add(&mut self, n: NewDoc) -> io::Result<Doc> {
        if self.file(&n.hash).is_none() {
            return Err(bad("file del documento mancante"));
        }
        if n.pages == 0 {
            return Err(bad("il PDF non ha pagine"));
        }
        // The count comes from the client (any device on the LAN) and sizes the slides and crops: keep it sane.
        if n.pages > MAX_PAGES {
            return Err(bad("il PDF ha troppe pagine"));
        }
        let full = [0.0, 0.0, 1.0, 1.0];
        let crops = (0..n.pages).map(|i| n.crops.get(i).copied().filter(sane_crop).unwrap_or(full)).collect();
        let name = n.name.trim().trim_end_matches(".pdf").trim_end_matches(".PDF").trim();
        let name = if name.is_empty() { "Documento" } else { name }.to_string();
        let doc = match self.list.iter_mut().find(|d| d.hash == n.hash) {
            Some(d) => {
                d.name = name;
                d.pages = n.pages;
                d.crops = crops;
                d.used = now_ms();
                d.clone()
            }
            None => {
                let d = Doc { hash: n.hash, name, pages: n.pages, crops, fit: "fit".into(), trim: false, used: now_ms() };
                self.list.push(d.clone());
                d
            }
        };
        self.save()?;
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
        write_atomic(&dir.join(format!("{page}.jpg")), jpeg)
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

    /// Remove the document, its file and its thumbnails. Answers false if it wasn't in the list (its files, if any, go
    /// anyway: a file pdf.js couldn't read is stored before it is measured).
    pub fn delete(&mut self, hash: &str) -> io::Result<bool> {
        let before = self.list.len();
        self.list.retain(|d| d.hash != hash);
        let listed = self.list.len() != before;
        if listed {
            self.save()?;
        }
        if valid_hash(hash) {
            let _ = fs::remove_file(self.dir.join(format!("{hash}.pdf")));
            let _ = fs::remove_dir_all(self.dir.join(hash));
        }
        Ok(listed)
    }
}

/// A margin box must be inside the page and not degenerate; anything else means "no trim" for that page.
fn sane_crop(c: &[f32; 4]) -> bool {
    c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)) && c[2] - c[0] > 0.02 && c[3] - c[1] > 0.02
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

    #[test]
    fn store_list_and_delete() {
        let dir = tmp("store");
        let mut docs = Docs::open(dir.clone()).unwrap();
        assert!(docs.put_file(b"not a pdf").is_err());
        let (hash, known) = docs.put_file(PDF).unwrap();
        assert_eq!(known, None);
        assert!(docs.file(&hash).is_some());
        let d = docs.add(NewDoc { hash: hash.clone(), name: "Notices.pdf".into(), pages: 2, crops: vec![[0.1, 0.1, 0.9, 0.9], [5.0, 0.0, 1.0, 1.0]] }).unwrap();
        assert!(docs.add(NewDoc { hash: hash.clone(), name: "x".into(), pages: MAX_PAGES + 1, crops: vec![] }).is_err());
        assert_eq!(d.name, "Notices");
        assert_eq!(d.crops, vec![[0.1, 0.1, 0.9, 0.9], [0.0, 0.0, 1.0, 1.0]]); // the broken box falls back to the page
        assert_eq!(d.fit, "fit");

        // Dropping the same file again finds it; its layout is kept.
        docs.set_layout(&hash, "width", true).unwrap();
        let (_, known) = docs.put_file(PDF).unwrap();
        assert_eq!(known.map(|d| (d.fit, d.trim)), Some(("width".into(), true)));

        // The index survives a restart.
        let mut docs = Docs::open(dir.clone()).unwrap();
        assert_eq!(docs.list().len(), 1);
        docs.put_thumb(&hash, 1, &[0xFF, 0xD8, 0xFF, 0]).unwrap();
        assert!(docs.put_thumb(&hash, 3, &[0xFF, 0xD8, 0xFF, 0]).is_err());
        assert!(docs.thumb(&hash, 1).is_some());

        assert!(docs.delete(&hash).unwrap());
        assert!(!docs.delete(&hash).unwrap());
        assert!(docs.file(&hash).is_none() && docs.thumb(&hash, 1).is_none());
        assert!(docs.list().is_empty());

        // A stored file that never made it into the list (pdf.js couldn't read it) can be removed too.
        let (hash, _) = docs.put_file(PDF).unwrap();
        assert!(!docs.delete(&hash).unwrap());
        assert!(docs.file(&hash).is_none());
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
        let d = Doc { hash: "h".into(), name: "n".into(), pages: 3, crops: vec![], fit: "width".into(), trim: false, used: 0 };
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
