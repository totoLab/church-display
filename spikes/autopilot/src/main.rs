//! Autopilot spike: listen to a song (WAV file or microphone) with Vosk and print which slide
//! the follower would put on air, and when. See README.md.

mod belief;
mod follow;

use follow::{Follower, Params};
use std::collections::BTreeSet;
use std::time::Instant;
use vosk::{DecodingState, Model, Recognizer};

struct Args {
    model: String,
    song: String,
    wav: Option<String>,
    mic: bool,
    free: bool,
    truth: Option<String>,
    quiet: bool,
    predict: bool,
    hints: Option<String>,
    words: Option<String>,
    bursts: bool,
    belief: bool,
    melody: Option<String>,
    trace: Option<String>,
    live: Option<String>,
}

fn usage() -> ! {
    eprintln!(
        "usage: autopilot-spike --model DIR --song FILE (--wav FILE | --mic) [--free] [--predict] [--hints FILE] [--truth FILE] [--quiet]\n\
         --free   no word list (open vocabulary), to compare\n\
         --words FILE  Whisper as the ears instead of Vosk (whisper-words.py), with --wav for the length; --model not needed\n\
         --belief  probabilistic follower (belief.rs) instead of the rules, with --words; env BELIEF=gain:8 style overrides, see belief.rs\n\
         --melody FILE  with --belief: refalign.py --dump output, the melody as a second ear (BELIEF mel=, melpace=)\n\
         --live RAW  with --belief: follow a recording as it grows (16 kHz mono s16le, research/live.sh), tailing --words and --melody\n\
         --trace FILE  with --belief: write one JSON line per 0.5 s for viz.py\n\
         --bursts  follower tuned for whole phrases at once (Whisper)\n\
         --hints FILE  background check results (whisper-hints.py): 'seconds<TAB>words' lines\n\
         --predict  also move on when a slide's predicted end has passed (see follow::Pace)\n\
         --truth  expected slide start times, one 'seconds slide' per line, to score the run"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args { model: String::new(), song: String::new(), wav: None, mic: false, free: false, truth: None, quiet: false, predict: false, hints: None, words: None, bursts: false, belief: false, trace: None, melody: None, live: None };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        match k.as_str() {
            "--model" => a.model = it.next().unwrap_or_else(|| usage()),
            "--song" => a.song = it.next().unwrap_or_else(|| usage()),
            "--wav" => a.wav = Some(it.next().unwrap_or_else(|| usage())),
            "--truth" => a.truth = Some(it.next().unwrap_or_else(|| usage())),
            "--mic" => a.mic = true,
            "--free" => a.free = true,
            "--quiet" => a.quiet = true,
            "--predict" => a.predict = true,
            "--bursts" => a.bursts = true,
            "--belief" => a.belief = true,
            "--melody" => a.melody = Some(it.next().unwrap_or_else(|| usage())),
            "--trace" => a.trace = Some(it.next().unwrap_or_else(|| usage())),
            "--words" => a.words = Some(it.next().unwrap_or_else(|| usage())),
            "--live" => a.live = Some(it.next().unwrap_or_else(|| usage())),
            "--hints" => a.hints = Some(it.next().unwrap_or_else(|| usage())),
            _ => usage(),
        }
    }
    if (a.model.is_empty() && a.words.is_none()) || a.song.is_empty() || [a.wav.is_some(), a.mic, a.live.is_some()].iter().filter(|&&x| x).count() != 1 {
        usage();
    }
    a
}

/// Slides separated by blank lines; `#` lines ignored; a leading `R:` marks the chorus.
fn load_song(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path).expect("read song");
    let mut slides = Vec::new();
    let mut cur = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            if !cur.is_empty() {
                slides.push(cur.join("\n"));
                cur.clear();
            }
        } else {
            cur.push(line.strip_prefix("R:").unwrap_or(line).trim().to_string());
        }
    }
    slides
}

/// Words of the song in the model's spelling. Vosk drops words missing from its vocabulary,
/// so report them: those can never be recognised.
fn word_list(model: &mut Model, slides: &[String]) -> (Vec<String>, Vec<String>) {
    let mut known = BTreeSet::new();
    let mut missing = BTreeSet::new();
    for s in slides {
        // Repeat markers are not sung; curly apostrophes (VideoPsalm) are elisions like straight ones.
        let s = follow::strip_repeat(s).replace('’', "'");
        for raw in s.split(|c: char| !(c.is_alphanumeric() || c == '\'')) {
            let w = raw.to_lowercase();
            if w.is_empty() {
                continue;
            }
            // Elisions: the vocabulary may have "dell'" + "anima", or "t" + "innalziamo" (the small
            // Italian model spells them as the bare letter), rather than "t'innalziamo".
            let parts: Vec<String> = match w.split_once('\'') {
                Some((a, b)) if model.find_word(&w).is_none() => {
                    let a = if model.find_word(&format!("{a}'")).is_some() { format!("{a}'") } else { a.to_string() };
                    vec![a, b.to_string()]
                }
                _ => vec![w.clone()],
            };
            for p in parts {
                if p.is_empty() {
                    continue;
                }
                if model.find_word(&p).is_some() {
                    known.insert(p);
                } else if let Some(full) = ["o", "e", "no", "re"].iter().map(|e| format!("{p}{e}")).find(|f| model.find_word(f).is_some()) {
                    // Lyrics drop endings ("eleviam", "adorazion", "passeran"): listen for the full word,
                    // the follower matches it back (`follow::same`).
                    known.insert(full);
                } else {
                    missing.insert(p);
                }
            }
        }
    }
    (known.into_iter().collect(), missing.into_iter().collect())
}

fn load_hints(path: &str) -> std::collections::VecDeque<(f32, String)> {
    let mut h: Vec<(f32, String)> = std::fs::read_to_string(path)
        .expect("read hints")
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let t = f.next()?.parse().ok()?;
            Some((t, f.next()?.to_string())) // a third column (sung times) is not used yet
        })
        .collect();
    h.sort_by(|a, b| a.0.total_cmp(&b.0));
    h.into()
}

/// `READY<TAB>words[<TAB>sung times]`: arrival time and each word with its sung time when the file has one.
fn load_timed(path: &str) -> Vec<(f32, Vec<(Option<f32>, String)>)> {
    let mut v: Vec<_> = std::fs::read_to_string(path).expect("read words").lines().filter_map(parse_timed).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

fn parse_timed(l: &str) -> Option<(f32, Vec<(Option<f32>, String)>)> {
    let mut f = l.split('\t');
    let ready: f32 = f.next()?.parse().ok()?;
    let words: Vec<&str> = f.next()?.split_whitespace().collect();
    let sung: Vec<f32> = f.next().map(|s| s.split_whitespace().filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let ws = words.iter().enumerate().map(|(i, w)| (sung.get(i).copied().filter(|_| sung.len() == words.len()), w.to_string())).collect();
    Some((ready, ws))
}

/// Live: the complete lines appended to `path` since byte `pos` (the file may not exist yet).
fn tail(path: &str, pos: &mut u64) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return vec![] };
    let mut s = String::new();
    if f.seek(SeekFrom::Start(*pos)).is_err() || f.read_to_string(&mut s).is_err() { return vec![]; }
    let Some(end) = s.rfind('\n') else { return vec![] };
    *pos += end as u64 + 1;
    s[..end].lines().map(String::from).collect()
}

/// Live: seconds recorded so far in a 16 kHz mono s16le file.
fn recorded(path: &str) -> f32 { std::fs::metadata(path).map_or(0.0, |m| m.len() as f32 / 32000.0) }

fn run_belief(args: &Args, slides: &[String], words_file: &str) {
    let live = args.live.as_deref();
    let mut words: std::collections::VecDeque<_> = if live.is_some() { Default::default() } else { load_timed(words_file).into() };
    let mut secs = match live {
        Some(_) => f32::INFINITY,
        None => {
            let reader = hound::WavReader::open(args.wav.as_deref().expect("--words needs --wav (for the length)")).expect("open wav");
            reader.duration() as f32 / reader.spec().sample_rate as f32
        }
    };
    let (mut words_pos, mut mel_pos) = (0u64, 0u64);
    let truth = args.truth.as_deref().map(load_truth).unwrap_or_default();
    let mut trace = args.trace.as_ref().map(|p| std::fs::File::create(p).expect("create trace"));
    if let Some(f) = trace.as_mut() {
        use std::io::Write;
        let texts: Vec<String> = slides.iter().map(|s| format!("{:?}", s)).collect();
        writeln!(f, "{{\"song\":[{}],\"secs\":{},\"truth\":[{}]}}", texts.join(","), if secs.is_finite() { secs } else { 0.0 },
            truth.iter().map(|(t, s)| format!("[{t},{s}]")).collect::<Vec<_>>().join(",")).unwrap();
    }
    let mut b = belief::Belief::new(slides, belief::Params::from_env());
    if let Some(m) = &args.melody { b.set_melody(if live.is_some() { vec![] } else { belief::load_melody(m) }); }
    let mut events = Vec::new();
    println!("{:7.2}s  >>> slide 1 (start)", 0.0);
    let (mut t, mut heard, mut slow) = (0.1f32, Vec::<String>::new(), 0f32);
    let (mut grew, mut last_len) = (Instant::now(), 0.0f32);
    while t <= secs + 5.0 {
        if let Some(raw) = live {
            // Wait for the audio to reach t; the recording stopping for 3 s ends the run.
            loop {
                let now = recorded(raw);
                if now > last_len { (grew, last_len) = (Instant::now(), now); }
                if now >= t { break; }
                if grew.elapsed().as_secs_f32() > 3.0 { secs = last_len; break; }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if !secs.is_finite() {
                words.extend(tail(words_file, &mut words_pos).iter().filter_map(|l| parse_timed(l)));
                if let Some(m) = &args.melody { b.add_melody(tail(m, &mut mel_pos).iter().filter_map(|l| belief::parse_mel(l))); }
            } else { break; }
        }
        while words.front().is_some_and(|h| h.0 <= t) {
            let (ready, ws) = words.pop_front().unwrap();
            heard.extend(ws.iter().map(|w| w.1.clone()));
            let c = Instant::now();
            b.hear(ready, &ws, t);
            slow = slow.max(c.elapsed().as_secs_f32());
        }
        let c = Instant::now();
        let moved = b.update(t);
        slow = slow.max(c.elapsed().as_secs_f32());
        if let Some(to) = moved {
            println!("{t:7.2}s  >>> slide {}", to + 1);
            events.push((t, to));
        }
        if let Some(f) = trace.as_mut() {
            if (t * 10.0).round() as i64 % 5 == 0 {
                use std::io::Write;
                let truth_now = truth.iter().rev().find(|x| x.0 <= t).map(|x| x.1 as i64).unwrap_or(-1);
                let probs: Vec<String> = b.mass(t).iter().map(|x| format!("{x:.3}")).collect();
                let hw: Vec<String> = heard.drain(..).map(|w| format!("{w:?}")).collect();
                let mel = b.melody_at(t).map_or("null".into(), |m| format!("{{\"slide\":{},\"frac\":{:.3},\"p\":[{}]}}", m.slide, m.frac,
                    m.p.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(",")));
                writeln!(f, "{{\"t\":{t:.1},\"shown\":{},\"truth\":{truth_now},\"p\":[{}],\"words\":[{}],\"moved\":{},\"mel\":{mel}}}",
                    b.shown, probs.join(","), hw.join(","), moved.is_some()).unwrap();
            }
        }
        t += 0.1;
    }
    println!("slowest update {:.1} ms", slow * 1000.0);
    if !truth.is_empty() {
        score(&truth, &events);
        wrong_share(slides, &truth, &events, secs);
    }
}

/// Share of the recording with a slide on screen that differs (in text) from the marked one.
fn wrong_share(slides: &[String], truth: &[(f32, usize)], events: &[(f32, usize)], secs: f32) {
    let key = |i: usize| follow::content_words(follow::strip_repeat(&slides[i]));
    let (mut wrong, mut shown, mut ev, mut t) = (0, 0usize, events.iter().peekable(), 0.0f32);
    let steps = (secs * 10.0) as usize;
    for _ in 0..steps {
        while ev.peek().is_some_and(|e| e.0 <= t) { shown = ev.next().unwrap().1; }
        let tr = truth.iter().rev().find(|x| x.0 <= t).map(|x| x.1).unwrap_or(0);
        if key(tr) != key(shown) { wrong += 1; }
        t += 0.1;
    }
    println!("wrong slide on screen {:.1}% of {secs:.0} s", 100.0 * wrong as f32 / steps.max(1) as f32);
}

fn load_truth(path: &str) -> Vec<(f32, usize)> {
    std::fs::read_to_string(path)
        .expect("read truth")
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
        })
        .collect()
}

struct Run {
    follower: Follower,
    pace: follow::Pace,
    events: Vec<(f32, usize)>,
    last_partial: String,
    quiet: bool,
    predict: bool,
    /// Background check results not yet available, in time order: (available at, words).
    hints: std::collections::VecDeque<(f32, String)>,
    /// Last change of slide: (time, slide left), so an old hint window can't send it back.
    last_change: (f32, Option<usize>),
    /// An end-of-slide change held back until the last line should be over: (show at, change).
    pending: Option<(f32, follow::Advance)>,
}

/// `EndOfSlide` knows the last line has started (2 content words left) but not when it ends: the
/// change is shown when those words should have been sung at the slide's pace, minus LEAD (0: the
/// user found 1 s early still too early), never more than MAX_HOLD after it fired.
/// Words of the new slide show it at once.
const LEAD: f32 = 0.0;
/// Seconds after a change during which a hint may not return to the slide just left.
const HINT_GUARD: f32 = 10.0;
const MAX_HOLD: f32 = 5.0;

/// Seconds past the predicted end before `--predict` moves on, and the share of the slide that must
/// have been heard (with its own pace) for the prediction to be trusted.
const PREDICT_GRACE: f32 = 1.5;
const PREDICT_MIN_SHARE: f32 = 0.4;

impl Run {
    fn feed(&mut self, rec: &mut Recognizer, chunk: &[i16], t: f32) {
        self.recognise(rec, chunk, t);
        while self.hints.front().is_some_and(|h| h.0 <= t) {
            let (_, text) = self.hints.pop_front().unwrap();
            let (at, left) = self.last_change;
            let forbid = left.filter(|_| t - at < HINT_GUARD);
            let partial = follow::content_words(&self.last_partial).len();
            if !self.quiet {
                println!("{t:7.2}s  hint     {text}");
            }
            let a = self.follower.hint(&text, forbid, partial);
            if a.is_some() {
                self.pending = None;
            }
            self.note(a, t);
        }
        self.tick(t);
    }

    /// Held-back changes and `--predict` moves, once per chunk.
    fn tick(&mut self, t: f32) {
        if let Some((at, a)) = self.pending {
            if t >= at || (self.follower.current == a.to && self.follower.progress().0 > 0) {
                self.pending = None;
                self.show(a, t);
            }
        }
        if self.predict && self.pending.is_none() && !self.follower.frozen {
            let due = self.pace.predict().filter(|e| {
                e.own_pace && e.sung as f32 >= PREDICT_MIN_SHARE * e.total as f32 && t > e.at + PREDICT_GRACE
            });
            if due.is_some() {
                let a = self.follower.predicted_end(follow::content_words(&self.last_partial).len());
                self.note(a, t);
            }
        }
    }

    /// Whisper's words (whisper-words.py) fed as if they were Vosk final results.
    fn feed_words(&mut self, words: &mut std::collections::VecDeque<(f32, String)>, t: f32) {
        let young = !self.events.is_empty() && t - self.last_change.0 < self.follower.params.dwell;
        self.follower.frozen = young || self.pending.is_some();
        while words.front().is_some_and(|h| h.0 <= t) {
            let (_, text) = words.pop_front().unwrap();
            if !self.quiet {
                println!("{t:7.2}s  final    {text}");
            }
            let a = self.follower.finalize(&text);
            self.note(a, t);
        }
        self.tick(t);
    }

    fn recognise(&mut self, rec: &mut Recognizer, chunk: &[i16], t: f32) {
        match rec.accept_waveform(chunk) {
            Ok(DecodingState::Finalized) => {
                let text = rec.result().single().map(|r| r.text.to_string()).unwrap_or_default();
                if !self.quiet && !text.is_empty() {
                    println!("{t:7.2}s  final    {text}");
                }
                let a = self.follower.finalize(&text);
                self.note(a, t);
                if !self.quiet && !text.is_empty() {
                    let (pos, len) = self.follower.progress();
                    let guess = match self.pace.predict() {
                        Some(e) => format!(
                            " · {:.0}% sung · ends ≈ {:.1}s (in {:.0}s, {:.1} s/word{})",
                            100.0 * e.sung as f32 / e.total.max(1) as f32,
                            e.at,
                            (e.at - t).max(0.0),
                            e.secs_per_word,
                            if e.own_pace { "" } else { ", song pace" }
                        ),
                        None => String::new(),
                    };
                    let rank: Vec<String> = self.follower.ranking().iter().filter(|r| r.1 > 0.0).take(3)
                        .map(|(j, sc)| format!("{} {sc:.1}", j + 1)).collect();
                    let rank = if rank.is_empty() { String::new() } else { format!(" · rank {}", rank.join(" > ")) };
                    println!("           at {pos}/{len} of slide {}{guess}{rank}", self.follower.current + 1);
                }
                self.last_partial.clear();
            }
            Ok(_) => {
                let text = rec.partial_result().partial.to_string();
                if text != self.last_partial {
                    if !self.quiet && !text.is_empty() {
                        println!("{t:7.2}s  partial  {text}");
                    }
                    let a = self.follower.partial(&text);
                    self.note(a, t);
                    self.last_partial = text;
                }
            }
            Err(e) => eprintln!("vosk: {e}"),
        }
    }

    fn note(&mut self, a: Option<follow::Advance>, t: f32) {
        // Prediction made before this result, to compare with what the follower did.
        let before = self.pace.predict();
        self.pace.update(t, self.follower.current, self.follower.sung());
        let Some(a) = a else { return };
        if a.rule == follow::Rule::Repeat {
            println!("{t:7.2}s  ... slide {} again (repeat)", a.to + 1);
            return;
        }
        // A newer decision replaces a change still held back.
        self.pending = None;
        if let Some(e) = before {
            println!("           (slide was predicted to end at {:.1}s: {:+.1}s from this decision)", e.at, e.at - t);
            let hold = (e.secs_per_word * Params::default().end_remaining as f32 - LEAD).clamp(0.0, MAX_HOLD);
            if a.rule == follow::Rule::EndOfSlide && hold > 0.05 {
                println!("{t:7.2}s  last line: slide {} in {hold:.1}s", a.to + 1);
                self.pending = Some((t + hold, a));
                return;
            }
        }
        self.show(a, t);
    }

    fn show(&mut self, a: follow::Advance, t: f32) {
        self.last_change = (t, self.events.last().map(|e| e.1).or(Some(0)).filter(|&s| s != a.to));
        println!("{t:7.2}s  >>> slide {} ({:?})", a.to + 1, a.rule);
        self.events.push((t, a.to));
    }
}

fn main() {
    let args = parse_args();
    vosk::set_log_level(vosk::LogLevel::Error);
    let slides = load_song(&args.song);
    println!("song: {} slides", slides.len());

    if let (true, Some(words_file)) = (args.belief, &args.words) {
        run_belief(&args, &slides, words_file);
        return;
    }
    if let Some(words_file) = &args.words {
        let mut words = load_hints(words_file);
        let wav = args.wav.as_deref().expect("--words needs --wav (for the length)");
        let reader = hound::WavReader::open(wav).expect("open wav");
        let secs = reader.duration() as f32 / reader.spec().sample_rate as f32;
        let mut run = Run { follower: Follower::new(&slides, if args.bursts { Params::bursts() } else { Params::default() }), pace: Default::default(), events: Vec::new(), last_partial: String::new(), quiet: args.quiet, predict: args.predict, pending: None, hints: Default::default(), last_change: (0.0, None) };
        println!("{:7.2}s  >>> slide 1 (start)", 0.0);
        let mut t = 0.1;
        while t <= secs + 5.0 {
            run.feed_words(&mut words, t);
            t += 0.1;
        }
        if let Some(truth) = &args.truth {
            let truth = load_truth(truth);
            score(&truth, &run.events);
            wrong_share(&slides, &truth, &run.events, secs);
        }
        return;
    }

    let t0 = Instant::now();
    let mut model = Model::new(args.model.as_str()).expect("load model");
    println!("model loaded in {:.1}s", t0.elapsed().as_secs_f32());

    let (words, missing) = word_list(&mut model, &slides);
    println!("word list: {} words, {} not in the model's vocabulary {:?}", words.len(), missing.len(), missing);

    let make_rec = |rate: f32| -> Recognizer {
        let rec = if args.free {
            Recognizer::new(&model, rate)
        } else {
            let mut grammar = words.clone();
            grammar.push("[unk]".into());
            Recognizer::new_with_grammar(&model, rate, &grammar)
        };
        rec.expect("create recognizer (does the model support a word list?)")
    };

    let mut run = Run { follower: Follower::new(&slides, Params::default()), pace: Default::default(), events: Vec::new(), last_partial: String::new(), quiet: args.quiet, predict: args.predict, pending: None, hints: args.hints.as_deref().map(load_hints).unwrap_or_default(), last_change: (0.0, None) };
    println!("{:7.2}s  >>> slide 1 (start)", 0.0);

    if let Some(wav) = &args.wav {
        let mut reader = hound::WavReader::open(wav).expect("open wav");
        let spec = reader.spec();
        assert!(spec.channels == 1 && spec.bits_per_sample == 16, "need 16-bit mono WAV (ffmpeg -ac 1 -ar 16000 -sample_fmt s16)");
        let rate = spec.sample_rate as f32;
        let samples: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
        let mut rec = make_rec(rate);
        rec.set_partial_words(false);
        let step = (rate * 0.1) as usize; // 100 ms chunks, like a live stream
        let t1 = Instant::now();
        for (i, chunk) in samples.chunks(step).enumerate() {
            run.feed(&mut rec, chunk, (i * step + chunk.len()) as f32 / rate);
        }
        let text = rec.final_result().single().map(|r| r.text.to_string()).unwrap_or_default();
        let a = run.follower.finalize(&text);
        run.note(a, samples.len() as f32 / rate);
        let audio = samples.len() as f32 / rate;
        println!("processed {audio:.1}s of audio in {:.1}s ({:.0}x real time)", t1.elapsed().as_secs_f32(), audio / t1.elapsed().as_secs_f32());
    } else {
        mic::run(&make_rec, &mut run);
    }

    if let Some(truth) = &args.truth {
        score(&load_truth(truth), &run.events);
    }
}

/// For each expected slide change, when did the follower make it? Negative = before the new
/// slide's first word (the goal), positive = late.
fn score(truth: &[(f32, usize)], events: &[(f32, usize)]) {
    println!("\nexpected  slide  follower   delta");
    let mut ok = 0;
    let mut from = 0.0f32;
    // The first slide is on air from the start: nothing to score.
    for (i, &(t, slide)) in truth.iter().enumerate().skip(1) {
        let until = truth.get(i + 1).map(|x| x.0).unwrap_or(f32::MAX);
        // The first switch to this slide after the previous slide started and before the next one does.
        let hit = events.iter().find(|&&(et, es)| es == slide && et > from && et < until);
        match hit {
            Some(&(et, _)) => {
                ok += 1;
                println!("{t:7.2}s  {:>5}  {et:7.2}s  {:+6.2}s", slide + 1, et - t);
            }
            None => println!("{t:7.2}s  {:>5}  missed", slide + 1),
        }
        from = t;
    }
    let wrong = events.len().saturating_sub(ok);
    println!("{ok}/{} changes made, {wrong} extra or wrong", truth.len().saturating_sub(1));
}

#[cfg(feature = "mic")]
mod mic {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    pub fn run(make_rec: &dyn Fn(f32) -> Recognizer, run: &mut Run) {
        let host = cpal::default_host();
        let dev = host.default_input_device().expect("no input device");
        let cfg = dev.default_input_config().expect("input config");
        let rate = cfg.sample_rate().0 as f32;
        let ch = cfg.channels() as usize;
        println!("listening on {} ({rate} Hz, {ch} ch). Ctrl C to stop.", dev.name().unwrap_or_default());
        let (tx, rx) = std::sync::mpsc::channel::<Vec<i16>>();
        let err = |e| eprintln!("audio: {e}");
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(
                &cfg.into(),
                move |d: &[f32], _: &_| {
                    let _ = tx.send(d.chunks(ch).map(|f| (f[0] * i16::MAX as f32) as i16).collect());
                },
                err,
                None,
            ),
            cpal::SampleFormat::I16 => dev.build_input_stream(
                &cfg.into(),
                move |d: &[i16], _: &_| {
                    let _ = tx.send(d.chunks(ch).map(|f| f[0]).collect());
                },
                err,
                None,
            ),
            f => panic!("unsupported sample format {f:?}"),
        }
        .expect("open input stream");
        stream.play().expect("start stream");
        let mut rec = make_rec(rate);
        let start = Instant::now();
        for chunk in rx {
            run.feed(&mut rec, &chunk, start.elapsed().as_secs_f32());
        }
    }
}

#[cfg(not(feature = "mic"))]
mod mic {
    use super::*;
    pub fn run(_: &dyn Fn(f32) -> Recognizer, _: &mut Run) {
        eprintln!("built without the `mic` feature: cargo run --features mic");
        std::process::exit(2)
    }
}
