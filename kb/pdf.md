# PDF display

A PDF is one more kind of live content: `kind: "pdf"`, one slide per page (label = page number, no text), so Next/Prev/
Goto, the slide list and the phone work as for songs. Design and decisions: PLAN.md "PDF display", kb/decisions.md.

## Where things live
- **Core** (`src-tauri/src/docs.rs`): `docs/` next to `assets/` in the app data folder, **never synced** (sync copies
  `assets/` both ways, so a PDF there would reach every PC). `docs/<sha256>.pdf`, `docs/<sha256>/<page>.jpg`
  thumbnails (1-based), `docs/index.json` (name, pages, per-page ink boxes, fit, trim, last used). The core never parses
  PDF: pdf.js measures the file in the operator window and sends the results.
- **Live state**: `pdf: { hash, fit, zoom, cx, cy, trim, crops }` (`docs::PdfView`). Always serialized, `null` included:
  clients `Object.assign` the state, so a key left out would keep the old PDF on screen.
  Commands `show_doc { hash, page? }` and `pdf_view { fit?, zoom?, cx?, cy?, trim? }`. A page change resets the view
  (zoom 1, centred, or the top of the page in "width"); fit and trim are remembered per document.
- **Frontend**: `src/pdfmath.js` (pure layout maths, shared by renderer and controls), `src/pdf.js` (pdf.js wrapper:
  `PageView`, `prerender`, `analyze`), `src/PdfPage.svelte`, `src/DocsPanel.svelte`. Thumbnails in `SlideList.svelte`.
- **API**: `GET/POST /api/docs`, `POST /api/docs/file` (raw bytes; answers `{hash, doc}`, `doc` set when already known),
  `GET /api/docs/{hash}/file`, `GET/POST /api/docs/{hash}/thumb/{page}`, `POST /api/docs/ready`, `POST /api/docs/{hash}/delete`.

## Preview and page list
`GET /api/preview?doc=<hash>` lays a document out off air (it doesn't touch "last used"). `SlideList` draws the thumbnail
grid for it (`item.hash`) as for the PDF on air. Each panel closes the preview if its document disappears (`ondocs`).
The grid is `minmax(max(min(220px, 100%), 50% - 6px), 1fr)`: two columns at most, one when the list is under ~450 px.

## How a page is drawn
- (`cx`, `cy`) is the centre of the view as fractions of the shown box (the trimmed box when trim is on). Each screen
  computes its own layout from it (`layout()` in `pdfmath.js`), clamping so page edges never come into view when the
  page is bigger than the screen: the projector and the 16:9 preview frame the page the same way.
- Only the visible part of the page is drawn, into a canvas the size of that part (`visible()`), with the pdf.js
  viewport offset. Reason: pdf.js fills the **whole canvas** with white before drawing (`beginDrawing`), so a
  screen-sized canvas would paint the letterbox white. It also keeps a 5× zoom as cheap as 1×.
- Zoom/pan answer at once with a CSS transform of the canvas on screen (`PageView.morph`), then redraw sharp ~90 ms
  after the input settles (into a new canvas, swapped in when done, so there is never a half-drawn page).
- The projector pre-renders the next page at its reset view (`prerender`, keyed by everything the drawing depends on).
- pdf.js (~560 kB + 1.3 MB worker) is imported dynamically: phones never download it. Its fonts, cmaps, wasm decoders and
  ICC profiles are served from `/pdfjs/` (copied by the `pdfjs-data` plugin in `vite.config.js`): never a CDN.

## Import
`analyze()` renders each page at ≤640×640 for the thumbnail and finds the ink box on that render: the paper colour is the
second-lowest of the four corners per channel (one inked corner doesn't fool it), ink = summed channel difference > 60,
padded 2%. Less than 3% to gain on both axes → no trim for that page. Order: upload the file (the core dedups by hash) →
measure → `POST /api/docs` → thumbnails → `ready` (clients reload the list). If pdf.js can't read it (damaged,
password), the stored file is deleted again (`delete` removes files even when the document never made the list).

## Gotchas
- **Tauri drag-and-drop**: Tauri 2 windows catch file drops natively by default, and the webview never sees HTML5
  `drop` events. `"dragDropEnabled": false` on the main window in `tauri.conf.json`.
- **pdf.js 6**: `PDFDocumentProxy` has no `destroy()` any more; destroy the loading task (`getDocument(...)`) instead.
- **Svelte dev warning** `state_proxy_equality_mismatch` at startup comes from pdf.js's own feature detection calling
  `Array.prototype.includes` (Svelte's dev build patches it). Harmless; dev only.
- A Svelte `onwheel` attribute can't `preventDefault` reliably; the preview uses an attachment with `{ passive: false }`.
- WebKitGTK won't start headless in the cloud container (even a static page hangs under Xvfb), so the Linux-webview
  check of pdf.js has to be done on a real desktop (`tools/wk-shot.py`).

## Testing
Synthetic PDFs: print an HTML file with the headless Chromium (`chrome-headless-shell --no-sandbox --print-to-pdf=x.pdf
file:///…/doc.html`). Never use real documents in tests. On the throwaway instance (kb/debugging.md §2b), Playwright's
`setInputFiles('input[type=file]', …)` drives the import; a drop can be faked with a `DataTransfer` built in the page and
`dispatchEvent('…', 'drop', { dataTransfer })`.
