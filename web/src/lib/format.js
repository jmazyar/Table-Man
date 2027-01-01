export const currencies = ['EUR', 'USD', 'GBP', 'CHF', 'CNY', 'CAD', 'AUD', 'INR', 'HKD', 'SGD', 'BRL', 'MXN', 'ARS', 'COP', 'PEN', 'NGN', 'GHS', 'ZAR', 'KES', 'THB', 'MYR', 'IDR', 'VND'];

/** Currencies paid in whole units only (no cents in practice), with large menu prices. */
export const wholeUnits = currency => ['IDR', 'VND'].includes(currency);

/** Attributes of a price field in the currency: up to 100 million units for IDR and VND. */
export const priceInput = currency => wholeUnits(currency) ? {max: '100000000', step: '1'} : {max: '100000', step: '0.01'};

// Making a number format is slow next to using one, and long lists show many prices: one per currency.
const formats = new Map();
export function money(value, currency) {
  const code = currency || 'EUR';
  let format = formats.get(code);
  if (!format) {
    format = new Intl.NumberFormat(undefined, {style: 'currency', currency: code, ...(wholeUnits(code) ? {maximumFractionDigits: 0} : {})});
    formats.set(code, format);
  }
  return format.format((Number(value) || 0) / 100);
}

export const dateTime = value => new Date(value).toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'});
export const time = value => new Date(value).toLocaleTimeString(undefined, {hour: '2-digit', minute: '2-digit'});
export const dayLabel = value => new Date(value).toLocaleDateString(undefined, {weekday: 'long', day: 'numeric', month: 'long'});

/** Minutes since the given time, for kitchen tickets. */
export const minutesAgo = value => Math.max(0, Math.round((Date.now() - new Date(value).getTime()) / 60000));

/** Where the app is served from: "/" normally, a sub-folder for the online demo. */
export const base = import.meta.env.BASE_URL;

/** The restaurant slug in a /r/<slug> path, or null. */
export const slugFromPath = pathname => {
  const match = pathname.slice(base.length - 1).match(/^\/r\/([^/]+)\/?$/);
  return match ? decodeURIComponent(match[1]) : null;
};

/** True when this page was opened as localhost, an address other devices cannot use. */
export const isLocalAddress = () => ['localhost', '127.0.0.1', '::1', '[::1]'].includes(location.hostname);

// The origin used in links and QR codes. The dashboard sets it to the server's network address
// when it was opened as localhost, so printed codes work on guests' phones.
let shareOrigin = null;
export const setShareOrigin = origin => { shareOrigin = origin; };

/** This server's address as other devices on the network reach it, such as http://192.168.1.20:8080. */
export const shareBase = () => shareOrigin || location.origin;

/** The dashboard address for staff devices. */
export const dashboardUrl = () => `${shareOrigin || location.origin}${base}?owner=1`;

export const restaurantUrl = (slug, table) =>
  `${shareOrigin || location.origin}${base}r/${encodeURIComponent(slug)}${table ? `?table=${table}#guest-menu` : ''}`;

export const fulfillmentLabel = order =>
  order.table_number != null ? `Table ${order.table_number}`
    : ({delivery: 'Delivery', eat_in: 'Eat in', takeaway: 'Takeaway', table: 'Table'})[order.fulfillment] || 'Takeaway';

export const orderStatuses = ['new', 'accepted', 'preparing', 'ready', 'completed', 'cancelled'];
export const orderStatusLabel = {
  awaiting_payment: 'Waiting for payment', new: 'Received', accepted: 'Accepted', preparing: 'Being prepared', ready: 'Ready', completed: 'Completed', cancelled: 'Cancelled',
};
export const reservationStatuses = ['pending', 'confirmed', 'seated', 'no_show', 'declined', 'cancelled'];
export const reservationStatusLabel = {
  pending: 'Pending', confirmed: 'Confirmed', seated: 'Seated', no_show: 'No-show', declined: 'Declined', cancelled: 'Cancelled',
};
export const requestLabel = {assistance: 'Assistance requested', water: 'Water requested', bill: 'Bill requested'};
export const weekdays = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];

/** Groups repeated item ids into [{id, count}] while keeping first-seen order. */
export function countItems(ids) {
  const counts = new Map();
  ids.forEach(id => counts.set(id, (counts.get(id) || 0) + 1));
  return [...counts].map(([id, count]) => ({id, count}));
}

/** Groups order item snapshots by name for display, e.g. "2 × Soup". */
export function summarizeItems(items) {
  const counts = new Map();
  items.forEach(item => counts.set(item.name, (counts.get(item.name) || 0) + 1));
  return [...counts].map(([name, count]) => ({name, count}));
}

export const localDateInput = (date = new Date()) => {
  const offset = date.getTimezoneOffset() * 60000;
  return new Date(date.getTime() - offset).toISOString().slice(0, 10);
};

/** Languages written right to left. */
const RTL = ['ar', 'fa', 'he', 'ur'];
export const direction = code => RTL.includes(code) ? 'rtl' : undefined;

/** The first of the browser's languages that the menu offers, such as "de" for de-AT, or null. */
export function preferredLanguage(offered, wanted = navigator.languages || [navigator.language]) {
  for (const tag of wanted.filter(Boolean)) {
    const lower = tag.toLowerCase();
    const chinese = lower.startsWith('zh') ? (/-(tw|hk|mo|hant)/.test(lower) ? 'zh-Hant' : 'zh-Hans') : null;
    const match = offered.find(code => code.toLowerCase() === lower) || (chinese && offered.includes(chinese) ? chinese : null)
      || offered.find(code => code.toLowerCase() === lower.split('-')[0]);
    if (match) return match;
  }
  return null;
}

/** A menu item, category or allergen text in `lang`, falling back to the menu's own language. */
export function translator(languages, lang) {
  const own = !languages || !lang || lang === languages.base;
  const field = (item, name) => (own ? null : item.translations?.[lang]?.[name]) || item[name];
  return {
    name: item => field(item, 'name'),
    description: item => field(item, 'description'),
    allergens: item => field(item, 'allergens'),
    category: category => (own ? null : languages.categories?.[lang]?.[category]) || category,
  };
}

/** A tax rate in hundredths of a percent, such as 1900 → "19 %". */
export const percent = rate => `${(rate / 100).toLocaleString(undefined, {maximumFractionDigits: 2})} %`;

/** Payment providers' names. */
export const providerNames = {stripe: 'Stripe', mollie: 'Mollie', paypal: 'PayPal', razorpay: 'Razorpay', mercadopago: 'Mercado Pago', paystack: 'Paystack', sumup: 'SumUp'};
/** Booking sites and delivery apps that orders and bookings come from (services.rs). */
export const serviceNames = {thefork: 'TheFork', opentable: 'OpenTable', collins: 'Collins', mergeport: 'Mergeport', ifood: 'iFood', hubrise: 'HubRise'};

/** Delivery apps staff can pick when typing in an app's order, with the countries where each is
 * common: the order screen offers those of the restaurant's country first. */
export const DELIVERY_APPS = [
  ['ubereats', 'Uber Eats', 'US CA MX AU NZ JP TW GB IE FR BE NL DE ES PT CH CL CR GT PA DO ZA KE'],
  ['doordash', 'DoorDash', 'US CA AU NZ JP DE'],
  ['grubhub', 'Grubhub', 'US'],
  ['skipthedishes', 'SkipTheDishes', 'CA'],
  ['deliveroo', 'Deliveroo', 'GB IE FR BE IT AE KW QA HK SG'],
  ['justeat', 'Just Eat', 'GB IE ES IT CH DK'],
  ['lieferando', 'Lieferando', 'DE AT'],
  ['thuisbezorgd', 'Thuisbezorgd', 'NL'],
  ['takeaway', 'Takeaway.com', 'BE LU'],
  ['pyszne', 'Pyszne.pl', 'PL'],
  ['wolt', 'Wolt', 'FI SE NO DK EE LV LT PL CZ SK HU HR SI RS GR CY MT DE AT LU JP IL KZ GE AZ'],
  ['foodora', 'foodora', 'SE NO AT HU CZ FI'],
  ['bolt', 'Bolt Food', 'EE LV LT PL CZ SK HR GE UA MT'],
  ['glovo', 'Glovo', 'ES IT PT PL RO UA GE KZ MA KE NG GH UG CI'],
  ['talabat', 'talabat', 'AE KW QA BH OM JO EG IQ'],
  ['yemeksepeti', 'Yemeksepeti', 'TR'],
  ['trendyol', 'Trendyol Yemek', 'TR'],
  ['swiggy', 'Swiggy', 'IN'],
  ['zomato', 'Zomato', 'IN'],
  ['foodpanda', 'foodpanda', 'TW HK SG MY TH PH PK BD KH LA'],
  ['grab', 'GrabFood', 'SG MY TH PH VN ID KH MM'],
  ['gofood', 'GoFood', 'ID'],
  ['shopeefood', 'ShopeeFood', 'ID VN'],
  ['baemin', 'Baemin', 'KR'],
  ['coupangeats', 'Coupang Eats', 'KR'],
  ['demaecan', 'Demae-can', 'JP'],
  ['menulog', 'Menulog', 'AU NZ'],
  ['ifood', 'iFood', 'BR'],
  ['rappi', 'Rappi', 'CO MX BR AR CL PE EC CR UY'],
  ['pedidosya', 'PedidosYa', 'AR UY PY BO CL EC CR DO GT HN NI PA SV VE PE'],
  ['didifood', 'DiDi Food', 'MX CO CR'],
  ['mrd', 'Mr D', 'ZA'],
];
/** Courier services for the restaurant's own deliveries (couriers.rs), and where a courier is. */
export const COURIERS = {doordash_drive: 'DoorDash', stuart: 'Stuart'};
export const courierStatusLabel = {requested: 'Looking for a courier', assigned: 'Courier on the way to you', at_pickup: 'Courier is here',
  picked_up: 'On the way to the guest', delivered: 'Delivered', cancelled: 'Courier called off'};

/** Where an order came from, for its badge: a connected service, an app staff picked, or another app. */
export const sourceName = key => serviceNames[key] || DELIVERY_APPS.find(([id]) => id === key)?.[1] || (key === 'other' ? 'a delivery app' : key);

/** The currency of a country, among the currencies TableMan offers. */
const COUNTRY_CURRENCY = {
  EUR: 'AD AT BE BL CY DE EE ES FI FR GF GP GR HR IE IT LT LU LV MC ME MF MQ MT NL PM PT RE SI SK SM VA YT',
  USD: 'AS EC GU MP PA PR SV TL US VI', GBP: 'GB GG IM JE', CHF: 'CH LI', CNY: 'CN', CAD: 'CA', AUD: 'AU', INR: 'IN', HKD: 'HK',
  SGD: 'SG', BRL: 'BR', MXN: 'MX', ARS: 'AR', COP: 'CO', PEN: 'PE', NGN: 'NG', GHS: 'GH', ZAR: 'ZA', KES: 'KE', THB: 'TH',
  MYR: 'MY', IDR: 'ID', VND: 'VN',
};
export const currencyFor = country => Object.keys(COUNTRY_CURRENCY).find(code => COUNTRY_CURRENCY[code].split(' ').includes(country)) || null;

/** This browser's country, from its language settings (such as de-AT → AT), or ''. */
export const browserCountry = () => (navigator.languages || [navigator.language]).map(l => (l || '').split('-')[1]).find(r => /^[A-Z]{2}$/.test(r || '')) || '';
