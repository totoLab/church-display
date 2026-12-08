# Probabilistic follower: requirements (draft, 2026-12-08)

Replaces the rules in `spikes/autopilot/src/follow.rs` with a belief over where in the song the singing is.
Idea from church-slides' forward filter ([autopilot-research.md](autopilot-research.md), last section).
Product rules stay in CLAUDE.md "Autopilot"; this covers only the follower. Numbers marked *proposed* are not agreed yet.

## Goal
Fewer wrong moves and better timing than today's rules, with one model for every engine that outputs words.

## In scope
- One song: the one on air. Output: "show slide N", or nothing.
- Stays a spike, replayable on recordings. No app integration, no UI.

## Out of scope
Picking songs or verses, chords and melody, tempo estimation, talk detection beyond R7, training anything.

## Inputs
- The song's slides as text, with repeat markers (`x2`, `bis`).
- Timed words, `SECONDS<TAB>words`, as `--words` reads today. Words arrive late; only arrival time is known.
- The slide on air, including manual changes by the operator.

## Behaviour
- **R1 Positions.** The state is every content word of every slide, in song order; an `x2` slide has its words twice.
- **R2 Moves.** From a position the singing may stay, advance a few words, or, mainly at a slide's end, go to the start of
  any slide (next most likely; chorus return and song restart possible).
- **R3 Evidence.** Each heard word raises the positions it matches (the existing fuzzy match), weighted by how
  distinctive the word is. An unmatched word changes little: engines invent and mishear.
- **R4 Time.** With no words the belief drifts forward at the song's pace, so a missed line does not freeze it.
- **R5 Slide belief.** A slide's probability is the sum over its positions; slides with identical text are pooled.
- **R6 Switching.** Show another slide only when it holds at least 0.5 (*proposed*). Going back to the slide just left,
  within 4 s, needs 0.8 (*proposed*).
- **R7 Start.** No move before a phrase of the song has been heard (3 matched words, *proposed*), so talk and intros do nothing.
- **R8 Operator.** A manual slide change moves the whole belief to that slide's start; following continues from there.
- **R9 Anticipation.** Switch when the next slide is about to be sung, by a lead time that is one parameter.
- **R10 Suggest or move.** The follower reports the slide and its probability; whether the app moves or only suggests
  is the app's choice.

## Non-functional
- Pure Rust in the spike crate, no new dependency.
- Same words file in, same moves out (no randomness).
- One update under 10 ms on a song of 500 words.
- All tunable numbers in one `Params` struct.

## Acceptance
Scored on the same words files as T18/T19, plus one new measure: **share of time the wrong slide is on screen**
(counts how long a mistake lasts, which "wrong moves" does not).

Baseline to beat, Whisper GPU words, 11 copies, 52 changes (T19):

| Made | Within 5 s | Wrong moves |
|---|---|---|
| 49 | 33 | 8 |

Pass (*proposed*): at least 49 made, at least 36 within 5 s, at most 6 wrong moves, and a lower wrong-slide share than
`--bursts`. With Nemotron and Vosk words it must not be worse than today's default rules.

**Test data.** The 4 held-out copies have been looked at while tuning the rules, so they are no longer clean. Before
tuning, the user marks at least 4 more recordings (many unmarked copies exist), used only for the final check.

The rules stay in the code until the model passes.

## Open questions
1. Is a wrong move worse than a late one? Proposed: yes; when in doubt, stay.
2. Automatic moves or suggestions only in the first app version?
3. Add the reference-performance follower (T14) as a second kind of evidence later? Not in this version.
