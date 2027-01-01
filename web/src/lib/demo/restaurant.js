/** The restaurant itself: sign-in, profile and design, the setup checklist, backups, the team and the guest page. */
import {bad, Fail, int, invalid, iso, OK, trimmed} from './util.js';
import {checkSlug, db, findBy, nextId, photos, r, save, setDb, setPhoto} from './state.js';
import {addonsOn} from './addons.js';
import {languagesView, menuItems, photoUrl} from './menu.js';

function profile() {
  const {name, currency, google_review_url, country_code, hero_color, hero_message, hero_style, timezone, tables_count,
    delivery_enabled, accept_cash, accept_card, ordering_enabled = true, reservations_enabled = true} = r();
  return {name, currency, google_review_url, country_code, hero_color, hero_message, hero_style, timezone, tables_count,
    delivery_enabled, accept_cash, accept_card, ordering_enabled, reservations_enabled, waitlist_enabled: Boolean(r().waitlist_enabled),
    guest_layout: r().guest_layout || 'classic',
    brand_color: r().brand_color || null, brand_mode: r().brand_mode || null, logo_url: photos.logo || null,
    menu_languages: languagesView(), hero_image_url: photos.hero || null, reservation_duration: r().duration, email_enabled: false,
    tax_rate: r().tax_rate || 0, tax_label: r().tax_label || null, tips_enabled: Boolean(r().tips_enabled), tax_added: Boolean(r().tax_added),
    // Email and backup folders belong to TableMan on the owner's own computer.
    installation_owner: false};
}

/** The setup checklist: what the sample restaurant has, and steps marked by hand. */
const setupView = () => ({marked: db.setup || {}, dishes: db.menu.length, orders: db.orders.filter(o => o.status !== 'awaiting_payment').length,
  hours: db.hours.length, team: db.staff.length});

export function hoursView() {
  return [...db.hours].sort((a, b) => a.weekday - b.weekday || a.opens.localeCompare(b.opens));
}

// Countries, as in the server's list.
const COUNTRY_NAMES = {AU: 'Australia', CA: 'Canada', CH: 'Switzerland', CN: 'China', DE: 'Germany', ES: 'Spain', FR: 'France',
  GB: 'United Kingdom', HK: 'Hong Kong SAR China', IT: 'Italy', NL: 'Netherlands', SG: 'Singapore', US: 'United States'};
const countries = filter => Object.entries(COUNTRY_NAMES).filter(([code]) => filter(code))
  .sort((a, b) => a[1].localeCompare(b[1])).map(([code, name]) => ({code, name}));

const notInDemo = () => { throw bad('Passwords and accounts are not used in the online demo.'); };

export const restaurantRoutes = [
  ['GET', /^\/health$/, () => ({status: 'ok'})],
  ['POST', /^\/(login|register)$/, () => ({token: 'demo'})],
  ['POST', /^\/password\/forgot$/, () => OK],
  ['POST', /^\/password\/reset$/, notInDemo],
  ['PUT', /^\/password$/, notInDemo],

  ['GET', /^\/me$/, () => ({...profile(), id: 1, slug: r().slug, role: 'owner', user_name: r().name, user_email: r().email, email: r().email, addons: addonsOn(), shop_kind: r().shop_kind || null})],
  ['PUT', /^\/me$/, (m, body) => {
    const name = trimmed(body.name), tables = int(body.tables_count);
    if (!name || name.length > 120 || !(tables >= 1 && tables <= 500)) throw invalid();
    const review = trimmed(body.google_review_url);
    if (review && !/^https:\/\/([a-z0-9-]+\.)*(google\.com|g\.page|maps\.app\.goo\.gl)(\/|$)/i.test(review)) throw bad('Enter a valid HTTPS Google review link');
    Object.assign(r(), {name, tables_count: tables});
    if (body.google_review_url !== undefined) r().google_review_url = review;
    if (body.country_code !== undefined) r().country_code = body.country_code || null;
    for (const key of ['currency', 'delivery_enabled', 'accept_cash', 'accept_card', 'ordering_enabled', 'reservations_enabled', 'waitlist_enabled', 'tips_enabled', 'tax_added']) if (body[key] !== undefined) r()[key] = body[key];
    if (body.tax_rate !== undefined) {
      const rate = int(body.tax_rate);
      if (!(rate >= 0 && rate <= 5000)) throw bad('Enter a tax rate from 0 to 50 %.');
      r().tax_rate = rate;
    }
    if (body.tax_label !== undefined) r().tax_label = trimmed(body.tax_label);
    if (body.shop_kind !== undefined) {
      if (body.shop_kind && !['cafe', 'restaurant', 'takeaway', 'bar'].includes(body.shop_kind)) throw bad('Choose what kind of place it is.');
      r().shop_kind = body.shop_kind || null;
    }
    return OK;
  }],
  ['DELETE', /^\/me$/, () => { throw bad('The demo restaurant cannot be deleted. Use "Reset demo" at the top to start over.'); }],
  ['PUT', /^\/design$/, (m, body) => {
    if (!/^#[0-9a-f]{6}$/i.test(body.hero_color || '') || !trimmed(body.hero_message)) throw invalid();
    Object.assign(r(), {hero_color: body.hero_color, hero_message: body.hero_message.trim()});
    if (body.hero_style) r().hero_style = body.hero_style;
    if (body.guest_layout) {
      if (!['classic', 'menu', 'gallery', 'bold', 'minimal'].includes(body.guest_layout)) throw invalid();
      r().guest_layout = body.guest_layout;
    }
    if (body.brand_color !== undefined) {
      if (body.brand_color && !/^#[0-9a-f]{6}$/i.test(body.brand_color)) throw invalid();
      r().brand_color = body.brand_color ? body.brand_color.toLowerCase() : null;
    }
    if (body.brand_mode !== undefined) {
      if (!['light', 'dark', 'auto'].includes(body.brand_mode)) throw invalid();
      r().brand_mode = body.brand_mode;
    }
    return OK;
  }],
  ['PUT', /^\/design\/image$/, (m, body) => { setPhoto('hero', photoUrl(body)); return OK; }],
  ['DELETE', /^\/design\/image$/, () => { setPhoto('hero', null); return OK; }],
  ['PUT', /^\/design\/logo$/, (m, body) => { setPhoto('logo', photoUrl(body)); return OK; }],
  ['DELETE', /^\/design\/logo$/, () => { setPhoto('logo', null); return OK; }],
  ['GET', /^\/network$/, () => ({address: location.origin, local_address: null, loopback_only: false, devices: [
    {address: '192.168.1.42', agent: 'Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Version/17.0 Mobile/15E148 Safari/604.1',
      user: 'Sam', seen_at: new Date(Date.now() - 180000).toISOString(), this_device: false},
    {address: '192.168.1.31', agent: navigator.userAgent, user: 'Owner', seen_at: new Date().toISOString(), this_device: true},
  ]})],
  ['GET', /^\/setup$/, () => setupView()],
  ['PUT', /^\/setup$/, (m, body) => { db.setup ||= {}; if (body.done === false) delete db.setup[body.step]; else db.setup[body.step] = Date.now(); return setupView(); }],
  ['GET', /^\/backup$/, () => { (db.setup ||= {}).backup = Date.now(); save(); return {tableman_backup: 1, demo: true, created_at: new Date().toISOString(), data: db}; }],
  ['POST', /^\/backup$/, (m, body) => {
    const backup = body.backup || {};
    if (backup.tableman_backup !== 1) throw bad('This is not a TableMan backup file, or the file is damaged.');
    if (!backup.demo || !backup.data?.restaurant) throw bad('The demo can only restore backups saved from the demo.');
    setDb(backup.data);
    return {restored: {menu: db.menu.length, orders: db.orders.length}};
  }],
  ['GET', /^\/countries$/, () => countries(() => true)],

  ['GET', /^\/staff$/, () => [...db.staff].sort((a, b) => a.name.localeCompare(b.name))],
  ['POST', /^\/staff$/, (m, body) => {
    const name = trimmed(body.name), email = trimmed(body.email);
    if (!name || !email || !email.includes('@') || !['manager', 'staff'].includes(body.role) || (body.password || '').length < 8) throw invalid();
    if (db.staff.some(s => s.email.toLowerCase() === email.toLowerCase()) || email.toLowerCase() === r().email) throw new Fail(409, 'That email is already registered');
    const member = {id: nextId(), name, email, role: body.role, created_at: iso(Date.now())};
    db.staff.push(member);
    return {id: member.id};
  }],
  ['PUT', /^\/staff\/(\d+)$/, (m, body) => {
    const member = findBy(db.staff, m[1], 'Team member');
    if (!trimmed(body.name) || !['manager', 'staff'].includes(body.role)) throw invalid();
    Object.assign(member, {name: body.name.trim(), role: body.role});
    return OK;
  }],
  ['DELETE', /^\/staff\/(\d+)$/, m => { db.staff = db.staff.filter(s => s.id !== Number(m[1])); return OK; }],
  ['PUT', /^\/staff\/(\d+)\/password$/, m => { findBy(db.staff, m[1], 'Team member'); return OK; }],

  ['GET', /^\/public\/([^/]+)$/, m => {
    checkSlug(m[1]);
    const view = {...profile(), menu: menuItems(), opening_hours: hoursView()};
    // Add-ons that are off leave no trace on the guest page.
    const on = addonsOn();
    if (!on.includes('languages')) view.menu_languages = {...view.menu_languages, extra: []};
    if (!on.includes('google')) view.google_review_url = null;
    return view;
  }],
];
