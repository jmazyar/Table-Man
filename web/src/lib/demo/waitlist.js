/** The waitlist at the door, joined from a QR code or by staff. */
import {bad, HOUR, int, invalid, iso, missing, OK, token, trimmed} from './util.js';
import {checkSlug, checkTable, db, findBy, nextId, r, withoutToken} from './state.js';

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

export const waitlistRoutes = [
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
];
