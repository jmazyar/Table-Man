/** The self-order kiosk and the self-checkout, where guests scan the barcodes of products (kiosk.rs). */
import {bad, Fail, iso, missing} from './util.js';
import {db} from './state.js';
import {addonsOn} from './addons.js';
import {placeOrder} from './orders.js';
import {fromKiosk} from './checkout.js';

const KIOSK_DEFAULTS = {card: true, qr: true, counter: true, print: true, eat_in: true, takeaway: true};
const kioskView = () => ({...KIOSK_DEFAULTS, ...db.kiosk});
function kioskOrder(id) {
  const order = db.orders.find(o => o.id === Number(id) && fromKiosk(o));
  if (!order) throw missing('Order not found');
  return {id: order.id, status: order.status, payment_status: order.payment_status, total: order.total, currency: order.currency, number: order.daily_number};
}

export const kioskRoutes = [
  ['GET', /^\/kiosk$/, () => kioskView()],
  ['PUT', /^\/kiosk$/, (m, body) => {
    const next = {...kioskView()};
    for (const key of Object.keys(KIOSK_DEFAULTS)) if (typeof body[key] === 'boolean') next[key] = body[key];
    if (!(next.card || next.qr || next.counter)) throw bad('Keep at least one way to pay.');
    if (!(next.eat_in || next.takeaway)) throw bad('Offer eating here, taking away, or both.');
    db.kiosk = next;
    return next;
  }],
  ['POST', /^\/kiosk\/orders$/, (m, body) => {
    if (!addonsOn().includes('kiosk')) throw new Fail(403, 'Self-order kiosk is turned off. A manager can turn it on under More → Add-ons.');
    const s = kioskView(), scan = Boolean(body.scan);
    const fulfillment = scan ? 'takeaway' : body.fulfillment;
    if (!(fulfillment === 'eat_in' ? s.eat_in : fulfillment === 'takeaway' ? s.takeaway || scan : false)) throw bad('Choose eat here or take away.');
    // Scanned goods paid at the counter wait as ready, so staff see them among the active orders until paid (kiosk.rs).
    const status = body.pay === 'now' && (s.card || s.qr) ? 'awaiting_payment' : body.pay === 'counter' && s.counter ? (scan ? 'ready' : 'new') : null;
    if (!status) throw bad('This way to pay is not offered here.');
    return placeOrder({items: body.items, fulfillment, request_id: body.request_id}, scan ? 'self_checkout' : 'kiosk', status);
  }],
  ['POST', /^\/kiosk\/orders\/(\d+)\/counter$/, m => {
    const order = db.orders.find(o => o.id === Number(m[1]) && fromKiosk(o));
    if (order?.status === 'awaiting_payment') Object.assign(order, {status: order.source === 'self_checkout' ? 'ready' : 'new', updated_at: iso(Date.now())});
    const view = kioskOrder(m[1]);
    if (view.status === 'cancelled') throw bad('This order was cancelled. Please order again.');
    return view;
  }],
  ['POST', /^\/kiosk\/orders\/(\d+)\/cancel$/, m => {
    const order = db.orders.find(o => o.id === Number(m[1]) && fromKiosk(o));
    if (order?.status === 'awaiting_payment' && order.payment_status === 'unpaid') Object.assign(order, {status: 'cancelled', updated_at: iso(Date.now())});
    return kioskOrder(m[1]);
  }],
  ['POST', /^\/kiosk\/orders\/(\d+)\/print$/, () => { throw bad('Receipt printers work in TableMan on your own computer, not in this demo.'); }],
];
