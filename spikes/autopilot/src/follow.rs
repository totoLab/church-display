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
            '×' => 'x', // VideoPsalm repeat markers come as "(x2)" and "(×2)"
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
pub fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    // Shortened lyric forms: "passeran" sung, heard as "passeranno".
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    if short.chars().count() >= 6 && long.len() - short.len() <= 2 && long.starts_with(short) {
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


/// Longest common subsequence of heard words and a slide, each matched slide word counting its weight (see `distinctiveness`).
fn weighted_lcs(a: &[String], b: &[String], w: &[f32]) -> f32 {
    let mut prev = vec![0f32; b.len() + 1];
    for x in a {
        let mut row = vec![0f32; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            let take = if same(x, y) { prev[j] + w[j] } else { 0.0 };
            row[j + 1] = take.max(prev[j + 1]).max(row[j]);
        }
        prev = row;
    }
    prev[b.len()]
}

/// Weight of each word of each slide: 1 / number of different slides holding it. Identical slides (the
/// chorus written out twice) count once, so their words stay distinctive against the verses.
pub fn distinctiveness(slides: &[Vec<String>]) -> Vec<Vec<f32>> {
    let mut distinct: Vec<&Vec<String>> = Vec::new();
    for s in slides {
        if !distinct.contains(&s) {
            distinct.push(s);
        }
    }
    slides
        .iter()
        .map(|s| {
            s.iter()
                .map(|w| 1.0 / distinct.iter().filter(|d| d.iter().any(|x| same(x, w))).count().max(1) as f32)
                .collect()
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    EndOfSlide,
    Jump,
    /// End of a pass of a slide marked "x2"/"bis": the slide stays on air for the repeat.
    Repeat,
    /// The slide's predicted end (`Pace`) passed without its closing words being heard.
    Predicted,
    /// The background check (Whisper, a few seconds late) found another slide clearly better.
    Hint,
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
    /// Seconds a slide stays on air before the follower may leave it.
    pub dwell: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { window: 6, lookahead: 6, end_remaining: 1, jump_margin: 2, jump_share: 0.5, jump_min: 3, dwell: 0.0 }
    }
}

impl Params {
    /// For ears that deliver whole phrases at once (Whisper, `--bursts`). SWEEP="name=v,..." overrides.
    pub fn bursts() -> Self {
        // Swept on 7 recordings, checked on 4 others (research/sweep.py, T19). Use with --predict.
        let mut p = Params { window: 14, lookahead: 4, end_remaining: 0, jump_share: 0.3, jump_min: 4, dwell: 6.0, ..Params::default() };
        for (k, v) in std::env::var("SWEEP").unwrap_or_default().split(',').filter_map(|kv| kv.split_once('=')) {
            let v: f32 = v.parse().expect("SWEEP value");
            match k {
                "window" => p.window = v as usize,
                "lookahead" => p.lookahead = v as usize,
                "end" => p.end_remaining = v as usize,
                "margin" => p.jump_margin = v as usize,
                "share" => p.jump_share = v,
                "min" => p.jump_min = v as usize,
                "dwell" => p.dwell = v,
                _ => panic!("SWEEP: unknown {k}"),
            }
        }
        p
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

/// The slide text without its trailing repeat marker ("(x2)", "(×2)", "x 3", "(bis)").
pub fn strip_repeat(text: &str) -> &str {
    let t = text.trim_end();
    let body = t.trim_end_matches(|c: char| c == ')' || c.is_whitespace());
    let lower = body.to_lowercase();
    let cut = if lower.ends_with("bis") {
        Some(body.len() - 3)
    } else {
        let digits = body.trim_end_matches(|c: char| c.is_ascii_digit());
        let before = digits.trim_end();
        (digits.len() < body.len() && (before.ends_with('x') || before.ends_with('×') || before.ends_with('X')))
            .then(|| before.len() - before.chars().last().unwrap().len_utf8())
    };
    match cut {
        // Only a marker standing on its own: "...cuor.(x2)", "...] x 3", not the word "max2".
        Some(i) if body[..i].chars().last().map_or(true, |c| !c.is_alphanumeric()) => {
            body[..i].trim_end_matches(|c: char| c == '(' || c.is_whitespace())
        }
        _ => t,
    }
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
    /// Per slide word: how much hearing it says about being in that slide (`distinctiveness`).
    weights: Vec<Vec<f32>>,
    /// Recent words the last decision looked at (for `ranking`).
    window: Vec<String>,
    repeats: Vec<usize>,
    pub current: usize,
    pub params: Params,
    /// The slide has not been on air for `Params::dwell` yet: no leaving it.
    pub frozen: bool,
    /// Passes of the slide on air already sung to the end (for "x2" slides).
    passes: usize,
    /// Position in the slide on air after the final words (content words sung so far).
    pos: usize,
    /// Final words heard since the last decision.
    heard: Vec<String>,
    /// Leading words of the utterance in progress that were heard before the last decision.
    skip: usize,
    /// Words of the previous slide still to be sung when we moved on (`end_remaining`): heard right
    /// after the move, they belong to it, not to the new slide (which often ends the same way).
    tail: Vec<String>,
}

/// How many leading `words` are the old slide's `tail` being finished (in order, misses allowed).
fn leftover(tail: &[String], words: &[String]) -> usize {
    let mut t = 0;
    for (i, w) in words.iter().enumerate() {
        match tail[t..].iter().position(|x| same(x, w)) {
            Some(k) => t += k + 1,
            None => return i,
        }
    }
    words.len()
}

impl Follower {
    pub fn new(slides: &[String], params: Params) -> Self {
        let words: Vec<Vec<String>> = slides.iter().map(|s| content_words(strip_repeat(s))).collect();
        Follower {
            weights: distinctiveness(&words),
            window: Vec::new(),
            slides: words,
            repeats: slides.iter().map(|s| repeats(s)).collect(),
            current: 0,
            params,
            frozen: false,
            passes: 0,
            pos: 0,
            heard: Vec::new(),
            skip: 0,
            tail: Vec::new(),
        }
    }

    /// The operator moved the slide by hand: follow from there.
    pub fn set_current(&mut self, slide: usize, partial_len: usize) {
        self.current = slide.min(self.slides.len().saturating_sub(1));
        self.passes = 0;
        self.pos = 0;
        self.heard.clear();
        self.skip = partial_len;
        self.tail.clear();
    }

    /// A late, fuller transcript of the last seconds (Whisper). Ranks the slides on it like `decide`
    /// does: another slide that clearly wins is put on air; otherwise nothing changes.
    /// `forbid`: a slide it may not go to (the one just left, whose words still fill an old window).
    pub fn hint(&mut self, text: &str, forbid: Option<usize>, partial_len: usize) -> Option<Advance> {
        let words = content_words(text);
        let p = &self.params;
        if words.len() < p.jump_min {
            return None;
        }
        let n = self.slides.len();
        let score = |j: usize| weighted_lcs(&words, &self.slides[j], &self.weights[j]);
        let here = score(self.current);
        let mut best: Option<(f32, usize)> = None;
        for step in 1..n {
            let j = (self.current + step) % n;
            let m = score(j);
            if Some(j) != forbid && best.is_none_or(|(bm, _)| m > bm) {
                best = Some((m, j));
            }
        }
        match best.filter(|&(m, _)| m >= p.jump_min as f32 && m >= here + p.jump_margin as f32) {
            Some((_, j)) => {
                self.set_current(j, partial_len);
                self.pos = track(&self.slides[j], 0, &words, usize::MAX);
                Some(Advance { to: j, rule: Rule::Hint })
            }
            // Moving the position too was tried: it ended "(x2)" passes early on stale words.
            None => None,
        }
    }

    /// The slide on air should be over by now (see `Pace`): move to the next one, if any.
    /// `partial_len`: words of the utterance in progress, already heard on the old slide.
    pub fn predicted_end(&mut self, partial_len: usize) -> Option<Advance> {
        (self.current + 1 < self.slides.len()).then(|| {
            self.set_current(self.current + 1, partial_len);
            Advance { to: self.current, rule: Rule::Predicted }
        })
    }

    /// Content words sung so far in the slide on air, and how many it has.
    pub fn progress(&self) -> (usize, usize) {
        (self.pos, self.slides[self.current].len())
    }

    /// Content words sung so far in the slide on air counting "(x2)" passes, and how many in all passes.
    pub fn sung(&self) -> (usize, usize) {
        let n = self.slides[self.current].len();
        (self.passes * n + self.pos, n * self.repeats[self.current])
    }

    /// Every slide scored on the recent words, best first: matched words weighted by how distinctive
    /// they are (a word shared by two different slides counts half). Ties keep song order.
    pub fn ranking(&self) -> Vec<(usize, f32)> {
        let mut r: Vec<(usize, f32)> =
            (0..self.slides.len()).map(|j| (j, weighted_lcs(&self.window, &self.slides[j], &self.weights[j]))).collect();
        r.sort_by(|a, b| b.1.total_cmp(&a.1));
        r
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
        let mut new = &utterance[skip..];
        if self.heard.is_empty() {
            new = &new[leftover(&self.tail, new)..];
        }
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
            // scattered words, rarely a whole opening line. Words count by how distinctive they are,
            // so words shared between slides decide little. A jump must beat the slide on air by
            // a margin, so an identical copy of the chorus never wins; between equals, the
            // nearest one forward (the next chorus, not the previous one).
            let score = |j: usize| weighted_lcs(window, &self.slides[j], &self.weights[j]);
            let here = score(self.current);
            let mut best: Option<(f32, usize)> = None; // (weighted matched words, slide)
            for step in 1..n {
                let j = (self.current + step) % n;
                let m = score(j);
                if best.is_none_or(|(bm, _)| m > bm) {
                    best = Some((m, j));
                }
            }
            best.filter(|&(m, _)| {
                m >= p.jump_min as f32 && m >= here + p.jump_margin as f32 && m / window.len() as f32 >= p.jump_share
            })
            .map(|(_, j)| Advance { to: j, rule: Rule::Jump })
        } else {
            None
        };

        let decision = decision.filter(|a| a.rule == Rule::Repeat || !self.frozen);

        match decision {
            Some(a) => {
                self.tail = match a.rule {
                    Rule::Jump => Vec::new(),
                    _ => cur[pos.min(cur.len())..].to_vec(),
                };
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
                self.tail.clear();
            }
            None => {}
        }
        self.window = window.to_vec();
        decision
    }
}

/// When will the slide on air end? The share of it sung so far, against the time it took.
///
/// Pace (seconds per content word) comes from the placed words of this slide: from the first one
/// to the latest, not from when the slide went on air, so an intro or a lost opening word does not
/// skew it. With fewer than 3 placed words, the median pace of the slides already finished.
#[derive(Default)]
pub struct Pace {
    slide: Option<usize>,
    total: usize,
    /// (time, words sung) of the first and latest placed word in the slide on air.
    first: Option<(f32, usize)>,
    last: Option<(f32, usize)>,
    finished: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prediction {
    /// Time the slide's last word should be sung.
    pub at: f32,
    pub sung: usize,
    pub total: usize,
    pub secs_per_word: f32,
    /// Pace measured in this slide (true) or borrowed from the finished ones (false).
    pub own_pace: bool,
}

impl Pace {
    /// Call after every result with `Follower::current` and `Follower::sung`.
    pub fn update(&mut self, t: f32, slide: usize, (sung, total): (usize, usize)) {
        if self.slide != Some(slide) {
            if let Some(r) = self.own_rate() {
                self.finished.push(r);
            }
            *self = Pace { slide: Some(slide), finished: std::mem::take(&mut self.finished), ..Default::default() };
        }
        self.total = total;
        if sung == 0 {
            return;
        }
        match (self.first, self.last) {
            (None, _) => self.first = Some((t, sung)),
            (Some(_), last) if last.map_or(true, |(_, s)| sung > s) => self.last = Some((t, sung)),
            _ => {}
        }
    }

    fn own_rate(&self) -> Option<f32> {
        let ((t0, s0), (t1, s1)) = (self.first?, self.last?);
        (s1 >= s0 + 2).then(|| (t1 - t0) / (s1 - s0) as f32)
    }

    fn song_rate(&self) -> Option<f32> {
        let mut r = self.finished.clone();
        r.sort_by(f32::total_cmp);
        r.get(r.len() / 2).copied()
    }

    pub fn predict(&self) -> Option<Prediction> {
        let (t, sung) = self.last.or(self.first)?;
        let (rate, own_pace) = match self.own_rate() {
            Some(r) => (r, true),
            None => (self.song_rate()?, false),
        };
        let left = self.total.saturating_sub(sung);
        Some(Prediction { at: t + left as f32 * rate, sung, total: self.total, secs_per_word: rate, own_pace })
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
    fn pace_predicts_the_end_from_the_share_sung() {
        let mut p = Pace::default();
        p.update(0.0, 0, (0, 10)); // slide on air, intro: no word yet
        assert_eq!(p.predict(), None);
        p.update(20.0, 0, (1, 10)); // first word at 20 s
        assert_eq!(p.predict(), None); // one word: no pace yet, no finished slide either
        p.update(22.0, 0, (2, 10));
        p.update(24.0, 0, (3, 10)); // 2 s per word, 7 words left
        let e = p.predict().unwrap();
        assert!(e.own_pace && (e.at - 38.0).abs() < 1e-3, "{e:?}");
        p.update(30.0, 0, (3, 10)); // a result with no new word does not move the estimate
        assert_eq!(p.predict().unwrap().at, e.at);
        // Next slide, one word placed: borrows the finished slide's pace.
        p.update(40.0, 1, (0, 8));
        p.update(41.0, 1, (2, 8));
        let e = p.predict().unwrap();
        assert!(!e.own_pace && (e.at - 53.0).abs() < 1e-3, "{e:?}");
    }

    #[test]
    fn shared_words_count_less_and_identical_slides_count_once() {
        let s: Vec<Vec<String>> =
            [V1, CH, "alfa beta primo nono", CH].iter().map(|t| content_words(t)).collect();
        let w = distinctiveness(&s);
        assert_eq!(w[1][0], 0.5); // "alfa": in the chorus and in slide 3 (the two choruses count once)
        assert_eq!(w[1][4], 1.0); // "epsilon": only in the chorus
        assert_eq!(w[0][0], 0.5); // "primo": verse and slide 3
    }

    #[test]
    fn ranking_prefers_the_slide_with_distinctive_words() {
        let shared = "primo secondo alfa beta";
        let mut f = Follower::new(&[V1.into(), CH.into(), shared.into()], Params::default());
        f.finalize("alfa beta gamma");
        let r = f.ranking();
        assert_eq!(r[0].0, 1, "{r:?}"); // chorus: gamma is its own
        assert!(r[0].1 > r[1].1);
    }

    #[test]
    fn hint_moves_to_a_clearly_better_slide_but_not_back() {
        let mut f = Follower::new(&slides(), Params::default());
        assert_eq!(f.hint("nono decimo undicesimo dodicesimo", None, 0).unwrap().to, 2);
        assert_eq!(f.progress().0, 4);
        // A window still full of the slide just left does not send it back.
        assert_eq!(f.hint("primo secondo terzo quarto", Some(0), 0), None);
    }

    #[test]
    fn sung_counts_repeat_passes() {
        let ch2 = format!("{CH} (x2)");
        let mut f = Follower::new(&[ch2, V2.into()], Params::default());
        assert_eq!(f.sung(), (0, 16));
        f.finalize("alfa beta gamma delta");
        assert_eq!(f.sung(), (4, 16));
        f.finalize("epsilon zeta theta"); // end of the first pass
        f.finalize("alfa beta");
        assert_eq!(f.sung(), (10, 16));
    }

    #[test]
    fn shortened_lyric_forms_match_the_full_word() {
        assert!(same("passeran", "passeranno"));
        assert!(same("eleviamo", "eleviam"));
        assert!(same("adorazion", "adorazione"));
        assert!(!same("amore", "amorevole"));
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
    fn end_of_the_old_slide_sung_after_the_move_does_not_finish_the_new_one() {
        // Both slides end "cometa lontana"; the follower moves with "lontana" still to come.
        let s = ["primo secondo terzo quarto cometa lontana".to_string(),
                 "alfa beta cometa lontana".to_string(),
                 "nono decimo undicesimo".to_string()];
        let mut f = Follower::new(&s, Params::default());
        assert_eq!(f.partial("primo secondo terzo quarto cometa").map(|a| a.to), Some(1));
        assert_eq!(f.partial("primo secondo terzo quarto cometa lontana"), None);
        assert_eq!(f.current, 1);
    }

    #[test]
    fn repeat_marker() {
        assert_eq!(repeats("una via per me.(x2)"), 2);
        assert_eq!(repeats("alleluia (bis)"), 2);
        assert_eq!(repeats("canta x 3"), 3);
        assert_eq!(repeats("solo una volta"), 1);
        assert_eq!(repeats("Dio d’amor.] (×2)"), 2);
        assert_eq!(strip_repeat("Dio d’amor.] (×2)"), "Dio d’amor.]");
        assert_eq!(strip_repeat("una via per me.(x2)"), "una via per me.");
        assert_eq!(strip_repeat("canta x 3"), "canta");
        assert_eq!(strip_repeat("alleluia (bis)"), "alleluia");
        assert_eq!(strip_repeat("solo una volta"), "solo una volta");
        assert_eq!(strip_repeat("c'era una volta bis"), "c'era una volta");
        assert_eq!(strip_repeat("il nostro abisso"), "il nostro abisso");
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
    fn frozen_slide_stays() {
        let mut f = Follower::new(&slides(), Params::default());
        f.frozen = true;
        assert_eq!(f.finalize("primo secondo terzo quarto quinto sesto settimo"), None);
        f.frozen = false;
        assert_eq!(f.finalize("ottavo").unwrap().to, 1);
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
        let a = f.partial("quinto sesto settimo").unwrap();
        assert_eq!(a.to, 1);
    }
}
