// Pictures for the screens (theme backgrounds, logos) are drawn on a 4K screen at most. A bigger upload is scaled down
// before it is stored: a 6000 px photo costs memory on every screen and travels through the sync folder for nothing.
const MAX_SIDE = 3840;

/** Whether `blob` is (or, for a GIF, may be) a moving picture: drawing it on a canvas would keep only one frame. */
export async function isAnimated(blob) {
  if (blob.type === 'image/gif') return true;
  // APNG declares itself with an acTL chunk, animated WebP with ANIM, both before the picture data.
  const head = new TextDecoder('latin1').decode(await blob.slice(0, 65536).arrayBuffer());
  if (head.startsWith('RIFF')) return head.includes('ANIM');
  return head.slice(1, 4) === 'PNG' && head.includes('acTL');
}

/** `file`, or a copy scaled to fit MAX_SIDE (same format, so a PNG logo keeps its transparency). Animated and small images pass as they are. */
export async function fitImage(file) {
  try {
    if (await isAnimated(file)) return file;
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
