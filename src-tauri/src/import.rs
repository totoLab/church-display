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

/// A Bible file in any format we read: our plain JSON verse list, or a getBible v2 translation (`{translation, books:
/// [{nr, name, chapters: [{chapter, verses: [{verse, text}]}]}]}`). Errors are Italian, shown as-is in Settings.
pub fn any_bible(src: &str) -> Result<Bible, String> {
    let src = src.trim_start_matches('\u{feff}');
    let b = match serde_json::from_str::<GbBible>(src) {
        Ok(g) => Bible {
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
        },
        Err(_) => json_bible(src).map_err(|_| "file non riconosciuto: serve una Bibbia in formato JSON (elenco di versetti o getBible)".to_string())?,
    };
    let b = Bible { translation: b.translation.trim().to_string(), verses: b.verses.into_iter().filter(|v| !v.4.is_empty()).collect() };
    if b.translation.is_empty() {
        return Err("la Bibbia non ha un nome".into());
    }
    if b.verses.is_empty() {
        return Err("nessun versetto nel file".into());
    }
    Ok(b)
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
        let b = any_bible(gb).unwrap();
        assert_eq!(b.translation, "Prova");
        assert_eq!(b.verses.len(), 1); // the empty verse is dropped
        assert_eq!((b.verses[0].0, b.verses[0].1.as_str(), b.verses[0].2, b.verses[0].3, b.verses[0].4.as_str()), (43, "Giovanni", 3, 16, "testo uno"));
        assert_eq!(any_bible("\u{feff}{\"translation\":\"T\",\"verses\":[[1,\"Genesi\",1,1,\"a\"]]}").unwrap().verses.len(), 1);
        assert!(any_bible("{}").is_err() && any_bible(r#"{"translation":"T","verses":[]}"#).is_err());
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
