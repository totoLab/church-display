// Synthetic library for the UI checks (never samples/): one songbook, a small Bible.
import { api } from './core.js';

const song = (title, number, texts) => ({ id: '', title, book: 'Raccolta UI', number, sections: texts.map((text, i) => ({ label: `S${i + 1}`, text })) });

export default async function seed() {
  if ((await api('/api/songs?q=Primo canto')).length) return;
  await api('/api/songs', song('Primo canto', 1, ['prima strofa uno', 'seconda strofa uno', 'terza strofa uno']));
  await api('/api/songs', song('Secondo canto', 2, ['prima strofa due', 'seconda strofa due']));
  await api('/api/songs', song('Terzo canto', 3, ['unica strofa tre']));
  const books = [[19, 'Salmi'], [43, 'Giovanni']].map(([nr, name]) => ({
    nr, name, chapters: [1, 2, 3].map((chapter) => ({ chapter, verses: Array.from({ length: 20 }, (_, i) => ({ verse: i + 1, text: `${name} ${chapter}:${i + 1} testo di prova` })) })),
  }));
  await api('/api/bibles', JSON.stringify({ translation: 'Prova UI', books }));
}
