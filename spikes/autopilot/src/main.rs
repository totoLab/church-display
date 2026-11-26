//! Autopilot spike: listen to a song (WAV file or microphone) with Vosk and print which slide
//! the follower would put on air, and when. See README.md.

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
}

fn usage() -> ! {
    eprintln!(
        "usage: autopilot-spike --model DIR --song FILE (--wav FILE | --mic) [--free] [--truth FILE] [--quiet]\n\
         --free   no word list (open vocabulary), to compare\n\
         --truth  expected slide start times, one 'seconds slide' per line, to score the run"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args { model: String::new(), song: String::new(), wav: None, mic: false, free: false, truth: None, quiet: false };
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
            _ => usage(),
        }
    }
    if a.model.is_empty() || a.song.is_empty() || (a.wav.is_none() == !a.mic) {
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
        for raw in s.split(|c: char| !(c.is_alphanumeric() || c == '\'')) {
            let w = raw.to_lowercase();
            if w.is_empty() {
                continue;
            }
            // Elisions: the vocabulary may have "dell'" + "anima" rather than "dell'anima".
            let parts: Vec<String> = match w.split_once('\'') {
                Some((a, b)) if model.find_word(&w).is_none() => vec![format!("{a}'"), b.to_string()],
                _ => vec![w.clone()],
            };
            for p in parts {
                if p.is_empty() {
                    continue;
                }
                if model.find_word(&p).is_some() {
                    known.insert(p);
                } else {
                    missing.insert(p);
                }
            }
        }
    }
    (known.into_iter().collect(), missing.into_iter().collect())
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
    events: Vec<(f32, usize)>,
    last_partial: String,
    quiet: bool,
}

impl Run {
    fn feed(&mut self, rec: &mut Recognizer, chunk: &[i16], t: f32) {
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
                    println!("           at {pos}/{len} of slide {}", self.follower.current + 1);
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
        if let Some(a) = a {
            if a.rule == follow::Rule::Repeat {
                println!("{t:7.2}s  ... slide {} again (repeat)", a.to + 1);
            } else {
                println!("{t:7.2}s  >>> slide {} ({:?})", a.to + 1, a.rule);
                self.events.push((t, a.to));
            }
        }
    }
}

fn main() {
    let args = parse_args();
    vosk::set_log_level(vosk::LogLevel::Error);
    let slides = load_song(&args.song);
    println!("song: {} slides", slides.len());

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

    let mut run = Run { follower: Follower::new(&slides, Params::default()), events: Vec::new(), last_partial: String::new(), quiet: args.quiet };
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
