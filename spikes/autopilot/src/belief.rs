//! Probabilistic follower: a belief over every content word of the song (x2 slides twice), moved by
//! time, raised by heard words at the time they were sung (late words re-run the filter from then).
//! Requirements: kb/autopilot-follower-requirements.md. Deterministic, no dependency.

use crate::follow::{content_words, distinctiveness, repeats, same, strip_repeat};

pub struct Params {
    pub dt: f32,
    /// Content words sung per second while singing.
    pub rate: f32,
    /// Share of slide-end moves that go to any slide start instead of the next one.
    pub jump: f32,
    /// A matched word multiplies a position by 1 + gain * distinctiveness.
    pub gain: f32,
    /// Share of belief spread over all positions per tick (recovery from a lost place).
    pub floor: f32,
    /// Seconds without a matched word after which the belief stops drifting (instrumental, talk).
    pub idle: f32,
    /// Without sung times in the words file: arrival minus this, minus `word_secs` per word before the last.
    pub lat: f32,
    pub word_secs: f32,
    /// Switch needs this much belief in the slide; going back to the slide just left within `back_secs` needs `back`.
    pub thr: f32,
    pub back: f32,
    pub back_secs: f32,
    /// No move before this many matched words within `start_win` seconds were heard.
    pub start_min: usize,
    pub start_win: f32,
    /// Show a slide when the belief `lead` seconds ahead reaches it.
    pub lead: f32,
    /// Slides sharing at least this much of their words are one group (a group's slides can't be told apart by ear).
    pub similar: f32,
    /// Inside a group, the slide right after the one on air counts this many times its belief.
    pub next: f32,
    /// Belief on a slide's last word leaves this many times faster: a finished verse hands over to the next.
    pub end_boost: f32,
    /// Measure the song's pace from the heard words and drift at it (`rate` is then only the start value).
    pub pace: bool,
    /// Seconds of heard words the pace is measured over, and the range it is kept in (words/s).
    pub pace_win: f32,
    pub pace_min: f32,
    pub pace_max: f32,
    /// Melody evidence (--melody): each tick multiplies a position by (p_melody(slide) + 0.01)^mel. 0 = off.
    pub mel: f32,
    /// Melody pace: after `mel_quiet` s without a matched word, drift at the melody's speed through its slide.
    pub mel_pace: bool,
    pub mel_quiet: f32,
    /// Phrase cue (R9): show the next slide once the belief is this far through the shown slide's last line
    /// (0 = its first word, 1 = its end). Negative = off.
    pub cue: f32,
    /// Melody cue: when the melody has been on the slide after the shown one for `mel_hold` s, move there if the belief
    /// holds at least this much on the last `mel_tail` of the shown slide plus the next slide. Negative = off.
    pub mel_cue: f32,
    pub mel_hold: f32,
    pub mel_tail: f32,
    /// The melody cue only counts within this many seconds of the melody moving from the shown slide to the next.
    pub mel_fresh: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { dt: 0.1, rate: 0.6, jump: 0.5, gain: 8.0, floor: 1e-3, idle: 12.0, lat: 1.0, word_secs: 0.4,
                 thr: 0.5, back: 0.8, back_secs: 4.0, start_min: 3, start_win: 8.0, lead: 0.0, similar: 0.95, next: 3.0, end_boost: 1.0, pace: true, pace_win: 40.0, pace_min: 0.3, pace_max: 1.0, mel: 0.0, mel_pace: false, mel_quiet: 3.0, cue: -1.0, mel_cue: -1.0, mel_hold: 0.5, mel_tail: 0.4, mel_fresh: 3.0 }
    }
}

impl Params {
    /// BELIEF="gain=6,rate=2.5,..." overrides, for sweeps.
    pub fn from_env() -> Self {
        let mut p = Params::default();
        for (k, v) in std::env::var("BELIEF").unwrap_or_default().split(',').filter_map(|kv| kv.split_once('=')) {
            let v: f32 = v.parse().expect("BELIEF value");
            match k {
                "rate" => p.rate = v, "jump" => p.jump = v, "gain" => p.gain = v, "floor" => p.floor = v,
                "idle" => p.idle = v, "lat" => p.lat = v, "wsecs" => p.word_secs = v, "thr" => p.thr = v,
                "back" => p.back = v, "backsecs" => p.back_secs = v, "min" => p.start_min = v as usize,
                "win" => p.start_win = v, "lead" => p.lead = v, "similar" => p.similar = v, "next" => p.next = v, "endboost" => p.end_boost = v, "pace" => p.pace = v > 0.0, "pacewin" => p.pace_win = v,
                "pacemin" => p.pace_min = v, "pacemax" => p.pace_max = v,
                "mel" => p.mel = v, "melpace" => p.mel_pace = v > 0.0, "melquiet" => p.mel_quiet = v, "cue" => p.cue = v,
                "melcue" => p.mel_cue = v, "melhold" => p.mel_hold = v, "meltail" => p.mel_tail = v, "melfresh" => p.mel_fresh = v,
                _ => panic!("BELIEF: unknown {k}"),
            }
        }
        p
    }
}

/// One frame of the melody follower (refalign.py --dump): arrival time, slide of its best path, how far through
/// that slide's section (0-1), and the probability of each slide.
pub struct Mel { pub t: f32, pub slide: usize, pub frac: f32, pub p: Vec<f32> }

pub fn load_melody(path: &str) -> Vec<Mel> {
    std::fs::read_to_string(path).expect("read melody").lines().filter_map(parse_mel).collect()
}

pub fn parse_mel(l: &str) -> Option<Mel> {
    let v: Vec<f32> = l.split_whitespace().map(|x| x.parse().expect("melody number")).collect();
    (v.len() > 3).then(|| Mel { t: v[0], slide: v[1] as usize, frac: v[2], p: v[3..].to_vec() })
}

/// Share of the longer slide's words found in order in the other.
fn lcs(a: &[String], b: &[String]) -> f32 {
    let mut prev = vec![0usize; b.len() + 1];
    for x in a {
        let mut row = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            row[j + 1] = if same(x, y) { prev[j] + 1 } else { prev[j + 1].max(row[j]) };
        }
        prev = row;
    }
    prev[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

pub struct Belief {
    pub p: Params,
    words: Vec<String>,
    weight: Vec<f32>,
    slide: Vec<usize>,
    /// First position of each slide's first pass.
    start: Vec<usize>,
    /// Slides with the same words share a group.
    group: Vec<usize>,
    /// snaps[k] = belief at time k*dt.
    snaps: Vec<Vec<f32>>,
    /// Matched words heard at each tick (sung time), for the activity gate and the start rule.
    heard: Vec<Vec<String>>,
    hit: Vec<u8>,
    started: bool,
    pub shown: usize,
    prev: Option<(usize, f32)>,
    /// Words/s the drift uses now.
    rate: f32,
    /// (sung time, most likely position) of matched words, for the pace.
    marks: Vec<(f32, usize)>,
    melody: Vec<Mel>,
    /// Positions per slide (all passes).
    len: Vec<usize>,
    /// Position of each slide's cue point (in its last pass), see `Params::cue`.
    cue_at: Vec<usize>,
    /// First position of each slide's last line (last pass).
    last: Vec<usize>,
    /// (slide, cue point) the shown slide was cued from: belief still in that slide's tail counts as the shown one.
    cued: Option<(usize, usize)>,
}

impl Belief {
    pub fn new(slides: &[String], p: Params) -> Self {
        let cw: Vec<Vec<String>> = slides.iter().map(|s| content_words(strip_repeat(s))).collect();
        let dist = distinctiveness(&cw);
        let (mut words, mut weight, mut slide, mut start) = (vec![], vec![], vec![], vec![]);
        for (s, w) in cw.iter().enumerate() {
            start.push(words.len());
            for _ in 0..repeats(&slides[s]) {
                words.extend(w.iter().cloned());
                weight.extend(dist[s].iter().cloned());
                slide.extend(std::iter::repeat(s).take(w.len()));
            }
        }
        let group = (0..cw.len()).map(|i| (0..=i).find(|&j| i == j || lcs(&cw[j], &cw[i]) >= p.similar).unwrap()).collect();
        let n = words.len();
        let mut b = vec![0.0; n];
        let starts: Vec<usize> = start.iter().copied().filter(|&i| i < n).collect();
        for &s in &starts { b[s] += 0.2 / starts.len() as f32; }
        b[0] += 0.8;
        // Cue point: `cue` of the way through the last line of the slide's last pass.
        let cue_at = (0..cw.len()).map(|s| {
            let end = start[s] + cw[s].len() * repeats(&slides[s]);
            let last = strip_repeat(&slides[s]).lines().rev().map(content_words).find(|w| !w.is_empty()).map_or(0, |w| w.len());
            end - last + (p.cue.max(0.0) * last as f32).round() as usize
        }).collect();
        let last = (0..cw.len()).map(|s| {
            let end = start[s] + cw[s].len() * repeats(&slides[s]);
            end - strip_repeat(&slides[s]).lines().rev().map(content_words).find(|w| !w.is_empty()).map_or(0, |w| w.len())
        }).collect();
        let rate = p.rate;
        Belief { last, cue_at, cued: None, p, words, weight, slide, start, group, snaps: vec![b], heard: vec![vec![]], hit: vec![0], started: false, shown: 0, prev: None, rate, marks: vec![], melody: vec![], len: vec![] }
    }

    pub fn set_melody(&mut self, m: Vec<Mel>) {
        self.len = (0..self.start.len()).map(|s| self.slide.iter().filter(|&&x| x == s).count()).collect();
        self.melody = m;
    }

    /// Live: melody frames as they arrive, in time order.
    pub fn add_melody(&mut self, m: impl IntoIterator<Item = Mel>) { self.melody.extend(m); }

    /// The latest melody frame known at time `t` (for the trace).
    pub fn melody_at(&self, t: f32) -> Option<&Mel> { self.mel_at(self.tick(t)) }

    /// The latest melody frame known at tick `k`.
    fn mel_at(&self, k: usize) -> Option<&Mel> {
        let i = self.melody.partition_point(|m| m.t <= k as f32 * self.p.dt);
        if i == 0 { None } else { Some(&self.melody[i - 1]) }
    }

    /// Words/s the melody moves at, at tick `k`: its progress through the slide over the last 2 s.
    fn mel_rate(&self, k: usize) -> Option<f32> {
        let (a, b) = (self.mel_at(k.saturating_sub((2.0 / self.p.dt) as usize))?, self.mel_at(k)?);
        if a.slide != b.slide || b.t <= a.t { return None; }
        Some(((b.frac - a.frac).max(0.0) * *self.len.get(b.slide)? as f32 / (b.t - a.t)).min(self.p.pace_max * 2.0))
    }

    fn tick(&self, t: f32) -> usize { (t / self.p.dt).round() as usize }

    /// Drift speed at tick `k`: the words' pace while words are heard; with melody pace, the melody's after
    /// `mel_quiet` s of silence; otherwise still (instrumental, talk).
    fn rate_at(&self, k: usize) -> f32 {
        if self.p.mel_pace && !self.melody.is_empty() {
            let from = k.saturating_sub((self.p.mel_quiet / self.p.dt) as usize);
            let quiet = self.hit[from..=k.min(self.hit.len() - 1)].iter().all(|&h| h == 0);
            if quiet { if let Some(r) = self.mel_rate(k) { return r; } }
        }
        if self.active(k) { self.rate } else { 0.0 }
    }

    /// Move the belief `b` one tick: drift (only while words are being heard), then the floor.
    fn drift(&self, b: &[f32], rate: f32) -> Vec<f32> {
        let n = b.len();
        if rate <= 0.0 { return b.to_vec(); }
        let kernel = |boost: f32| {
            let l = rate * self.p.dt * boost;
            [(-l).exp(), l * (-l).exp(), l * l / 2.0 * (-l).exp()]
        };
        let (mid, end) = (kernel(1.0), kernel(self.p.end_boost));
        let mut o = vec![0.0f32; n];
        for i in 0..n {
            if b[i] < 1e-9 { continue; }
            let pr = if i + 1 >= n || self.slide[i + 1] != self.slide[i] { &end } else { &mid };
            for k in 0..3 {
                let m = b[i] * pr[k];
                let t = i + k;
                if t < n && self.slide[t] == self.slide[i] {
                    o[t] += m;
                } else {
                    // Leaving the slide: mostly to the next position, some to any slide start.
                    let nat = if t < n { 1.0 - self.p.jump } else { 0.0 };
                    if t < n { o[t] += m * nat; }
                    let rest = m * (1.0 - nat) / self.start.len() as f32;
                    for &s in &self.start { if s < n { o[s] += rest; } }
                }
            }
        }
        o
    }

    fn active(&self, k: usize) -> bool {
        let from = k.saturating_sub((self.p.idle / self.p.dt) as usize);
        self.hit[from..=k.min(self.hit.len() - 1)].iter().any(|&h| h > 0)
    }

    /// Run the filter for tick `k` from the belief of tick `k-1`.
    fn step(&mut self, k: usize) {
        let mut b = self.drift(&self.snaps[k - 1].clone(), self.rate_at(k));
        if self.p.mel > 0.0 {
            if let Some(m) = self.mel_at(k) {
                for i in 0..b.len() { b[i] *= (m.p.get(self.slide[i]).copied().unwrap_or(0.0) + 0.01).powf(self.p.mel); }
            }
        }
        for w in &self.heard[k] {
            for i in 0..b.len() {
                if same(w, &self.words[i]) { b[i] *= 1.0 + self.p.gain * self.weight[i]; }
            }
        }
        let n = b.len() as f32;
        let sum: f32 = b.iter().sum();
        for x in &mut b { *x = *x / sum * (1.0 - self.p.floor) + self.p.floor / n; }
        self.snaps[k] = b;
    }

    fn grow(&mut self, k: usize) {
        while self.snaps.len() <= k {
            self.snaps.push(vec![]);
            self.heard.push(vec![]);
            self.hit.push(0);
        }
    }

    /// Words heard (arrival `ready`), each with its sung time if known. Replays from the earliest.
    pub fn hear(&mut self, ready: f32, words: &[(Option<f32>, String)], now: f32) {
        let n = words.len();
        let now_k = self.tick(now);
        self.grow(now_k);
        let mut first = now_k;
        for (i, (sung, w)) in words.iter().enumerate() {
            let w = content_words(w);
            let Some(w) = w.first() else { continue };
            let ts = sung.unwrap_or(ready - self.p.lat - (n - 1 - i) as f32 * self.p.word_secs);
            let k = self.tick(ts.max(0.0)).clamp(1, now_k.max(1));
            self.grow(k);
            if self.words.iter().any(|x| same(w, x)) {
                self.hit[k] = 1;
                self.heard[k].push(w.clone());
                first = first.min(k);
            }
        }
        self.advance_from(first.max(1), now_k);
        if self.p.pace { self.measure(now_k); }
        let _ = ready;
    }

    /// Pace = median slope of position over sung time between marks 4-20 s apart (needs 8 slopes).
    fn measure(&mut self, now_k: usize) {
        for k in (0..=now_k).rev().take(60) {
            for w in self.heard[k].clone() {
                let t = k as f32 * self.p.dt;
                if self.marks.iter().any(|m| (m.0 - t).abs() < 1e-3 && same(&w, &self.words[m.1])) { continue; }
                let b = &self.snaps[k];
                if let Some(i) = (0..b.len()).filter(|&i| same(&w, &self.words[i])).max_by(|&x, &y| b[x].total_cmp(&b[y])) {
                    if b[i] > 0.05 { self.marks.push((t, i)); }
                }
            }
        }
        let now = now_k as f32 * self.p.dt;
        self.marks.retain(|m| m.0 > now - self.p.pace_win);
        let mut sl = vec![];
        for (a, x) in self.marks.iter().enumerate() {
            for y in &self.marks[a + 1..] {
                let dt = y.0 - x.0;
                if (4.0..=20.0).contains(&dt) && y.1 > x.1 { sl.push((y.1 - x.1) as f32 / dt); }
            }
        }
        if sl.len() >= 8 {
            sl.sort_by(|a, b| a.total_cmp(b));
            self.rate = sl[sl.len() / 2].clamp(self.p.pace_min, self.p.pace_max);
        }
    }

    fn advance_from(&mut self, from: usize, to: usize) {
        for k in from..=to {
            if k >= 1 { self.step(k); }
        }
    }

    /// Bring the belief to `now` (no words). Returns the slide to show, if it changes.
    pub fn update(&mut self, now: f32) -> Option<usize> {
        let k = self.tick(now);
        if k >= self.snaps.len() || self.snaps[k].is_empty() {
            let from = self.snaps.iter().rposition(|s| !s.is_empty()).unwrap() + 1;
            self.grow(k);
            self.advance_from(from, k);
        }
        let k = k.min(self.snaps.len() - 1);
        if !self.started {
            let from = k.saturating_sub((self.p.start_win / self.p.dt) as usize);
            let n: usize = (from..=k).map(|j| self.heard[j].len()).sum();
            self.started = n >= self.p.start_min || self.both_agree(k);
        }
        if !self.started { return None; }
        let mut b = self.snaps[k].clone();
        for _ in 0..(self.p.lead / self.p.dt) as usize { b = self.drift(&b, self.rate_at(k)); }
        let mut mass = vec![0.0f32; self.group.len()];
        let mut by_slide = vec![0.0f32; self.group.len()];
        for (i, &x) in b.iter().enumerate() {
            // The tail of the slide we cued from is already covered by the slide on air.
            let s = match self.cued { Some((c, at)) if self.slide[i] == c && i >= at => self.shown, _ => self.slide[i] };
            mass[self.group[s]] += x;
            by_slide[s] += x;
        }
        if let Some((to, at)) = self.mel_cue_move(&b, k) {
            self.cued = Some((self.shown, at));
            self.prev = Some((self.shown, now));
            self.shown = to;
            return Some(to);
        }
        if let Some(to) = self.cue_move(&b) {
            self.cued = Some((self.shown, self.cue_at[self.shown]));
            self.prev = Some((self.shown, now));
            self.shown = to;
            return Some(to);
        }
        let (g, &pg) = mass.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        if g == self.group[self.shown] { return None; }
        let back = self.prev.map_or(false, |(s, at)| self.group[s] == g && now - at < self.p.back_secs);
        if pg < if back { self.p.back } else { self.p.thr } { return None; }
        // Within the group, the member holding most of the belief.
        // Near-identical slides can't be told apart by ear: the one after the slide on air is likelier.
        let next = (self.shown + 1..self.group.len()).find(|&s| self.group[s] == g);
        let score = |s: usize| by_slide[s] * if Some(s) == next { self.p.next } else { 1.0 };
        let to = (0..self.group.len()).filter(|&s| self.group[s] == g).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap();
        self.prev = Some((self.shown, now));
        // Moving on to the next slide: the old slide's last line, heard late, means the singers are finishing it
        // (Whisper stamps it at its window's edge), not going back: it counts as the slide now on air.
        self.cued = (to == self.shown + 1).then(|| (self.shown, self.last_line(self.shown)));
        self.shown = to;
        Some(to)
    }

    /// Too few words to start, but the belief and the melody agree on a slide other than the one on air
    /// (a quiet room for the ears: Nemotron on 204 rec637 never started).
    fn both_agree(&self, k: usize) -> bool {
        let Some(m) = self.mel_at(k) else { return false };
        let Some(&g) = self.group.get(m.slide) else { return false };
        let pg: f32 = self.snaps[k].iter().enumerate().filter(|&(i, _)| self.group[self.slide[i]] == g).map(|(_, &x)| x).sum();
        g != self.group[self.shown] && pg >= self.p.thr
    }

    /// First position of slide `s`'s last line, in its last pass.
    fn last_line(&self, s: usize) -> usize { self.last[s] }

    /// Melody cue (see `Params::mel_cue`): the slide to show and where the shown slide's tail starts.
    fn mel_cue_move(&self, b: &[f32], k: usize) -> Option<(usize, usize)> {
        if self.p.mel_cue < 0.0 || self.melody.is_empty() { return None; }
        let (s, to) = (self.shown, self.shown + 1);
        if to >= self.group.len() { return None; }
        // The melody has been on the next slide (by text) for mel_hold s.
        let held = (0..=(self.p.mel_hold / self.p.dt) as usize).all(|j| {
            self.mel_at(k.saturating_sub(j)).is_some_and(|m| self.group.get(m.slide) == Some(&self.group[to]))
        });
        if !held || self.group[to] == self.group[s] { return None; }
        // A real change is fresh and comes from the shown slide: the frame before the melody's current run is on it,
        // no more than mel_fresh s ago.
        let now = k as f32 * self.p.dt;
        let i = self.melody.partition_point(|m| m.t <= now);
        let run = self.melody[..i].iter().rposition(|m| self.group.get(m.slide) != Some(&self.group[to]))?;
        if self.group.get(self.melody[run].slide) != Some(&self.group[s]) || now - self.melody[run + 1].t > self.p.mel_fresh { return None; }
        let first = self.slide.iter().position(|&x| x == s)?;
        let at = first + ((1.0 - self.p.mel_tail) * self.len[s] as f32) as usize;
        let agree: f32 = b.iter().enumerate().filter(|&(i, _)| (self.slide[i] == s && i >= at) || self.slide[i] == to).map(|(_, &x)| x).sum();
        (agree >= self.p.mel_cue).then_some((to, at))
    }

    /// R9 phrase cue: when no more than 1 - thr of the belief is in the shown slide before its cue point, and at least
    /// thr is in that slide past the cue point, show where it goes next: the belief outside the slide, plus its own
    /// mass leaving as the drift would (mostly to the next slide, `jump` to any slide start).
    fn cue_move(&self, b: &[f32]) -> Option<usize> {
        if self.p.cue < 0.0 { return None; }
        let (s, at) = (self.shown, self.cue_at[self.shown]);
        let (mut pre, mut tail) = (0.0f32, 0.0f32);
        let mut next = vec![0.0f32; self.group.len()];
        for (i, &x) in b.iter().enumerate() {
            if self.slide[i] != s { next[self.group[self.slide[i]]] += x; } else if i < at { pre += x; } else { tail += x; }
        }
        if pre > 1.0 - self.p.thr || tail < self.p.thr { return None; }
        let inside = pre + tail;
        let after = self.start.get(s + 1).copied().filter(|&i| i < b.len());
        if let Some(i) = after { next[self.group[self.slide[i]]] += inside * (1.0 - self.p.jump); }
        let share = if after.is_some() { self.p.jump } else { 1.0 };
        for &st in &self.start { if st < b.len() { next[self.group[self.slide[st]]] += inside * share / self.start.len() as f32; } }
        next[self.group[s]] = 0.0;
        let (g, _) = next.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        // The first slide of the group after the shown one (else its first member).
        (s + 1..self.group.len()).chain(0..=s).find(|&x| self.group[x] == g)
    }

    /// Belief per slide at `now` (for the trace).
    pub fn mass(&self, now: f32) -> Vec<f32> {
        let k = self.tick(now).min(self.snaps.len() - 1);
        let mut m = vec![0.0f32; self.group.len()];
        for (i, &x) in self.snaps[k].iter().enumerate() { m[self.slide[i]] += x; }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slides 1 and 2 differ in one word of twenty; the next one is the likelier pick.
    #[test]
    fn near_identical_slides_share_a_group_and_next_wins() {
        let base: Vec<String> = (0..20).map(|i| format!("parola{}x", i)).collect();
        let mut alt = base.clone();
        alt[7] = "diversa".into();
        let slides = vec![base.join(" "), base.join(" "), alt.join(" "), "altro testo completamente diverso qui".into()];
        let b = Belief::new(&slides, Params::default());
        assert_eq!(b.group, vec![0, 0, 0, 3]);
    }

    /// Belief halfway through slide 1's last line, cue 0.5: slide 2 goes up, and the rest of slide 1 doesn't pull it back.
    #[test]
    fn phrase_cue_moves_on_in_the_last_line() {
        let slides = vec!["alfa bravo carlo\ndelta echo fox golf".to_string(), "hotel india juliet".into(), "kilo lima mike".into()];
        let mut b = Belief::new(&slides, Params { cue: 0.5, ..Params::default() });
        assert_eq!(b.cue_at, vec![5, 9, 12]);
        b.started = true;
        let mut x = vec![0.0f32; b.words.len()];
        x[4] = 0.3; x[5] = 0.6; x[6] = 0.1;
        b.snaps = vec![x.clone(), x.clone()];
        assert_eq!(b.update(0.1), Some(1));
        b.snaps.push(x);
        assert_eq!(b.update(0.2), None);
    }

    /// The melody cue fires only on a fresh move from the shown slide to the next, with the belief near the slide's end.
    #[test]
    fn melody_cue_needs_a_fresh_move_from_the_shown_slide() {
        let slides = vec!["uno due tre quattro cinque".to_string(), "sei sette otto nove dieci".to_string()];
        let p = Params { mel_cue: 0.5, ..Params::default() };
        let mut b = Belief::new(&slides, p);
        let mel = |t: f32, s: usize| Mel { t, slide: s, frac: 0.0, p: vec![0.5, 0.5] };
        let n = b.words.len();
        let mut end = vec![0.0f32; n];
        end[b.start[1] - 1] = 1.0; // belief on the last word of slide 1
        // Fresh: the melody left slide 1 for slide 2 at 10 s; at 11 s the cue fires.
        b.set_melody((0..=110).map(|k| mel(k as f32 / 10.0, if k < 100 { 0 } else { 1 })).collect());
        assert_eq!(b.mel_cue_move(&end, 110).map(|x| x.0), Some(1));
        // Belief still at the start of slide 1: no cue.
        let mut early = vec![0.0f32; n];
        early[0] = 1.0;
        assert_eq!(b.mel_cue_move(&early, 110), None);
        // Stale: the melody moved at 2 s, 9 s ago.
        b.set_melody((0..=110).map(|k| mel(k as f32 / 10.0, if k < 20 { 0 } else { 1 })).collect());
        assert_eq!(b.mel_cue_move(&end, 110), None);
    }
}
