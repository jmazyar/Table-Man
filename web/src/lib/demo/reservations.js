/** Bookings: the same rules as the server, in this browser's time zone (reservations.rs). */
import {bad, DAY, Fail, HOUR, int, invalid, iso, localZone, MINUTE, missing, OK, parseDay, token, trimmed} from './util.js';
import {checkSlug, checkTable, db, findBy, nextId, r, withoutToken} from './state.js';
import {hoursView} from './restaurant.js';

const reservationView = withoutToken;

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

export const reservationRoutes = [
  ['GET', /^\/reservations\/calendar$/, () => { throw bad('The bookings calendar works in TableMan on your own computer, not in this demo.'); }],
  ['POST', /^\/reservations\/calendar$/, () => { throw bad('The bookings calendar works in TableMan on your own computer, not in this demo.'); }],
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
