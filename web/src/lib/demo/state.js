/**
 * The demo's one database, kept in this browser's localStorage, and lookups every area uses. Every module
 * reads the same `db` binding from here; only this module replaces it (setDb), so nothing holds a stale copy.
 */
import {missing} from './util.js';
import {seed} from './seed.js';

const KEY = 'tableman_demo';

export let db;
export const photos = {}; // menu id, "hero" or "logo" -> object URL, kept in memory only

function load() {
  try {
    const stored = JSON.parse(localStorage.getItem(KEY));
    if (stored?.version === 1) return stored;
  } catch { /* start over */ }
  return seed();
}
export function save() {
  try { localStorage.setItem(KEY, JSON.stringify(db)); } catch { /* storage full or blocked: keep working in memory */ }
}
/** Loads the sample data on the first request. */
export const ready = () => { db ||= load(); };
/** Puts in a restored backup's data. */
export const setDb = data => { db = data; };
export const nextId = () => ++db.next;

/** Sets or, without a URL, removes a photo, freeing the one it replaces. */
export function setPhoto(key, url) {
  if (photos[key]) URL.revokeObjectURL(photos[key]);
  if (url) photos[key] = url;
  else delete photos[key];
}

/** Starts the demo again with fresh sample data. */
export function resetDemo() {
  localStorage.removeItem(KEY);
}

export const r = () => db.restaurant;

/** Leaves out the private guest token, as the server's staff views do. */
export const withoutToken = entry => { const view = {...entry}; delete view.public_token; return view; };

export function checkSlug(slug) {
  if (slug !== r().slug) throw missing('Restaurant not found');
}
export function checkTable(number) {
  if (!Number.isInteger(number) || number < 1 || number > r().tables_count) throw missing('Table not found');
}
export function findBy(list, id, what) {
  const found = list.find(entry => entry.id === Number(id));
  if (!found) throw missing(`${what} not found`);
  return found;
}
