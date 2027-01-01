/** The menu: dishes, their photos and barcodes, and the menu's languages (menu.rs). */
import {bad, Fail, int, invalid, missing, OK, trimmed} from './util.js';
import {db, findBy, nextId, photos, setPhoto} from './state.js';

// Menu languages, as menu.rs keeps them.
const LANGUAGES = [['de', 'Deutsch'], ['en', 'English'], ['es', 'Español'], ['fr', 'Français'], ['it', 'Italiano'], ['ja', '日本語'],
  ['ko', '한국어'], ['nl', 'Nederlands'], ['pt', 'Português'], ['ru', 'Русский'], ['tr', 'Türkçe'], ['zh-Hans', '简体中文'], ['zh-Hant', '繁體中文'], ['ar', 'العربية']];
export function languagesView() {
  const stored = db.languages || {base: 'en', extra: [], categories: {}};
  const names = Object.fromEntries([stored.base, ...stored.extra].map(code => [code, LANGUAGES.find(([c]) => c === code)?.[1] || code]));
  return {...stored, names};
}

export const menuItems = () => [...db.menu].sort((a, b) => a.position - b.position || a.id - b.id)
  .map(item => ({translations: {}, ...item, photo_url: photos[item.id] || null}));

function validItem(fields, id = null) {
  const name = trimmed(fields.name), price = int(fields.price);
  if (!name || name.length > 120 || !(price >= 0 && price <= 10000000000)) throw invalid();
  const text = (value, max) => { const t = (value || '').trim(); if (t.length > max) throw invalid(); return t; };
  const valid = {name, price, description: text(fields.description, 500), category: text(fields.category, 100), allergens: text(fields.allergens, 500)};
  // The barcode, scanned at the self-checkout: left out, it stays as it is (menu.rs).
  if (typeof fields.barcode === 'string') {
    const code = fields.barcode.trim();
    if (code.length > 64 || /[^\x21-\x7e]/.test(code)) throw bad('A barcode has up to 64 letters and digits, without spaces.');
    const other = code && db.menu.find(item => item.barcode === code && item.id !== id);
    if (other) throw bad(`${other.name} already has this barcode.`);
    valid.barcode = code || null;
  }
  return valid;
}

export function photoUrl(form) {
  const file = form instanceof FormData ? form.get('photo') : null;
  if (!file?.size) throw bad('Choose an image');
  if (!['image/jpeg', 'image/png'].includes(file.type)) throw bad('Use a JPEG or PNG image');
  if (file.size > 5 * 1024 * 1024) throw new Fail(413, 'Image must be under 5 MB');
  return URL.createObjectURL(file);
}

export const menuRoutes = [
  ['GET', /^\/menu$/, () => menuItems()],
  ['GET', /^\/menu\/languages$/, () => ({...languagesView(), known: LANGUAGES.map(([code, name]) => ({code, name}))})],
  ['PUT', /^\/menu\/languages$/, (m, body) => {
    if (!LANGUAGES.some(([c]) => c === body.base)) throw bad('Choose the language your menu is written in.');
    const extra = [...new Set((body.extra || []).filter(code => code !== body.base))];
    if (!extra.every(code => LANGUAGES.some(([c]) => c === code))) throw bad('Unknown language');
    if (extra.length > 8) throw bad('Choose at most 8 languages.');
    db.languages = {base: body.base, extra, categories: Object.fromEntries(Object.entries(body.categories || {}).filter(([code]) => extra.includes(code)))};
    return {...languagesView(), known: LANGUAGES.map(([code, name]) => ({code, name}))};
  }],
  ['POST', /^\/menu\/many$/, (m, body) => {
    const items = Array.isArray(body.items) ? body.items : [];
    if (!items.length || items.length > 500) throw bad('Add between 1 and 500 dishes at a time.');
    const valid = items.map(item => validItem(item));
    const last = Math.max(0, ...db.menu.map(i => i.position));
    valid.forEach((fields, n) => db.menu.push({id: nextId(), ...fields, available: true, position: last + 1 + n}));
    return menuItems();
  }],
  ['POST', /^\/menu$/, async (m, body) => {
    let fields = body, photo = null;
    if (body instanceof FormData) {
      fields = JSON.parse(await body.get('item').text());
      if (body.get('photo')?.size) photo = photoUrl(body);
    }
    const item = {id: nextId(), ...validItem(fields), available: fields.available ?? true, position: Math.max(0, ...db.menu.map(i => i.position)) + 1};
    db.menu.push(item);
    if (photo) setPhoto(item.id, photo);
    return {id: item.id};
  }],
  ['PUT', /^\/menu\/(\d+)$/, (m, body) => {
    const item = findBy(db.menu, m[1], 'Menu item');
    Object.assign(item, validItem(body, item.id));
    if (body.available !== undefined) item.available = Boolean(body.available);
    if (body.translations && typeof body.translations === 'object') item.translations = body.translations;
    return OK;
  }],
  ['DELETE', /^\/menu\/(\d+)$/, m => { db.menu = db.menu.filter(i => i.id !== Number(m[1])); setPhoto(Number(m[1]), null); return OK; }],
  ['PUT', /^\/menu\/(\d+)\/availability$/, (m, body) => { findBy(db.menu, m[1], 'Menu item').available = Boolean(body.available); return OK; }],
  ['PUT', /^\/menu\/(\d+)\/photo$/, (m, body) => { findBy(db.menu, m[1], 'Menu item'); setPhoto(Number(m[1]), photoUrl(body)); return OK; }],
  ['DELETE', /^\/menu\/(\d+)\/photo$/, m => { setPhoto(Number(m[1]), null); return OK; }],
  ['POST', /^\/menu\/(\d+)\/move$/, (m, body) => {
    const items = menuItems().map(i => db.menu.find(entry => entry.id === i.id));
    const index = items.findIndex(i => i.id === Number(m[1]));
    if (index < 0) throw missing('Menu item not found');
    const target = body.direction === 'up' ? index - 1 : body.direction === 'down' ? index + 1 : null;
    if (target === null) throw invalid();
    if (target >= 0 && target < items.length) [items[index], items[target]] = [items[target], items[index]];
    items.forEach((item, i) => { item.position = i + 1; });
    return OK;
  }],
  ['PUT', /^\/menu\/order$/, (m, body) => {
    const ids = Array.isArray(body.ids) ? body.ids : null;
    if (!ids) throw invalid();
    if ([...ids].sort((a, b) => a - b).join() !== db.menu.map(i => i.id).sort((a, b) => a - b).join()) throw bad('The menu has changed. Refresh the page and try again.');
    ids.forEach((id, i) => { db.menu.find(entry => entry.id === id).position = i + 1; });
    return OK;
  }],
];
