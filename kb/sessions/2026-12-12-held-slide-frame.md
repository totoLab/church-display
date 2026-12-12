# 2026-12-12 — Slide frame under Schermo vuoto

Bug: with preview off, Next while the screen was blank moved the slide but the list showed no frame (SlideList's `.cur`
required `!live.blank && !live.logo`), so un-blanking showed an unannounced slide.
Fix: `.cur` follows `live.index` whenever the list shows what's on air; a `.held` modifier (dashed border, no fill)
marks it while blank/logo, tagged «NASCOSTA» (HIDDEN); «IN ONDA» stays only for slides really on screen. Test in `tests/ui/operator.spec.js`.
