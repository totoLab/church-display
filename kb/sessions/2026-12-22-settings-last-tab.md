# 2026-12-22: Settings remembers its tab

- Settings used to always open on Temi. Now it opens on the last tab used on this PC, Generale the first time.
- The stored id is checked against `TABS`: a renamed or removed tab falls back to Generale instead of a blank page.
- The language-change reload (`churchdisplay-reopen` in sessionStorage) still wins over the stored tab.
- Check: `tests/ui/settings.spec.js` «Settings opens on the last tab used on this PC».
