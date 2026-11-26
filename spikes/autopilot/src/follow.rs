//! Follow the song on air from recognised words.
//!
//! Input: the words the recogniser heard (partial results of the utterance in progress, and
//! final results at each pause). Output: "go to slide N" decisions.
//!
//! Two rules, both only over words heard since the last change of slide:
//! - `EndOfSlide`: the window matches the last line of the slide on air, so move to the next one
//!   while that line is still being sung (what a good operator does).
//! - `Jump`: the window matches the opening of another slide (the first rule was missed, or the
//!   singers went back to the chorus). Prefers the next slide on a tie.

/// Lowercase, strip Italian accents, keep letters and digits. Apostrophes split words
/// (`dell'anima` -> `dell`, `anima`).
pub fn fold_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        let c = match ch {
            'à' | 'á' | 'À' | 'Á' => 'a',
            'è' | 'é' | 'È' | 'É' => 'e',
            'ì' | 'í' | 'Ì' | 'Í' => 'i',
            'ò' | 'ó' | 'Ò' | 'Ó' => 'o',
            'ù' | 'ú' | 'Ù' | 'Ú' => 'u',
            c => c,
        };
        if c.is_alphanumeric() {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Short function words get lost first under noise and say nothing about where we are.
const STOP: &[&str] = &[
    "che", "del", "dal", "nel", "per", "con", "non", "una", "uno", "gli", "dei", "sul", "nei", "tra", "fra",
    "noi", "voi", "mio", "tuo", "suo", "tua", "sua", "mia", "chi", "poi", "sia", "era", "dell", "nella", "della",
];

/// Folded words minus function words (two letters or fewer, or in `STOP`).
pub fn content_words(text: &str) -> Vec<String> {
    fold_words(text).into_iter().filter(|w| w.chars().count() > 2 && !STOP.contains(&w.as_str())).collect()
}

/// Same word, allowing one edit on longer words (recogniser slips like `canteremo`/`canteremmo`).
fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().min(b.len()) < 5 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    // Edit distance <= 1.
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return false;
        }
        match a.len().cmp(&b.len()) {
            std::cmp::Ordering::Greater => i += 1,
            std::cmp::Ordering::Less => j += 1,
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
        }
    }
    edits + (a.len() - i) + (b.len() - j) <= 1
}

/// Longest common subsequence length, with `same` as equality.
fn lcs(a: &[String], b: &[String]) -> usize {
    let mut prev = vec![0usize; b.len() + 1];
    for x in a {
        let mut row = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            row[j + 1] = if same(x, y) { prev[j] + 1 } else { prev[j + 1].max(row[j]) };
        }
        prev = row;
    }
    prev[b.len()]
}

/// Share of `target` found, in order, in `window`.
fn score(window: &[String], target: &[String]) -> f32 {
    if target.is_empty() {
        return 0.0;
    }
    lcs(window, target) as f32 / target.len() as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    EndOfSlide,
    Jump,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Advance {
    pub to: usize,
    pub rule: Rule,
}

pub struct Params {
    /// Recent words compared against the slides.
    pub window: usize,
    /// Words at the end of a slide that make up its "last line".
    pub tail: usize,
    /// Words at the start of a slide used by `Jump`.
    pub head: usize,
    pub end_threshold: f32,
    pub jump_threshold: f32,
    /// Share of the window found in the slide on air above which we never jump away.
    pub inside_threshold: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { window: 6, tail: 4, head: 4, end_threshold: 0.6, jump_threshold: 0.75, inside_threshold: 0.7 }
    }
}

pub struct Follower {
    slides: Vec<Vec<String>>,
    pub current: usize,
    params: Params,
    /// Final words heard since the last change of slide.
    heard: Vec<String>,
    /// Leading words of the utterance in progress that were heard before the last change.
    skip: usize,
}

impl Follower {
    pub fn new(slides: &[String], params: Params) -> Self {
        Follower {
            slides: slides.iter().map(|s| content_words(s)).collect(),
            current: 0,
            params,
            heard: Vec::new(),
            skip: 0,
        }
    }

    /// The operator moved the slide by hand: follow from there.
    #[allow(dead_code)] // used by the tests; the app will call it on manual next/prev
    pub fn set_current(&mut self, slide: usize, partial_len: usize) {
        self.current = slide.min(self.slides.len().saturating_sub(1));
        self.heard.clear();
        self.skip = partial_len;
    }

    /// Partial result of the utterance in progress (the whole utterance so far).
    pub fn partial(&mut self, text: &str) -> Option<Advance> {
        let words = content_words(text);
        self.decide(&words)
    }

    /// Final result: the utterance ended at a pause.
    pub fn finalize(&mut self, text: &str) -> Option<Advance> {
        let words = content_words(text);
        let skip = self.skip.min(words.len());
        let decision = self.decide(&words);
        if decision.is_none() {
            self.heard.extend(words[skip..].iter().cloned());
        }
        self.skip = 0;
        decision
    }

    fn decide(&mut self, utterance: &[String]) -> Option<Advance> {
        let skip = self.skip.min(utterance.len());
        let mut recent: Vec<String> = self.heard.clone();
        recent.extend(utterance[skip..].iter().cloned());
        let p = &self.params;
        let window = &recent[recent.len().saturating_sub(p.window)..];
        if window.len() < 2 {
            return None;
        }

        let cur = &self.slides[self.current];
        let tail = &cur[cur.len().saturating_sub(p.tail)..];
        let decision = if self.current + 1 < self.slides.len() && score(window, tail) >= p.end_threshold {
            Some(Advance { to: self.current + 1, rule: Rule::EndOfSlide })
        } else if lcs(window, cur) as f32 / window.len() as f32 >= p.inside_threshold {
            // The words still belong to the slide on air (also stops hopping between two
            // identical copies of the chorus).
            None
        } else {
            let mut best: Option<(f32, usize)> = None;
            let here = lcs(window, cur);
            for (j, s) in self.slides.iter().enumerate() {
                let head = &s[..s.len().min(p.head)];
                // A jump must explain more of what was heard than the slide on air does
                // (an identical copy of the chorus never can).
                if j == self.current || lcs(window, head) <= here {
                    continue;
                }
                let sc = score(window, head);
                let better = match best {
                    None => true,
                    Some((b, bj)) => sc > b || (sc == b && j == self.current + 1 && bj != j),
                };
                if better {
                    best = Some((sc, j));
                }
            }
            best.filter(|(sc, _)| *sc >= p.jump_threshold)
                .map(|(_, j)| Advance { to: j, rule: Rule::Jump })
        };

        if let Some(a) = decision {
            self.current = a.to;
            self.heard.clear();
            self.skip = utterance.len();
        }
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = "primo secondo terzo quarto\nquinto sesto settimo ottavo";
    const CH: &str = "alfa beta gamma delta\nepsilon zeta theta iota";
    const V2: &str = "nono decimo undicesimo dodicesimo\ntredicesimo quattordicesimo quindicesimo sedicesimo";

    fn slides() -> Vec<String> {
        vec![V1.into(), CH.into(), V2.into()]
    }

    #[test]
    fn folds_accents_and_apostrophes() {
        assert_eq!(fold_words("Città, dell'Anima è"), ["citta", "dell", "anima", "e"]);
        assert_eq!(content_words("e la speranza ci accompagna nella tua pace"), ["speranza", "accompagna", "pace"]);
    }

    #[test]
    fn fuzzy_word_match() {
        assert!(same("canteremo", "canteremmo"));
        assert!(same("grazia", "grazie"));
        assert!(!same("mare", "male")); // short words must match exactly
    }

    #[test]
    fn advances_on_last_line_while_it_is_sung() {
        let mut f = Follower::new(&slides(), Params::default());
        assert_eq!(f.partial("primo secondo terzo quarto"), None);
        let a = f.partial("primo secondo terzo quarto quinto sesto settimo").unwrap();
        assert_eq!(a, Advance { to: 1, rule: Rule::EndOfSlide });
        // The rest of the same utterance belongs to the old slide: no double advance.
        assert_eq!(f.partial("primo secondo terzo quarto quinto sesto settimo ottavo"), None);
        assert_eq!(f.current, 1);
    }

    #[test]
    fn survives_recognition_errors_and_lost_small_words() {
        let mut f = Follower::new(&slides(), Params::default());
        let a = f.partial("primo second e terzo [unk] la quinto settimo ottavo").unwrap();
        assert_eq!(a.to, 1);
    }

    #[test]
    fn jumps_when_the_end_was_missed() {
        let mut f = Follower::new(&slides(), Params::default());
        f.finalize("primo secondo");
        // Last line of slide 1 never heard; singers are already on the chorus.
        let a = f.partial("alfa beta gamma delta").unwrap();
        assert_eq!(a, Advance { to: 1, rule: Rule::Jump });
    }

    #[test]
    fn back_to_chorus() {
        let mut f = Follower::new(&slides(), Params::default());
        f.set_current(2, 0);
        let a = f.partial("alfa beta gamma delta").unwrap();
        assert_eq!(a, Advance { to: 1, rule: Rule::Jump });
    }

    #[test]
    fn never_hops_between_copies_of_the_chorus() {
        let s: Vec<String> = vec![V1.into(), CH.into(), V2.into(), CH.into()];
        let mut f = Follower::new(&s, Params::default());
        f.set_current(1, 0);
        assert_eq!(f.partial("alfa beta gamma delta epsilon"), None);
        assert_eq!(f.current, 1);
        // Its end still moves on to the next verse, not to the other copy.
        assert_eq!(f.partial("alfa beta gamma delta epsilon zeta theta iota").unwrap().to, 2);
    }

    #[test]
    fn one_misheard_word_does_not_jump_to_the_other_chorus() {
        let s: Vec<String> = vec![V1.into(), CH.into(), V2.into(), CH.into()];
        let mut f = Follower::new(&s, Params::default());
        f.set_current(1, 0);
        f.finalize("ottavo"); // leftover from the verse
        assert_eq!(f.partial("alfa beta gamma secondo"), None);
        assert_eq!(f.current, 1);
    }

    #[test]
    fn stays_at_the_last_slide() {
        let mut f = Follower::new(&slides(), Params::default());
        f.set_current(2, 0);
        assert_eq!(f.partial("tredicesimo quattordicesimo quindicesimo sedicesimo"), None);
    }

    #[test]
    fn words_across_pauses_count() {
        let mut f = Follower::new(&slides(), Params::default());
        assert_eq!(f.finalize("quinto sesto"), None);
        let a = f.partial("settimo ottavo").unwrap();
        assert_eq!(a.to, 1);
    }
}
