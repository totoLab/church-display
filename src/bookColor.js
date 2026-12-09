// Automatic songbook colours: a fixed palette picked by hashing the name, so every PC and phone agrees without any setup.
const PALETTE = ['#2563eb', '#0d9488', '#7c3aed', '#c2410c', '#be185d', '#4d7c0f', '#0e7490', '#a16207'];
export const bookColor = (name, custom) => {
  if (custom) return custom;
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.codePointAt(0)) >>> 0;
  return PALETTE[h % PALETTE.length];
};
