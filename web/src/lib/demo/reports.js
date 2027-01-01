/** Reports over a range of days, the orders as CSV, and the end-of-day report (reports.rs). */
import {bad, DAY, dayKey, int, iso, localZone, parseDay, trimmed} from './util.js';
import {db, r} from './state.js';
import {includedTax} from './checkout.js';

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

/** The end-of-day report for a day in this browser's time zone, as reports.rs makes it. */
function dayReport(date) {
  const day = date || dayKey(Date.now());
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day)) throw bad('Enter dates as YYYY-MM-DD');
  const start = parseDay(day).getTime(), end = start + DAY;
  const within = time => { const t = Date.parse(time); return t >= start && t < end; };
  const takings = {};
  const add = (method, amount) => { takings[method] ||= {amount: 0, payments: 0}; takings[method].amount += amount; takings[method].payments += 1; };
  db.orders.filter(o => o.payment_status === 'paid' && o.paid_at && within(o.paid_at) && o.total - (o.paid_part || 0) > 0)
    .forEach(o => add(['cash', 'card', 'transfer', 'online', 'delivery_app', 'other'].includes(o.payment_method) ? o.payment_method : 'unrecorded', o.total - (o.paid_part || 0)));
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
  const labels = {cash: 'Cash', card: 'Card', transfer: 'Bank transfer', online: 'Online and app payments', delivery_app: 'Paid in delivery apps', other: 'Other', unrecorded: 'Not recorded'};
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

export const reportRoutes = [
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

  ['GET', /^\/reports$/, (m, body, query) => report(query)],
  ['GET', /^\/reports\/orders\.csv$/, (m, body, query) => csv(query)],
];
