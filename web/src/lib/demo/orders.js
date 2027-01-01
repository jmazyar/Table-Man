/** Orders: placing them from staff, guests and the kiosk, and moving them through the kitchen (orders.rs). */
import {bad, dayKey, Fail, int, invalid, iso, missing, OK, token, trimmed} from './util.js';
import {checkSlug, checkTable, db, findBy, nextId, r, withoutToken} from './state.js';

export const ACTIVE = ['new', 'accepted', 'preparing', 'ready'];

const orderView = withoutToken;

/** The day's next short number, counted from midnight (orders.rs). */
const dailyNumber = () => 1 + Math.max(0, ...db.orders.filter(o => dayKey(Date.parse(o.created_at)) === dayKey(Date.now())).map(o => o.daily_number || 0));

export function placeOrder(body, source, status = 'new') {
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
  if (placed) return {id: placed.id, status: placed.status, token: placed.public_token, total: placed.total, currency: placed.currency, number: placed.daily_number, repeated: true};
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
    status, fulfillment, payment_method: app ? 'delivery_app' : payment, payment_status: app ? 'paid' : 'unpaid', paid_at: app ? now : null,
    external_service: app, external_id: app ? appOrder : null,
    delivery_name: delivery ? name : null, delivery_phone: delivery ? phone : null, delivery_address: delivery ? address : null,
    note: trimmed(body.note), source, created_at: now, updated_at: now, public_token: token(), request_id: requestId, daily_number: dailyNumber(),
  };
  db.orders.push(order);
  return {id: order.id, status: order.status, token: order.public_token, total: order.total, currency: order.currency, number: order.daily_number};
}

export const orderRoutes = [
  ['POST', /^\/orders\/\d+\/courier$/, () => { throw bad('Couriers work in TableMan on your own computer, not in this demo.'); }],

  ['GET', /^\/orders$/, (m, body, query) => {
    if (query.get('active') === 'true') return db.orders.filter(o => ACTIVE.includes(o.status)).sort((a, b) => a.id - b.id).map(orderView);
    const status = query.get('status');
    return db.orders.filter(o => !status || o.status === status).sort((a, b) => b.id - a.id).slice(0, 200).map(orderView);
  }],
  ['POST', /^\/orders$/, (m, body) => placeOrder(body, 'staff')],
  ['POST', /^\/orders\/\d+\/ticket$/, () => { throw bad('Kitchen printers work in TableMan on your own computer, not in this demo.'); }],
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

  ['POST', /^\/public\/([^/]+)\/orders$/, (m, body) => {
    checkSlug(m[1]);
    if (r().ordering_enabled === false) throw bad('This restaurant does not take orders online. Please order with a member of staff.');
    return placeOrder(body, 'guest');
  }],
  ['GET', /^\/public\/([^/]+)\/orders\/([^/]+)$/, m => {
    checkSlug(m[1]);
    const o = db.orders.find(order => order.public_token === m[2]);
    if (!o) throw missing('Order not found');
    const {id, status, payment_status, payment_method, items, total, currency, fulfillment, table_number, created_at} = o;
    return {id, status, payment_status, payment_method, items, total, currency, fulfillment, table_number, created_at};
  }],
];
