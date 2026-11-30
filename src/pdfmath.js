// Where a PDF page sits on a screen. Pure maths, shared by the renderer (pdf.js) and the controls (keys, preview drag,
// phone buttons), so every screen frames the page the same way at its own resolution.
//
// The view comes from the live state: { fit: 'fit'|'fill'|'width', zoom ≥ 1, cx, cy, trim } where (cx, cy) is the
// centre of the view as fractions of the box being shown (the trimmed box when `trim` is on, else the whole page).

export const ZOOM_STEP = 1.25;
export const MAX_ZOOM = 5; // same as the core's docs::MAX_ZOOM
export const FITS = ['fit', 'fill', 'width'];

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const FULL = [0, 0, 1, 1];

/** The view a page starts from: whole fit, centred, or the top of the page when fitting the width (as the core's reset). */
export const resetView = (fit) => ({ zoom: 1, cx: 0.5, cy: fit === 'width' ? 0 : 0.5 });

/**
 * Lay a page of `pw` × `ph` (PDF units) out on a `W` × `H` screen.
 * Returns the scale `s` (screen px per PDF unit), the shown box on screen (`left`, `top`, `cw`, `ch`) and where the
 * whole page's top-left corner lands (`ox`, `oy`; off screen when trimmed or zoomed).
 * A box bigger than the screen is clamped so its edges never come into view; a smaller one is centred.
 */
export function layout(W, H, pw, ph, crop, v) {
  const [x0, y0, x1, y1] = v.trim && crop ? crop : FULL;
  const bw = pw * (x1 - x0), bh = ph * (y1 - y0);
  const sx = W / bw, sy = H / bh;
  const s0 = v.fit === 'fill' ? Math.max(sx, sy) : v.fit === 'width' ? sx : Math.min(sx, sy);
  const s = s0 * clamp(v.zoom || 1, 1, MAX_ZOOM);
  const cw = bw * s, ch = bh * s;
  const left = cw <= W ? (W - cw) / 2 : clamp(W / 2 - v.cx * cw, W - cw, 0);
  const top = ch <= H ? (H - ch) / 2 : clamp(H / 2 - v.cy * ch, H - ch, 0);
  return { s, left, top, cw, ch, ox: left - x0 * pw * s, oy: top - y0 * ph * s };
}

/** The centre actually shown (after clamping), as fractions of the box: what to send so the state matches the screen. */
export const centre = (L, W, H) => ({ cx: clamp((W / 2 - L.left) / L.cw, 0, 1), cy: clamp((H / 2 - L.top) / L.ch, 0, 1) });

/** The part of the screen the box covers (what gets drawn). Empty if it is off screen. */
export function visible(L, W, H) {
  const x = Math.max(0, L.left), y = Math.max(0, L.top);
  return { x, y, w: Math.max(0, Math.min(W, L.left + L.cw) - x), h: Math.max(0, Math.min(H, L.top + L.ch) - y) };
}

/**
 * New view after zooming by `k` about the screen point (`X`, `Y`) (default: the centre), so the point under it stays put.
 * `frame` = { L, W, H } of the screen being pointed at; without one, the centre of the view is kept.
 */
export function zoomed(v, k, frame, X, Y) {
  const zoom = clamp((v.zoom || 1) * k, 1, MAX_ZOOM);
  if (!frame) return { zoom };
  const { L, W, H } = frame;
  X ??= W / 2;
  Y ??= H / 2;
  const kk = zoom / (v.zoom || 1);
  const fx = (X - L.left) / L.cw, fy = (Y - L.top) / L.ch; // the box point under (X, Y)
  return { zoom, cx: clamp((W / 2 - X) / (L.cw * kk) + fx, 0, 1), cy: clamp((H / 2 - Y) / (L.ch * kk) + fy, 0, 1) };
}

/** New centre after moving the content by (`dx`, `dy`) screen px (drag right = content follows the pointer). */
export function panned(frame, dx, dy) {
  const { L, W, H } = frame;
  const left = L.cw <= W ? L.left : clamp(L.left + dx, W - L.cw, 0);
  const top = L.ch <= H ? L.top : clamp(L.top + dy, H - L.ch, 0);
  return centre({ ...L, left, top }, W, H);
}
