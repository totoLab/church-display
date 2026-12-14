//! Bible index (chapter navigation) and typed-reference lookup (`gv 3 16`, `john 3:16-18`).
use crate::import::{Bible, Verse};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

/// Fewer exact hits than this (songs or verses): also try looser matches.
pub const FEW: usize = 8;

/// Typos forgiven in a word of `len` letters.
pub fn tolerance(len: usize) -> usize {
    if len >= 7 { 2 } else { 1 }
}

/// Edits (insert, delete, change, swap of two neighbours) from `a` to `b`.
/// Lengths more than 2 apart return just that difference: already past any `tolerance`.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 2 {
        return a.len().abs_diff(b.len());
    }
    let (mut before, mut prev): (Vec<usize>, Vec<usize>) = (vec![], (0..=b.len()).collect());
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() {
            let mut d = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + (a[i - 1] != b[j - 1]) as usize);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            cur.push(d);
        }
        before = std::mem::replace(&mut prev, cur);
    }
    prev[b.len()]
}

/// Is `term` (a word of the text) what `w` (a typed word) meant? With `typing` (the last word, maybe unfinished)
/// the start of a longer term counts too; from 5 letters, because with 4 one edit matches half the library (`lont` ~ `mont`…).
pub fn typo(w: &str, term: &str, typing: bool) -> bool {
    let n = w.chars().count();
    let close = |t: &str| distance(w, t) <= tolerance(n);
    n >= 4 && (close(term) || (typing && n >= 5 && term.chars().count() >= n && close(&term.chars().take(n).collect::<String>())))
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// Lowercase, accent-free, typographic apostrophes flattened. Used for every search.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            '’' | '‘' | '`' => '\'',
            c => c,
        })
        .collect()
}

#[derive(Serialize)]
pub struct BookInfo {
    pub no: u8,
    pub name: String,
    /// Verse count of each chapter (index 0 = chapter 1).
    pub chapters: Vec<u16>,
}

pub struct BibleIndex {
    pub translation: String,
    pub books: Vec<BookInfo>,
    verses: Vec<Verse>,
    /// (book, chapter) → range into `verses`.
    chapters: BTreeMap<(u8, u16), (usize, usize)>,
    /// Folded text of each verse and every word in them, built on the first word search.
    text: OnceLock<(Vec<String>, HashSet<String>)>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Ref {
    pub book: u8,
    pub chapter: u16,
    pub verse: u16,
    pub to: u16,
}

impl BibleIndex {
    pub fn new(mut b: Bible) -> Self {
        b.verses.sort_by_key(|v| (v.0, v.2, v.3));
        let mut chapters: BTreeMap<(u8, u16), (usize, usize)> = BTreeMap::new();
        let mut books: Vec<BookInfo> = vec![];
        for (i, v) in b.verses.iter().enumerate() {
            let e = chapters.entry((v.0, v.2)).or_insert((i, 0));
            e.1 += 1;
            if books.last().map(|k| k.no) != Some(v.0) {
                books.push(BookInfo { no: v.0, name: v.1.clone(), chapters: vec![] });
            }
        }
        for ((book, _), (_, len)) in &chapters {
            if let Some(k) = books.iter_mut().find(|k| k.no == *book) {
                k.chapters.push(*len as u16);
            }
        }
        BibleIndex { translation: b.translation, books, verses: b.verses, chapters, text: OnceLock::new() }
    }

    pub fn chapter(&self, book: u8, chapter: u16) -> Option<&[Verse]> {
        self.chapters.get(&(book, chapter)).map(|&(s, n)| &self.verses[s..s + n])
    }

    pub fn book_name(&self, book: u8) -> &str {
        self.books.iter().find(|b| b.no == book).map_or("", |b| b.name.as_str())
    }

    /// The chapter after `(book, chapter)`, crossing into the next book (the preacher goes off-script).
    pub fn next_chapter(&self, book: u8, chapter: u16) -> Option<(u8, u16)> {
        use std::ops::Bound::{Excluded, Unbounded};
        self.chapters.range((Excluded((book, chapter)), Unbounded)).next().map(|(k, _)| *k)
    }

    pub fn prev_chapter(&self, book: u8, chapter: u16) -> Option<(u8, u16)> {
        self.chapters.range(..(book, chapter)).next_back().map(|(k, _)| *k)
    }

    /// Verses containing every word of `q` (as a word prefix, accent-insensitive; numbers exact), in book order.
    /// With few of those, verses matching with typos follow.
    // ponytail: scans every verse per search (a whole Bible is ~31k); an FTS5 table if that ever feels slow.
    pub fn search(&self, q: &str, limit: usize) -> Vec<&Verse> {
        let q = fold(q);
        let typed: Vec<&str> = words(&q).collect();
        if !typed.iter().any(|w| w.chars().count() >= 3) {
            return vec![];
        }
        let (texts, vocab) = self.text.get_or_init(|| {
            let texts: Vec<String> = self.verses.iter().map(|v| fold(&v.4)).collect();
            let vocab = texts.iter().flat_map(|t| words(t)).map(String::from).collect();
            (texts, vocab)
        });
        let mut out: Vec<usize> = vec![];
        for fuzzy in [false, true] {
            // For each typed word, the words of the text that count as it.
            let wanted: Vec<HashSet<&str>> = typed
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let number = w.chars().all(|c| c.is_ascii_digit());
                    let hit = |t: &str| if number { t == *w } else { t.starts_with(w) || (fuzzy && typo(w, t, i == typed.len() - 1)) };
                    vocab.iter().map(String::as_str).filter(|t| hit(t)).collect()
                })
                .collect();
            let found: Vec<usize> = texts
                .iter()
                .enumerate()
                .filter(|(i, t)| !out.contains(i) && wanted.iter().all(|set| words(t).any(|w| set.contains(w))))
                .map(|(i, _)| i)
                .take(limit - out.len())
                .collect();
            out.extend(found);
            if out.len() >= FEW.min(limit) {
                break;
            }
        }
        out.into_iter().map(|i| &self.verses[i]).collect()
    }

    /// Resolve typed input such as `gv 3 16`, `gv 3:16-18`, `1 gv 4`, `sal 23`, `john 3 16`.
    pub fn lookup(&self, q: &str) -> Result<Ref, String> {
        let q = fold(q);
        let tokens: Vec<&str> = q.split(|c: char| c.is_whitespace() || matches!(c, ':' | '.' | ',')).filter(|t| !t.is_empty()).collect();
        // Numbers from the end are chapter / verse; everything before is the book name ("1 gv" → "1gv").
        let mut nums: Vec<&str> = vec![];
        let mut i = tokens.len();
        while i > 0 && nums.len() < 2 && tokens[i - 1].chars().next().is_some_and(|c| c.is_ascii_digit()) && (i > 1 || nums.is_empty()) {
            nums.push(tokens[i - 1]);
            i -= 1;
        }
        // "1 gv 3": the only digits left before the book name belong to the name.
        nums.reverse();
        let name: String = tokens[..i].concat();
        if name.is_empty() {
            return Err("manca il libro".into());
        }
        let book = self.find_book(&name)?;
        let chapter: u16 = nums.first().and_then(|n| n.parse().ok()).unwrap_or(1);
        let (verse, to) = match nums.get(1) {
            None => (1, 1),
            Some(v) => match v.split_once('-') {
                Some((a, b)) => (a.parse().unwrap_or(1), b.parse().unwrap_or(0)),
                None => (v.parse().unwrap_or(1), 0),
            },
        };
        let slides = self.chapter(book, chapter).ok_or_else(|| format!("{} non ha il capitolo {chapter}", self.book_name(book)))?;
        if verse as usize > slides.len() {
            return Err(format!("{} {chapter} ha {} versetti", self.book_name(book), slides.len()));
        }
        Ok(Ref { book, chapter, verse, to: to.max(verse) })
    }

    fn find_book(&self, name: &str) -> Result<u8, String> {
        let name: String = name.chars().filter(|c| *c != '.').collect();
        if let Some(n) = ALIASES.iter().position(|a| a.split(',').any(|x| x == name)) {
            return Ok(n as u8 + 1);
        }
        let mut hits: Vec<u8> = vec![];
        for b in &self.books {
            let it: String = fold(&b.name).chars().filter(|c| !c.is_whitespace()).collect();
            let en = EN_NAMES.get(b.no as usize - 1).map(|n| n.replace(' ', "").to_lowercase()).unwrap_or_default();
            if name.len() >= 2 && (it.starts_with(&name) || en.starts_with(&name)) {
                hits.push(b.no);
            }
        }
        match hits.as_slice() {
            [one] => Ok(*one),
            [] => {
                // A typo: close to a whole name, or to the start of one. The closest book wins.
                let n = name.chars().count();
                let off = |full: &str| distance(&name, full).min(distance(&name, &full.chars().take(n).collect::<String>()));
                let typo: Vec<(usize, u8)> = self
                    .books
                    .iter()
                    .map(|b| {
                        let it: String = fold(&b.name).chars().filter(|c| !c.is_whitespace()).collect();
                        let en = EN_NAMES.get(b.no as usize - 1).map(|n| n.replace(' ', "").to_lowercase()).unwrap_or_default();
                        (off(&it).min(off(&en)), b.no)
                    })
                    .filter(|&(d, _)| n >= 4 && d <= tolerance(n))
                    .collect();
                let best = typo.iter().map(|t| t.0).min();
                match typo.iter().filter(|t| Some(t.0) == best).collect::<Vec<_>>().as_slice() {
                    [one] => Ok(one.1),
                    [] => Err(format!("libro «{name}» non trovato")),
                    _ => Err(format!("«{name}» è ambiguo")),
                }
            }
            _ => Err(format!("«{name}» è ambiguo")),
        }
    }
}

pub const EN_NAMES: [&str; 66] = [
    "Genesis", "Exodus", "Leviticus", "Numbers", "Deuteronomy", "Joshua", "Judges", "Ruth", "1 Samuel", "2 Samuel", "1 Kings", "2 Kings",
    "1 Chronicles", "2 Chronicles", "Ezra", "Nehemiah", "Esther", "Job", "Psalms", "Proverbs", "Ecclesiastes", "Song of Solomon", "Isaiah",
    "Jeremiah", "Lamentations", "Ezekiel", "Daniel", "Hosea", "Joel", "Amos", "Obadiah", "Jonah", "Micah", "Nahum", "Habakkuk", "Zephaniah",
    "Haggai", "Zechariah", "Malachi", "Matthew", "Mark", "Luke", "John", "Acts", "Romans", "1 Corinthians", "2 Corinthians", "Galatians",
    "Ephesians", "Philippians", "Colossians", "1 Thessalonians", "2 Thessalonians", "1 Timothy", "2 Timothy", "Titus", "Philemon", "Hebrews",
    "James", "1 Peter", "2 Peter", "1 John", "2 John", "3 John", "Jude", "Revelation",
];

/// Italian (CEI-style) and English abbreviations, folded and without spaces, indexed by book number − 1.
const ALIASES: [&str; 66] = [
    "gen,gn,ge", "es,ex,exo", "lv,lev", "nm,num,nu", "dt,deut", "gs,jos,josh", "gdc,gd,jdg,judg", "rt,ru,rut", "1sam,1sm,1s", "2sam,2sm,2s",
    "1re,1ki,1kgs", "2re,2ki,2kgs", "1cr,1ch,1chr", "2cr,2ch,2chr", "esd,ezr", "ne,neh", "est,esth", "gb,job", "sal,sl,ps,psa,psalm", "pr,prv,prov",
    "qo,ec,eccl,eccles", "ct,cant,sos,song", "is,isa", "ger,jer", "lam,la", "ez,eze,ezek", "dn,dan", "os,hos", "gl,joe", "am",
    "abd,ob,oba", "gio,jon", "mic,mi", "na,nah", "ab,hab", "sof,zep", "ag,hag", "zc,zec,zech", "ml,mal", "mt,mat,matt",
    "mc,mr,mk,mar", "lc,lk,luk", "gv,gi,jn,joh", "at,act", "rm,ro,rom", "1cor,1co", "2cor,2co", "gal,ga", "ef,eph", "fil,php,phil",
    "col", "1ts,1th,1thess", "2ts,2th,2thess", "1tm,1ti,1tim", "2tm,2ti,2tim", "tt,tit", "flm,phm,phlm", "eb,heb", "gc,jas,jm", "1pt,1pe,1pet",
    "2pt,2pe,2pet", "1gv,1jn,1jo", "2gv,2jn,2jo", "3gv,3jn,3jo", "gd,jud", "ap,rev,re",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BibleIndex {
        let mut verses = vec![];
        for (no, name, chapters) in [(19u8, "Salmi", 2u16), (43, "Giovanni", 4), (62, "1 Giovanni", 1)] {
            for c in 1..=chapters {
                for v in 1..=20u16 {
                    verses.push(Verse(no, name.into(), c, v, format!("{name} {c}:{v}")));
                }
            }
        }
        BibleIndex::new(Bible { translation: "T".into(), verses })
    }

    fn r(book: u8, chapter: u16, verse: u16, to: u16) -> Ref {
        Ref { book, chapter, verse, to }
    }

    #[test]
    fn typed_references() {
        let b = sample();
        assert_eq!(b.lookup("gv 3 16"), Ok(r(43, 3, 16, 16)));
        assert_eq!(b.lookup("GV 3:16-18"), Ok(r(43, 3, 16, 18)));
        assert_eq!(b.lookup("john 3 16"), Ok(r(43, 3, 16, 16)));
        assert_eq!(b.lookup("giovanni 3"), Ok(r(43, 3, 1, 1)));
        assert_eq!(b.lookup("1 gv 1 5"), Ok(r(62, 1, 5, 5)));
        assert_eq!(b.lookup("sal 2"), Ok(r(19, 2, 1, 1)));
        assert_eq!(b.lookup("giov 3 1"), Ok(r(43, 3, 1, 1)));
        assert!(b.lookup("gv 9 1").is_err()); // no chapter 9
        assert!(b.lookup("gv 3 99").is_err()); // no verse 99
        assert!(b.lookup("zzz 1 1").is_err());
        assert!(b.lookup("").is_err());
    }

    #[test]
    fn book_name_typos() {
        let b = sample();
        assert_eq!(b.lookup("giovani 3 16"), Ok(r(43, 3, 16, 16))); // closer to Giovanni than to 1 Giovanni
        assert_eq!(b.lookup("1 giovani 1 5"), Ok(r(62, 1, 5, 5)));
        assert_eq!(b.lookup("slami 2"), Ok(r(19, 2, 1, 1))); // swapped letters
        assert!(b.lookup("slm 2").unwrap_err().contains("non trovato")); // too short to guess
        // Two books equally close.
        let two = BibleIndex::new(Bible { translation: "T".into(), verses: vec![Verse(8, "Marta".into(), 1, 1, "x".into()), Verse(9, "Marte".into(), 1, 1, "x".into())] });
        assert!(two.lookup("marto 1").unwrap_err().contains("ambiguo"));
    }

    #[test]
    fn verse_search() {
        let v = |c, n, text: &str| Verse(19, "Salmi".into(), c, n, text.into());
        let b = BibleIndex::new(Bible {
            translation: "T".into(),
            verses: vec![v(1, 1, "Il pastore non mancherà"), v(1, 2, "la città del pastora"), v(2, 1, "quaranta giorni, 40 notti"), v(2, 2, "400 anni")],
        });
        let find = |q: &str| b.search(q, 20).iter().map(|v| (v.2, v.3)).collect::<Vec<_>>();
        assert_eq!(find("MANCHERA pastor"), [(1, 1)]); // every word, prefixes, accents and case ignored
        assert_eq!(find("pastora"), [(1, 2), (1, 1)]); // exact before typo, despite book order
        assert_eq!(find("citat"), [(1, 2)]); // swapped letters
        assert_eq!(find("mnacher"), [(1, 1)]); // typo in an unfinished word
        assert_eq!(find("40 notti"), [(2, 1)]); // numbers exact
        assert!(find("il").is_empty()); // too short to search
        assert_eq!(b.search("pastor", 1).len(), 1);
    }

    #[test]
    fn typo_distance() {
        assert_eq!(distance("pastore", "pastore"), 0);
        assert_eq!(distance("pastroe", "pastore"), 1); // swap
        assert_eq!(distance("pastor", "pastore"), 1); // missing
        assert_eq!(distance("pastorre", "pastore"), 1); // extra
        assert_eq!(distance("pastare", "pastore"), 1); // changed
        assert_eq!(distance("città", "citta"), 1); // counts letters, not bytes; callers fold accents first
        assert!(distance("pa", "pastore") > 2);
        assert_eq!((tolerance(4), tolerance(6), tolerance(7)), (1, 1, 2));
    }

    #[test]
    fn chapter_navigation_crosses_books() {
        let b = sample();
        assert_eq!(b.next_chapter(43, 4), Some((62, 1)));
        assert_eq!(b.prev_chapter(62, 1), Some((43, 4)));
        assert_eq!(b.prev_chapter(19, 1), None);
        assert_eq!(b.books[1].chapters, vec![20, 20, 20, 20]);
    }
}
