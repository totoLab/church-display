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
    "unk", // Vosk's [unk] token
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    EndOfSlide,
    Jump,
    /// End of a pass of a slide marked "x2"/"bis": the slide stays on air for the repeat.
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Advance {
    pub to: usize,
    pub rule: Rule,
}

pub struct Params {
    /// Recent words compared against the slides (for jumps).
    pub window: usize,
    /// Where we are in the slide on air moves forward only, by at most this many words per
    /// heard word (missed words are normal; a word much further ahead needs the word before it too).
    pub lookahead: usize,
    /// Move on when at most this many words of the slide are left.
    pub end_remaining: usize,
    /// A jump needs this many more matched words in the other slide than in the slide on air...
    pub jump_margin: usize,
    /// ...and this share of the window matched there...
    pub jump_share: f32,
    /// ...and at least this many matched words.
    pub jump_min: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params { window: 6, lookahead: 6, end_remaining: 2, jump_margin: 2, jump_share: 0.5, jump_min: 3 }
    }
}

/// Repeat count written at the end of a slide: "(x2)", "x 3", "(bis)". 1 if none.
pub fn repeats(text: &str) -> usize {
    let w = fold_words(text);
    match w.as_slice() {
        [.., x, n] if x == "x" => n.parse().unwrap_or(1),
        [.., last] if last == "bis" => 2,
        [.., last] if last.len() > 1 && last.starts_with('x') => last[1..].parse().unwrap_or(1),
        _ => 1,
    }
    .clamp(1, 9)
}

/// Move the position in `slide` forward over the heard `words`.
fn track(slide: &[String], mut pos: usize, words: &[String], lookahead: usize) -> usize {
    for (i, w) in words.iter().enumerate() {
        let near = pos..slide.len().min(pos.saturating_add(lookahead));
        if let Some(k) = near.clone().find(|&k| same(&slide[k], w)) {
            pos = k + 1;
            continue;
        }
        // Re-anchor further ahead only if the previous heard word sits just before it.
        if let Some(prev) = i.checked_sub(1).map(|j| &words[j]) {
            if let Some(k) = (near.end..slide.len())
                .find(|&k| same(&slide[k], w) && (k.saturating_sub(3)..k).any(|j| same(&slide[j], prev)))
            {
                pos = k + 1;
            }
        }
    }
    pos
}

pub struct Follower {
    slides: Vec<Vec<String>>,
    repeats: Vec<usize>,
    pub current: usize,
    params: Params,
    /// Passes of the slide on air already sung to the end (for "x2" slides).
    passes: usize,
    /// Position in the slide on air after the final words (content words sung so far).
    pos: usize,
    /// Final words heard since the last decision.
    heard: Vec<String>,
    /// Leading words of the utterance in progress that were heard before the last decision.
    skip: usize,
}

impl Follower {
    pub fn new(slides: &[String], params: Params) -> Self {
        Follower {
            slides: slides.iter().map(|s| content_words(s).into_iter().filter(|w| w != "bis").collect()).collect(),
            repeats: slides.iter().map(|s| repeats(s)).collect(),
            current: 0,
            params,
            passes: 0,
            pos: 0,
            heard: Vec::new(),
            skip: 0,
        }
    }

    /// The operator moved the slide by hand: follow from there.
    #[allow(dead_code)] // used by the tests; the app will call it on manual next/prev
    pub fn set_current(&mut self, slide: usize, partial_len: usize) {
        self.current = slide.min(self.slides.len().saturating_sub(1));
        self.passes = 0;
        self.pos = 0;
        self.heard.clear();
        self.skip = partial_len;
    }

    /// Content words sung so far in the slide on air, and how many it has.
    pub fn progress(&self) -> (usize, usize) {
        (self.pos, self.slides[self.current].len())
    }

    /// Partial result of the utterance in progress (the whole utterance so far).
    pub fn partial(&mut self, text: &str) -> Option<Advance> {
        let words = content_words(text);
        self.decide(&words, false)
    }

    /// Final result: the utterance ended at a pause.
    pub fn finalize(&mut self, text: &str) -> Option<Advance> {
        let words = content_words(text);
        let decision = self.decide(&words, true);
        self.skip = 0;
        decision
    }

    fn decide(&mut self, utterance: &[String], is_final: bool) -> Option<Advance> {
        let skip = self.skip.min(utterance.len());
        let new = &utterance[skip..];
        let p = &self.params;
        let n = self.slides.len();
        let cur = &self.slides[self.current];
        let pos = track(cur, self.pos, new, p.lookahead);

        let mut recent: Vec<String> = self.heard.clone();
        recent.extend(new.iter().cloned());
        let window = &recent[recent.len().saturating_sub(p.window)..];

        let at_end = !cur.is_empty() && pos + p.end_remaining >= cur.len() && pos > 0;
        let more_passes = self.passes + 1 < self.repeats[self.current];
        let decision = if at_end && more_passes {
            Some(Advance { to: self.current, rule: Rule::Repeat })
        } else if at_end && self.current + 1 < n {
            Some(Advance { to: self.current + 1, rule: Rule::EndOfSlide })
        } else if window.len() >= p.jump_min {
            // Which slide explains the heard words best, anywhere in it? Real singing gives
            // scattered words, rarely a whole opening line. A jump must beat the slide on air by
            // a margin, so an identical copy of the chorus never wins; between equals, the
            // nearest one forward (the next chorus, not the previous one).
            let here = lcs(window, cur);
            let mut best: Option<(usize, usize)> = None; // (matched words, slide)
            for step in 1..n {
                let j = (self.current + step) % n;
                let m = lcs(window, &self.slides[j]);
                if best.is_none_or(|(bm, _)| m > bm) {
                    best = Some((m, j));
                }
            }
            best.filter(|&(m, _)| m >= p.jump_min && m >= here + p.jump_margin && m as f32 / window.len() as f32 >= p.jump_share)
                .map(|(_, j)| Advance { to: j, rule: Rule::Jump })
        } else {
            None
        };

        match decision {
            Some(a) => {
                self.pos = match a.rule {
                    Rule::Jump => track(&self.slides[a.to], 0, window, usize::MAX),
                    _ => 0,
                };
                if a.rule == Rule::Repeat {
                    self.passes += 1;
                } else {
                    self.current = a.to;
                    self.passes = 0;
                }
                self.heard.clear();
                self.skip = utterance.len();
            }
            None if is_final => {
                self.pos = pos;
                self.heard.extend(new.iter().cloned());
            }
            None => {}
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
    fn repeat_marker() {
        assert_eq!(repeats("una via per me.(x2)"), 2);
        assert_eq!(repeats("alleluia (bis)"), 2);
        assert_eq!(repeats("canta x 3"), 3);
        assert_eq!(repeats("solo una volta"), 1);
    }

    #[test]
    fn slide_marked_x2_waits_for_the_second_pass() {
        let ch2 = format!("{CH} (x2)");
        let s: Vec<String> = vec![ch2, V2.into()];
        let mut f = Follower::new(&s, Params::default());
        assert_eq!(f.partial("alfa beta gamma delta epsilon zeta theta").unwrap().rule, Rule::Repeat);
        assert_eq!(f.current, 0);
        let a = f.partial("alfa beta gamma delta epsilon zeta theta iota alfa beta gamma delta epsilon zeta theta").unwrap();
        assert_eq!(a, Advance { to: 1, rule: Rule::EndOfSlide });
    }

    #[test]
    fn scattered_words_bring_back_the_chorus() {
        let s: Vec<String> = vec![CH.into(), V2.into(), CH.into()];
        let mut f = Follower::new(&s, Params::default());
        f.set_current(1, 0);
        f.finalize("beta");
        f.finalize("delta [unk]");
        // Mid-chorus words, never its opening line in one go: forward to the next chorus copy.
        assert_eq!(f.partial("zeta theta").unwrap(), Advance { to: 2, rule: Rule::Jump });
        // At the last chorus, more chorus words keep it there.
        assert_eq!(f.partial("zeta theta epsilon alfa"), None);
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
        assert_eq!(f.finalize("terzo quarto"), None);
        let a = f.partial("quinto sesto").unwrap();
        assert_eq!(a.to, 1);
    }
}
