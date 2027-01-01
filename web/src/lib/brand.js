import {useEffect, useState} from 'react';
import {presetFor} from './presets';

/*
 * The brand kit: one main colour (the restaurant's own, or its colour style's), light or dark,
 * and a logo, set once under More → Brand kit and used by every page. From the one colour come
 * all the shades a page needs, each checked to stay readable, so no choice gives unreadable text.
 */

const hex = value => /^#[0-9a-f]{6}$/i.test(value || '');
const rgb = color => [1, 3, 5].map(i => parseInt(color.slice(i, i + 2), 16));
const toHex = parts => `#${parts.map(v => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, '0')).join('')}`;

/** `amount` of the way from colour a to colour b. */
export function mix(a, b, amount) {
  const [x, y] = [rgb(a), rgb(b)];
  return toHex(x.map((v, i) => v + (y[i] - v) * amount));
}

function luminance(color) {
  const [r, g, b] = rgb(color).map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** The WCAG contrast ratio of two colours, 1 to 21. */
export function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

/** The colour, moved toward `toward` (black or white) until it reads well on `on`. */
export function readable(color, on, ratio = 4.5, toward = contrast(on, '#000000') > contrast(on, '#ffffff') ? '#000000' : '#ffffff') {
  for (let step = 0; step <= 20; step++) {
    const tried = mix(color, toward, step / 20);
    if (contrast(tried, on) >= ratio) return tried;
  }
  return toward;
}

/** Every shade of a guest page from one colour, as the colour styles in styles/guest.css have them. */
export function palette(color, dark) {
  if (!dark) {
    const bg = mix(color, '#ffffff', 0.93);
    const ink = readable(mix(color, '#000000', 0.72), bg, 10);
    return {
      bg, ink, muted: readable(mix(ink, bg, 0.35), bg, 5), accent: readable(color, '#ffffff', 4.8), onAccent: '#ffffff',
      soft: mix(color, '#ffffff', 0.85), card: mix(color, '#ffffff', 0.985), border: mix(color, '#ffffff', 0.8),
      hero: readable(color, '#ffffff', 4.8),
    };
  }
  const bg = mix(color, '#000000', 0.86);
  return {
    bg, ink: mix(color, '#ffffff', 0.92), muted: readable(mix(color, '#ffffff', 0.6), bg, 5), accent: readable(color, bg, 5.5, '#ffffff'), onAccent: bg,
    soft: mix(color, '#000000', 0.72), card: mix(color, '#000000', 0.8), border: mix(color, '#000000', 0.64),
    hero: readable(mix(color, '#000000', 0.35), '#ffffff', 4.8, '#000000'),
  };
}

/** The restaurant's main colour: its own, else its colour style's. */
export const mainColor = restaurant => (hex(restaurant?.brand_color) ? restaurant.brand_color : presetFor(restaurant?.hero_style || 'garden').color);

/** How a guest page looks: a colour style from styles/guest.css, or the restaurant's own colour. */
export function brandOf(restaurant, prefersDark = false) {
  const style = restaurant?.hero_style || 'garden';
  if (!hex(restaurant?.brand_color)) return {custom: false, theme: style, pattern: style, dark: Boolean(presetFor(style).dark), hero: presetFor(style).color, vars: {}};
  const mode = restaurant.brand_mode || 'light';
  const dark = mode === 'dark' || (mode === 'auto' && prefersDark);
  const p = palette(restaurant.brand_color, dark);
  return {
    custom: true, theme: 'custom', pattern: 'custom', dark, hero: p.hero,
    vars: {
      '--guest-bg': p.bg, '--guest-ink': p.ink, '--guest-muted': p.muted, '--guest-accent': p.accent, '--guest-on-accent': p.onAccent,
      '--guest-soft': p.soft, '--guest-card': p.card, '--guest-border': p.border, '--guest-pattern': `${p.accent}1c`,
    },
  };
}

/** The colours for staff screens, receipts and the checkout screen: the main colour, made
 * readable on white, for buttons and links. Status colours (new, late, paid) stay as they are. */
export function staffVars(restaurant, tinted = false) {
  const accent = readable(mainColor(restaurant), '#ffffff', 4.8);
  const vars = {'--accent': accent, '--accent-soft': mix(accent, '#ffffff', 0.88)};
  if (tinted) Object.assign(vars, {'--page': mix(accent, '#ffffff', 0.95), '--line': mix(accent, '#ffffff', 0.82)});
  return vars;
}

function usePrefersDark() {
  const query = typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)') : null;
  const [dark, setDark] = useState(Boolean(query?.matches));
  useEffect(() => {
    if (!query) return undefined;
    const changed = event => setDark(event.matches);
    query.addEventListener?.('change', changed);
    return () => query.removeEventListener?.('change', changed);
  }, []);
  return dark;
}

/** Sets CSS variables on the whole page while a component shows, so the page behind it follows. */
function useRootVars(vars) {
  const key = JSON.stringify(vars);
  useEffect(() => {
    const root = document.documentElement.style;
    const entries = Object.entries(vars);
    entries.forEach(([name, value]) => root.setProperty(name, value));
    return () => entries.forEach(([name]) => root.removeProperty(name));
  }, [key]);
}

/** A guest page's look, following the guest's phone between light and dark when asked to. */
export function useGuestBrand(restaurant) {
  const brand = brandOf(restaurant, usePrefersDark());
  useRootVars(restaurant ? brand.vars : {});
  useIcon(restaurant?.logo_url);
  return brand;
}

/** Staff screens, the checkout screen and receipts: the main colour on buttons and links. */
export function useStaffBrand(restaurant, tinted = false) {
  useRootVars(restaurant ? staffVars(restaurant, tinted) : {});
  useIcon(restaurant?.logo_url);
}

/** The logo as the browser tab's icon. */
function useIcon(url) {
  useEffect(() => {
    const link = document.querySelector('link[rel="icon"]');
    if (!url || !link) return undefined;
    const before = [link.href, link.type];
    link.type = '';
    link.href = url;
    return () => { [link.href, link.type] = before; };
  }, [url]);
}

/** Starting points: everything filled in for a kind of restaurant, to adjust afterwards. */
export const STARTERS = [
  {id: 'pizzeria', name: 'Pizzeria', hero_style: 'terracotta', guest_layout: 'classic', brand_color: '#b3402a', brand_mode: 'light', message: 'Wood-fired pizza and fresh pasta, made to order.'},
  {id: 'cafe', name: 'Café', hero_style: 'peach', guest_layout: 'gallery', brand_color: '#8a5a3c', brand_mode: 'light', message: 'Good coffee, fresh bakes and a seat by the window.'},
  {id: 'sushi', name: 'Sushi & ramen', hero_style: 'charcoal', guest_layout: 'minimal', brand_color: '#c0392b', brand_mode: 'dark', message: 'Made fresh in front of you. Itadakimasu!'},
  {id: 'fine', name: 'Fine dining', hero_style: 'bistro', guest_layout: 'menu', brand_color: '#5b4636', brand_mode: 'light', message: 'Seasonal cooking, local produce and a carefully chosen wine list.'},
  {id: 'burger', name: 'Burgers & street food', hero_style: 'saffron', guest_layout: 'bold', brand_color: '#d35400', brand_mode: 'light', message: 'Smashed, stacked and served fast.'},
  {id: 'bakery', name: 'Bakery', hero_style: 'rose', guest_layout: 'gallery', brand_color: '#a0524f', brand_mode: 'light', message: 'Baked every morning. Come early for the best choice.'},
  {id: 'bar', name: 'Bar & wine', hero_style: 'night', guest_layout: 'menu', brand_color: '#6c3b5a', brand_mode: 'dark', message: 'Good drinks, small plates and late evenings.'},
  {id: 'healthy', name: 'Healthy & salads', hero_style: 'mint', guest_layout: 'classic', brand_color: '#2e8b57', brand_mode: 'light', message: 'Fresh bowls and salads, full of colour.'},
];

/** Up to five main colours from a logo: its most used colours, leaving out white, black and grey,
 * each made readable on white. Black and grey logos get a darker grey to start from. */
export async function logoColors(url) {
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.src = url;
  await image.decode();
  const size = 64;
  const canvas = Object.assign(document.createElement('canvas'), {width: size, height: size});
  const context = canvas.getContext('2d', {willReadFrequently: true});
  context.drawImage(image, 0, 0, size, size);
  const data = context.getImageData(0, 0, size, size).data;
  const counts = new Map();
  for (let i = 0; i < data.length; i += 4) {
    if (data[i + 3] < 200) continue;
    const [r, g, b] = [data[i], data[i + 1], data[i + 2]];
    const high = Math.max(r, g, b);
    const low = Math.min(r, g, b);
    if (high - low < 28 || high < 30 || low > 235) continue;
    const key = toHex([r, g, b].map(v => (v >> 4) * 16 + 8));
    counts.set(key, (counts.get(key) || 0) + 1);
  }
  const chosen = [];
  for (const [color] of [...counts].sort((a, b) => b[1] - a[1])) {
    const far = chosen.every(other => rgb(other).reduce((sum, v, i) => sum + Math.abs(v - rgb(color)[i]), 0) > 90);
    if (far) chosen.push(color);
    if (chosen.length === 5) break;
  }
  const colors = chosen.map(color => readable(color, '#ffffff', 4.5));
  return colors.length ? [...new Set(colors)] : ['#3e4c5a'];
}

/** The brand kit as one file, to set up another restaurant (or a new computer) the same way. */
export async function exportKit(me) {
  const asData = async url => {
    if (!url) return null;
    const blob = await (await fetch(url)).blob();
    return new Promise(done => { const reader = new FileReader(); reader.onload = () => done(reader.result); reader.readAsDataURL(blob); });
  };
  return {
    tableman_brand_kit: 1,
    hero_style: me.hero_style, guest_layout: me.guest_layout, hero_message: me.hero_message,
    brand_color: me.brand_color || '', brand_mode: me.brand_mode || 'light',
    logo: await asData(me.logo_url), photo: await asData(me.hero_image_url),
  };
}

/** A picture from a brand kit file, ready to upload. */
export async function kitImage(data) {
  const found = typeof data === 'string' && /^data:image\/(png|jpeg);base64,(.*)$/.exec(data);
  if (!found) return null;
  // Decoded here: the page may not fetch data: addresses (web.rs, CSP).
  const binary = atob(found[2]);
  const bytes = Uint8Array.from(binary, char => char.charCodeAt(0));
  return new File([bytes], `image.${found[1] === 'png' ? 'png' : 'jpg'}`, {type: `image/${found[1]}`});
}
