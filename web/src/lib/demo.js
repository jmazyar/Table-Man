/**
 * The online demo's stand-in for the TableMan server. It answers the same /api requests with the
 * same JSON, from sample data kept in this browser's localStorage, so the demo needs no server.
 * Only the demo build loads this file (VITE_DEMO=1). Uploaded photos last until the page reloads.
 */
const KEY = 'tableman_demo';
const SLUG = 'demo-bistro';
const ACTIVE = ['new', 'accepted', 'preparing', 'ready'];
const MINUTE = 60000, HOUR = 60 * MINUTE, DAY = 24 * HOUR;

class Fail extends Error {
  constructor(status, detail) { super(detail); this.status = status; }
}
const bad = detail => new Fail(400, detail);
const missing = detail => new Fail(404, detail);
const invalid = () => bad('Please check the form');

const iso = ms => new Date(ms).toISOString();
const token = () => Array.from(crypto.getRandomValues(new Uint8Array(18)), b => b.toString(16).padStart(2, '0')).join('');
const localZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
const dayKey = ms => { const d = new Date(ms); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
const parseDay = text => { const [y, m, d] = text.split('-').map(Number); return new Date(y, m - 1, d); };
const trimmed = value => (typeof value === 'string' && value.trim()) ? value.trim() : null;
const int = value => (value === '' || value == null) ? null : Number.isInteger(Number(value)) ? Number(value) : NaN;

// ---------------------------------------------------------------------------------------------
// Sample data

function seed() {
  const now = Date.now();
  const menu = [
    ['Tomato soup', 'Roasted tomatoes, basil, sourdough croutons', 650, 'Starters', 'wheat'],
    ['Burrata', 'Burrata, peach, rocket, olive oil', 1150, 'Starters', 'milk'],
    ['Crispy calamari', 'Lemon aioli', 990, 'Starters', 'egg, molluscs, wheat'],
    ['Wild mushroom risotto', 'Parmesan, thyme, truffle oil', 1650, 'Mains', 'milk'],
    ['Grilled sea bass', 'Fennel, capers, new potatoes', 2250, 'Mains', 'fish'],
    ['Bistro burger', 'Aged beef, cheddar, pickles, fries', 1790, 'Mains', 'milk, wheat, mustard'],
    ['Garden bowl', 'Quinoa, roasted vegetables, tahini', 1450, 'Mains', 'sesame'],
    ['Chocolate tart', 'Sea salt, crème fraîche', 790, 'Desserts', 'milk, egg, wheat'],
    ['Lemon sorbet', '', 550, 'Desserts', ''],
    ['House lemonade', 'Mint and lime', 450, 'Drinks', ''],
    ['Espresso', '', 280, 'Drinks', ''],
    ['Glass of red wine', 'Primitivo, Puglia', 690, 'Drinks', 'sulphites'],
  ].map(([name, description, price, category, allergens], i) =>
    ({id: i + 1, name, description, price, category, allergens, available: name !== 'Lemon sorbet', position: i + 1}));
  const byName = Object.fromEntries(menu.map(item => [item.name, item]));
  const lines = names => names.map(name => ({id: byName[name].id, name, price: byName[name].price}));

  const orders = [];
  let id = 1;
  const order = (minutesAgo, fields, names) => {
    const items = lines(names);
    const at = now - minutesAgo * MINUTE;
    orders.push({
      id: id++, table_number: null, items, total: items.reduce((sum, item) => sum + item.price, 0), currency: 'EUR',
      status: 'new', fulfillment: 'table', payment_method: null, payment_status: 'unpaid', paid_at: null,
      delivery_name: null, delivery_phone: null, delivery_address: null, note: null, source: 'guest',
      created_at: iso(at), updated_at: iso(at), public_token: token(), ...fields,
    });
  };
  // Two weeks of completed orders for the reports.
  const sets = [['Tomato soup', 'Bistro burger', 'House lemonade'], ['Burrata', 'Grilled sea bass', 'Glass of red wine'],
    ['Wild mushroom risotto', 'Espresso'], ['Garden bowl', 'House lemonade', 'Chocolate tart'], ['Crispy calamari', 'Bistro burger', 'Bistro burger']];
  for (let day = 14; day >= 1; day--) {
    for (let n = 0; n < 3 + (day % 4); n++) {
      const takeaway = n % 3 === 2;
      order(day * 1440 - 600 + n * 50, {
        status: 'completed', payment_status: 'paid', payment_method: n % 2 ? 'cash' : 'card', paid_at: iso(now - day * DAY + n * 50 * MINUTE),
        table_number: takeaway ? null : 1 + ((day + n) % 8), fulfillment: takeaway ? 'takeaway' : 'table', source: n % 4 === 0 ? 'staff' : 'guest',
      }, sets[(day + n) % sets.length]);
    }
  }
  // Tonight's service.
  order(38, {table_number: 2, status: 'ready'}, ['Burrata', 'Grilled sea bass', 'Glass of red wine']);
  order(24, {table_number: 5, status: 'preparing', note: 'No onions, please'}, ['Bistro burger', 'Bistro burger', 'House lemonade']);
  order(12, {table_number: 3, status: 'accepted', source: 'staff'}, ['Wild mushroom risotto', 'Garden bowl']);
  order(4, {table_number: 5, status: 'new'}, ['Chocolate tart', 'Espresso', 'Espresso']);
  order(2, {fulfillment: 'takeaway', status: 'new', payment_method: 'card'}, ['Tomato soup', 'Garden bowl']);

  const today = new Date(); today.setHours(0, 0, 0, 0);
  const at = (days, hour, minute = 0) => { const d = new Date(today); d.setDate(d.getDate() + days); d.setHours(hour, minute); return d.getTime(); };
  const soon = new Date(now + 90 * MINUTE); soon.setMinutes(soon.getMinutes() < 30 ? 30 : 60, 0, 0);
  let rid = 1;
  const booking = (start, guest_name, party_size, status, fields = {}) => ({
    id: rid++, guest_name, contact: fields.contact || 'guest@example.com', party_size, starts_at: iso(start), status,
    note: fields.note || null, table_number: fields.table_number || null, public_token: token(), created_at: iso(now - 2 * DAY),
  });
  const reservations = [
    booking(soon.getTime(), 'Maria Rossi', 4, 'confirmed', {table_number: 6, note: 'Birthday'}),
    booking(at(1, 19), 'James Carter', 2, 'pending', {contact: '+44 7700 900123'}),
    booking(at(1, 20), 'Lena Fischer', 6, 'confirmed', {table_number: 8}),
    booking(at(2, 12, 30), 'Aiko Tanaka', 3, 'pending', {note: 'High chair'}),
    booking(at(-1, 19), 'Tom Becker', 2, 'seated'),
    booking(at(-2, 20), 'Sara Novak', 4, 'no_show'),
  ];

  const hours = [];
  for (let weekday = 1; weekday <= 7; weekday++) {
    if (weekday !== 1) hours.push({weekday, opens: '12:00', closes: '15:00'});
    hours.push({weekday, opens: '18:00', closes: '23:00'});
  }
  return {
    version: 1,
    restaurant: {
      id: 1, name: 'Demo Bistro', email: 'owner@demo-bistro.example', slug: SLUG, tables_count: 8, currency: 'EUR',
      delivery_enabled: true, google_review_url: null, country_code: 'DE', accept_cash: true, accept_card: true,
      hero_color: '#355e43', hero_message: 'Make yourself at home. Good food is just a few taps away.', hero_style: 'garden',
      timezone: localZone(), duration: 90, capacity: null, auto_confirm: false, ordering_enabled: true, reservations_enabled: true,
      shop_kind: 'restaurant',
    },
    hours, menu, orders, reservations,
    tables: {2: 'occupied', 3: 'occupied', 5: 'occupied', 7: 'cleaning'},
    requests: [{id: 1, owner_id: 1, table_number: 2, request_type: 'bill', status: 'new', created_at: iso(now - 3 * MINUTE), completed_at: null}],
    staff: [
      {id: 1, name: 'Alex Morgan', email: 'alex@demo-bistro.example', role: 'manager', created_at: iso(now - 30 * DAY)},
      {id: 2, name: 'Sam Lee', email: 'sam@demo-bistro.example', role: 'staff', created_at: iso(now - 10 * DAY)},
    ],
    next: 1000,
  };
}

let db;
const photos = {}; // menu id or "hero" -> object URL, kept in memory only

function load() {
  try {
    const stored = JSON.parse(localStorage.getItem(KEY));
    if (stored?.version === 1) return stored;
  } catch { /* start over */ }
  return seed();
}
function save() {
  try { localStorage.setItem(KEY, JSON.stringify(db)); } catch { /* storage full or blocked: keep working in memory */ }
}
const nextId = () => ++db.next;

/** Starts the demo again with fresh sample data. */
export function resetDemo() {
  localStorage.removeItem(KEY);
}

// ---------------------------------------------------------------------------------------------
// Shared views, matching the server's JSON

const r = () => db.restaurant;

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

// Add-ons, as addons.rs lists them: [id, group, name, summary, kind, countries, setup, needs]. The kind
// is an older switch of the restaurant ('column:…'), an add-on switch ('on' or 'off' by default), or a
// payment service ('service'), never connected in the demo.
const EUROPE = 'AT BE BG CH CY CZ DE DK EE ES FI FR GB GR HR HU IE IS IT LI LT LU LV MT NL NO PL PT RO SE SI SK';
const ADDONS = [
  ['ordering', 'guests', "Ordering from guests' phones", 'Guests scan the QR code on their table, order, and ask for water, help or the bill. Orders go straight to the kitchen.', 'column:ordering_enabled', '', '#tables'],
  ['bookings', 'guests', 'Online bookings', 'Guests book a table on your guest page and get a confirmation. Staff can always enter phone bookings.', 'column:reservations_enabled', '', '#settings'],
  ['delivery', 'guests', 'Your own delivery', 'Guests order for delivery on your guest page, with their address and phone number. Your own staff deliver.', 'column:delivery_enabled', '', null],
  ['waitlist', 'guests', 'Waitlist', 'When every table is taken, guests join the queue from a QR code at the door and see on their phone when their table is ready.', 'column:waitlist_enabled', '', '#waitlist'],
  ['checkout', 'paying', 'Checkout screen', 'A tablet at the counter or the table: guests see their bill, split it and pay by card, phone or bank code, and get a receipt.', 'on', '', '#checkout'],
  ['tips', 'paying', 'Tips', 'Guests can add 5, 10 or 15 % on the checkout screen.', 'column:tips_enabled', '', null, 'checkout'],
  ['stripe', 'paying', 'Stripe', 'Online payment and card readers: cards, Apple Pay, Google Pay and local methods, with your own Stripe account.', 'service', 'AU AT BE BR BG CA HR CY CZ DK EE FI FR DE GI GR HK HU IE IT JP LV LI LT LU MY MT MX NL NZ NO PL PT RO SG SK SI ES SE CH TH AE GB US', '#payments'],
  ['mollie', 'paying', 'Mollie', 'Online payment in Europe: cards, iDEAL, Bancontact, Klarna and more, with your own Mollie account.', 'service', EUROPE, '#payments'],
  ['paypal', 'paying', 'PayPal', 'Online payment with PayPal accounts and cards, with your own PayPal business account.', 'service', '', '#payments'],
  ['razorpay', 'paying', 'Razorpay', 'Online payment in India: UPI (Google Pay, PhonePe, Paytm), cards, net banking and wallets.', 'service', 'IN', '#payments'],
  ['mercadopago', 'paying', 'Mercado Pago', 'Online payment in Latin America: cards, Pix, Mercado Pago accounts and local methods.', 'service', 'AR BR CL CO MX PE UY', '#payments'],
  ['paystack', 'paying', 'Paystack', 'Online payment in Africa: cards, bank transfers, USSD and mobile money.', 'service', 'NG GH ZA KE CI', '#payments'],
  ['sumup', 'paying', 'SumUp card readers', "SumUp's card readers take the payment the checkout screen or staff send them.", 'service', 'AT BE BG BR CH CL CO CY CZ DE DK EE ES FI FR GB GR HR HU IE IT LT LU LV MT NL NO PE PL PT RO SE SI SK US', '#payments'],
  ['mergeport', 'delivery_apps', 'Wolt, Uber Eats, Lieferando and more (Mergeport)', 'Orders from Wolt, Uber Eats, Lieferando and Just Eat, foodora, Deliveroo and other apps, through one Mergeport connection.', 'service', 'AT BE CH CZ DE DK EE ES FI FR GB HU IE IT LT LU LV NL NO PL PT SE SK', null],
  ['hubrise', 'delivery_apps', 'Uber Eats, Deliveroo, Just Eat, Glovo, Wolt and more (HubRise)', 'Orders from Uber Eats, Deliveroo, Just Eat and Lieferando, Glovo, Wolt and many ordering websites, through one HubRise connection.', 'service', 'AE AL AM AR AT AU AZ BE BG CA CH CI CL CR CY CZ DE DK DO EC EE ES FI FR GB GE GR GT HR HU IE IL IS IT JP KE KG KW KZ LK LT LU LV MA MD ME MK MT MX NG NL NO NZ PA PL PT RO RS SE SI SK SV TN TR TW UA UG US ZA', null],
  ['ifood', 'delivery_apps', 'iFood', 'Orders from iFood, fetched every 30 seconds, which also keeps your store open on iFood.', 'service', 'BR', null],
  ['doordash_drive', 'couriers', 'DoorDash Drive', 'A DoorDash courier for your own delivery orders.', 'service', 'US CA AU NZ', null, 'delivery'],
  ['stuart', 'couriers', 'Stuart', 'A Stuart courier for your own delivery orders.', 'service', 'FR GB ES PL PT', null, 'delivery'],
  ['thefork', 'booking_sites', 'TheFork', 'Bookings from TheFork and TripAdvisor (formerly also Bookatable).', 'service', 'AT AU BE CH DE DK ES FR GB IT LU MC NL PT SE', null],
  ['opentable', 'booking_sites', 'OpenTable', 'Bookings from OpenTable.', 'service', 'AE AU CA DE GB HK IE JP MX NL NZ SG US', null],
  ['collins', 'booking_sites', 'Collins (DesignMyNight)', 'Bookings from Collins and DesignMyNight.', 'service', 'GB IE', null],
  ['google', 'extras', 'Google', 'Your menu, bookings and ordering from Google Search and Maps, and a button asking guests for a review.', 'on', '', '#google'],
  ['languages', 'extras', 'Menu in more languages', 'Guests choose their language on the guest page; you add the translations of your dishes.', 'on', '', '#menu'],
];
const ADDON_GROUPS = [
  {id: 'guests', title: 'For your guests', about: 'What guests can do from their phone: at the table, at the door and at home.'},
  {id: 'paying', title: 'Taking payment', about: 'Cash and your own card terminal always work. These add a checkout screen and payment services; each service charges its own fees.'},
  {id: 'delivery_apps', title: 'Delivery apps', about: 'Orders from delivery apps go straight to the kitchen, marked as paid in the app. The program on your computer connects them with the keys each service gives you; the demo cannot.'},
  {id: 'couriers', title: 'Couriers', about: 'A courier for your own delivery orders, sent with one tap from the order. The program on your computer connects them with the keys each service gives you; the demo cannot.'},
  {id: 'booking_sites', title: 'Booking sites', about: 'Bookings made on these sites come into the Bookings tab. The program on your computer connects them with the keys each site gives you; the demo cannot.'},
  {id: 'extras', title: 'More', about: 'Being found online, and a menu in more languages.'},
];
const addonOn = ([id, , , , kind]) => kind.startsWith('column:') ? Boolean(r()[kind.slice(7)] ?? ['ordering_enabled', 'reservations_enabled'].includes(kind.slice(7)))
  : kind === 'service' ? false : (r().addons?.[id] ?? kind === 'on');
const addonsOn = () => ADDONS.filter(addonOn).map(([id]) => id);
function addonsView() {
  const country = r().country_code || null;
  return {country, groups: ADDON_GROUPS, addons: ADDONS.map(a => {
    const [id, group, name, summary, kind, countries, setup, needs = null] = a;
    return {id, group, name, summary, on: addonOn(a), switch: kind !== 'service', here: !countries || countries.split(' ').includes(country), setup, needs};
  })};
}

// Menu languages, as menu.rs keeps them.
const LANGUAGES = [['de', 'Deutsch'], ['en', 'English'], ['es', 'Español'], ['fr', 'Français'], ['it', 'Italiano'], ['ja', '日本語'],
  ['ko', '한국어'], ['nl', 'Nederlands'], ['pt', 'Português'], ['ru', 'Русский'], ['tr', 'Türkçe'], ['zh-Hans', '简体中文'], ['zh-Hant', '繁體中文'], ['ar', 'العربية']];
function languagesView() {
  const stored = db.languages || {base: 'en', extra: [], categories: {}};
  const names = Object.fromEntries([stored.base, ...stored.extra].map(code => [code, LANGUAGES.find(([c]) => c === code)?.[1] || code]));
  return {...stored, names};
}

/** The setup checklist: what the sample restaurant has, and steps marked by hand. */
const setupView = () => ({marked: db.setup || {}, dishes: db.menu.length, orders: db.orders.filter(o => o.status !== 'awaiting_payment').length,
  hours: db.hours.length, team: db.staff.length});
const menuItems = () => [...db.menu].sort((a, b) => a.position - b.position || a.id - b.id)
  .map(item => ({translations: {}, ...item, photo_url: photos[item.id] || null}));

/** Leaves out the private guest token, as the server's staff views do. */
const withoutToken = entry => { const view = {...entry}; delete view.public_token; return view; };
const orderView = withoutToken;
const reservationView = withoutToken;

function checkSlug(slug) {
  if (slug !== r().slug) throw missing('Restaurant not found');
}
function checkTable(number) {
  if (!Number.isInteger(number) || number < 1 || number > r().tables_count) throw missing('Table not found');
}
function findBy(list, id, what) {
  const found = list.find(entry => entry.id === Number(id));
  if (!found) throw missing(`${what} not found`);
  return found;
}

// ---------------------------------------------------------------------------------------------
// Orders

function placeOrder(body, source) {
  const table = int(body.table_number);
  if (Number.isNaN(table) || (table !== null && table < 1)) throw invalid();
  if (!Array.isArray(body.items) || !body.items.length || body.items.length > 100) throw invalid();
  if (table !== null) checkTable(table);
  const requested = body.fulfillment || null;
  const fulfillment = table !== null ? 'table' : requested || 'takeaway';
  if (!['table', 'eat_in', 'takeaway', 'delivery'].includes(fulfillment) || (fulfillment === 'table' && table === null)
    || (table !== null && requested && requested !== 'table')) throw bad('Invalid order type');
  const delivery = fulfillment === 'delivery';
  if (delivery && !r().delivery_enabled) throw bad('Delivery is not available');
  const [name, phone, address] = [trimmed(body.delivery_name), trimmed(body.delivery_phone), trimmed(body.delivery_address)];
  if (delivery && !(name && phone && address)) throw bad('Enter a name, phone number and delivery address');
  // Staff typing in a delivery app's order: paid in the app (orders.rs).
  const app = trimmed(body.app), appOrder = trimmed(body.app_order);
  if (app && (source !== 'staff' || !/^[a-z0-9_]{1,30}$/.test(app) || table !== null || body.payment_method)) throw invalid();
  // An order sent again after a lost answer carries the same code: the first one is returned, not
  // a second order (orders.rs).
  const requestId = trimmed(body.request_id);
  if (requestId && !/^[A-Za-z0-9-]{1,64}$/.test(requestId)) throw invalid();
  const placed = requestId && db.orders.find(o => o.request_id === requestId);
  if (placed) return {id: placed.id, status: placed.status, token: placed.public_token, total: placed.total, currency: placed.currency, repeated: true};
  const twice = app && appOrder && db.orders.find(o => o.external_service === app && o.external_id === appOrder);
  if (twice) throw new Fail(409, `This app order is already in TableMan as order #${twice.id}.`);
  const payment = trimmed(body.payment_method);
  if (payment && !['cash', 'card'].includes(payment)) throw bad('Invalid payment method');
  if (payment && !r()[payment === 'cash' ? 'accept_cash' : 'accept_card']) throw bad('This payment method is not available');
  const items = body.items.map(id => {
    const item = db.menu.find(entry => entry.id === id && entry.available);
    if (!item) throw bad('Menu has changed, please refresh');
    // Tax added on top: the price on the order includes it, and "net" keeps the menu price (orders.rs).
    const rate = r().tax_added && r().tax_rate > 0 ? r().tax_rate : 0;
    return rate ? {id, name: item.name, price: item.price + Math.floor((item.price * rate + 5000) / 10000), net: item.price} : {id, name: item.name, price: item.price};
  });
  if (table !== null && (db.tables[table] || 'available') === 'available') db.tables[table] = 'occupied';
  const now = iso(Date.now());
  const order = {
    id: nextId(), table_number: table, items, total: items.reduce((sum, item) => sum + item.price, 0), currency: r().currency,
    status: 'new', fulfillment, payment_method: app ? 'delivery_app' : payment, payment_status: app ? 'paid' : 'unpaid', paid_at: app ? now : null,
    external_service: app, external_id: app ? appOrder : null,
    delivery_name: delivery ? name : null, delivery_phone: delivery ? phone : null, delivery_address: delivery ? address : null,
    note: trimmed(body.note), source, created_at: now, updated_at: now, public_token: token(), request_id: requestId,
  };
  db.orders.push(order);
  return {id: order.id, status: order.status, token: order.public_token};
}

// ---------------------------------------------------------------------------------------------
// Reservations: the same rules as the server, in this browser's time zone

const capacity = () => r().capacity ?? r().tables_count * 4;
const length = () => r().duration * MINUTE;
const holding = () => db.reservations.filter(b => ['pending', 'confirmed', 'seated'].includes(b.status))
  .map(b => ({start: Date.parse(b.starts_at), party: b.party_size}));
const toMinutes = text => { const [h, m] = text.split(':').map(Number); return h * 60 + m; };
const weekday = date => date.getDay() || 7;

function withinHours(start) {
  if (!db.hours.length) return true;
  const date = new Date(start);
  const minutes = date.getHours() * 60 + date.getMinutes();
  const end = minutes + r().duration;
  return db.hours.some(h => h.weekday === weekday(date) && minutes >= toMinutes(h.opens) && end <= toMinutes(h.closes));
}
function peakGuests(bookings, start) {
  const end = start + length();
  const points = [start, ...bookings.map(b => b.start).filter(s => s > start && s < end)];
  return Math.max(0, ...points.map(p => bookings.filter(b => b.start <= p && b.start + length() > p).reduce((sum, b) => sum + b.party, 0)));
}
const fits = (bookings, start, party) => party <= capacity() && withinHours(start) && peakGuests(bookings, start) + party <= capacity();

function slots(day, party) {
  const date = parseDay(day);
  const bookings = holding();
  const result = [];
  for (const h of db.hours.filter(h => h.weekday === weekday(date))) {
    for (let t = toMinutes(h.opens); t + r().duration <= toMinutes(h.closes); t += 30) {
      const start = new Date(date.getFullYear(), date.getMonth(), date.getDate(), Math.floor(t / 60), t % 60).getTime();
      if (start > Date.now() && fits(bookings, start, party) && !result.includes(start)) result.push(start);
    }
  }
  return result.sort((a, b) => a - b);
}

function validBooking(body) {
  const name = trimmed(body.guest_name), contact = trimmed(body.contact);
  const party = int(body.party_size);
  const start = Date.parse(body.starts_at);
  if (!name || name.length > 120 || !contact || contact.length < 3 || contact.length > 200 || !(party >= 1 && party <= 500)
    || !Number.isFinite(start) || (body.note && body.note.length > 500)) throw invalid();
  return {name, contact, party, start, note: trimmed(body.note)};
}

function addBooking(booking, status, table = null) {
  const entry = {
    id: nextId(), guest_name: booking.name, contact: booking.contact, party_size: booking.party, starts_at: iso(booking.start),
    status, note: booking.note, table_number: table, public_token: token(), created_at: iso(Date.now()),
  };
  db.reservations.push(entry);
  return {id: entry.id, status, token: entry.public_token};
}

// ---------------------------------------------------------------------------------------------
// Reports

function range(query) {
  const to = query.get('to') || dayKey(Date.now());
  const from = query.get('from') || dayKey(parseDay(to).getTime() - 29 * DAY);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(from) || !/^\d{4}-\d{2}-\d{2}$/.test(to)) throw bad('Enter dates as YYYY-MM-DD');
  if (from > to) throw bad('The start date must be before the end date');
  const end = parseDay(to); end.setDate(end.getDate() + 1);
  return {from, to, start: parseDay(from).getTime(), end: end.getTime()};
}
const inRange = ({start, end}, time) => { const t = Date.parse(time); return t >= start && t < end; };

function report(query) {
  const span = range(query);
  const orders = db.orders.filter(o => inRange(span, o.created_at));
  const totals = {}, byStatus = {}, byFulfillment = {}, items = {}, daily = {};
  for (const o of orders) {
    byStatus[o.status] = (byStatus[o.status] || 0) + 1;
    if (o.status !== 'completed') continue;
    const t = totals[o.currency] ||= {order_count: 0, total: 0, paid_total: 0};
    t.order_count++; t.total += o.total;
    if (o.payment_status === 'paid') t.paid_total += o.total;
    byFulfillment[o.fulfillment] = (byFulfillment[o.fulfillment] || 0) + 1;
    const d = daily[`${dayKey(Date.parse(o.created_at))}|${o.currency}`] ||= {order_count: 0, total: 0};
    d.order_count++; d.total += o.total;
    for (const line of o.items) {
      const entry = items[`${line.name}|${o.currency}`] ||= {quantity: 0, revenue: 0};
      entry.quantity++; entry.revenue += line.price;
    }
  }
  const bookings = db.reservations.filter(b => inRange(span, b.starts_at) && ['confirmed', 'seated', 'no_show'].includes(b.status));
  return {
    from: span.from, to: span.to, timezone: r().timezone,
    totals: Object.entries(totals).sort().map(([currency, t]) => ({currency, ...t, average: Math.round(t.total / t.order_count)})),
    by_status: Object.entries(byStatus).sort().map(([status, order_count]) => ({status, order_count})),
    by_fulfillment: Object.entries(byFulfillment).sort((a, b) => b[1] - a[1]).map(([fulfillment, order_count]) => ({fulfillment, order_count})),
    top_items: Object.entries(items).map(([key, v]) => { const [name, currency] = key.split('|'); return {name, currency, ...v}; })
      .sort((a, b) => b.quantity - a.quantity || b.revenue - a.revenue || a.name.localeCompare(b.name)).slice(0, 10),
    daily: Object.entries(daily).sort().map(([key, v]) => { const [day, currency] = key.split('|'); return {day, currency, ...v}; }),
    reservations: {count: bookings.length, guests: bookings.reduce((sum, b) => sum + b.party_size, 0), no_shows: bookings.filter(b => b.status === 'no_show').length},
    service_requests: db.requests.filter(q => inRange(span, q.created_at)).length,
  };
}

function csv(query) {
  const span = range(query);
  const cell = value => {
    if (value == null) return '';
    let text = String(value);
    if (/^[=+\-@\t\r]/.test(text) && !/^-?\d+(\.\d+)?$/.test(text)) text = `'${text}`;
    return `"${text.replaceAll('"', '""')}"`;
  };
  const rows = db.orders.filter(o => inRange(span, o.created_at)).map(o => [
    o.id, new Date(o.created_at).toISOString().slice(0, 19), o.fulfillment, o.table_number, o.status, o.payment_status,
    o.payment_method, o.currency, (o.total / 100).toFixed(2), o.items.map(i => i.name).join('; ') || null, o.note,
  ].map(cell).join(','));
  const text = ['order_id,created_at,type,table,status,payment_status,payment_method,currency,total,items,note', ...rows].join('\r\n') + '\r\n';
  return new Response(`﻿${text}`, {headers: {'Content-Type': 'text/csv;charset=UTF-8'}});
}

// ---------------------------------------------------------------------------------------------
// Countries, as in the server's list

const COUNTRY_NAMES = {AU: 'Australia', CA: 'Canada', CH: 'Switzerland', CN: 'China', DE: 'Germany', ES: 'Spain', FR: 'France',
  GB: 'United Kingdom', HK: 'Hong Kong SAR China', IT: 'Italy', NL: 'Netherlands', SG: 'Singapore', US: 'United States'};
const countries = filter => Object.entries(COUNTRY_NAMES).filter(([code]) => filter(code))
  .sort((a, b) => a[1].localeCompare(b[1])).map(([code, name]) => ({code, name}));

// ---------------------------------------------------------------------------------------------
// Routes

const OK = {ok: true};
const notInDemo = () => { throw bad('Passwords and accounts are not used in the online demo.'); };

// The checkout screen: payments are simulated and go through a few seconds after they start.
const DEMO_READER = {id: 'stripe:demo', provider: 'stripe', label: 'Counter reader', online: true, simulated: false, test_mode: true};
const PAID_AFTER_MS = 6000;
const CHECKOUT_METHODS = [
  ['card', 'Card', 'reader', [], 'Tap, insert or swipe your card, phone or watch on the card reader.'],
  ['bank:epc', 'Bank transfer', 'transfer', ['EUR'], 'Scan this code in your banking app. The account, amount and reference are filled in.'],
  ['bank:paynow', 'PayNow', 'transfer', ['SGD'], "Scan this code with PayLah!, your bank's app or any PayNow app."],
  ['bank:upi', 'UPI', 'transfer', ['INR'], "Scan this code with any UPI app: Google Pay, PhonePe, Paytm or your bank's app."],
  ['bank:pix', 'Pix', 'transfer', ['BRL'], "Scan this code with your bank's app to pay with Pix."],
  ['bank:promptpay', 'PromptPay', 'transfer', ['THB'], 'Scan this code with your banking app to pay with PromptPay.'],
  ['bank:swiss', 'QR-bill', 'transfer', ['CHF'], 'Scan this code with your banking app. The account, amount and reference are filled in.'],
  ['bank:duitnow', 'DuitNow QR', 'transfer', ['MYR'], "Scan this code with your banking app, Touch 'n Go or any DuitNow app."],
  ['bank:qris', 'QRIS', 'transfer', ['IDR'], 'Scan this code with your banking app, GoPay, OVO, DANA or any QRIS app.'],
  ['bank:vietqr', 'VietQR', 'transfer', ['VND'], 'Scan this code with your banking app. The account, amount and reference are filled in.'],
  ['stripe:wechat_pay', 'WeChat Pay', 'scan', ['AUD', 'CAD', 'CHF', 'CNY', 'EUR', 'GBP', 'HKD', 'SGD', 'USD'], 'Open WeChat, tap + and Scan, and scan this code.'],
  ['stripe:alipay', 'Alipay', 'phone', ['AUD', 'CAD', 'CNY', 'EUR', 'GBP', 'HKD', 'SGD', 'USD'], "Scan this code with your phone's camera; the page that opens continues in Alipay."],
  ['stripe:paynow', 'PayNow · PayLah!', 'scan', ['SGD'], "Scan this code with PayLah!, your bank's app or any PayNow app."],
  ['stripe:grabpay', 'GrabPay', 'phone', ['SGD'], ''],
  ['stripe:ideal', 'iDEAL', 'phone', ['EUR'], ''],
  ['stripe:bancontact', 'Bancontact', 'phone', ['EUR'], ''],
  ['stripe:twint', 'TWINT', 'phone', ['CHF'], ''],
  ['stripe:klarna', 'Klarna', 'phone', ['AUD', 'CAD', 'CHF', 'EUR', 'GBP', 'USD'], ''],
  ['razorpay:link', 'UPI · cards · net banking', 'phone', ['INR'], "Scan this code with your phone's camera and pay with UPI (Google Pay, PhonePe, Paytm), a card or net banking."],
  ['mercadopago:checkout', 'Mercado Pago', 'phone', ['ARS', 'BRL', 'COP', 'MXN', 'PEN'], ''],
  ['paystack:checkout', 'Card, bank or mobile money', 'phone', ['GHS', 'KES', 'NGN', 'ZAR'], ''],
  ['paypal:paypal', 'PayPal', 'phone', ['AUD', 'BRL', 'CAD', 'CHF', 'EUR', 'GBP', 'HKD', 'MXN', 'SGD', 'USD'], ''],
  ['stripe:card', 'Card on your phone', 'phone', [], "Scan this code with your phone's camera and pay with a card, Apple Pay or Google Pay."],
  ['cash', 'Cash', 'cash', [], 'Please pay at the counter. A member of staff confirms it here.'],
];
const PHONE_HINT = "Scan this code with your phone's camera and pay on the page that opens.";

const BANK_SCHEMES = {EUR: 'epc', CHF: 'swiss', SGD: 'paynow', INR: 'upi', BRL: 'pix', THB: 'promptpay', MYR: 'duitnow', IDR: 'qris', VND: 'vietqr'};
/** Paid in whole units: cash and bank codes only, as in util.rs. */
const WHOLE_UNITS = ['IDR', 'VND'];
const staffConfirmed = method => method === 'cash' || method?.startsWith('bank:');

function checkoutView() {
  const hidden = db.checkoutHidden || [];
  const scheme = BANK_SCHEMES[r().currency] || null;
  const bank = db.bank?.scheme === scheme ? db.bank : null;
  const methods = CHECKOUT_METHODS.filter(([id, , kind, currencies]) => (!currencies.length || currencies.includes(r().currency)) && (kind !== 'transfer' || (bank && id === `bank:${scheme}`))
    && (['cash', 'transfer'].includes(kind) || !WHOLE_UNITS.includes(r().currency)))
    .map(([id, label, kind, , hint]) => ({id, label, kind, hint: hint || PHONE_HINT, hidden: hidden.includes(id)}));
  return {currency: r().currency, methods, receipt_printer: null, kitchen_printer: null, tips_enabled: Boolean(r().tips_enabled), bank_scheme: scheme, bank: db.bank || null};
}

/** A receipt's tax, as checkout.rs works it out: exact when added on top, except for an equal share. */
function taxOf(items, p, tip, rate) {
  const added = items.length > 0 && items.every(item => item.net != null);
  const equal = Boolean(p.split?.people) || (!p.split && items.reduce((sum, item) => sum + item.price, 0) !== p.amount - tip);
  const amount = added && !equal ? items.reduce((sum, item) => sum + item.price - item.net, 0) : includedTax(p.amount - tip, rate);
  return {label: r().tax_label || 'Tax', rate, amount, added};
}

/** The demo's included tax, as checkout.rs works it out. */
const includedTax = (amount, rate) => rate > 0 ? Math.floor((amount * rate * 2 + 10000 + rate) / (2 * (10000 + rate))) : 0;

/** An open bill's tax and bank transfer code, as checkout.rs adds them. */
function billExtras(orders, title) {
  const items = orders.flatMap(o => o.items);
  const billTotal = orders.reduce((sum, o) => sum + o.total, 0);
  const rate = r().tax_rate || 0;
  const added = items.length > 0 && items.every(item => item.net != null);
  const tax = rate > 0 ? {label: r().tax_label || 'Tax', rate, added,
    amount: added ? items.reduce((sum, item) => sum + item.price - item.net, 0) : includedTax(billTotal, rate)} : null;
  const total = left(orders);
  const transfer = checkoutView().methods.some(m => m.kind === 'transfer' && !m.hidden);
  const reference = orders.length ? `TB${orders[0].id}` : '';
  const code = transfer && total > 0 && db.bank?.scheme === 'epc'
    ? `BCD\n002\n1\nSCT\n\n${db.bank.name || ''}\n${db.bank.iban || ''}\nEUR${(total / 100).toFixed(2)}\n\n\n${reference} ${title}` : null;
  return {tax, restaurant: r().name, bank_code: code, bank_reference: code ? reference : null};
}

/** Unpaid orders of a table or one order. */
function owing(table, order) {
  return db.orders.filter(o => o.status !== 'cancelled' && o.status !== 'awaiting_payment' && o.payment_status === 'unpaid'
    && (table != null ? o.table_number === table : o.id === order)).sort((a, b) => a.id - b.id);
}

/** Bill lines; an open bill's lines also list items guests sharing them paid part of. */
function lines(items, open = false) {
  const list = [];
  items.forEach(item => {
    let line = list.find(l => l.name === item.name && l.price === item.price);
    if (line) { line.count += 1; line.paid += item.paid ? 1 : 0; }
    else list.push(line = {name: item.name, price: item.price, ...(item.net != null ? {net: item.net} : {}), count: 1, paid: item.paid ? 1 : 0});
    if (open && !item.paid && item.shared) (line.shared ||= []).push({of: item.shared.of, left: item.shared.of - item.shared.count, owed: owed(item)});
  });
  return list;
}

// Split bills, as checkout.rs splits them.
const left = orders => orders.reduce((sum, o) => sum + o.total - (o.paid_part || 0), 0);
/** What is still owed on an item: its price, less what guests sharing it already paid. */
const owed = item => item.price - (item.shared?.paid || 0);
const byItem = orders => orders.every(o => (o.paid_part || 0) === o.items.reduce((sum, i) => sum + (i.paid ? i.price : i.price - owed(i)), 0));
/** One guest's part when the table said who had what, as checkout.rs shares_part works it out. */
function sharesPart(orders, picks) {
  if (!byItem(orders)) throw bad('This bill is being split equally, so it can no longer be split by item. Pay an equal share or the rest.');
  const taken = [];
  for (const pick of picks) {
    const of = int(pick.of) || 1, count = int(pick.count) || 1;
    if (of < 1 || of > 50 || count < 1 || count > 500) throw invalid();
    for (let n = 0; n < count; n++) {
      const units = orders.flatMap(o => o.items.map((item, index) => ({o, index, item})))
        .filter(({o, index, item}) => !item.paid && item.name === pick.name && item.price === pick.price && !taken.some(s => s.order === o.id && s.index === index));
      const found = (of > 1 && units.find(({item}) => item.shared?.of === of && item.shared.count < of)) || units.find(({item}) => !item.shared);
      if (!found) throw bad('Some of these items are already paid. Please choose again.');
      const guestsLeft = of - (found.item.shared?.count || 0);
      taken.push({order: found.o.id, index: found.index, of, amount: Math.ceil(owed(found.item) / guestsLeft)});
    }
  }
  const amount = taken.reduce((sum, s) => sum + s.amount, 0);
  if (!taken.length || amount <= 0) throw bad('Choose what you are paying for.');
  return {amount, split: {shares: taken}};
}

function splitPart(orders, people, picks, shares) {
  if (Array.isArray(shares)) return sharesPart(orders, shares);
  if (people > 1) return {amount: Math.ceil(left(orders) / people), split: {people}};
  if (!Array.isArray(picks)) return {amount: left(orders), split: null};
  if (!byItem(orders)) throw bad('This bill is being split equally, so it can no longer be split by item. Pay an equal share or the rest.');
  const taken = [];
  let amount = 0;
  for (const pick of picks) {
    let count = int(pick.count) || 0;
    // Whole items first, then ones others shared part of.
    [false, true].forEach(shared => orders.forEach(o => o.items.forEach((item, index) => {
      if (count > 0 && !item.paid && Boolean(item.shared) === shared && item.name === pick.name && item.price === pick.price && !taken.some(([id, i]) => id === o.id && i === index)) {
        taken.push([o.id, index]); amount += owed(item); count -= 1;
      }
    })));
    if (count > 0) throw bad('Some of these items are already paid. Please choose again.');
  }
  if (!taken.length || amount <= 0) throw bad('Choose what you are paying for.');
  return {amount, split: {items: taken}};
}

function paymentView(p) {
  if (p.status === 'pending' && !staffConfirmed(p.method) && Date.now() - p.started > PAID_AFTER_MS) payDemo(p);
  const {id, status, message, amount, tip = 0, currency, provider, reader, method, qr, receipt_token, table_number, order_id, split = null} = p;
  return {id, status, message, amount, tip, currency, provider, reader, method, qr, receipt_token, table_number, order_id, split};
}

function payDemo(p) {
  const now = iso(Date.now());
  const paidWith = p.method === 'card' ? 'card' : p.method === 'cash' ? 'cash' : p.method.startsWith('bank:') ? 'transfer' : 'online';
  const open = db.orders.filter(o => p.order_ids.includes(o.id) && o.payment_status === 'unpaid').sort((a, b) => a.id - b.id);
  if (p.split?.items) p.split.items.forEach(([id, index]) => {
    const o = open.find(order => order.id === id), item = o?.items[index];
    if (item && !item.paid) { o.paid_part = (o.paid_part || 0) + owed(item); item.paid = true; }
  });
  else if (p.split?.shares) p.split.shares.forEach(share => {
    const o = open.find(order => order.id === share.order), item = o?.items[share.index];
    if (!item || item.paid) return;
    const cost = Math.min(share.amount, owed(item));
    if (share.of > 1) {
      item.shared = {of: share.of, count: (item.shared?.count || 0) + 1, paid: (item.shared?.paid || 0) + cost};
      if (item.shared.count >= share.of || item.shared.paid >= item.price) item.paid = true;
    } else item.paid = true;
    o.paid_part = (o.paid_part || 0) + cost;
  });
  else if (p.split?.people) {
    let rest = p.amount - (p.tip || 0);
    open.forEach(o => { const share = Math.max(0, Math.min(rest, o.total - (o.paid_part || 0))); o.paid_part = (o.paid_part || 0) + share; rest -= share; });
  }
  open.filter(o => !p.split || (o.paid_part || 0) >= o.total)
    .forEach(o => Object.assign(o, {payment_status: 'paid', payment_method: paidWith, paid_at: now, updated_at: now, status: o.status === 'ready' ? 'completed' : o.status}));
  if (p.table_number != null && !owing(p.table_number, null).length) {
    db.requests.filter(q => q.table_number === p.table_number && q.status === 'new').forEach(q => Object.assign(q, {status: 'completed', completed_at: now}));
    db.tables[p.table_number] = 'cleaning';
  }
  Object.assign(p, {status: 'paid', paid: Date.now()});
  save();
}

function findPayment(id) {
  const p = (db.payments || []).find(entry => entry.id === id);
  if (!p) throw missing('Payment not found');
  return p;
}

const routes = [
  ['GET', /^\/health$/, () => ({status: 'ok'})],
  ['POST', /^\/(login|register)$/, () => ({token: 'demo'})],
  ['POST', /^\/password\/forgot$/, () => OK],
  ['POST', /^\/password\/reset$/, notInDemo],
  ['PUT', /^\/password$/, notInDemo],

  ['GET', /^\/me$/, () => ({...profile(), id: 1, slug: r().slug, role: 'owner', user_name: r().name, user_email: r().email, email: r().email, addons: addonsOn(), shop_kind: r().shop_kind || null})],
  ['GET', /^\/addons$/, () => addonsView()],
  ['PUT', /^\/addons\/([a-z]+)$/, (m, body) => {
    const addon = ADDONS.find(([id]) => id === m[1]);
    if (!addon) throw missing('No such add-on');
    const [id, , , , kind, , , needs] = addon;
    if (kind === 'service') throw bad('Connect or disconnect this service under More → Payments.');
    const on = Boolean(body.on);
    if (on && needs && !addonsOn().includes(needs)) throw bad(`Turn on ${ADDONS.find(([other]) => other === needs)[2]} first.`);
    if (kind.startsWith('column:')) r()[kind.slice(7)] = on;
    else (r().addons ||= {})[id] = on;
    if (!on) for (const other of ADDONS) if (other[7] === id && other[4].startsWith('column:')) r()[other[4].slice(7)] = false;
    return addonsView();
  }],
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
  ['PUT', /^\/design\/image$/, (m, body) => { photos.hero = photoUrl(body); return OK; }],
  ['DELETE', /^\/design\/image$/, () => { delete photos.hero; return OK; }],
  ['PUT', /^\/design\/logo$/, (m, body) => { photos.logo = photoUrl(body); return OK; }],
  ['DELETE', /^\/design\/logo$/, () => { delete photos.logo; return OK; }],
  ['GET', /^\/network$/, () => ({address: location.origin, local_address: null, loopback_only: false, devices: [
    {address: '192.168.1.42', agent: 'Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Version/17.0 Mobile/15E148 Safari/604.1',
      user: 'Sam', seen_at: new Date(Date.now() - 180000).toISOString(), this_device: false},
    {address: '192.168.1.31', agent: navigator.userAgent, user: 'Owner', seen_at: new Date().toISOString(), this_device: true},
  ]})],
  ['GET', /^\/terminals$/, () => ({readers: [DEMO_READER], problems: []})],
  ['GET', /^\/payments\/attention$/, () => []],
  ['GET', /^\/setup$/, () => setupView()],
  ['PUT', /^\/setup$/, (m, body) => { db.setup ||= {}; if (body.done === false) delete db.setup[body.step]; else db.setup[body.step] = Date.now(); return setupView(); }],
  ['GET', /^\/payments$/, () => ({providers: ['stripe', 'mollie', 'paypal', 'razorpay', 'mercadopago', 'paystack', 'sumup'].map(provider => ({provider, connected: false, online_enabled: false}))})],
  ['PUT', /^\/payments\/(stripe|mollie|paypal|razorpay|mercadopago|paystack|sumup)$/, () => { throw bad('Online payments work in TableMan on your own computer, not in this demo.'); }],
  ['GET', /^\/checkout$/, () => checkoutView()],
  ['PUT', /^\/checkout$/, (m, body) => {
    if (body.receipt_printer || body.kitchen_printer) throw bad('Printers work in TableMan on your own computer, not in this demo.');
    if (body.bank) {
      const scheme = BANK_SCHEMES[r().currency];
      if (!scheme) throw bad('TableMan has no bank payment codes for this currency yet.');
      db.bank = Object.keys(body.bank).length ? {...body.bank, scheme} : null;
    }
    if (Array.isArray(body.hidden)) db.checkoutHidden = body.hidden.filter(id => CHECKOUT_METHODS.some(([known]) => known === id));
    return checkoutView();
  }],
  ['GET', /^\/checkout\/bill$/, (m, body, query) => {
    const table = int(query.get('table')), order = int(query.get('order'));
    if ((table == null) === (order == null) || Number.isNaN(table) || Number.isNaN(order)) throw invalid();
    const orders = owing(table, order);
    return {title: table != null ? `Table ${table}` : `Order #${order}`, table_number: table, order_id: order, orders: orders.length,
      lines: lines(orders.flatMap(o => o.items), true), total: left(orders), paid: orders.reduce((sum, o) => sum + (o.paid_part || 0), 0),
      bill_total: orders.reduce((sum, o) => sum + o.total, 0), by_item: byItem(orders), currency: orders[0]?.currency || r().currency,
      ...billExtras(orders, table != null ? `Table ${table}` : `Order #${order}`)};
  }],
  ['POST', /^\/checkout\/bill\/print$/, () => { throw bad('Receipt printers work in TableMan on your own computer, not in this demo.'); }],
  ['POST', /^\/checkout\/unlock$/, (m, body) => {
    if (!trimmed(body.password)) throw bad('Wrong password.');
    return OK;
  }],
  ['POST', /^\/terminal-payments$/, (m, body) => {
    const table = int(body.table_number), order = int(body.order_id);
    const orders = owing(table, order);
    if (!orders.length) throw bad('Nothing to pay: there are no unpaid orders.');
    const method = body.reader ? 'card' : body.method;
    const known = CHECKOUT_METHODS.find(([id]) => id === method);
    if (!known) throw bad('Unknown payment method');
    db.payments ||= [];
    const {amount: part, split} = splitPart(orders, int(body.people), body.items, body.shares);
    const tip = int(body.tip) || 0;
    if (tip < 0 || tip > part) throw bad('The tip cannot be more than the bill.');
    const amount = part + tip;
    if (db.payments.some(other => other.status === 'pending' && (split || other.split) && other.order_ids.some(id => orders.some(o => o.id === id)))) {
      throw new Fail(409, 'Another payment for this bill is in progress. Finish or cancel it first.');
    }
    const id = nextId();
    const qr = known[2] === 'transfer' ? `BCD\n002\n1\nSCT\n\n${db.bank?.name || ''}\n${db.bank?.iban || ''}\nEUR${(amount / 100).toFixed(2)}\n\n\nTM${id}`
      : ['scan', 'phone'].includes(known[2]) ? `https://example.com/tableman-demo-payment/${method}` : null;
    const p = {id, status: 'pending', message: null, amount, tip, split, currency: orders[0].currency,
      provider: method === 'cash' ? 'cash' : method.split(':')[0], reader: body.reader || null, method, receipt_token: token(), started: Date.now(), qr,
      table_number: table, order_id: order, order_ids: orders.map(o => o.id)};
    db.payments.push(p);
    return paymentView(p);
  }],
  ['GET', /^\/terminal-payments\/(\d+)$/, m => paymentView(findPayment(Number(m[1])))],
  ['POST', /^\/terminal-payments\/(\d+)\/cancel$/, m => {
    const p = findPayment(Number(m[1]));
    if (p.status === 'pending') Object.assign(p, {status: 'cancelled', message: 'Cancelled.'});
    return paymentView(p);
  }],
  ['POST', /^\/terminal-payments\/(\d+)\/cash$/, (m, body) => {
    const p = findPayment(Number(m[1]));
    if (!trimmed(body.password)) throw bad('Wrong password.');
    if (p.status === 'pending') payDemo(p);
    return paymentView(p);
  }],
  ['POST', /^\/terminal-payments\/(\d+)\/simulate$/, m => { const p = findPayment(Number(m[1])); if (p.status === 'pending') payDemo(p); return paymentView(p); }],
  ['POST', /^\/terminal-payments\/(\d+)\/print$/, () => { throw bad('Receipt printers work in TableMan on your own computer, not in this demo.'); }],
  ['GET', /^\/receipts\/([^/]+)$/, m => {
    const p = (db.payments || []).find(entry => entry.receipt_token === m[1]);
    if (!p) throw missing('Receipt not found');
    paymentView(p);
    const paidAt = p.paid || p.started;
    const orders = db.orders.filter(o => p.order_ids.includes(o.id));
    const items = orders.flatMap(o => o.items.map((item, index) => ({...item, order: o.id, index})))
      .filter(item => p.split?.items ? p.split.items.some(([id, i]) => id === item.order && i === item.index)
        : p.split?.shares ? p.split.shares.some(s => s.order === item.order && s.index === item.index) : !(p.split == null && item.paid))
      .map(item => {
        // Their part of a shared item: "Pizza (1/3)" at what they paid for it.
        const share = p.split?.shares?.find(s => s.order === item.order && s.index === item.index);
        if (!share || share.of < 2) return {...item, paid: false};
        const net = item.net != null ? {net: Math.round(item.net * share.amount / Math.max(1, item.price))} : {};
        return {...item, ...net, name: `${item.name} (1/${share.of})`, price: share.amount, paid: false};
      });
    const sum = items.reduce((total, item) => total + item.price, 0);
    const tip = p.tip || 0, rate = r().tax_rate || 0;
    return {number: p.id, status: p.status, restaurant: {name: r().name, address: r().address || null, phone: r().phone || null, review_url: r().google_review_url || null,
      hero_style: r().hero_style, brand_color: r().brand_color || null, brand_mode: r().brand_mode || null, logo_url: photos.logo || null},
      table_number: p.table_number, order_id: p.order_id, lines: lines(items),
      split: p.split?.people || (!p.split && sum !== p.amount - tip) ? 'equal' : p.split?.items || p.split?.shares ? 'items' : null, bill_total: orders.reduce((total, o) => total + o.total, 0),
      amount: p.amount, tip, tax: rate ? taxOf(items, p, tip, rate) : null, currency: p.currency, method: CHECKOUT_METHODS.find(([id]) => id === p.method)?.[1] || 'Card',
      paid_at: iso(paidAt), local_time: new Date(paidAt).toLocaleString()};
  }],
  ['GET', /^\/backup$/, () => { (db.setup ||= {}).backup = Date.now(); save(); return {tableman_backup: 1, demo: true, created_at: new Date().toISOString(), data: db}; }],
  ['POST', /^\/backup$/, (m, body) => {
    const backup = body.backup || {};
    if (backup.tableman_backup !== 1) throw bad('This is not a TableMan backup file, or the file is damaged.');
    if (!backup.demo || !backup.data?.restaurant) throw bad('The demo can only restore backups saved from the demo.');
    db = backup.data;
    return {restored: {menu: db.menu.length, orders: db.orders.length}};
  }],
  ['GET', /^\/countries$/, () => countries(() => true)],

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
    const valid = items.map(validItem);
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
    if (photo) photos[item.id] = photo;
    return {id: item.id};
  }],
  ['PUT', /^\/menu\/(\d+)$/, (m, body) => {
    const item = findBy(db.menu, m[1], 'Menu item');
    Object.assign(item, validItem(body));
    if (body.available !== undefined) item.available = Boolean(body.available);
    if (body.translations && typeof body.translations === 'object') item.translations = body.translations;
    return OK;
  }],
  ['DELETE', /^\/menu\/(\d+)$/, m => { db.menu = db.menu.filter(i => i.id !== Number(m[1])); return OK; }],
  ['PUT', /^\/menu\/(\d+)\/availability$/, (m, body) => { findBy(db.menu, m[1], 'Menu item').available = Boolean(body.available); return OK; }],
  ['PUT', /^\/menu\/(\d+)\/photo$/, (m, body) => { findBy(db.menu, m[1], 'Menu item'); photos[m[1]] = photoUrl(body); return OK; }],
  ['DELETE', /^\/menu\/(\d+)\/photo$/, m => { delete photos[m[1]]; return OK; }],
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
  ['POST', /^\/orders\/\d+\/courier$/, () => { throw bad('Couriers work in TableMan on your own computer, not in this demo.'); }],
  ['PUT', /^\/menu\/order$/, (m, body) => {
    const ids = Array.isArray(body.ids) ? body.ids : null;
    if (!ids) throw invalid();
    if ([...ids].sort((a, b) => a - b).join() !== db.menu.map(i => i.id).sort((a, b) => a - b).join()) throw bad('The menu has changed. Refresh the page and try again.');
    ids.forEach((id, i) => { db.menu.find(entry => entry.id === id).position = i + 1; });
    return OK;
  }],

  ['GET', /^\/orders$/, (m, body, query) => {
    if (query.get('active') === 'true') return db.orders.filter(o => ACTIVE.includes(o.status)).sort((a, b) => a.id - b.id).map(orderView);
    const status = query.get('status');
    return db.orders.filter(o => !status || o.status === status).sort((a, b) => b.id - a.id).slice(0, 200).map(orderView);
  }],
  ['POST', /^\/orders$/, (m, body) => placeOrder(body, 'staff')],
  ['POST', /^\/orders\/\d+\/ticket$/, () => { throw bad('Kitchen printers work in TableMan on your own computer, not in this demo.'); }],
  ['GET', /^\/reservations\/calendar$/, () => { throw bad('The bookings calendar works in TableMan on your own computer, not in this demo.'); }],
  ['POST', /^\/reservations\/calendar$/, () => { throw bad('The bookings calendar works in TableMan on your own computer, not in this demo.'); }],
  ['PUT', /^\/orders\/(\d+)$/, (m, body) => {
    const order = findBy(db.orders, m[1], 'Order');
    if (![...ACTIVE, 'completed', 'cancelled'].includes(body.status)) throw bad('Invalid status');
    Object.assign(order, {status: body.status, updated_at: iso(Date.now())});
    return OK;
  }],
  ['PUT', /^\/orders\/(\d+)\/payment$/, (m, body) => {
    const order = findBy(db.orders, m[1], 'Order');
    if (!['paid', 'unpaid'].includes(body.payment_status)) throw bad('Invalid payment status');
    const now = iso(Date.now());
    Object.assign(order, {payment_status: body.payment_status, paid_at: body.payment_status === 'paid' ? now : null, updated_at: now});
    if (body.payment_method) order.payment_method = body.payment_method;
    return OK;
  }],

  ['GET', /^\/requests$/, (m, body, query) => query.get('active') === 'true'
    ? db.requests.filter(q => q.status === 'new').sort((a, b) => a.id - b.id)
    : [...db.requests].sort((a, b) => b.id - a.id).slice(0, 200)],
  ['PUT', /^\/requests\/(\d+)$/, (m, body) => {
    const request = findBy(db.requests, m[1], 'Request');
    if (!['new', 'completed'].includes(body.status)) throw bad('Invalid status');
    Object.assign(request, {status: body.status, completed_at: body.status === 'completed' ? iso(Date.now()) : null});
    return OK;
  }],

  ['GET', /^\/tables$/, () => {
    const now = Date.now();
    return Array.from({length: r().tables_count}, (_, i) => {
      const n = i + 1;
      const orders = db.orders.filter(o => o.table_number === n);
      const next = db.reservations.filter(b => b.table_number === n && b.status === 'confirmed'
        && Date.parse(b.starts_at) >= now - 30 * MINUTE && Date.parse(b.starts_at) <= now + 3 * HOUR)
        .sort((a, b) => Date.parse(a.starts_at) - Date.parse(b.starts_at))[0];
      return {
        table_number: n, status: db.tables[n] || 'available',
        active_orders: orders.filter(o => ACTIVE.includes(o.status)).length,
        open_requests: db.requests.filter(q => q.table_number === n && q.status === 'new').length,
        unpaid_total: orders.filter(o => o.status !== 'cancelled' && o.payment_status === 'unpaid' && o.currency === r().currency).reduce((sum, o) => sum + o.total - (o.paid_part || 0), 0),
        upcoming_reservation: next ? `${next.guest_name} · ${next.party_size}` : null,
      };
    });
  }],
  ['PUT', /^\/tables\/(\d+)$/, (m, body) => {
    checkTable(Number(m[1]));
    if (!['available', 'occupied', 'reserved', 'cleaning'].includes(body.status)) throw bad('Invalid table status');
    db.tables[m[1]] = body.status;
    return OK;
  }],
  ['GET', /^\/tables\/(\d+)\/bill$/, m => {
    const number = Number(m[1]);
    checkTable(number);
    const orders = db.orders.filter(o => o.table_number === number && o.status !== 'cancelled' && o.payment_status === 'unpaid').sort((a, b) => a.id - b.id);
    const totals = {};
    orders.forEach(o => { totals[o.currency] = (totals[o.currency] || 0) + o.total; });
    return {
      table_number: number,
      orders: orders.map(({id, items, total, currency, status, created_at}) => ({id, items, total, currency, status, created_at})),
      totals: Object.entries(totals).sort().map(([currency, total]) => ({currency, total})),
    };
  }],
  ['POST', /^\/tables\/(\d+)\/settle$/, (m, body) => {
    const number = Number(m[1]);
    if (!['cash', 'card', 'transfer', 'other'].includes(body.payment_method)) throw bad('Invalid payment method');
    checkTable(number);
    const now = iso(Date.now());
    let paid = 0;
    for (const o of db.orders.filter(o => o.table_number === number && o.status !== 'cancelled' && o.payment_status === 'unpaid')) {
      Object.assign(o, {payment_status: 'paid', payment_method: body.payment_method, paid_at: now, updated_at: now, status: o.status === 'ready' ? 'completed' : o.status});
      paid++;
    }
    db.requests.filter(q => q.table_number === number && q.status === 'new').forEach(q => Object.assign(q, {status: 'completed', completed_at: now}));
    db.tables[number] = 'cleaning';
    return {ok: true, orders_paid: paid};
  }],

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

  ['GET', /^\/reservations$/, (m, body, query) => {
    const since = Date.now() - 3 * HOUR;
    const scope = query.get('scope') || 'upcoming';
    if (!['upcoming', 'past'].includes(scope)) throw bad('Invalid scope');
    const upcoming = scope === 'upcoming';
    return db.reservations.filter(b => (Date.parse(b.starts_at) >= since) === upcoming)
      .sort((a, b) => (Date.parse(a.starts_at) - Date.parse(b.starts_at)) * (upcoming ? 1 : -1)).map(reservationView);
  }],
  ['POST', /^\/reservations$/, (m, body) => {
    const booking = validBooking(body);
    const table = int(body.table_number);
    if (table !== null) checkTable(table);
    if (booking.start <= Date.now() - 12 * HOUR) throw bad('Choose a current or future date and time');
    return addBooking(booking, 'confirmed', table);
  }],
  ['PUT', /^\/reservations\/(\d+)$/, (m, body) => {
    const booking = findBy(db.reservations, m[1], 'Reservation');
    const table = int(body.table_number);
    if (body.status && !['pending', 'confirmed', 'declined', 'cancelled', 'seated', 'no_show'].includes(body.status)) throw bad('Invalid status');
    if (table !== null) checkTable(table);
    if (body.status) booking.status = body.status;
    if (body.clear_table) booking.table_number = null;
    else if (table !== null) booking.table_number = table;
    return OK;
  }],
  ['GET', /^\/reservation-settings$/, () => ({
    timezone: r().timezone, duration_minutes: r().duration, capacity: r().capacity, auto_confirm: r().auto_confirm,
    tables_count: r().tables_count, default_capacity: r().tables_count * 4, hours: hoursView(),
  })],
  ['PUT', /^\/reservation-settings$/, (m, body) => {
    const duration = int(body.duration_minutes), cap = int(body.capacity);
    if (!body.timezone || !(duration >= 15 && duration <= 480) || Number.isNaN(cap) || (cap !== null && !(cap >= 1 && cap <= 5000)) || !Array.isArray(body.hours)) throw invalid();
    for (const h of body.hours) {
      if (!/^\d{2}:\d{2}$/.test(h.opens || '') || !/^\d{2}:\d{2}$/.test(h.closes || '') || !(h.weekday >= 1 && h.weekday <= 7)) throw bad('Enter opening hours as HH:MM');
      if (h.closes <= h.opens) throw bad('Closing time must be after opening time on the same day');
    }
    Object.assign(r(), {timezone: body.timezone, duration, capacity: cap, auto_confirm: Boolean(body.auto_confirm)});
    db.hours = body.hours.map(h => ({weekday: Number(h.weekday), opens: h.opens, closes: h.closes}));
    return OK;
  }],
  ['GET', /^\/timezones$/, () => (Intl.supportedValuesOf?.('timeZone') || [localZone()]).filter(z => z.includes('/')).sort()],

  ['GET', /^\/reports\/day$/, (m, body, query) => dayReport(query.get('date'))],
  ['POST', /^\/reports\/day\/close$/, (m, body) => {
    const counted = int(body.counted_cash);
    if (!(counted >= 0)) throw bad('Enter the cash you counted.');
    const report = dayReport(body.date);
    db.closes ||= {};
    db.closes[report.day] = {counted_cash: counted, expected_cash: report.expected_cash, note: trimmed(body.note), closed_by: 'Owner', closed_at: iso(Date.now())};
    return dayReport(report.day);
  }],
  ['POST', /^\/reports\/day\/print$/, () => { throw bad('Receipt printers work in TableMan on your own computer, not in this demo.'); }],

  ['GET', /^\/waitlist$/, () => {
    const list = (db.waitlist || []).filter(e => Date.now() - Date.parse(e.created_at) < 12 * HOUR).map(withoutToken);
    return {active: list.filter(e => ['waiting', 'called'].includes(e.status)), done: list.filter(e => !['waiting', 'called'].includes(e.status)).reverse().slice(0, 20)};
  }],
  ['POST', /^\/waitlist$/, (m, body) => ({id: joinWaitlist(body).id})],
  ['PUT', /^\/waitlist\/(\d+)$/, (m, body) => {
    const entry = findBy(db.waitlist || [], m[1], 'Waitlist entry');
    if (!['waiting', 'called', 'seated', 'left'].includes(body.status)) throw bad('Invalid status');
    const table = int(body.table_number);
    if (table != null) checkTable(table);
    Object.assign(entry, {status: body.status, table_number: table ?? entry.table_number}, body.status === 'called' ? {called_at: iso(Date.now())} : {});
    return OK;
  }],
  ['GET', /^\/public\/([^/]+)\/waitlist$/, m => {
    checkSlug(m[1]);
    return {enabled: Boolean(r().waitlist_enabled), waiting: (db.waitlist || []).filter(e => e.status === 'waiting').length};
  }],
  ['POST', /^\/public\/([^/]+)\/waitlist$/, (m, body) => {
    checkSlug(m[1]);
    if (!r().waitlist_enabled) throw bad('This restaurant has no waitlist right now. Please ask a member of staff.');
    const entry = joinWaitlist(body);
    return {id: entry.id, token: entry.public_token};
  }],
  ['GET', /^\/public\/([^/]+)\/waitlist\/([^/]+)$/, m => {
    checkSlug(m[1]);
    const entry = (db.waitlist || []).find(e => e.public_token === m[2]);
    if (!entry) throw missing('You are not on the waitlist.');
    const {guest_name, party_size, status, table_number, created_at, called_at} = entry;
    const ahead = db.waitlist.filter(e => e.status === 'waiting' && e.id < entry.id).length;
    return {guest_name, party_size, status, table_number, created_at, called_at, ...(status === 'waiting' ? {ahead} : {})};
  }],
  ['POST', /^\/public\/([^/]+)\/waitlist\/([^/]+)\/leave$/, m => {
    checkSlug(m[1]);
    const entry = (db.waitlist || []).find(e => e.public_token === m[2] && ['waiting', 'called'].includes(e.status));
    if (!entry) throw bad('You are no longer on the waitlist.');
    entry.status = 'left';
    return OK;
  }],

  ['GET', /^\/reports$/, (m, body, query) => report(query)],
  ['GET', /^\/reports\/orders\.csv$/, (m, body, query) => csv(query)],

  ['GET', /^\/public\/([^/]+)$/, m => {
    checkSlug(m[1]);
    const view = {...profile(), menu: menuItems(), opening_hours: hoursView()};
    // Add-ons that are off leave no trace on the guest page.
    const on = addonsOn();
    if (!on.includes('languages')) view.menu_languages = {...view.menu_languages, extra: []};
    if (!on.includes('google')) view.google_review_url = null;
    return view;
  }],
  ['POST', /^\/public\/([^/]+)\/orders$/, (m, body) => {
    checkSlug(m[1]);
    if (r().ordering_enabled === false) throw bad('This restaurant does not take orders online. Please order with a member of staff.');
    return placeOrder(body, 'guest');
  }],
  ['GET', /^\/public\/([^/]+)\/orders\/([^/]+)$/, m => {
    checkSlug(m[1]);
    const o = db.orders.find(order => order.public_token === m[2]);
    if (!o) throw missing('Order not found');
    const {id, status, payment_status, items, total, currency, fulfillment, table_number, created_at} = o;
    return {id, status, payment_status, items, total, currency, fulfillment, table_number, created_at};
  }],
  ['POST', /^\/public\/([^/]+)\/requests$/, (m, body) => {
    checkSlug(m[1]);
    const table = int(body.table_number);
    if (!(table >= 1)) throw invalid();
    if (!['assistance', 'water', 'bill'].includes(body.request_type)) throw bad('Invalid request type');
    checkTable(table);
    let request = db.requests.find(q => q.table_number === table && q.request_type === body.request_type && q.status === 'new');
    if (!request) {
      request = {id: nextId(), owner_id: 1, table_number: table, request_type: body.request_type, status: 'new', created_at: iso(Date.now()), completed_at: null};
      db.requests.push(request);
    }
    return {id: request.id, status: request.status};
  }],
  ['GET', /^\/public\/([^/]+)\/availability$/, (m, body, query) => {
    checkSlug(m[1]);
    const date = query.get('date') || '', party = int(query.get('party') ?? 2);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) throw bad('Enter a date as YYYY-MM-DD');
    const result = {hours_configured: db.hours.length > 0, timezone: r().timezone, max_party_size: capacity(), slots: []};
    if (!db.hours.length || !(party >= 1) || parseDay(date).getTime() > Date.now() + 180 * DAY) return result;
    result.slots = slots(date, party).map(start => ({
      starts_at: iso(start).replace(/\.\d{3}Z$/, 'Z'),
      label: new Date(start).toLocaleTimeString([], {hour: '2-digit', minute: '2-digit', hour12: false}),
    }));
    return result;
  }],
  ['POST', /^\/public\/([^/]+)\/reservations$/, (m, body) => {
    checkSlug(m[1]);
    if (r().reservations_enabled === false) throw bad('This restaurant does not take reservations online. Please call the restaurant.');
    const booking = validBooking(body);
    if (booking.start <= Date.now()) throw bad('Choose a future date and time');
    if (booking.start > Date.now() + 180 * DAY) throw bad('Reservations open up to 180 days ahead');
    if (booking.party > capacity()) throw bad(`For groups larger than ${capacity()}, please contact the restaurant directly`);
    if (!withinHours(booking.start)) throw bad('The restaurant does not take reservations at that time. Choose another time.');
    if (!fits(holding(), booking.start, booking.party)) throw new Fail(409, 'That time is fully booked. Choose another time.');
    return addBooking(booking, r().auto_confirm ? 'confirmed' : 'pending');
  }],
  ['GET', /^\/public\/([^/]+)\/reservations\/([^/]+)$/, m => {
    checkSlug(m[1]);
    const b = db.reservations.find(entry => entry.public_token === m[2]);
    if (!b) throw missing('Reservation not found');
    const {guest_name, party_size, starts_at, status, note} = b;
    return {guest_name, party_size, starts_at, status, note};
  }],
  ['POST', /^\/public\/([^/]+)\/reservations\/([^/]+)\/cancel$/, m => {
    checkSlug(m[1]);
    const b = db.reservations.find(entry => entry.public_token === m[2]);
    if (!b) throw missing('Reservation not found');
    if (!['pending', 'confirmed'].includes(b.status) || Date.parse(b.starts_at) <= Date.now()) {
      throw bad('This reservation can no longer be cancelled online. Please contact the restaurant.');
    }
    b.status = 'cancelled';
    return OK;
  }],
];

function joinWaitlist(body) {
  const name = trimmed(body.guest_name), party = int(body.party_size);
  if (!name || name.length > 120) throw invalid();
  if (!(party >= 1 && party <= 100)) throw bad('Enter how many you are, from 1 to 100.');
  db.waitlist ||= [];
  const entry = {id: nextId(), guest_name: name, party_size: party, contact: trimmed(body.contact), status: 'waiting', table_number: null,
    public_token: token(), created_at: iso(Date.now()), called_at: null};
  db.waitlist.push(entry);
  return entry;
}

/** The end-of-day report for a day in this browser's time zone, as reports.rs makes it. */
function dayReport(date) {
  const day = date || dayKey(Date.now());
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day)) throw bad('Enter dates as YYYY-MM-DD');
  const start = parseDay(day).getTime(), end = start + DAY;
  const within = time => { const t = Date.parse(time); return t >= start && t < end; };
  const takings = {};
  const add = (method, amount) => { takings[method] ||= {amount: 0, payments: 0}; takings[method].amount += amount; takings[method].payments += 1; };
  db.orders.filter(o => o.payment_status === 'paid' && o.paid_at && within(o.paid_at) && o.total - (o.paid_part || 0) > 0)
    .forEach(o => add(['cash', 'card', 'transfer', 'online', 'other'].includes(o.payment_method) ? o.payment_method : 'unrecorded', o.total - (o.paid_part || 0)));
  const taking = p => p.method === 'cash' ? 'cash' : p.method === 'card' ? 'card' : p.method.startsWith('bank:') ? 'transfer' : 'online';
  const paidToday = (db.payments || []).filter(p => p.status === 'paid' && within(iso(p.paid)));
  paidToday.filter(p => p.split).forEach(p => add(taking(p), p.amount));
  // Tips of whole-bill payments come on top of their orders.
  paidToday.filter(p => !p.split && p.tip > 0).forEach(p => { add(taking(p), p.tip); takings[taking(p)].payments -= 1; });
  const tips = paidToday.reduce((sum, p) => sum + (p.tip || 0), 0);
  const taxed = Object.values(takings).reduce((sum, t) => sum + t.amount, 0) - tips;
  const placed = db.orders.filter(o => within(o.created_at) && o.status !== 'awaiting_payment');
  const live = placed.filter(o => o.status !== 'cancelled');
  const unpaid = live.filter(o => o.payment_status === 'unpaid');
  const counts = {};
  live.flatMap(o => o.items).forEach(item => { counts[item.name] ||= {name: item.name, quantity: 0, revenue: 0}; counts[item.name].quantity += 1; counts[item.name].revenue += item.price; });
  const labels = {cash: 'Cash', card: 'Card', transfer: 'Bank transfer', online: 'Online and app payments', other: 'Other', unrecorded: 'Not recorded'};
  const close = db.closes?.[day];
  return {
    day, today: day === dayKey(Date.now()), timezone: localZone(), currency: r().currency,
    takings: Object.keys(labels).filter(method => takings[method]).map(method => ({method, label: labels[method], ...takings[method]})),
    takings_total: Object.values(takings).reduce((sum, t) => sum + t.amount, 0),
    expected_cash: takings.cash?.amount || 0,
    tips, tax: {label: r().tax_label || 'Tax', amount: includedTax(taxed, r().tax_rate || 0)},
    orders: {count: live.length, cancelled: placed.length - live.length, sales: live.reduce((sum, o) => sum + o.total, 0), unpaid_count: unpaid.length,
      unpaid_total: unpaid.reduce((sum, o) => sum + o.total - (o.paid_part || 0), 0), other_currency: 0},
    top_items: Object.values(counts).sort((a, b) => b.quantity - a.quantity || b.revenue - a.revenue).slice(0, 10),
    close: close ? {...close, difference: close.counted_cash - close.expected_cash} : null,
  };
}

function hoursView() {
  return [...db.hours].sort((a, b) => a.weekday - b.weekday || a.opens.localeCompare(b.opens));
}

function validItem(fields) {
  const name = trimmed(fields.name), price = int(fields.price);
  if (!name || name.length > 120 || !(price >= 0 && price <= 10000000000)) throw invalid();
  const text = (value, max) => { const t = (value || '').trim(); if (t.length > max) throw invalid(); return t; };
  return {name, price, description: text(fields.description, 500), category: text(fields.category, 100), allergens: text(fields.allergens, 500)};
}

function photoUrl(form) {
  const file = form instanceof FormData ? form.get('photo') : null;
  if (!file?.size) throw bad('Choose an image');
  if (!['image/jpeg', 'image/png'].includes(file.type)) throw bad('Use a JPEG or PNG image');
  if (file.size > 5 * 1024 * 1024) throw new Fail(413, 'Image must be under 5 MB');
  return URL.createObjectURL(file);
}

/** Answers a request for /api/... as the server would. Same signature as fetch(). */
export async function demoFetch(url, init = {}) {
  db ||= load();
  const address = new URL(url, location.origin);
  const path = address.pathname.replace(/^\/api/, '');
  const method = (init.method || 'GET').toUpperCase();
  const route = routes.find(([m, pattern]) => m === method && pattern.test(path));
  try {
    if (!route) throw missing('Not found');
    let body = init.body ?? null;
    if (typeof body === 'string') body = JSON.parse(body);
    const result = await route[2](path.match(route[1]), body ?? {}, address.searchParams);
    if (method !== 'GET') save();
    if (result instanceof Response) return result;
    return new Response(JSON.stringify(result), {headers: {'Content-Type': 'application/json'}});
  } catch (error) {
    const status = error instanceof Fail ? error.status : error instanceof SyntaxError ? 400 : 500;
    if (status === 500) console.error(error);
    return new Response(JSON.stringify({detail: status === 500 ? 'Something went wrong' : error.message}), {status, headers: {'Content-Type': 'application/json'}});
  }
}
