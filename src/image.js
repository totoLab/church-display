// Pictures for the screens (theme backgrounds, logos) are drawn on a 4K screen at most. A bigger upload is scaled down
// before it is stored: a 6000 px photo costs memory on every screen and travels through the sync folder for nothing.
const MAX_SIDE = 3840;

/** `file`, or a copy scaled to fit MAX_SIDE (same format, so a PNG logo keeps its transparency). GIF and small images pass as they are. */
export async function fitImage(file) {
  if (file.type === 'image/gif') return file;
  try {
    const bmp = await createImageBitmap(file);
    const k = MAX_SIDE / Math.max(bmp.width, bmp.height);
    if (k >= 1) return (bmp.close(), file);
    const c = new OffscreenCanvas(Math.round(bmp.width * k), Math.round(bmp.height * k));
    c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height);
    bmp.close();
    return await c.convertToBlob({ type: file.type === 'image/png' || file.type === 'image/webp' ? file.type : 'image/jpeg', quality: 0.9 });
  } catch {
    return file; // can't decode here: let the core accept or refuse it
  }
}
