/** Tables, their bills, and guests' requests for water, help or the bill. */
import {bad, HOUR, int, invalid, iso, MINUTE, OK} from './util.js';
import {checkSlug, checkTable, db, findBy, nextId, r} from './state.js';
import {ACTIVE} from './orders.js';

export const tableRoutes = [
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
];
